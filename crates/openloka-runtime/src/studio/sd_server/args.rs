use base64::Engine as _;
use openloka_core::AppError;
use serde_json::json;

use crate::studio::sdcpp::SdCppInvocation;

pub const SD_SERVER_PORT: u16 = 11437;

/// Builds the CLI args for launching `sd-server` with a pinned model and warm caches.
pub fn build_sd_server_args(inv: &SdCppInvocation, idle_ttl_secs: Option<u64>) -> Vec<String> {
    build_sd_server_args_with_port(inv, idle_ttl_secs, SD_SERVER_PORT)
}

/// Builds the CLI args for launching `sd-server` on an explicit loopback `port`.
pub fn build_sd_server_args_with_port(
    inv: &SdCppInvocation,
    idle_ttl_secs: Option<u64>,
    port: u16,
) -> Vec<String> {
    let mut args = vec![
        "--listen-ip".to_string(),
        "127.0.0.1".to_string(),
        "--listen-port".to_string(),
        port.to_string(),
        "--mmap".to_string(),
        "--conv-direct".to_string(),
        "auto".to_string(),
        "--conditioning-cache-size".to_string(),
        "16".to_string(),
    ];

    if let Some(ttl) = idle_ttl_secs {
        args.push("--weight-residency-ttl".to_string());
        args.push(ttl.to_string());
    } else {
        args.push("--weight-residency-ttl".to_string());
        args.push("-1".to_string());
    }

    if inv.is_modular_diffusion {
        args.push("--diffusion-model".to_string());
    } else {
        args.push("-m".to_string());
    }
    args.push(inv.primary_path.to_string_lossy().into_owned());

    if let Some(p) = &inv.vae_path {
        args.push("--vae".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.clip_l_path {
        args.push("--clip_l".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.t5xxl_path {
        args.push("--t5xxl".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_path {
        args.push("--llm".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_vision_path {
        args.push("--llm_vision".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(attn) = inv
        .attn_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--attn-type".to_string());
        args.push(attn.to_string());
    } else if inv.flash_attention {
        args.push("--diffusion-fa".to_string());
    }
    if inv.offload_to_cpu {
        args.push("--offload-to-cpu".to_string());
    }
    if let Some(backend) = inv
        .backend_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--backend".to_string());
        args.push(backend.to_string());
    }
    // Note: `--cache-mode` and `--cache-option` are passed per-request inside `<sd_cpp_extra_args>`
    // rather than baked into server startup flags, so toggling 4-step Lightning LoRA on/off never
    // restarts `sd-server` or reloads multi-gigabyte diffusion weights.
    if let Some(model_args) = inv
        .model_args
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--model-args".to_string());
        args.push(model_args.to_string());
    }
    if let Some(lora_dir) = &inv.lora_model_dir {
        args.push("--lora-model-dir".to_string());
        args.push(lora_dir.to_string_lossy().into_owned());
        args.push("--lora-apply-mode".to_string());
        args.push("auto".to_string());
    }
    if inv.vae_tiling {
        args.push("--vae-tiling".to_string());
    }
    if let Some(threads) = inv.threads.filter(|&t| t > 0) {
        args.push("-t".to_string());
        args.push(threads.to_string());
    }
    args
}

/// Extracts `<lora:stem:weight>` and `<lora:|high_noise|stem:weight>` tags from a prompt
/// for `sd-server`, returning `(clean_prompt, extra_args_lora_array)`.
/// `sd-server` ignores inline `<lora:...>` prompt tags and expects absolute file paths
/// under `extra_args.lora`.
pub fn extract_lora_tags_for_sd_server(
    prompt: &str,
    lora_model_dir: Option<&std::path::Path>,
) -> (String, Vec<serde_json::Value>) {
    let mut clean = String::with_capacity(prompt.len());
    let mut loras = Vec::new();
    let mut rest = prompt;
    while let Some(idx) = rest.find("<lora:") {
        clean.push_str(&rest[..idx]);
        let after = &rest[idx + 6..];
        let Some(end) = after.find('>') else {
            clean.push_str(&rest[idx..]);
            rest = "";
            break;
        };
        let body = &after[..end];
        let (is_high_noise, inner) = if let Some(stripped) = body.strip_prefix("|high_noise|") {
            (true, stripped)
        } else {
            (false, body)
        };
        let (raw_name, raw_weight) = match inner.rsplit_once(':') {
            Some((name, w)) => (name.trim(), w.trim()),
            None => (inner.trim(), "1.0"),
        };
        let weight = raw_weight.parse::<f64>().unwrap_or(1.0);
        if !raw_name.is_empty() {
            let filename = if raw_name.to_ascii_lowercase().ends_with(".safetensors") {
                raw_name.to_string()
            } else {
                format!("{raw_name}.safetensors")
            };
            let full_path = match lora_model_dir {
                Some(dir) => dir.join(&filename).to_string_lossy().into_owned(),
                None => filename,
            };
            loras.push(json!({
                "path": full_path,
                "multiplier": weight,
                "is_high_noise": is_high_noise,
            }));
        }
        rest = &after[end + 1..];
    }
    clean.push_str(rest);
    let collapsed = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    (collapsed, loras)
}

/// Encodes generation parameters into `sd-server`'s `<sd_cpp_extra_args>` prompt envelope.
/// `sd-server` expects sampling parameters nested under `sample_params` (`sample_steps`,
/// `sample_method`, and `guidance.txt_cfg`) and LoRA weights under `lora` with absolute paths.
pub fn build_sd_server_prompt_with_extra_args(inv: &SdCppInvocation) -> String {
    let (clean_prompt, loras) =
        extract_lora_tags_for_sd_server(&inv.prompt, inv.lora_model_dir.as_deref());

    let mut sample_params = serde_json::Map::new();
    sample_params.insert("sample_steps".to_string(), json!(inv.steps.max(1)));
    sample_params.insert(
        "guidance".to_string(),
        json!({ "txt_cfg": inv.cfg_scale }),
    );
    if let Some(s) = inv
        .sampler
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none")
    {
        sample_params.insert("sample_method".to_string(), json!(s));
    }

    let mut extra = serde_json::Map::new();
    extra.insert(
        "sample_params".to_string(),
        serde_json::Value::Object(sample_params),
    );
    if !loras.is_empty() {
        extra.insert("lora".to_string(), json!(loras));
    }
    if let Some(seed) = inv.seed {
        extra.insert("seed".to_string(), json!(seed));
    }
    if let Some(st) = inv.strength {
        extra.insert("strength".to_string(), json!(st.clamp(0.05, 1.0)));
    }
    if let Some(neg) = inv
        .negative_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        extra.insert("negative_prompt".to_string(), json!(neg));
    }
    match inv
        .cache_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(mode) => {
            extra.insert("cache_mode".to_string(), json!(mode));
            if let Some(opt) = inv
                .cache_option
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                extra.insert("cache_option".to_string(), json!(opt));
            }
        }
        None => {
            extra.insert("cache_mode".to_string(), json!("disabled"));
        }
    }
    let extra_json = serde_json::Value::Object(extra).to_string();
    format!("{clean_prompt}<sd_cpp_extra_args>{extra_json}</sd_cpp_extra_args>")
}


pub(super) fn push_multipart_field(buf: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    buf.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .as_bytes(),
    );
}

pub(super) fn push_multipart_file(
    buf: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) {
    buf.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    buf.extend_from_slice(bytes);
    buf.extend_from_slice(b"\r\n");
}

pub(super) async fn parse_b64_image_response(resp: reqwest::Response) -> Result<Vec<u8>, AppError> {
    let json_val: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::EngineStartFailed(format!("Invalid sd-server JSON: {e}")))?;
    let b64 = json_val
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("b64_json"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            AppError::EngineStartFailed(
                "sd-server response missing data[0].b64_json".to_string(),
            )
        })?;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| AppError::EngineStartFailed(format!("Invalid base64 image from sd-server: {e}")))
}

