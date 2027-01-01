use super::*;
use crate::types::QuantQualityTier;

fn target_qwen3_14b() -> GgufMetadata {
    GgufMetadata {
        file_path: "C:/models/Qwen3-14B-Q4_K_M.gguf".to_string(),
        general_name: Some("Qwen3-14B".to_string()),
        architecture: "qwen3".to_string(),
        file_type: Some(15),
        quant_label: "Q4_K_M".to_string(),
        quant_quality_tier: QuantQualityTier::BalancedRecommended,
        gguf_version: 3,
        tensor_count: 300,
        metadata_kv_count: 25,
        block_count: 40,
        context_length: 32768,
        embedding_length: 5120,
        head_count: Some(40),
        head_count_kv: Some(8),
        key_length: Some(128),
        value_length: Some(128),
        expert_count: None,
        expert_used_count: None,
        is_moe: false,
        total_file_bytes: 9 * GIB,
        shard_count: 1,
        non_expert_bytes: 9 * GIB,
        expert_bytes_total: 0,
        embedding_and_output_bytes: 500_000_000,
        per_layer_expert_bytes: 0,
        per_layer_total_bytes: 200_000_000,
        tokenizer_model: Some("gpt2".to_string()),
        vocab_size: Some(151936),
        metadata_schema_version: 0,
        per_layer_embd_bytes: 0,
        kv_attention_layers: None,
        sliding_window: None,
        nextn_predict_layers: None,
        general_type: None,
        sampling_defaults: None,
    }
}

#[test]
fn classifies_auxiliary_drafters() {
    assert_eq!(
        classify_drafter_method("Qwen3-14B-Dflash2-Q8_0.gguf", "dflash"),
        Some(SpeculativeMethod::DraftDflash2)
    );
    assert_eq!(
        classify_drafter_method("dflash-Qwen3-14B.gguf", "dflash"),
        Some(SpeculativeMethod::DraftDflash)
    );
    assert_eq!(
        classify_drafter_method("Qwen3-EAGLE3-Q8_0.gguf", "qwen3"),
        Some(SpeculativeMethod::DraftEagle3)
    );
    assert_eq!(
        classify_drafter_method("mtp-Qwen3-14B-Q8_0.gguf", "qwen3"),
        Some(SpeculativeMethod::DraftMtp)
    );
    assert_eq!(
        classify_drafter_method("mtp-Qwen4-35B-A3B-Q8_0.gguf", "qwen4exp"),
        Some(SpeculativeMethod::DraftMtp)
    );
    assert_eq!(
        classify_drafter_method("Qwen4-35B-A3B-UD-Q4_K_M-00001-of-00002.gguf", "qwen4exp"),
        None
    );
    assert_eq!(classify_drafter_method("Qwen3-0.6B-Q8_0.gguf", "qwen3"), None);
}

#[test]
fn matches_compatible_drafters_and_rejects_mismatches() {
    let target = target_qwen3_14b();
    let candidates = vec![
        DraftCandidateInput {
            path: target.file_path.clone(),
            display_name: "Qwen3-14B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: Some("gpt2".to_string()),
            vocab_size: Some(151936),
            size_bytes: 9 * GIB,
        },
        DraftCandidateInput {
            path: "C:/models/Qwen3-0.6B-badvocab.gguf".to_string(),
            display_name: "Qwen3-0.6B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: Some("gpt2".to_string()),
            vocab_size: Some(128256),
            size_bytes: 600 * 1024 * 1024,
        },
        DraftCandidateInput {
            path: "C:/models/Qwen3-0.6B-badtok.gguf".to_string(),
            display_name: "Qwen3-0.6B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: Some("llama".to_string()),
            vocab_size: Some(151936),
            size_bytes: 600 * 1024 * 1024,
        },
        DraftCandidateInput {
            path: "C:/models/Qwen3-4B-Q4_K_M.gguf".to_string(),
            display_name: "Qwen3-4B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: Some("gpt2".to_string()),
            vocab_size: Some(151936),
            size_bytes: (2.5 * GIB as f64) as u64,
        },
        DraftCandidateInput {
            path: "C:/models/Qwen3-0.6B-Q8_0.gguf".to_string(),
            display_name: "Qwen3-0.6B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: Some("gpt2".to_string()),
            vocab_size: Some(151936),
            size_bytes: 640 * 1024 * 1024,
        },
        DraftCandidateInput {
            path: "C:/models/Llama3-8B-Dflash2-Q8_0.gguf".to_string(),
            display_name: "Llama3-8B-Dflash2".to_string(),
            architecture: "dflash".to_string(),
            tokenizer_model: None,
            vocab_size: None,
            size_bytes: 900 * 1024 * 1024,
        },
        DraftCandidateInput {
            path: "C:/models/mtp-Qwen3-14B-Q8_0.gguf".to_string(),
            display_name: "mtp-Qwen3-14B".to_string(),
            architecture: "qwen3".to_string(),
            tokenizer_model: None,
            vocab_size: None,
            size_bytes: 800 * 1024 * 1024,
        },
        DraftCandidateInput {
            path: "C:/models/Qwen3-14B-Dflash2-Q8_0.gguf".to_string(),
            display_name: "Qwen3-14B-Dflash2".to_string(),
            architecture: "dflash".to_string(),
            tokenizer_model: None,
            vocab_size: None,
            size_bytes: 1_100 * 1024 * 1024,
        },
    ];

    let matched = match_compatible_drafters(&target, &candidates);
    assert_eq!(matched.len(), 3);
    assert_eq!(matched[0].method, SpeculativeMethod::DraftDflash2);
    assert_eq!(matched[1].method, SpeculativeMethod::DraftMtp);
    assert_eq!(matched[2].method, SpeculativeMethod::DraftSimple);
}

