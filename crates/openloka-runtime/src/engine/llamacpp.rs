use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use openloka_core::capabilities::apply_llama_capabilities;
use openloka_core::planner::build_llama_cli_args;
use openloka_core::planner::oom::{classify_oom, downgrade_plan_with_port};
use openloka_core::{
    AppError, BackendCapabilities, BackendKind, EngineKind, GgufMetadata, LaunchPlan,
};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::engine::capabilities::{
    apply_compiled_cache_env, build_isolated_path, probe_llama_capabilities,
};
use crate::engine::job::ChildJobGuard;
use crate::engine::{ExecutionBackend, FailureKind, RunningEngineProcess};
use crate::events::EventSink;

const MAX_STDERR_LINES: usize = 200;
const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(250);
const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(120);
const NVME_STRETCH_STARTUP_TIMEOUT: Duration = Duration::from_secs(240);
const WARMUP_TIMEOUT: Duration = Duration::from_secs(15);

fn resolve_startup_timeout(base_timeout: Duration, args: &[String]) -> Duration {
    if args.iter().any(|a| a == "--no-warmup") && base_timeout == DEFAULT_STARTUP_TIMEOUT {
        NVME_STRETCH_STARTUP_TIMEOUT
    } else {
        base_timeout
    }
}

pub struct LlamaCppEngine {
    startup_timeout: Duration,
}

impl LlamaCppEngine {
    pub fn new() -> Self {
        Self {
            startup_timeout: DEFAULT_STARTUP_TIMEOUT,
        }
    }

    pub fn with_timeout(startup_timeout: Duration) -> Self {
        Self { startup_timeout }
    }
}

