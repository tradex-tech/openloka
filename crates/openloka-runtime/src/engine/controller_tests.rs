use std::sync::Arc;

use crate::engine::controller::{detect_non_standalone_model, RuntimeController};
use crate::engine::ActiveProcessSlot;
use crate::events::{EventSink, NoopEventSink};

fn make_controller() -> RuntimeController {
    RuntimeController::new(ActiveProcessSlot::default())
}

#[tokio::test]
async fn heavy_studio_slot_unloads_idle_llm_when_enabled() {
    let ctrl = make_controller();
    let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
    ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string())
        .await;
    assert!(ctrl.is_running().await);

    let _slot = ctrl.acquire_heavy_studio_slot(true, sink).await.unwrap();
    assert!(!ctrl.is_running().await);
}

#[tokio::test]
async fn heavy_studio_slot_keeps_llm_when_auto_unload_disabled() {
    let ctrl = make_controller();
    let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
    ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string())
        .await;

    let _slot = ctrl.acquire_heavy_studio_slot(false, sink).await.unwrap();
    assert!(ctrl.is_running().await);
}

#[tokio::test]
async fn heavy_studio_slot_rejects_when_llm_stream_is_in_flight() {
    let ctrl = make_controller();
    let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
    ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string())
        .await;
    let _active = ctrl.acquire_in_flight().await;

    let err = ctrl
        .acquire_heavy_studio_slot(true, sink)
        .await
        .err()
        .unwrap();
    assert_eq!(err.code(), "ERR_RUNTIME_BUSY");
    assert!(ctrl.is_running().await);
}

#[test]
fn detect_non_standalone_model_blocks_drafters_and_mtp_heads() {
    assert_eq!(
        detect_non_standalone_model("C:/m/dflash-Muse-Glimmer-1.5-30B-Q8_0.gguf", "dflash"),
        Some("dflash")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/mtp-Qwen4-35B-A3B-Uncensored-Q8_0.gguf", "qwen4exp"),
        Some("mtp")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Qwen4-35B-A3B-UD-Q4_K_M-00001-of-00002.gguf", "qwen4exp"),
        None
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/mmproj-F16.gguf", "clip"),
        Some("auxiliary")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Dflash2-Q8_0.gguf", "qwen3"),
        Some("dflash")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Qwen4-35B-A3B-engram-IQ4_NL.gguf", "qwen3"),
        Some("auxiliary")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Huihui-Qwen4-35B-A3B-patch-all-5.gguf", "qwen3"),
        Some("auxiliary")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Heretic-V2-DenseOnly.gguf", "qwen3"),
        Some("auxiliary")
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Qwen3-8B-Q4_K_M.gguf", "qwen3"),
        None
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/granite-3b-code-instruct-Q4_K_M.gguf", "granite"),
        None
    );
    assert_eq!(
        detect_non_standalone_model("C:/m/Hermes-3-Llama-3.1-8B-Q4_K_M.gguf", "llama"),
        None
    );
}

