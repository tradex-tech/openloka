mod args;
mod jobs;

pub use args::{
    build_sd_server_args, build_sd_server_args_with_port, build_sd_server_prompt_with_extra_args,
    build_sdcpp_v1_img_gen_payload, SD_SERVER_PORT,
};

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::{AppError, StudioRuntimeStatus};
use serde_json::json;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::engine::job::ChildJobGuard;
use crate::events::EventSink;
use crate::studio::sdcpp::{stream_sdcpp_pipe_dynamic, SdCppInvocation, SdJobContext};

#[derive(Debug, Clone, Default)]
pub struct SdServerCapabilities {
    pub cancel_generating: bool,
    pub cache: bool,
    pub vid_gen: bool,
}

struct RunningSdServer {
    port: u16,
    model_id: String,
    model_name: String,
    offload_to_cpu: bool,
    backend_override: Option<String>,
    model_args: Option<String>,
    lora_model_dir: Option<PathBuf>,
    vae_tiling: bool,
    capabilities: SdServerCapabilities,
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
}

impl Default for SdServerManager {
    fn default() -> Self {
        Self::new()
    }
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

    /// Checks whether the resident `sd-server` exceeded its idle TTL and unloads it if so.
    /// Invoked centrally by `ResourceGovernor`'s single unified reaper.
    pub async fn reap_if_idle(&self, sink: Option<&Arc<dyn EventSink>>) -> bool {
        let should_unload = {
            let busy = self.in_flight.load(Ordering::SeqCst) > 0;
            let guard = self.inner.lock().await;
            match guard.as_ref() {
                Some(srv) if !busy => srv
                    .idle_ttl_secs
                    .is_some_and(|ttl| srv.last_activity.elapsed() >= Duration::from_secs(ttl)),
                _ => false,
            }
        };
        if should_unload {
            tracing::info!("Unloading idle sd-server to release GPU memory");
            self.unload(sink).await;
            return true;
        }
        false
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
    ) -> Result<
        (
            u16,
            Arc<std::sync::Mutex<Option<SdJobContext>>>,
            Arc<Mutex<Vec<String>>>,
        ),
        AppError,
    > {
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
            let port = crate::fabric::resolve_available_loopback_port(SD_SERVER_PORT);
            let args = build_sd_server_args_with_port(inv, idle_ttl_secs, port);
            let mut cmd = Command::new(binary_path);
            cmd.args(&args)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if let Some(dir) = binary_path.parent() {
                cmd.current_dir(dir);
            }
            crate::engine::capabilities::apply_compiled_cache_env(&mut cmd);
            #[cfg(windows)]
            {
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            let mut child = cmd.spawn().map_err(|e| {
                AppError::EngineStartFailed(format!("Failed spawning sd-server: {e}"))
            })?;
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
                port,
                model_id: model_id.to_string(),
                model_name: model_name.to_string(),
                offload_to_cpu: inv.offload_to_cpu,
                backend_override: inv.backend_override.clone(),
                model_args: inv.model_args.clone(),
                lora_model_dir: inv.lora_model_dir.clone(),
                vae_tiling: inv.vae_tiling,
                capabilities: SdServerCapabilities::default(),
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

            let probe_url = format!("http://127.0.0.1:{port}/v1/models");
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
                        let probed_caps = self.probe_runtime_capabilities(port).await;
                        if let Some(srv) = self.inner.lock().await.as_mut() {
                            srv.capabilities = probed_caps.clone();
                        }
                        tracing::info!(
                            model = %model_name,
                            startup_ms = start_wait.elapsed().as_millis() as u64,
                            cancel_generating = probed_caps.cancel_generating,
                            vid_gen = probed_caps.vid_gen,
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
        Ok((
            srv.port,
            Arc::clone(&srv.job_ctx),
            Arc::clone(&srv.log_buf),
        ))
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
        let body = json!({
            "prompt": build_sd_server_prompt_with_extra_args(inv),
            "size": format!("{}x{}", inv.width.max(64), inv.height.max(64)),
            "n": 1,
            "response_format": "b64_json",
        });
        let client = self.client.clone();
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
            move |port| {
                let url = format!("http://127.0.0.1:{port}/v1/images/generations");
                client.post(&url).json(&body)
            },
            sink,
        )
        .await
    }

    pub(crate) fn parse_capabilities_json(val: &serde_json::Value) -> SdServerCapabilities {
        let vid_gen = val
            .get("supported_modes")
            .and_then(|m| m.as_array())
            .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("vid_gen")));
        let features = val.get("features").unwrap_or(val);
        SdServerCapabilities {
            cancel_generating: features
                .get("cancel_generating")
                .or_else(|| val.get("cancel_generating"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            cache: features
                .get("cache")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| val.get("cache").is_some()),
            vid_gen,
        }
    }

    async fn probe_runtime_capabilities(&self, port: u16) -> SdServerCapabilities {
        let url = format!("http://127.0.0.1:{port}/sdcpp/v1/capabilities");
        let Ok(resp) = self
            .client
            .get(&url)
            .timeout(Duration::from_millis(800))
            .send()
            .await
        else {
            return SdServerCapabilities::default();
        };
        let Ok(val) = resp.json::<serde_json::Value>().await else {
            return SdServerCapabilities::default();
        };
        Self::parse_capabilities_json(&val)
    }
}

#[cfg(test)]
mod tests;
