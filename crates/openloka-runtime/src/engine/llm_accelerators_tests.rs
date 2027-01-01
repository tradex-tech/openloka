use std::fs;
use uuid::Uuid;

use openloka_core::{
    evaluate_speculative_speedup_gate, GgufMetadata, ModelRecord, ModelSourceType,
    QuantQualityTier,
};

use crate::engine::lifecycle::resolve_auto_overrides_with_hw_fp;
use crate::engine::llm_accelerators::{
    get_speculative_gate_verdict, list_llm_accelerator_packs, remove_llm_accelerator_pack,
    save_speculative_gate_verdict, verify_and_finalize_drafter_gguf,
};
use crate::hub::security::SecurityGate;
use crate::store::Store;

fn sample_dense_model(id: &str) -> ModelRecord {
    let gib = 1024 * 1024 * 1024u64;
    let meta = GgufMetadata {
        file_path: "C:/models/Qwen3-14B-Q4_K_M.gguf".to_string(),
        general_name: Some("Qwen3-14B".to_string()),
        architecture: "qwen3".to_string(),
        file_type: Some(15),
        quant_label: "Q4_K_M".to_string(),
        quant_quality_tier: QuantQualityTier::BalancedRecommended,
        gguf_version: 3,
        tensor_count: 400,
        metadata_kv_count: 24,
        block_count: 48,
        context_length: 32768,
        embedding_length: 5120,
        head_count: Some(40),
        head_count_kv: Some(8),
        key_length: Some(128),
        value_length: Some(128),
        expert_count: None,
        expert_used_count: None,
        is_moe: false,
        total_file_bytes: 9 * gib,
        shard_count: 1,
        non_expert_bytes: 9 * gib,
        expert_bytes_total: 0,
        embedding_and_output_bytes: 500_000_000,
        per_layer_expert_bytes: 0,
        per_layer_total_bytes: 180_000_000,
        tokenizer_model: None,
        vocab_size: None,
        metadata_schema_version: 0,
        per_layer_embd_bytes: 0,
        kv_attention_layers: None,
        sliding_window: None,
        nextn_predict_layers: None,
        general_type: None,
        sampling_defaults: None,
    };
    ModelRecord {
        id: id.to_string(),
        display_name: "Qwen3-14B-Instruct".to_string(),
        path: meta.file_path.clone(),
        source_type: ModelSourceType::Custom,
        directory_id: None,
        architecture: Some("qwen3".to_string()),
        quant_label: Some("Q4_K_M".to_string()),
        quant_quality_tier: QuantQualityTier::BalancedRecommended,
        file_size_bytes: 9 * gib,
        shard_count: 1,
        is_moe: false,
        block_count: Some(48),
        expert_count: None,
        max_context_len: Some(32768),
        metadata: Some(meta),
        last_used_at: None,
        created_at: 0,
        trust_tier: None,
        sha256_verified: true,
        template_audit_status: None,
        force_safe_template: false,
        traits: Vec::new(),
    }
}

