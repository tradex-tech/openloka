use base64::Engine as _;
use openloom_core::AppError;
use serde_json::json;

use crate::studio::sdcpp::SdCppInvocation;

pub const SD_SERVER_PORT: u16 = 11437;

/// Builds the CLI args for launching `sd-server` with a pinned model and warm caches.
pub fn build_sd_server_args(inv: &SdCppInvocation, idle_ttl_secs: Option<u64>) -> Vec<String> {
    let mut args = vec![
        "--listen-ip".to_string(),
        "127.0.0.1".to_string(),
        "--listen-port".to_string(),
        SD_SERVER_PORT.to_string(),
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
    if let Some(cache) = inv
        .cache_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--cache-mode".to_string());
        args.push(cache.to_string());
    }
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

/// Encodes generation parameters into `sd-server`'s `<sd_cpp_extra_args>` prompt envelope.
/// `sd-server` expects sampling parameters nested under `sample_params` (`sample_steps`,
/// `sample_method`, and `guidance.txt_cfg`).
pub fn build_sd_server_prompt_with_extra_args(inv: &SdCppInvocation) -> String {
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
    let extra_json = serde_json::Value::Object(extra).to_string();
    format!("{}<sd_cpp_extra_args>{extra_json}</sd_cpp_extra_args>", inv.prompt)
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