#[test]
fn auto_pair_sibling_engram_attaches_ple_and_lazy_offload_when_table_shard_missing() {
    use crate::engine::controller::auto_pair_sibling_engram;
    use openloka_core::planner::{build_llama_cli_args, compute_launch_plan, GIB};
    use openloka_core::{
        BackendKind, GgufMetadata, HardwareSnapshot, ModelRecord, ModelSourceType,
        QuantQualityTier,
    };

    let tmp = std::env::temp_dir().join(format!(
        "openloka_ple_pair_{}",
        uuid::Uuid::new_v4().simple()
    ));
    let quant_dir = tmp.join("UD-Q3_K_XL");
    let engram_dir = tmp.join("engram");
    std::fs::create_dir_all(&quant_dir).unwrap();
    std::fs::create_dir_all(&engram_dir).unwrap();

    // Only shard 1 exists on disk; shard 2 is absent because user downloaded compact Q2_K Engram table.
    let shard1 = quant_dir.join("Qwen4-35B-A3B-UD-Q3_K_XL-00001-of-00002.gguf");
    let ple_q2 = engram_dir.join("Qwen4-35B-A3B-engram-Q2_K.gguf");
    std::fs::write(&shard1, b"stub-shard-1").unwrap();
    std::fs::write(&ple_q2, b"stub-engram-q2").unwrap();

    let meta = GgufMetadata {
        file_path: shard1.to_string_lossy().into_owned(),
        general_name: Some("Qwen4-35B-A3B".to_string()),
        architecture: "qwen4exp".to_string(),
        file_type: Some(15),
        quant_label: "UD-Q3_K_XL".to_string(),
        quant_quality_tier: QuantQualityTier::DynamicImatrix,
        gguf_version: 3,
        tensor_count: 911,
        metadata_kv_count: 68,
        block_count: 40,
        context_length: 262144,
        embedding_length: 2048,
        head_count: Some(16),
        head_count_kv: Some(2),
        key_length: Some(256),
        value_length: Some(256),
        expert_count: Some(256),
        expert_used_count: Some(8),
        is_moe: true,
        total_file_bytes: 18 * GIB,
        shard_count: 2,
        non_expert_bytes: 2 * GIB,
        expert_bytes_total: 16 * GIB,
        embedding_and_output_bytes: 800_000_000,
        per_layer_expert_bytes: (16 * GIB) / 40,
        per_layer_total_bytes: (17 * GIB) / 40,
        tokenizer_model: None,
        vocab_size: Some(248320),
        metadata_schema_version: openloka_core::GGUF_METADATA_SCHEMA_VERSION,
        per_layer_embd_bytes: 0,
        kv_attention_layers: Some(10),
        sliding_window: None,
        nextn_predict_layers: None,
        general_type: Some("model".to_string()),
        sampling_defaults: None,
    };
    let model = ModelRecord {
        id: "ple-test".to_string(),
        display_name: "Qwen4-35B-A3B".to_string(),
        path: shard1.to_string_lossy().into_owned(),
        source_type: ModelSourceType::Custom,
        directory_id: None,
        architecture: Some("qwen4exp".to_string()),
        quant_label: Some("UD-Q3_K_XL".to_string()),
        quant_quality_tier: QuantQualityTier::DynamicImatrix,
        file_size_bytes: 18 * GIB,
        shard_count: 2,
        is_moe: true,
        block_count: Some(40),
        expert_count: Some(256),
        max_context_len: Some(262144),
        metadata: Some(meta.clone()),
        last_used_at: None,
        created_at: 0,
        trust_tier: None,
        sha256_verified: false,
        template_audit_status: None,
        force_safe_template: false,
        traits: Vec::new(),
    };
    let hw = HardwareSnapshot {
        os: "Windows 11".to_string(),
        arch: "x86_64".to_string(),
        cpu_brand: "Test CPU".to_string(),
        physical_cores: 8,
        p_core_count: 4,
        logical_cores: 16,
        total_ram_bytes: 24 * GIB,
        free_ram_bytes: 16 * GIB,
        gpus: Vec::new(),
        selected_gpu_index: None,
        available_backends: vec![BackendKind::Cpu],
        recommended_backend: BackendKind::Cpu,
        captured_at_ms: 0,
        commit_total_bytes: None,
        commit_available_bytes: None,
    };

    let mut plan = compute_launch_plan(&hw, &meta, None);
    auto_pair_sibling_engram(&model, &meta, &hw, &mut plan);
    plan.cli_args = build_llama_cli_args(&plan, &model.path, "127.0.0.1", 11436);

    let expected_ple = ple_q2.to_string_lossy().into_owned();
    assert_eq!(plan.ple_path.as_deref(), Some(expected_ple.as_str()));
    assert_eq!(plan.lazy_mode.as_deref(), Some("on"));
    assert_eq!(plan.load_mode.as_deref(), Some("mmap"));
    assert!(plan
        .tensor_overrides
        .iter()
        .any(|o| o == "per_layer_token_embd=CPU"));
    assert!(plan
        .cli_args
        .windows(2)
        .any(|w| w[0] == "--ple" && w[1] == expected_ple));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
#[ignore = "Real-hardware UMA Full-GPU Direct Gemma-4-26B-A4B benchmark via RuntimeController"]
async fn real_uma_gemma4_26b_direct_launch_and_throughput_verify() {
    use std::path::PathBuf;
    use std::time::Instant;
    use openloka_core::{BackendKind, EngineKind, EngineRecord, ModelRecord, ModelSourceType};
    use crate::hardware::create_hardware_probe;

    let local_app = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
    let model_path = PathBuf::from(&local_app)
        .join("OpenLoka")
        .join("models")
        .join("gemma-4-26B-A4B-it-UD-IQ4_XS.gguf");
    assert!(model_path.exists(), "missing {}", model_path.display());

    let engines_root = PathBuf::from(&local_app).join("OpenLoka").join("engines");
    let mut llama_bin = None;
    if let Ok(entries) = std::fs::read_dir(&engines_root) {
        for e in entries.flatten() {
            let candidate = e.path().join("llama-server.exe");
            if candidate.exists() {
                llama_bin = Some(candidate);
                break;
            }
        }
    }
    let llama_bin = llama_bin.expect("missing installed llama-server.exe");

    let hw = create_hardware_probe().snapshot().await.expect("hw snapshot");
    let meta = openloka_core::gguf::parse_gguf_file(&model_path).expect("gguf parse");
    let model = ModelRecord {
        id: "verify-gemma4-26b".to_string(),
        display_name: "Gemma-4-26B-A4B-It".to_string(),
        path: model_path.to_string_lossy().into_owned(),
        source_type: ModelSourceType::Custom,
        directory_id: None,
        architecture: Some(meta.architecture.clone()),
        quant_label: Some(meta.quant_label.clone()),
        quant_quality_tier: meta.quant_quality_tier,
        file_size_bytes: meta.total_file_bytes,
        shard_count: meta.shard_count,
        is_moe: meta.is_moe,
        block_count: Some(meta.block_count),
        expert_count: meta.expert_count,
        max_context_len: Some(meta.context_length),
        metadata: Some(meta),
        last_used_at: None,
        created_at: 0,
        trust_tier: None,
        sha256_verified: false,
        template_audit_status: None,
        force_safe_template: false,
        traits: Vec::new(),
    };
    let engine = EngineRecord {
        id: "verify-llama-vk".to_string(),
        kind: EngineKind::LlamaCpp,
        version: "b13638".to_string(),
        backend: BackendKind::Vulkan,
        binary_path: llama_bin.to_string_lossy().into_owned(),
        sha256: None,
        is_active: true,
        installed_at_ms: 0,
    };

    let ctrl = make_controller();
    let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
    let t_load = Instant::now();
    let status = ctrl
        .start_model(&model, &engine, &hw, None, Arc::clone(&sink))
        .await
        .expect("start_model");
    let load_secs = t_load.elapsed().as_secs_f64();
    let plan = status.plan.expect("active plan");
    println!(
        "V5-205 RuntimeController Launch: load={load_secs:.2}s ngl={} cpu_moe_all={} moe_cache_fit={} load_mode={:?}",
        plan.gpu_layers, plan.cpu_moe_all, plan.moe_cache_fit, plan.load_mode
    );
    assert!(!plan.cpu_moe_all, "Gemma-4-26B must not use --cpu-moe on 32 GB UMA");
    assert!(plan.moe_cache_fit, "expected --moe-cache-fit");
    assert_eq!(plan.load_mode.as_deref(), Some("none"));

    let base_url = ctrl.active_internal_base_url().await.expect("base_url");
    let code_block = "pub fn merge_ranges(mut v: Vec<(i64, i64)>) -> Vec<(i64, i64)> {\n    v.sort_unstable_by_key(|x| x.0);\n    let mut out: Vec<(i64, i64)> = Vec::with_capacity(v.len());\n    for (s, e) in v {\n        if let Some(last) = out.last_mut().filter(|l| s <= l.1) {\n            last.1 = last.1.max(e);\n        } else {\n            out.push((s, e));\n        }\n    }\n    out\n}\n".repeat(8);
    let client = reqwest::Client::new();
    let resp: serde_json::Value = client
        .post(format!("{base_url}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": "gemma4",
            "temperature": 0.0,
            "max_tokens": 96,
            "messages": [
                { "role": "user", "content": format!("Review the following Rust code and explain its invariants concisely:\n```rust\n{code_block}\n```") }
            ]
        }))
        .send()
        .await
        .expect("completion send")
        .json()
        .await
        .expect("completion json");

    let _ = ctrl.stop_model(Arc::clone(&sink)).await.expect("stop_model");

    let timings = &resp["timings"];
    let prefill_tps = timings["prompt_per_second"].as_f64().unwrap_or(0.0);
    let decode_tps = timings["predicted_per_second"].as_f64().unwrap_or(0.0);
    println!(
        "V5-205 Real Timings: load={load_secs:.2}s | prefill={prefill_tps:.2} tok/s | decode={decode_tps:.2} tok/s"
    );
    assert!(prefill_tps >= 200.0, "expected >= 200 tok/s code prefill, got {prefill_tps:.2}");
    assert!(decode_tps >= 12.0, "expected >= 12.0 tok/s decode, got {decode_tps:.2}");
}
