use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use openloom_core::{AppError, StudioRuntimeStatus};
use serde_json::json;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::engine::job::ChildJobGuard;
use crate::events::EventSink;
use crate::studio::sdcpp::{stream_sdcpp_pipe_dynamic, SdCppInvocation, SdJobContext};

pub const SD_SERVER_PORT: u16 = 11437;

struct RunningSdServer {
    model_id: String,
    model_name: String,
    offload_to_cpu: bool,
    backend_override: Option<String>,
    cache_mode: Option<String>,
    model_args: Option<String>,
    lora_model_dir: Option<PathBuf>,
    vae_tiling: bool,
    child: Child,
    pid: Option<u32>,
    _job_guard: Option<ChildJobGuard>,
    last_activity: Instant,
    idle_ttl_secs: Option<u64>,
    job_ctx: Arc<std::sync::Mutex<Option<SdJobContext>>>,
    log_buf: Arc<Mutex<Vec<String>>>,
}

/// Manages a hot-resident `sd-server.exe` process on `127.0.0.1:11437` for fast
/// consecutive generations with conditioning caching and automatic idle GPU release.
#[derive(Clone)]
pub struct SdServerManager {
    inner: Arc<Mutex<Option<RunningSdServer>>>,
    pid_mirror: Arc<std::sync::Mutex<Option<u32>>>,
    in_flight: Arc<AtomicUsize>,
    client: reqwest::Client,
    reaper_started: Arc<AtomicBool>,
}

