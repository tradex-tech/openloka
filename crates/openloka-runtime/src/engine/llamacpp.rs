use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use openloka_core::capabilities::apply_llama_capabilities;
use openloka_core::planner::build_llama_cli_args;
use openloka_core::planner::oom::{classify_oom, downgrade_plan_with_port};
use openloka_core::{AppError, BackendCapabilities, BackendKind, EngineKind, GgufMetadata, LaunchPlan};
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

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::EngineStartFailed(format!("Failed to spawn llama-server: {e}")))?;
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
                    sink_clone.emit_json(
                        "runtime://log",
                        json!({ "line": line, "level": level }),
                    );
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
                // Wait briefly for stderr reader to flush final lines.
                tokio::time::sleep(Duration::from_millis(80)).await;
                let tail = proc.tail_text();
                return match self.classify_failure(&tail) {
                    FailureKind::Oom => Err(AppError::EngineOom(tail)),
                    FailureKind::UnsupportedFlag(flag) => {
                        Err(AppError::EngineStartFailed(format!("unsupported flag: {flag}\n{tail}")))
                    }
                    FailureKind::Other(_) => Err(AppError::EngineStartFailed(format!(
                        "llama-server exited with status {status}: {tail}"
                    ))),
                };
            }

            if let Ok(resp) = client.get(&health_url).send().await {
                if resp.status().is_success() {
                    if !is_no_warmup {
                        // Best-effort silent 1-token warmup to trigger GPU shader compilation during load.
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

/// Starts an engine using the initial plan, automatically:
/// - probing `binary --help` once to gate unsupported CLI flags cleanly before spawning,
/// - falling back once to text-only mode if a vision projector (`--mmproj`) fails to load at runtime, and
/// - downgrading up to 2 times via `downgrade_plan` on OOM failures (`runtime://fallback`).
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
                        if flag == "--mmproj" && !mmproj_retried && current_plan.mmproj_path.is_some() =>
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
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use openloka_core::planner::compute_launch_plan;
    use openloka_core::{BackendKind, GpuAdapter, HardwareSnapshot, QuantQualityTier};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample_meta_moe() -> GgufMetadata {
        GgufMetadata {
            file_path: "qwen3-30b.gguf".to_string(),
            general_name: Some("Qwen3-30B-A3B".to_string()),
            architecture: "qwen3moe".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 500,
            metadata_kv_count: 30,
            block_count: 48,
            context_length: 32768,
            embedding_length: 2048,
            head_count: Some(32),
            head_count_kv: Some(4),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: Some(128),
            expert_used_count: Some(8),
            is_moe: true,
            total_file_bytes: 17_500_000_000,
            shard_count: 1,
            non_expert_bytes: 2_500_000_000,
            expert_bytes_total: 15_000_000_000,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: 15_000_000_000 / 48,
            per_layer_total_bytes: 17_000_000_000 / 48,
            tokenizer_model: None,
            vocab_size: None,
        }
    }

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
            free_ram_bytes: 22 * 1024 * 1024 * 1024,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 16 * 1024 * 1024 * 1024,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    #[test]
    fn build_args_emits_expected_modern_flags() {
        let engine = LlamaCppEngine::new();
        let meta = sample_meta_moe();
        let mut plan = compute_launch_plan(&sample_hw(), &meta, None);

        let full = engine.build_args(&plan, "m.gguf", "127.0.0.1", 11436);
        assert!(full.windows(2).any(|w| w == ["--cache-reuse", "256"]));
        assert!(full.windows(2).any(|w| w == ["-t", "6"]));
        assert!(full.contains(&"--n-cpu-moe".to_string()));

        // Gemma-4 emits --swa-full, and mmproj emits --image-max-tokens.
        let mut gemma_meta = sample_meta_moe();
        gemma_meta.architecture = "gemma4".to_string();
        let mut gemma_plan = compute_launch_plan(&sample_hw(), &gemma_meta, None);
        assert!(gemma_plan.swa_full);
        gemma_plan.mmproj_path = Some("mmproj.gguf".to_string());
        gemma_plan.image_max_tokens = Some(1024);
        let gemma_args = engine.build_args(&gemma_plan, "g.gguf", "127.0.0.1", 11436);
        assert!(gemma_args.contains(&"--swa-full".to_string()));
        assert!(gemma_args.windows(2).any(|w| w == ["--image-max-tokens", "1024"]));

        // Capability gating removes unsupported flags cleanly before spawning.
        let minimal_caps = openloka_core::capabilities::parse_llama_help_capabilities("-m FILE");
        let gated = apply_llama_capabilities(&mut plan, &minimal_caps);
        assert!(gated.contains(&"--cache-reuse"));
        let stripped = engine.build_args(&plan, "m.gguf", "127.0.0.1", 11436);
        assert!(!stripped.contains(&"--cache-reuse".to_string()));
    }

    #[test]
    fn classify_failure_detects_oom_and_mmproj_runtime_error() {
        let engine = LlamaCppEngine::new();
        assert_eq!(
            engine.classify_failure("vk::OutOfDeviceMemoryError allocating kv"),
            FailureKind::Oom
        );
        assert_eq!(
            engine.classify_failure("error: failed to load clip projector --mmproj bad.gguf"),
            FailureKind::UnsupportedFlag("--mmproj".to_string())
        );
        assert!(matches!(
            engine.classify_failure("corrupted gguf header"),
            FailureKind::Other(_)
        ));
    }

    struct MockOomEngine {
        attempts: AtomicUsize,
        fail_until: usize,
        saw_no_mmproj: Arc<Mutex<bool>>,
    }

    #[async_trait]
    impl ExecutionBackend for MockOomEngine {
        fn kind(&self) -> EngineKind {
            EngineKind::LlamaCpp
        }

        fn build_args(
            &self,
            plan: &LaunchPlan,
            model_path: &str,
            bind_host: &str,
            bind_port: u16,
        ) -> Vec<String> {
            LlamaCppEngine::new().build_args(plan, model_path, bind_host, bind_port)
        }

        async fn start(
            &self,
            _binary_path: &Path,
            args: &[String],
            _bind_port: u16,
            _sink: Arc<dyn EventSink>,
        ) -> Result<RunningEngineProcess, AppError> {
            let n = self.attempts.fetch_add(1, Ordering::SeqCst);
            if !args.contains(&"--mmproj".to_string()) {
                *self.saw_no_mmproj.lock().unwrap() = true;
            }
            if n == 0 && self.fail_until == 99 {
                return Err(AppError::EngineStartFailed(
                    "failed to load clip projector --mmproj bad.gguf".to_string(),
                ));
            }
            if self.fail_until != 99 && n < self.fail_until {
                return Err(AppError::EngineOom("vk::OutOfDeviceMemoryError".to_string()));
            }
            Err(AppError::Internal(format!("REACHED_ATTEMPT_{n}")))
        }

        fn classify_failure(&self, stderr_tail: &str) -> FailureKind {
            LlamaCppEngine::new().classify_failure(stderr_tail)
        }
    }

    #[tokio::test]
    async fn oom_fallback_emits_two_downgrades_then_stops() {
        let meta = sample_meta_moe();
        let plan = compute_launch_plan(&sample_hw(), &meta, None);
        let sink = Arc::new(RecordingEventSink::new());
        let engine = MockOomEngine {
            attempts: AtomicUsize::new(0),
            fail_until: 5,
            saw_no_mmproj: Arc::new(Mutex::new(false)),
        };

        let res = start_with_oom_fallback(
            &engine,
            Path::new("llama-server.exe"),
            "m.gguf",
            &meta,
            &plan,
            "127.0.0.1",
            11436,
            sink.clone(),
        )
        .await;

        assert!(matches!(res, Err(AppError::EngineOom(_))));
        assert_eq!(engine.attempts.load(Ordering::SeqCst), 3); // Level 0, 1, 2
        let fallbacks = sink.events_named("runtime://fallback");
        assert_eq!(fallbacks.len(), 2);
        assert_eq!(fallbacks[0]["level"], 1);
        assert_eq!(fallbacks[1]["level"], 2);
    }

    #[tokio::test]
    async fn mmproj_runtime_failure_retries_text_only() {
        let meta = sample_meta_moe();
        let mut plan = compute_launch_plan(&sample_hw(), &meta, None);
        plan.mmproj_path = Some("bad_mmproj.gguf".to_string());
        plan.image_max_tokens = Some(1024);
        let sink = Arc::new(RecordingEventSink::new());
        let flag = Arc::new(Mutex::new(false));
        let engine = MockOomEngine {
            attempts: AtomicUsize::new(0),
            fail_until: 99,
            saw_no_mmproj: flag.clone(),
        };

        let res = start_with_oom_fallback(
            &engine,
            Path::new("llama-server.exe"),
            "m.gguf",
            &meta,
            &plan,
            "127.0.0.1",
            11436,
            sink,
        )
        .await;
        assert!(*flag.lock().unwrap());
        assert!(matches!(res, Err(AppError::Internal(s)) if s == "REACHED_ATTEMPT_1"));
    }

    #[test]
    fn resolve_startup_timeout_widens_only_default_for_no_warmup() {
        let regular = vec!["-m".to_string(), "m.gguf".to_string()];
        let no_warmup = vec!["-m".to_string(), "m.gguf".to_string(), "--no-warmup".to_string()];
        assert_eq!(
            resolve_startup_timeout(DEFAULT_STARTUP_TIMEOUT, &regular),
            DEFAULT_STARTUP_TIMEOUT
        );
        assert_eq!(
            resolve_startup_timeout(DEFAULT_STARTUP_TIMEOUT, &no_warmup),
            NVME_STRETCH_STARTUP_TIMEOUT
        );
        let custom = Duration::from_secs(10);
        assert_eq!(resolve_startup_timeout(custom, &no_warmup), custom);
    }
}