#[test]
fn gates_dflash_by_target_draft_ratio_and_hardware_class() {
    let mut qwen3_4b = target_qwen3_14b();
    qwen3_4b.file_path = "C:/models/Qwen3-4B-Q4_K_M.gguf".to_string();
    qwen3_4b.general_name = Some("Qwen3-4B".to_string());
    qwen3_4b.total_file_bytes = (2.32 * GIB as f64) as u64;

    let dflash_4b = vec![DraftCandidateInput {
        path: "C:/models/Qwen3-4B-DFlash.Q8_0.gguf".to_string(),
        display_name: "Qwen3-4B-DFlash".to_string(),
        architecture: "dflash".to_string(),
        tokenizer_model: None,
        vocab_size: None,
        size_bytes: 550 * 1024 * 1024,
    }];
    assert!(match_compatible_drafters_for_hardware(
        &qwen3_4b,
        &dflash_4b,
        Some(HardwareClass::UnifiedMemoryIgpu)
    )
    .is_empty());

    let mut qwen3_32b = target_qwen3_14b();
    qwen3_32b.file_path = "C:/models/Qwen3-32B-Q4_K_M.gguf".to_string();
    qwen3_32b.general_name = Some("Qwen3-32B".to_string());
    qwen3_32b.total_file_bytes = 19 * GIB;
    let dflash_32b = vec![DraftCandidateInput {
        path: "C:/models/Qwen3-32B-DFlash.Q8_0.gguf".to_string(),
        display_name: "Qwen3-32B-DFlash".to_string(),
        architecture: "dflash".to_string(),
        tokenizer_model: None,
        vocab_size: None,
        size_bytes: 900 * 1024 * 1024,
    }];
    assert_eq!(
        match_compatible_drafters_for_hardware(
            &qwen3_32b,
            &dflash_32b,
            Some(HardwareClass::UnifiedMemoryIgpu)
        )
        .len(),
        1
    );

    let mut qwen3_8b = target_qwen3_14b();
    qwen3_8b.file_path = "C:/models/Qwen3-8B-Q4_K_M.gguf".to_string();
    qwen3_8b.general_name = Some("Qwen3-8B".to_string());
    qwen3_8b.total_file_bytes = 5 * GIB;
    let dflash_8b = vec![DraftCandidateInput {
        path: "C:/models/Qwen3-8B-DFlash.Q8_0.gguf".to_string(),
        display_name: "Qwen3-8B-DFlash".to_string(),
        architecture: "dflash".to_string(),
        tokenizer_model: None,
        vocab_size: None,
        size_bytes: 600 * 1024 * 1024,
    }];
    assert_eq!(
        match_compatible_drafters_for_hardware(
            &qwen3_8b,
            &dflash_8b,
            Some(HardwareClass::DiscreteCudaHigh)
        )
        .len(),
        1
    );
}