impl Default for LlamaCppEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ExecutionBackend for LlamaCppEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::LlamaCpp
    }

    fn capabilities(&self, binary_path: &Path, backend: BackendKind) -> BackendCapabilities {
        BackendCapabilities::from_llama_cli(&probe_llama_capabilities(binary_path), backend)
    }

    fn build_args(
        &self,
        plan: &LaunchPlan,
        model_path: &str,
        bind_host: &str,
        bind_port: u16,
    ) -> Vec<String> {
        build_llama_cli_args(plan, model_path, bind_host, bind_port)
    }

    async fn start(
        &self,
        binary_path: &Path,
        args: &[String],
        bind_port: u16,
        sink: Arc<dyn EventSink>,
    ) -> Result<RunningEngineProcess, AppError> {
        if !binary_path.exists() {
            return Err(AppError::EngineNotFound(format!(
                "Engine binary not found: {}",
                binary_path.display()
            )));
        }

        let mut cmd = Command::new(binary_path);
        cmd.args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = binary_path.parent() {
            cmd.current_dir(dir);
            cmd.env("PATH", build_isolated_path(dir));
        }
        apply_compiled_cache_env(&mut cmd);
        if crate::engine::ioring_moe::is_ioring_sidecar_binary(binary_path) {
            cmd.env("OPENLOKA_IORING_MOE", "1");
            cmd.env(
                "OPENLOKA_IORING_QD",
                crate::engine::ioring_moe::DEFAULT_IORING_QUEUE_DEPTH.to_string(),
            );
            cmd.env("OPENLOKA_IORING_CACHE_MIB", "auto");
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|e| {
            AppError::EngineStartFailed(format!("Failed to spawn llama-server: {e}"))
        })?;
        let pid = child.id();
        let job_guard = pid.and_then(ChildJobGuard::attach);

        let stderr_tail: Arc<Mutex<VecDeque<String>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(MAX_STDERR_LINES)));
        let log_task = child.stderr.take().map(|stderr| {
            let tail = Arc::clone(&stderr_tail);
            let sink_clone = Arc::clone(&sink);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let level = if line.to_ascii_lowercase().contains("error") {
                        "error"
                    } else if line.to_ascii_lowercase().contains("warn") {
                        "warn"
                    } else {
                        "info"
                    };
                    if let Ok(mut buf) = tail.lock() {
                        if buf.len() >= MAX_STDERR_LINES {
                            buf.pop_front();
                        }
                        buf.push_back(line.clone());
                    }
                    sink_clone.emit_json("runtime://log", json!({ "line": line, "level": level }));
                }
            })
        });

        let mut proc = RunningEngineProcess {
            kind: EngineKind::LlamaCpp,
            pid,
            port: bind_port,
            child,
            job_guard,
            stderr_tail,
            log_task,
        };

        let health_url = format!("http://127.0.0.1:{bind_port}/health");
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let is_no_warmup = args.iter().any(|a| a == "--no-warmup");
        let effective_timeout = resolve_startup_timeout(self.startup_timeout, args);
        let deadline = Instant::now() + effective_timeout;

        loop {
            if let Ok(Some(status)) = proc.child.try_wait() {
                tokio::time::sleep(Duration::from_millis(80)).await;
                let tail = proc.tail_text();
                return match self.classify_failure(&tail) {
                    FailureKind::Oom => Err(AppError::EngineOom(tail)),
                    FailureKind::UnsupportedFlag(flag) => Err(AppError::EngineStartFailed(
                        format!("unsupported flag: {flag}\n{tail}"),
                    )),
                    FailureKind::UnsupportedArchitecture(detail) => {
                        Err(AppError::EngineUnsupported(format!(
                            "The active llama.cpp engine does not support this model architecture yet. Open Hardware & Engines to install the latest llama.cpp release.\n{detail}"
                        )))
                    }
                    FailureKind::Other(_) => Err(AppError::EngineStartFailed(format!(
                        "llama-server exited with status {status}: {tail}"
                    ))),
                };
            }

            if let Ok(resp) = client.get(&health_url).send().await {
                if resp.status().is_success() {
                    if !is_no_warmup {
                        run_silent_warmup(bind_port, &sink).await;
                    } else {
                        sink.emit_json(
                            "runtime://log",
                            json!({
                                "line": "Skipped startup warmup (--no-warmup) to avoid NVMe cold-scan stall",
                                "level": "info"
                            }),
                        );
                    }
                    return Ok(proc);
                }
            }

            if Instant::now() >= deadline {
                let tail = proc.tail_text();
                let _ = self.stop(proc).await;
                return Err(AppError::EngineStartFailed(format!(
                    "Timed out waiting for /health on port {bind_port}: {tail}"
                )));
            }

            tokio::time::sleep(HEALTH_POLL_INTERVAL).await;
        }
    }

    fn classify_failure(&self, stderr_tail: &str) -> FailureKind {
        let lower = stderr_tail.to_ascii_lowercase();
        let is_unsupported = lower.contains("unknown")
            || lower.contains("invalid")
            || lower.contains("unrecognized")
            || lower.contains("unsupported");
        if (is_unsupported || lower.contains("failed to load clip") || lower.contains("projector"))
            && (lower.contains("--mmproj") || lower.contains(" -mm") || lower.contains("projector"))
        {
            return FailureKind::UnsupportedFlag("--mmproj".to_string());
        }
        if (is_unsupported
            || lower.contains("failed")
            || lower.contains("incompatible")
            || lower.contains("vocab"))
            && (lower.contains("--spec-type")
                || lower.contains(" -md")
                || lower.contains("draft model")
                || lower.contains("speculative"))
        {
            return FailureKind::UnsupportedFlag("--spec-type".to_string());
        }
        if lower.contains("unknown model architecture")
            || lower.contains("unknown tensor")
            || lower.contains("unsupported gguf")
        {
            return FailureKind::UnsupportedArchitecture(stderr_tail.to_string());
        }
        if classify_oom(stderr_tail) {
            return FailureKind::Oom;
        }
        FailureKind::Other(stderr_tail.to_string())
    }
}

