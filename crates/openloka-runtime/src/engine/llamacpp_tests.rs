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
        metadata_schema_version: 0,
        per_layer_embd_bytes: 0,
        kv_attention_layers: None,
        sliding_window: None,
        nextn_predict_layers: None,
        general_type: None,
        sampling_defaults: None,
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
    assert_eq!(engine.attempts.load(Ordering::SeqCst), 3);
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
    let no_warmup = vec![
        "-m".to_string(),
        "m.gguf".to_string(),
        "--no-warmup".to_string(),
    ];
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

#[test]
fn classify_failure_detects_unsupported_architecture() {
    let eng = LlamaCppEngine::new();
    let kind = eng.classify_failure("llama_model_load: error loading model: unknown model architecture: 'qwen5'");
    assert!(matches!(kind, FailureKind::UnsupportedArchitecture(_)));
    let kind2 = eng.classify_failure("error loading model vocabulary: unsupported gguf format");
    assert!(matches!(kind2, FailureKind::UnsupportedArchitecture(_)));
}

struct MockDraftFailEngine {
    attempts: AtomicUsize,
    saw_no_draft: Arc<Mutex<bool>>,
}

#[async_trait]
impl ExecutionBackend for MockDraftFailEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::LlamaCpp
    }
    fn capabilities(&self, _: &Path, backend: BackendKind) -> BackendCapabilities {
        BackendCapabilities::from_llama_cli(&openloka_core::LlamaCliCapabilities::all_enabled(), backend)
    }
    fn build_args(&self, plan: &LaunchPlan, model_path: &str, host: &str, port: u16) -> Vec<String> {
        openloka_core::planner::build_llama_cli_args(plan, model_path, host, port)
    }
    async fn start(
        &self,
        _: &Path,
        args: &[String],
        _: u16,
        _: Arc<dyn EventSink>,
    ) -> Result<RunningEngineProcess, AppError> {
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
        if attempt == 0 {
            assert!(args.contains(&"--spec-type".to_string()));
            return Err(AppError::EngineStartFailed(
                "failed to load draft model: incompatible vocab size".to_string(),
            ));
        }
        *self.saw_no_draft.lock().unwrap() =
            !args.contains(&"--spec-type".to_string()) && !args.contains(&"-md".to_string());
        Err(AppError::Internal("REACHED_BASE_RETRY".to_string()))
    }
    fn classify_failure(&self, stderr_tail: &str) -> FailureKind {
        LlamaCppEngine::new().classify_failure(stderr_tail)
    }
}

#[tokio::test]
async fn speculative_drafter_failure_retries_base_model_cleanly() {
    let meta = sample_meta_moe();
    let mut plan = compute_launch_plan(&sample_hw(), &meta, None);
    plan.draft_model_path = Some("bad_draft.gguf".to_string());
    plan.spec_type = Some("draft-simple".to_string());
    plan.spec_draft_n_max = Some(6);
    plan.spec_draft_p_min = Some(0.5);
    plan.spec_draft_kv_type = Some(openloka_core::KvCacheType::Q4_0);
    let sink = Arc::new(RecordingEventSink::new());
    let flag = Arc::new(Mutex::new(false));
    let engine = MockDraftFailEngine {
        attempts: AtomicUsize::new(0),
        saw_no_draft: flag.clone(),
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
    assert!(matches!(res, Err(AppError::Internal(s)) if s == "REACHED_BASE_RETRY"));
}
