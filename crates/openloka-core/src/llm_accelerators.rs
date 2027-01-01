use serde::{Deserialize, Serialize};

use crate::planner::GIB;
use crate::security::TrustTier;
use crate::speculative::SpeculativeMethod;
use crate::types::GgufMetadata;

/// Minimum net decode throughput multiplier required by the 5-second Empirical Speedup Gate.
pub const MIN_SPECULATIVE_SPEEDUP_RATIO: f64 = 1.15;
/// Maximum allowed TTFT regression (milliseconds) when speculative decoding is enabled.
pub const MAX_SPECULATIVE_TTFT_DELTA_MS: f64 = 350.0;

/// Curated, SHA-256-pinned LLM Speculative Decoding Drafter accelerator pack.
///
/// Phase 0 (`V5-003`) empirical Zenbook benchmark proved Sparse MoE models (`Gemma-4-26B-A4B`)
/// regress under batch draft verification due to union-of-experts memory bandwidth amplification.
/// Therefore, curated packs strictly target Dense `>= 12B–14B+` models and pair with the
/// mandatory 5-second Empirical Speedup Gate (`>= 1.15x` net decode speedup & `<= +350 ms` TTFT).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct LlmAcceleratorPack {
    pub id: String,
    pub display_name: String,
    pub target_family: String,
    pub target_arch: String,
    pub target_min_params_label: String,
    pub publisher: String,
    pub trust_tier: TrustTier,
    pub repo_id: String,
    pub remote_path: String,
    pub local_filename: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
    pub expected_sha256: String,
    pub method: SpeculativeMethod,
    pub recommended_draft_n_max: u32,
    pub speedup_hint: String,
    pub installed: bool,
}

/// Persisted 64-token A/B measurement from the Empirical Speedup Gate on the user's hardware.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct LlmSpeculativeGateVerdict {
    pub target_model_id: String,
    pub target_model_name: String,
    pub pack_id: Option<String>,
    pub draft_filename: String,
    pub hardware_fp: String,
    pub baseline_decode_tps: f64,
    pub speculative_decode_tps: f64,
    pub speedup_ratio: f64,
    pub baseline_ttft_ms: f64,
    pub speculative_ttft_ms: f64,
    pub ttft_delta_ms: f64,
    pub passed: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub measured_at_ms: i64,
}

/// Evaluates whether a measured target + drafter pair passes the Empirical Speedup Gate.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_speculative_speedup_gate(
    target_model_id: String,
    target_model_name: String,
    pack_id: Option<String>,
    draft_filename: String,
    hardware_fp: String,
    baseline_decode_tps: f64,
    speculative_decode_tps: f64,
    baseline_ttft_ms: f64,
    speculative_ttft_ms: f64,
    measured_at_ms: i64,
) -> LlmSpeculativeGateVerdict {
    let safe_base = baseline_decode_tps.max(0.01);
    let speedup_ratio = speculative_decode_tps / safe_base;
    let ttft_delta_ms = speculative_ttft_ms - baseline_ttft_ms;
    let passed = baseline_decode_tps > 0.0
        && speculative_decode_tps > 0.0
        && speedup_ratio >= MIN_SPECULATIVE_SPEEDUP_RATIO
        && ttft_delta_ms <= MAX_SPECULATIVE_TTFT_DELTA_MS;

    LlmSpeculativeGateVerdict {
        target_model_id,
        target_model_name,
        pack_id,
        draft_filename,
        hardware_fp,
        baseline_decode_tps,
        speculative_decode_tps,
        speedup_ratio,
        baseline_ttft_ms,
        speculative_ttft_ms,
        ttft_delta_ms,
        passed,
        measured_at_ms,
    }
}