async fn run_silent_warmup(bind_port: u16, sink: &Arc<dyn EventSink>) {
    let warmup_started = Instant::now();
    let warmup_client = match reqwest::Client::builder().timeout(WARMUP_TIMEOUT).build() {
        Ok(c) => c,
        Err(_) => return,
    };
    let url = format!("http://127.0.0.1:{bind_port}/v1/chat/completions");
    let body = json!({
        "model": "warmup",
        "messages": [{ "role": "user", "content": "." }],
        "max_tokens": 4,
        "temperature": 0.0,
        "stream": false
    });
    match warmup_client.post(&url).json(&body).send().await {
        Ok(_) => {
            let ms = warmup_started.elapsed().as_millis();
            sink.emit_json(
                "runtime://log",
                json!({
                    "line": format!("Engine warmup completed in {ms} ms"),
                    "level": "info"
                }),
            );
        }
        Err(err) => {
            tracing::debug!(error = %err, "Silent warmup skipped or timed out");
        }
    }
}

/// Starts an engine using the initial plan, automatically gating unsupported CLI flags,
/// falling back once to text-only if `--mmproj` fails, and downgrading up to 2 times on OOM.
#[allow(clippy::too_many_arguments)]
pub async fn start_with_oom_fallback(
    engine: &dyn ExecutionBackend,
    binary_path: &Path,
    model_path: &str,
    meta: &GgufMetadata,
    initial_plan: &LaunchPlan,
    bind_host: &str,
    bind_port: u16,
    sink: Arc<dyn EventSink>,
) -> Result<(RunningEngineProcess, LaunchPlan), AppError> {
    let mut current_plan = initial_plan.clone();
    let caps = probe_llama_capabilities(binary_path);
    let gated = apply_llama_capabilities(&mut current_plan, &caps);
    if !gated.is_empty() {
        sink.emit_json(
            "runtime://log",
            json!({
                "line": format!("Gated unsupported llama.cpp flags via --help probe: {}", gated.join(", ")),
                "level": "warn"
            }),
        );
    }
    let mut mmproj_retried = false;
    let mut draft_retried = false;

    loop {
        let args = engine.build_args(&current_plan, model_path, bind_host, bind_port);
        match engine
            .start(binary_path, &args, bind_port, Arc::clone(&sink))
            .await
        {
            Ok(proc) => return Ok((proc, current_plan)),
            Err(err) => {
                let err_text = err.to_string();
                let kind = match &err {
                    AppError::EngineOom(_) => FailureKind::Oom,
                    _ => engine.classify_failure(&err_text),
                };

                match kind {
                    FailureKind::UnsupportedFlag(flag)
                        if flag == "--mmproj"
                            && !mmproj_retried
                            && current_plan.mmproj_path.is_some() =>
                    {
                        mmproj_retried = true;
                        current_plan.mmproj_path = None;
                        current_plan.image_max_tokens = None;
                        sink.emit_json(
                            "runtime://log",
                            json!({
                                "line": "Multimodal projector (--mmproj) failed to load; retrying in text-only mode.",
                                "level": "warn"
                            }),
                        );
                        continue;
                    }
                    FailureKind::UnsupportedFlag(flag)
                        if flag == "--spec-type"
                            && !draft_retried
                            && current_plan.draft_model_path.is_some() =>
                    {
                        draft_retried = true;
                        current_plan.draft_model_path = None;
                        current_plan.spec_type = None;
                        current_plan.spec_draft_n_max = None;
                        current_plan.spec_draft_p_min = None;
                        current_plan.spec_draft_kv_type = None;
                        sink.emit_json(
                            "runtime://log",
                            json!({
                                "line": "Speculative drafter failed to load; retrying base model without acceleration companion.",
                                "level": "warn"
                            }),
                        );
                        continue;
                    }
                    FailureKind::Oom => {
                        if let Some(next_plan) =
                            downgrade_plan_with_port(&current_plan, meta, bind_port)
                        {
                            sink.emit_json(
                                "runtime://fallback",
                                json!({
                                    "level": next_plan.fallback_level,
                                    "reasonCode": "ERR_ENGINE_OOM",
                                    "previousPlan": current_plan,
                                    "nextPlan": next_plan,
                                }),
                            );
                            current_plan = next_plan;
                            continue;
                        }
                        return Err(err);
                    }
                    _ => return Err(err),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "llamacpp_tests.rs"]
mod tests;