#[test]
fn verify_and_finalize_drafter_rejects_tampered_sha256_and_deletes_part() {
    let tmp = std::env::temp_dir().join(format!(
        "openloka_llm_accel_sha_{}",
        Uuid::new_v4().simple()
    ));
    fs::create_dir_all(&tmp).unwrap();
    let part = tmp.join("qwen3-0.6b-drafter-q4_k_m.gguf.part");
    let dest = tmp.join("qwen3-0.6b-drafter-q4_k_m.gguf");
    fs::write(&part, b"corrupted payload").unwrap();

    let err = verify_and_finalize_drafter_gguf(
        &part,
        &dest,
        "0000000000000000000000000000000000000000000000000000000000000000",
        false,
    )
    .unwrap_err();
    assert!(err.to_string().contains("ERR_SECURITY_SHA256_MISMATCH"));
    assert!(!part.exists(), "tampered .part file must be deleted");
    assert!(!dest.exists());

    fs::write(&part, b"valid-bytes").unwrap();
    let ok_sha = SecurityGate::compute_file_sha256(&part).unwrap();
    verify_and_finalize_drafter_gguf(&part, &dest, &ok_sha, false).unwrap();
    assert!(dest.exists());
    assert!(!part.exists());

    let packs = list_llm_accelerator_packs(&tmp);
    assert_eq!(packs.len(), 4);
    assert!(packs.iter().any(|p| p.id == "qwen3-0.6b-drafter-q4km" && p.installed));

    remove_llm_accelerator_pack(&tmp, "qwen3-0.6b-drafter-q4km").unwrap();
    assert!(!dest.exists());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn empirical_gate_verdict_persists_and_blocks_low_gain_drafter_auto_attach() {
    let store = Store::open_in_memory().unwrap();
    let gib = 1024 * 1024 * 1024u64;
    let draft_meta = GgufMetadata {
        file_path: "C:/models/qwen3-0.6b-drafter.gguf".to_string(),
        general_name: Some("Qwen3-0.6B".to_string()),
        architecture: "qwen3".to_string(),
        file_type: Some(15),
        quant_label: "Q4_K_M".to_string(),
        quant_quality_tier: QuantQualityTier::BalancedRecommended,
        gguf_version: 3,
        tensor_count: 200,
        metadata_kv_count: 20,
        block_count: 28,
        context_length: 32768,
        embedding_length: 1024,
        head_count: Some(16),
        head_count_kv: Some(8),
        key_length: Some(64),
        value_length: Some(64),
        expert_count: None,
        expert_used_count: None,
        is_moe: false,
        total_file_bytes: 396_705_472,
        shard_count: 1,
        non_expert_bytes: 396_705_472,
        expert_bytes_total: 0,
        embedding_and_output_bytes: 120_000_000,
        per_layer_expert_bytes: 0,
        per_layer_total_bytes: 10_000_000,
        tokenizer_model: None,
        vocab_size: None,
        metadata_schema_version: 0,
        per_layer_embd_bytes: 0,
        kv_attention_layers: None,
        sliding_window: None,
        nextn_predict_layers: None,
        general_type: None,
        sampling_defaults: None,
    };
    store
        .upsert_scanned_models(&[openloka_core::ScannedModel {
            id: "draft-06b".to_string(),
            display_name: "Qwen3-0.6B".to_string(),
            path: draft_meta.file_path.clone(),
            source_type: ModelSourceType::Custom,
            directory_id: None,
            metadata: draft_meta,
        }])
        .unwrap();

    let target = sample_dense_model("qwen3-14b-id");
    assert_eq!(target.file_size_bytes, 9 * gib);

    // 1. Passing gate verdict (1.42x >= 1.15x) -> auto-attaches drafter!
    let pass_v = evaluate_speculative_speedup_gate(
        target.id.clone(),
        target.display_name.clone(),
        Some("qwen3-0.6b-drafter-q4km".into()),
        "qwen3-0.6b-drafter.gguf".into(),
        "hwfp_zenbook".into(),
        10.0,
        14.2,
        280.0,
        390.0,
        12345,
    );
    assert!(pass_v.passed);
    save_speculative_gate_verdict(&store, &pass_v).unwrap();

    let ov_enabled =
        resolve_auto_overrides_with_hw_fp(&store, &target, None, None, Some("hwfp_zenbook"))
            .unwrap();
    assert_eq!(
        ov_enabled.draft_model_path.as_deref(),
        Some("C:/models/qwen3-0.6b-drafter.gguf")
    );

    // 2. Failing gate verdict (1.03x < 1.15x) -> 100% intercepted & auto-disabled!
    let fail_v = evaluate_speculative_speedup_gate(
        target.id.clone(),
        target.display_name.clone(),
        Some("qwen3-0.6b-drafter-q4km".into()),
        "qwen3-0.6b-drafter.gguf".into(),
        "hwfp_zenbook".into(),
        10.0,
        10.3,
        280.0,
        410.0,
        12346,
    );
    assert!(!fail_v.passed);
    save_speculative_gate_verdict(&store, &fail_v).unwrap();
    assert!(!get_speculative_gate_verdict(&store, "hwfp_zenbook", &target.id)
        .unwrap()
        .passed);

    let ov_blocked =
        resolve_auto_overrides_with_hw_fp(&store, &target, None, None, Some("hwfp_zenbook"))
            .unwrap();
    assert_eq!(
        ov_blocked.draft_model_path, None,
        "low-gain speculative pair must be 100% blocked from auto-attaching"
    );
}

#[tokio::test]
#[ignore = "Real-hardware Empirical Speedup Gate A/B verification on local llama-server"]
async fn real_empirical_speedup_gate_intercepts_low_gain_pair() {
    use std::path::PathBuf;
    use std::sync::Arc;
    use openloka_core::{BackendKind, EngineKind, EngineRecord};
    use crate::engine::controller::RuntimeController;
    use crate::engine::llm_accelerators::verify_speculative_speedup;
    use crate::engine::ActiveProcessSlot;
    use crate::events::{EventSink, NoopEventSink};
    use crate::fabric::perf::list_perf_profiles;
    use crate::hardware::create_hardware_probe;

    let local_app = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
    let shared_dir = PathBuf::from(&local_app)
        .join("OpenLoka")
        .join("models")
        .join("studio")
        .join("shared");
    let target_path = shared_dir.join("Qwen3VL-8B-Instruct-Q4_K_M.gguf");
    let heavy_draft_path = shared_dir.join("Qwen3-4B-Q4_K_M.gguf");
    assert!(target_path.exists(), "missing {}", target_path.display());
    assert!(heavy_draft_path.exists(), "missing {}", heavy_draft_path.display());

    let engines_root = PathBuf::from(&local_app).join("OpenLoka").join("engines");
    let llama_bin = std::fs::read_dir(&engines_root)
        .unwrap()
        .flatten()
        .map(|e| e.path().join("llama-server.exe"))
        .find(|p| p.exists())
        .expect("missing installed llama-server.exe");

    let store = Store::open_in_memory().unwrap();
    store
        .upsert_engine(&EngineRecord {
            id: "gate-llama-vk".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b13638".to_string(),
            backend: BackendKind::Vulkan,
            binary_path: llama_bin.to_string_lossy().into_owned(),
            sha256: None,
            is_active: true,
            installed_at_ms: 0,
        })
        .unwrap();

    let meta = openloka_core::gguf::parse_gguf_file(&target_path).unwrap();
    let target = ModelRecord {
        id: "gate-qwen8b".to_string(),
        display_name: "Qwen3VL-8B-Instruct".to_string(),
        path: target_path.to_string_lossy().into_owned(),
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
        sha256_verified: true,
        template_audit_status: None,
        force_safe_template: false,
        traits: Vec::new(),
    };

    let hw = create_hardware_probe().snapshot().await.unwrap();
    let ctrl = RuntimeController::new(ActiveProcessSlot::default());
    let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);

    let verdict = verify_speculative_speedup(
        &store,
        &ctrl,
        &hw,
        &target,
        &heavy_draft_path,
        None,
        "draft-simple",
        4,
        sink,
    )
    .await
    .expect("verify_speculative_speedup");

    println!(
        "V5-203 Real Gate Verdict: base={:.2} t/s (ttft={:.0} ms) -> spec={:.2} t/s (ttft={:.0} ms) | ratio={:.2}x | passed={}",
        verdict.baseline_decode_tps,
        verdict.baseline_ttft_ms,
        verdict.speculative_decode_tps,
        verdict.speculative_ttft_ms,
        verdict.speedup_ratio,
        verdict.passed
    );
    assert!(!ctrl.is_running().await, "RuntimeController must return to idle after gate");
    assert!(
        !verdict.passed,
        "4B drafter on 8B target (50% size ratio) must fail 1.15x gate and be intercepted"
    );
    let profiles = list_perf_profiles(&store, 10).unwrap();
    assert!(profiles.len() >= 2, "expected baseline and +SPEC perf_profiles rows");

    let ov = resolve_auto_overrides_with_hw_fp(
        &store,
        &target,
        None,
        None,
        Some(&verdict.hardware_fp),
    )
    .unwrap();
    assert_eq!(ov.draft_model_path, None);
}