/// Returns the built-in catalog of SHA-256-pinned LLM Speculative Decoding Drafter packs.
/// Every entry's `size_bytes` and 64-character `expected_sha256` is verified against Hugging Face Git LFS.
pub fn builtin_llm_accelerator_packs() -> Vec<LlmAcceleratorPack> {
    vec![
        LlmAcceleratorPack {
            id: "qwen3-0.6b-drafter-q4km".to_string(),
            display_name: "Qwen3 0.6B Speculative Drafter (Q4_K_M)".to_string(),
            target_family: "Qwen3 Dense".to_string(),
            target_arch: "qwen3".to_string(),
            target_min_params_label: "14B / 32B Dense".to_string(),
            publisher: "unsloth".to_string(),
            trust_tier: TrustTier::Verified,
            repo_id: "unsloth/Qwen3-0.6B-GGUF".to_string(),
            remote_path: "Qwen3-0.6B-Q4_K_M.gguf".to_string(),
            local_filename: "qwen3-0.6b-drafter-q4_k_m.gguf".to_string(),
            size_bytes: 396_705_472,
            expected_sha256: "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a"
                .to_string(),
            method: SpeculativeMethod::DraftSimple,
            recommended_draft_n_max: 6,
            speedup_hint: "~1.3x–1.7x Code/JSON".to_string(),
            installed: false,
        },
        LlmAcceleratorPack {
            id: "qwen2.5-coder-0.5b-drafter-q4km".to_string(),
            display_name: "Qwen2.5-Coder 0.5B Official Drafter (Q4_K_M)".to_string(),
            target_family: "Qwen2.5 / Coder Dense".to_string(),
            target_arch: "qwen2".to_string(),
            target_min_params_label: "14B / 32B / 72B Dense".to_string(),
            publisher: "Qwen".to_string(),
            trust_tier: TrustTier::Verified,
            repo_id: "Qwen/Qwen2.5-Coder-0.5B-Instruct-GGUF".to_string(),
            remote_path: "qwen2.5-coder-0.5b-instruct-q4_k_m.gguf".to_string(),
            local_filename: "qwen2.5-coder-0.5b-drafter-q4_k_m.gguf".to_string(),
            size_bytes: 491_400_064,
            expected_sha256: "1d9614638d18024d0fbb36575a15f1302a3adf044df10345688ec4f6e1c4ff32"
                .to_string(),
            method: SpeculativeMethod::DraftSimple,
            recommended_draft_n_max: 6,
            speedup_hint: "~1.4x–2.0x Coding".to_string(),
            installed: false,
        },
        LlmAcceleratorPack {
            id: "llama3.2-1b-drafter-q4km".to_string(),
            display_name: "Llama 3.2 1B Speculative Drafter (Q4_K_M)".to_string(),
            target_family: "Llama 3.1 / 3.3 Dense".to_string(),
            target_arch: "llama".to_string(),
            target_min_params_label: "30B / 70B Dense".to_string(),
            publisher: "unsloth".to_string(),
            trust_tier: TrustTier::Verified,
            repo_id: "unsloth/Llama-3.2-1B-Instruct-GGUF".to_string(),
            remote_path: "Llama-3.2-1B-Instruct-Q4_K_M.gguf".to_string(),
            local_filename: "llama-3.2-1b-drafter-q4_k_m.gguf".to_string(),
            size_bytes: 807_694_368,
            expected_sha256: "3f5a22426976ab26cfe84dba63c1d08391717abb1af893e10f1b2968d862dcc1"
                .to_string(),
            method: SpeculativeMethod::DraftSimple,
            recommended_draft_n_max: 6,
            speedup_hint: "~1.5x–2.1x 70B".to_string(),
            installed: false,
        },
        LlmAcceleratorPack {
            id: "gemma3-1b-drafter-q4km".to_string(),
            display_name: "Gemma 3 1B Speculative Drafter (Q4_K_M)".to_string(),
            target_family: "Gemma 3 Dense".to_string(),
            target_arch: "gemma3".to_string(),
            target_min_params_label: "12B / 27B Dense".to_string(),
            publisher: "unsloth".to_string(),
            trust_tier: TrustTier::Verified,
            repo_id: "unsloth/gemma-3-1b-it-GGUF".to_string(),
            remote_path: "gemma-3-1b-it-Q4_K_M.gguf".to_string(),
            local_filename: "gemma-3-1b-drafter-q4_k_m.gguf".to_string(),
            size_bytes: 806_058_272,
            expected_sha256: "8270790f3ab69fdfe860b7b64008d9a19986d8df7e407bb018184caa08798ebd"
                .to_string(),
            method: SpeculativeMethod::DraftSimple,
            recommended_draft_n_max: 6,
            speedup_hint: "~1.3x–1.7x Dense".to_string(),
            installed: false,
        },
    ]
}

/// Returns `true` if `pack` is architecturally compatible with `target` and `target` is a
/// large Dense model without built-in MTP (`>= 7 GiB`, `!target.is_moe`, no `nextn_predict_layers`,
/// and at least `4x` larger than the drafter).
pub fn llm_accelerator_matches_model(pack: &LlmAcceleratorPack, target: &GgufMetadata) -> bool {
    if target.is_moe || target.nextn_predict_layers.is_some_and(|n| n > 0) {
        return false;
    }
    if target.total_file_bytes < 7 * GIB || pack.size_bytes.saturating_mul(4) > target.total_file_bytes {
        return false;
    }
    target.architecture.trim().eq_ignore_ascii_case(pack.target_arch.trim())
}