impl Default for SdServerManager {
    fn default() -> Self {
        Self::new()
    }
}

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
    if inv.flash_attention {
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

fn emit_runtime_status(sink: &Arc<dyn EventSink>, status: &StudioRuntimeStatus) {
    sink.emit_json(
        "studio://runtime-status",
        serde_json::to_value(status).unwrap_or_else(|_| json!({})),
    );
}

impl SdServerManager {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            inner: Arc::new(Mutex::new(None)),
            pid_mirror: Arc::new(std::sync::Mutex::new(None)),
            in_flight: Arc::new(AtomicUsize::new(0)),
            client,
            reaper_started: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn status(&self) -> StudioRuntimeStatus {
        let busy = self.in_flight.load(Ordering::SeqCst) > 0;
        let guard = self.inner.lock().await;
        match guard.as_ref() {
            Some(srv) => {
                let remaining = srv.idle_ttl_secs.map(|ttl| {
                    if busy {
                        ttl
                    } else {
                        ttl.saturating_sub(srv.last_activity.elapsed().as_secs())
                    }
                });
                StudioRuntimeStatus {
                    active: true,
                    busy,
                    model_id: Some(srv.model_id.clone()),
                    model_name: Some(srv.model_name.clone()),
                    idle_seconds_remaining: remaining,
                    backend: Some("sd-server".to_string()),
                }
            }
            None => StudioRuntimeStatus {
                active: false,
                busy: false,
                model_id: None,
                model_name: None,
                idle_seconds_remaining: None,
                backend: None,
            },
        }
    }

    /// Terminates any resident `sd-server` immediately and frees VRAM/RAM.
    pub async fn unload(&self, sink: Option<&Arc<dyn EventSink>>) {
        let existing = self.inner.lock().await.take();
        if let Ok(mut pid) = self.pid_mirror.lock() {
            *pid = None;
        }
        if let Some(mut srv) = existing {
            let _ = srv.child.kill().await;
            let _ = srv.child.wait().await;
        }
        if let Some(s) = sink {
            let st = StudioRuntimeStatus {
                active: false,
                busy: false,
                model_id: None,
                model_name: None,
                idle_seconds_remaining: None,
                backend: None,
            };
            emit_runtime_status(s, &st);
        }
    }

    /// Synchronous best-effort termination used during application exit.
    pub fn kill_sync(&self) {
        let pid = self.pid_mirror.lock().ok().and_then(|mut g| g.take());
        let Some(pid) = pid else {
            return;
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F", "/T"])
                .creation_flags(0x0800_0000)
                .status();
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("kill")
                .args(["-9", &pid.to_string()])
                .status();
        }
    }

    pub fn ensure_idle_reaper(&self, sink: Arc<dyn EventSink>) {
        if self
            .reaper_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let mgr = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15)).await;
                let should_unload = {
                    let busy = mgr.in_flight.load(Ordering::SeqCst) > 0;
                    let guard = mgr.inner.lock().await;
                    match guard.as_ref() {
                        Some(srv) if !busy => srv
                            .idle_ttl_secs
                            .is_some_and(|ttl| srv.last_activity.elapsed() >= Duration::from_secs(ttl)),
                        _ => false,
                    }
                };
                if should_unload {
                    tracing::info!("Unloading idle sd-server to release GPU memory");
                    mgr.unload(Some(&sink)).await;
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    async fn ensure_started(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        sink: &Arc<dyn EventSink>,
    ) -> Result<(Arc<std::sync::Mutex<Option<SdJobContext>>>, Arc<Mutex<Vec<String>>>), AppError> {
        let needs_restart = {
            let mut guard = self.inner.lock().await;
            if let Some(srv) = guard.as_mut() {
                if let Ok(Some(_)) = srv.child.try_wait() {
                    *guard = None;
                    true
                } else {
                    srv.idle_ttl_secs = idle_ttl_secs;
                    srv.model_id != model_id
                        || srv.offload_to_cpu != inv.offload_to_cpu
                        || srv.backend_override != inv.backend_override
                        || srv.cache_mode != inv.cache_mode
                        || srv.model_args != inv.model_args
                        || srv.lora_model_dir != inv.lora_model_dir
                        || srv.vae_tiling != inv.vae_tiling
                }
            } else {
                true
            }
        };

        if needs_restart {
            self.unload(None).await;
            let start_wait = Instant::now();
            let args = build_sd_server_args(inv, idle_ttl_secs);
            let mut cmd = Command::new(binary_path);
            cmd.args(&args)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if let Some(dir) = binary_path.parent() {
                cmd.current_dir(dir);
            }
            #[cfg(windows)]
            {
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            let mut child = cmd
                .spawn()
                .map_err(|e| AppError::EngineStartFailed(format!("Failed spawning sd-server: {e}")))?;
            let pid = child.id();
            let job_guard = pid.and_then(ChildJobGuard::attach);
            let job_ctx = Arc::new(std::sync::Mutex::new(None));
            let log_buf = Arc::new(Mutex::new(Vec::<String>::new()));

            if let Some(stdout) = child.stdout.take() {
                tokio::spawn(stream_sdcpp_pipe_dynamic(
                    stdout,
                    Arc::clone(sink),
                    Arc::clone(&job_ctx),
                    Arc::clone(&log_buf),
                ));
            }
            if let Some(stderr) = child.stderr.take() {
                tokio::spawn(stream_sdcpp_pipe_dynamic(
                    stderr,
                    Arc::clone(sink),
                    Arc::clone(&job_ctx),
                    Arc::clone(&log_buf),
                ));
            }

            if let Ok(mut pm) = self.pid_mirror.lock() {
                *pm = pid;
            }
            *self.inner.lock().await = Some(RunningSdServer {
                model_id: model_id.to_string(),
                model_name: model_name.to_string(),
                offload_to_cpu: inv.offload_to_cpu,
                backend_override: inv.backend_override.clone(),
                cache_mode: inv.cache_mode.clone(),
                model_args: inv.model_args.clone(),
                lora_model_dir: inv.lora_model_dir.clone(),
                vae_tiling: inv.vae_tiling,
                child,
                pid,
                _job_guard: job_guard,
                last_activity: Instant::now(),
                idle_ttl_secs,
                job_ctx,
                log_buf,
            });
            let st = self.status().await;
            emit_runtime_status(sink, &st);

            // Poll `/v1/models` until server finishes binding (up to 90s).
            let probe_url = format!("http://127.0.0.1:{SD_SERVER_PORT}/v1/models");
            let deadline = Instant::now() + Duration::from_secs(90);
            loop {
                if cancel.load(Ordering::SeqCst) {
                    self.unload(Some(sink)).await;
                    return Err(AppError::Internal("Cancelled".to_string()));
                }
                {
                    let mut guard = self.inner.lock().await;
                    if let Some(srv) = guard.as_mut() {
                        if let Ok(Some(status)) = srv.child.try_wait() {
                            let tail = srv.log_buf.lock().await.join(" | ");
                            let _ = status;
                            drop(guard);
                            self.unload(Some(sink)).await;
                            return Err(AppError::EngineStartFailed(format!(
                                "sd-server exited prematurely: {tail}"
                            )));
                        }
                    }
                }
                if let Ok(resp) = self
                    .client
                    .get(&probe_url)
                    .timeout(Duration::from_millis(800))
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        tracing::info!(
                            model = %model_name,
                            startup_ms = start_wait.elapsed().as_millis() as u64,
                            "sd-server ready on /v1/models"
                        );
                        break;
                    }
                }
                if Instant::now() >= deadline {
                    self.unload(Some(sink)).await;
                    return Err(AppError::EngineStartFailed(
                        "Timed out waiting for sd-server to become ready".to_string(),
                    ));
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }

        let guard = self.inner.lock().await;
        let srv = guard
            .as_ref()
            .ok_or_else(|| AppError::EngineStartFailed("sd-server missing".to_string()))?;
        let _ = srv.pid;
        Ok((Arc::clone(&srv.job_ctx), Arc::clone(&srv.log_buf)))
    }

    /// Generates a PNG image via the warm resident `sd-server`.
    #[allow(clippy::too_many_arguments)]
    pub async fn generate_t2i(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        job_id: &str,
        batch_item_index: usize,
        batch_item_total: usize,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError> {
        let url = format!("http://127.0.0.1:{SD_SERVER_PORT}/v1/images/generations");
        let body = json!({
            "prompt": build_sd_server_prompt_with_extra_args(inv),
            "size": format!("{}x{}", inv.width.max(64), inv.height.max(64)),
            "n": 1,
            "response_format": "b64_json",
        });
        let req = self.client.post(&url).json(&body);
        self.execute_image_request(
            binary_path,
            model_id,
            model_name,
            inv,
            idle_ttl_secs,
            cancel,
            job_id,
            batch_item_index,
            batch_item_total,
            "T2I",
            req,
            sink,
        )
        .await
    }

    /// Runs an image edit / reference-guided edit via the warm resident `sd-server`
    /// `/v1/images/edits` multipart endpoint.
    #[allow(clippy::too_many_arguments)]
    pub async fn edit_image(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        job_id: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError> {
        let mut image_paths: Vec<&Path> = Vec::new();
        if let Some(init) = inv.init_image.as_deref() {
            image_paths.push(init);
        }
        for r in &inv.reference_images {
            image_paths.push(r.as_path());
        }
        if image_paths.is_empty() {
            return Err(AppError::InvalidArgument(
                "sd-server edit_image requires at least one init or reference image".to_string(),
            ));
        }

        let boundary = format!("----OpenLoomBoundary{}", uuid::Uuid::new_v4().simple());
        let mut body = Vec::new();
        let prompt_env = build_sd_server_prompt_with_extra_args(inv);
        let size = format!("{}x{}", inv.width.max(64), inv.height.max(64));

        push_multipart_field(&mut body, &boundary, "prompt", &prompt_env);
        push_multipart_field(&mut body, &boundary, "size", &size);
        push_multipart_field(&mut body, &boundary, "n", "1");
        push_multipart_field(&mut body, &boundary, "response_format", "b64_json");

        for (idx, path) in image_paths.iter().enumerate() {
            let bytes = tokio::fs::read(path)
                .await
                .map_err(|e| AppError::Io(format!("Failed reading edit input image: {e}")))?;
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("image.png");
            let field_name = if image_paths.len() > 1 {
                "image[]"
            } else {
                "image"
            };
            let _ = idx;
            push_multipart_file(&mut body, &boundary, field_name, filename, "image/png", &bytes);
        }

        if let Some(mask_path) = inv.mask_image.as_deref() {
            let mask_bytes = tokio::fs::read(mask_path)
                .await
                .map_err(|e| AppError::Io(format!("Failed reading edit mask image: {e}")))?;
            push_multipart_file(
                &mut body,
                &boundary,
                "mask",
                "mask.png",
                "image/png",
                &mask_bytes,
            );
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        let url = format!("http://127.0.0.1:{SD_SERVER_PORT}/v1/images/edits");
        let req = self
            .client
            .post(&url)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);

        self.execute_image_request(
            binary_path,
            model_id,
            model_name,
            inv,
            idle_ttl_secs,
            cancel,
            job_id,
            1,
            1,
            "EDIT",
            req,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_image_request(
        &self,
        binary_path: &Path,
        model_id: &str,
        model_name: &str,
        inv: &SdCppInvocation,
        idle_ttl_secs: Option<u64>,
        cancel: &Arc<AtomicBool>,
        job_id: &str,
        batch_item_index: usize,
        batch_item_total: usize,
        op_label: &'static str,
        req: reqwest::RequestBuilder,
        sink: &Arc<dyn EventSink>,
    ) -> Result<Vec<u8>, AppError> {
        self.ensure_idle_reaper(Arc::clone(sink));
        sink.emit_json(
            "studio://job-progress",
            json!({
                "jobId": job_id,
                "phase": "loading_model",
                "currentStep": 0,
                "totalSteps": inv.steps,
                "percent": 5.0,
                "itemIndex": batch_item_index,
                "itemTotal": batch_item_total,
            }),
        );

        let (job_ctx, log_buf) = self
            .ensure_started(
                binary_path,
                model_id,
                model_name,
                inv,
                idle_ttl_secs,
                cancel,
                sink,
            )
            .await?;

        self.in_flight.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = job_ctx.lock() {
            *g = Some(SdJobContext {
                job_id: job_id.to_string(),
                batch_item_index,
                batch_item_total,
            });
        }
        emit_runtime_status(sink, &self.status().await);

        let req_start = Instant::now();
        let req_fut = req.send();
        let cancel_flag = Arc::clone(cancel);
        let cancel_fut = async move {
            while !cancel_flag.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        };

        let result = tokio::select! {
            _ = cancel_fut => {
                self.unload(Some(sink)).await;
                Err(AppError::Internal("Cancelled".to_string()))
            }
            resp = req_fut => {
                match resp {
                    Ok(r) => {
                        if !r.status().is_success() {
                            let status = r.status();
                            let txt = r.text().await.unwrap_or_default();
                            let tail = log_buf.lock().await.join(" | ");
                            Err(AppError::EngineStartFailed(format!(
                                "sd-server returned HTTP {status}: {txt} ({tail})"
                            )))
                        } else {
                            let decoded = parse_b64_image_response(r).await?;
                            tracing::info!(
                                op = op_label,
                                model = %model_name,
                                width = inv.width,
                                height = inv.height,
                                steps = inv.steps,
                                elapsed_ms = req_start.elapsed().as_millis() as u64,
                                "sd-server request completed"
                            );
                            Ok(decoded)
                        }
                    }
                    Err(e) => Err(AppError::EngineStartFailed(format!("sd-server HTTP failed: {e}"))),
                }
            }
        };

        if let Ok(mut g) = job_ctx.lock() {
            *g = None;
        }
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        if let Some(srv) = self.inner.lock().await.as_mut() {
            srv.last_activity = Instant::now();
        }
        emit_runtime_status(sink, &self.status().await);
        result
    }
}

fn push_multipart_field(buf: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    buf.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .as_bytes(),
    );
}

fn push_multipart_file(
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

async fn parse_b64_image_response(resp: reqwest::Response) -> Result<Vec<u8>, AppError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_sd_server_args_with_warm_cache_and_ttl() {
        let inv = SdCppInvocation {
            primary_path: PathBuf::from("C:/m/z_image_turbo-Q4_K_M.gguf"),
            is_modular_diffusion: true,
            vae_path: Some(PathBuf::from("C:/m/ae.safetensors")),
            llm_path: Some(PathBuf::from("C:/m/Qwen3-4B-Q4_K_M.gguf")),
            prompt: "minimal desk".to_string(),
            width: 768,
            height: 1344,
            steps: 8,
            cfg_scale: 1.0,
            sampler: Some("euler".to_string()),
            seed: Some(42),
            flash_attention: true,
            offload_to_cpu: false,
            backend_override: Some("te=cpu".to_string()),
            cache_mode: Some("easycache".to_string()),
            vae_tiling: true,
            threads: Some(6),
            ..Default::default()
        };
        let args = build_sd_server_args(&inv, Some(300));
        assert!(args.contains(&"--conditioning-cache-size".to_string()));
        assert!(args.contains(&"16".to_string()));
        assert!(args.contains(&"--mmap".to_string()));
        assert!(args.contains(&"--conv-direct".to_string()));
        assert!(args.contains(&"--weight-residency-ttl".to_string()));
        assert!(args.contains(&"300".to_string()));
        assert!(args.contains(&"-t".to_string()));
        assert!(args.contains(&"6".to_string()));
        assert!(args.windows(2).any(|w| w == ["--backend", "te=cpu"]));
        assert!(args.windows(2).any(|w| w == ["--cache-mode", "easycache"]));
        assert!(args.contains(&"--vae-tiling".to_string()));
        assert!(!args.contains(&"--offload-to-cpu".to_string()));

        let prompt_env = build_sd_server_prompt_with_extra_args(&inv);
        assert!(prompt_env.starts_with("minimal desk<sd_cpp_extra_args>"));
        assert!(prompt_env.contains("\"sample_params\":{"));
        assert!(prompt_env.contains("\"sample_steps\":8"));
        assert!(prompt_env.contains("\"sample_method\":\"euler\""));
        assert!(prompt_env.contains("\"txt_cfg\":1.0"));
        assert!(prompt_env.contains("\"seed\":42"));
    }
}