fn read_png_data_url(path: &std::path::Path) -> Result<String, AppError> {
    let bytes = std::fs::read(path)
        .map_err(|e| AppError::Io(format!("Failed reading image {}: {e}", path.display())))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/png;base64,{b64}"))
}

/// Builds the JSON payload for `sd-server`'s native async `POST /sdcpp/v1/img_gen` endpoint,
/// supporting T2I, Img2Img, Multi-Reference Edit, Mask Inpaint, per-request `cache_mode`/`cache_option`,
/// and LoRA arrays with `< 1s` non-destructive `/sdcpp/v1/jobs/<id>/cancel` support.
pub fn build_sdcpp_v1_img_gen_payload(inv: &SdCppInvocation) -> Result<serde_json::Value, AppError> {
    let (clean_prompt, loras) =
        extract_lora_tags_for_sd_server(&inv.prompt, inv.lora_model_dir.as_deref());

    let mut sample_params = serde_json::Map::new();
    sample_params.insert("sample_steps".to_string(), json!(inv.steps.max(1)));
    sample_params.insert(
        "guidance".to_string(),
        json!({ "txt_cfg": inv.cfg_scale }),
    );
    if let Some(s) = inv
        .sampler
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none")
    {
        sample_params.insert("sample_method".to_string(), json!(s));
    }

    let mut payload = serde_json::Map::new();
    payload.insert("prompt".to_string(), json!(clean_prompt));
    payload.insert("width".to_string(), json!(inv.width.max(64)));
    payload.insert("height".to_string(), json!(inv.height.max(64)));
    payload.insert("batch_count".to_string(), json!(1));
    payload.insert("output_format".to_string(), json!("png"));
    payload.insert(
        "sample_params".to_string(),
        serde_json::Value::Object(sample_params),
    );
    if let Some(seed) = inv.seed {
        payload.insert("seed".to_string(), json!(seed));
    }
    if let Some(neg) = inv
        .negative_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        payload.insert("negative_prompt".to_string(), json!(neg));
    }
    if !loras.is_empty() {
        payload.insert("lora".to_string(), json!(loras));
    }
    if let Some(init) = inv.init_image.as_deref() {
        payload.insert("init_image".to_string(), json!(read_png_data_url(init)?));
        if let Some(st) = inv.strength {
            payload.insert("strength".to_string(), json!(st.clamp(0.05, 1.0)));
        }
    }
    if !inv.reference_images.is_empty() {
        let mut refs = Vec::with_capacity(inv.reference_images.len());
        for r in &inv.reference_images {
            refs.push(read_png_data_url(r)?);
        }
        payload.insert("ref_images".to_string(), json!(refs));
        payload.insert("auto_resize_ref_image".to_string(), json!(true));
    }
    if let Some(mask) = inv.mask_image.as_deref() {
        payload.insert("mask_image".to_string(), json!(read_png_data_url(mask)?));
    }

    match inv
        .cache_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(mode) => {
            payload.insert("cache_mode".to_string(), json!(mode));
            if let Some(opt) = inv
                .cache_option
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                payload.insert("cache_option".to_string(), json!(opt));
            }
        }
        None => {
            payload.insert("cache_mode".to_string(), json!("disabled"));
        }
    }

    Ok(serde_json::Value::Object(payload))
}

pub(super) fn decode_completed_job_image(job_val: &serde_json::Value) -> Result<Vec<u8>, AppError> {
    let b64 = job_val
        .get("result")
        .and_then(|r| {
            r.get("images")
                .and_then(|arr| arr.as_array())
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("b64_json"))
                .and_then(|v| v.as_str())
                .or_else(|| r.get("b64_json").and_then(|v| v.as_str()))
        })
        .ok_or_else(|| {
            AppError::EngineStartFailed(
                "sd-server async job missing result.images[0].b64_json".to_string(),
            )
        })?;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| AppError::EngineStartFailed(format!("Invalid base64 image from sd-server job: {e}")))
}