/// Resolves the recommended verified speculative drafter pack for a target LLM, if any.
pub fn find_recommended_llm_accelerator(target: &GgufMetadata) -> Option<LlmAcceleratorPack> {
    builtin_llm_accelerator_packs()
        .into_iter()
        .find(|pack| llm_accelerator_matches_model(pack, target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::{validate_artifact_filename, ModelArtifactKind};
    use crate::types::QuantQualityTier;

    fn sample_target(arch: &str, size_gib: u64, is_moe: bool) -> GgufMetadata {
        GgufMetadata {
            file_path: format!("{arch}.gguf"),
            general_name: None,
            architecture: arch.to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 300,
            metadata_kv_count: 20,
            block_count: 48,
            context_length: 32768,
            embedding_length: 5120,
            head_count: Some(40),
            head_count_kv: Some(8),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: is_moe.then_some(64),
            expert_used_count: is_moe.then_some(8),
            is_moe,
            total_file_bytes: size_gib * GIB,
            shard_count: 1,
            non_expert_bytes: size_gib * GIB,
            expert_bytes_total: 0,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: 0,
            per_layer_total_bytes: 200_000_000,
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

    #[test]
    fn builtin_llm_packs_have_valid_64char_sha256_and_gguf_filenames() {
        let packs = builtin_llm_accelerator_packs();
        assert_eq!(packs.len(), 4);
        for p in &packs {
            assert_eq!(p.expected_sha256.len(), 64);
            assert!(p.expected_sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(p.size_bytes > 100_000_000);
            assert!(validate_artifact_filename(&p.local_filename, ModelArtifactKind::Llm).is_ok());
        }
    }

    #[test]
    fn matches_large_dense_models_and_rejects_sparse_moe_and_small_models() {
        let packs = builtin_llm_accelerator_packs();
        let qwen3_pack = &packs[0];

        assert!(llm_accelerator_matches_model(
            qwen3_pack,
            &sample_target("qwen3", 9, false)
        ));
        // Rejects small 4B / 8B (< 7 GiB) models
        assert!(!llm_accelerator_matches_model(
            qwen3_pack,
            &sample_target("qwen3", 5, false)
        ));
        // Rejects Sparse MoE models
        assert!(!llm_accelerator_matches_model(
            qwen3_pack,
            &sample_target("qwen3", 18, true)
        ));
        // Rejects models with built-in MTP
        let mut mtp_model = sample_target("qwen3", 9, false);
        mtp_model.nextn_predict_layers = Some(1);
        assert!(find_recommended_llm_accelerator(&mtp_model).is_none());
        assert_eq!(
            find_recommended_llm_accelerator(&sample_target("qwen3", 9, false)).map(|p| p.id),
            Some("qwen3-0.6b-drafter-q4km".to_string())
        );
        assert!(find_recommended_llm_accelerator(&sample_target("qwen3", 18, true)).is_none());
    }

    #[test]
    fn empirical_speedup_gate_enforces_1_15x_and_350ms_ttft_bounds() {
        let pass = evaluate_speculative_speedup_gate(
            "m1".into(),
            "Qwen3-14B".into(),
            Some("qwen3-0.6b-drafter-q4km".into()),
            "qwen3-0.6b-drafter-q4_k_m.gguf".into(),
            "fp123".into(),
            10.0,
            14.2,
            320.0,
            430.0,
            1000,
        );
        assert!(pass.passed);
        assert!((pass.speedup_ratio - 1.42).abs() < 1e-6);

        let slow = evaluate_speculative_speedup_gate(
            "m1".into(),
            "Qwen3-14B".into(),
            None,
            "draft.gguf".into(),
            "fp123".into(),
            10.0,
            11.1, // 1.11x < 1.15x
            300.0,
            350.0,
            1000,
        );
        assert!(!slow.passed);

        let high_ttft = evaluate_speculative_speedup_gate(
            "m1".into(),
            "Qwen3-14B".into(),
            None,
            "draft.gguf".into(),
            "fp123".into(),
            10.0,
            13.0,
            300.0,
            720.0, // +420 ms > +350 ms
            1000,
        );
        assert!(!high_ttft.passed);
    }
}
