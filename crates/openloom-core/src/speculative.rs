use serde::{Deserialize, Serialize};

use crate::acceleration::HardwareClass;
use crate::planner::GIB;
use crate::types::GgufMetadata;

const MAX_SIMPLE_DRAFT_BYTES: u64 = 3 * GIB;
const MIN_SIMPLE_TARGET_BYTES: u64 = 7 * GIB; // Standalone draft-simple only pays off on >= 12B-14B+ targets
const MIN_AUX_DRAFT_CAP_BYTES: u64 = 2_500_000_000;

/// Speculative decoding backends supported natively by `llama-server b13638+`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum SpeculativeMethod {
    DraftSimple,
    DraftMtp,
    DraftEagle3,
    DraftDflash,
    DraftDflash2,
}

impl SpeculativeMethod {
    pub fn as_cli_value(self) -> &'static str {
        match self {
            SpeculativeMethod::DraftSimple => "draft-simple",
            SpeculativeMethod::DraftMtp => "draft-mtp",
            SpeculativeMethod::DraftEagle3 => "draft-eagle3",
            SpeculativeMethod::DraftDflash => "draft-dflash",
            SpeculativeMethod::DraftDflash2 => "draft-dflash2",
        }
    }

    pub fn default_draft_n_max(self) -> u32 {
        match self {
            SpeculativeMethod::DraftDflash2 => 16,
            SpeculativeMethod::DraftEagle3 => 8,
            SpeculativeMethod::DraftDflash => 8,
            SpeculativeMethod::DraftMtp => 4,
            SpeculativeMethod::DraftSimple => 6,
        }
    }

    fn priority(self) -> u8 {
        match self {
            SpeculativeMethod::DraftDflash2 => 5,
            SpeculativeMethod::DraftEagle3 => 4,
            SpeculativeMethod::DraftMtp => 3,
            SpeculativeMethod::DraftDflash => 2,
            SpeculativeMethod::DraftSimple => 1,
        }
    }
}

/// Candidate local GGUF file inspected for speculative draft compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct DraftCandidateInput {
    pub path: String,
    pub display_name: String,
    pub architecture: String,
    pub tokenizer_model: Option<String>,
    pub vocab_size: Option<u32>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
}

/// A compatible speculative decoding draft model paired with a target model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct DraftPairCandidate {
    pub path: String,
    pub display_name: String,
    pub method: SpeculativeMethod,
    pub suggested_draft_n_max: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
}

/// Classifies an auxiliary speculative drafter GGUF (`dflash2`, `dflash`, `eagle3`, `mtp`).
/// Returns `None` for regular standalone models (which may still qualify as `DraftSimple`).
pub fn classify_drafter_method(path: &str, architecture: &str) -> Option<SpeculativeMethod> {
    let arch = architecture.trim().to_ascii_lowercase();
    let filename = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();

    if filename.contains("dflash2") || filename.contains("dflash-2") || arch == "dflash2" {
        return Some(SpeculativeMethod::DraftDflash2);
    }
    if filename.contains("dflash") || arch == "dflash" {
        return Some(SpeculativeMethod::DraftDflash);
    }
    if filename.contains("eagle3") || filename.contains("eagle-3") || arch == "eagle3" {
        return Some(SpeculativeMethod::DraftEagle3);
    }
    if filename.starts_with("mtp-")
        || filename.starts_with("mtp_")
        || filename.contains("-mtp-")
        || filename.contains("_mtp_")
        || arch == "qwen4exp"
    {
        return Some(SpeculativeMethod::DraftMtp);
    }
    None
}

fn family_token(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    const FAMILIES: &[&str] = &[
        "qwen4",
        "qwen3",
        "qwen2",
        "gemma4",
        "gemma3",
        "llama3",
        "deepseek",
        "mistral",
        "glm",
    ];
    FAMILIES.iter().copied().find(|fam| {
        if let Some(pos) = lower.find(fam) {
            let _ = pos;
            true
        } else {
            false
        }
    })
}

fn target_family_hint(target: &GgufMetadata) -> Option<&'static str> {
    family_token(&target.architecture)
        .or_else(|| target.general_name.as_deref().and_then(family_token))
        .or_else(|| family_token(&target.file_path))
}

fn is_disallowed_auxiliary(path_lower: &str) -> bool {
    path_lower.contains("mmproj") || path_lower.contains("imatrix") || path_lower.contains("patch")
}

/// Finds and ranks compatible local draft models for native speculative decoding.
/// Delegates to `match_compatible_drafters_for_hardware` without hardware-class gating.
pub fn match_compatible_drafters(
    target: &GgufMetadata,
    candidates: &[DraftCandidateInput],
) -> Vec<DraftPairCandidate> {
    match_compatible_drafters_for_hardware(target, candidates, None)
}

/// Returns `true` when an auxiliary drafter passes empirical target/draft ratio gates.
/// Phase 0 P0-2 showed `Qwen3-4B (2.32 GiB) + DFlash (550 MB)` regressed `-6.9%` to `-35.0%`
/// on UMA Arc 140T because the draft was `23%` of the target.
fn passes_auxiliary_hardware_gate(
    method: SpeculativeMethod,
    target_bytes: u64,
    draft_bytes: u64,
    hw_class: Option<HardwareClass>,
) -> bool {
    match hw_class {
        Some(HardwareClass::UnifiedMemoryIgpu | HardwareClass::CpuOnly) => match method {
            SpeculativeMethod::DraftDflash | SpeculativeMethod::DraftDflash2 => {
                target_bytes >= 7 * GIB && draft_bytes.saturating_mul(10) <= target_bytes
            }
            SpeculativeMethod::DraftEagle3 | SpeculativeMethod::DraftMtp => {
                draft_bytes.saturating_mul(8) <= target_bytes
            }
            SpeculativeMethod::DraftSimple => true,
        },
        Some(HardwareClass::DiscreteCudaHigh | HardwareClass::DiscreteGpuMid) => {
            target_bytes >= 4 * GIB && draft_bytes.saturating_mul(4) <= target_bytes
        }
        None => {
            let max_aux = (target_bytes / 2).max(MIN_AUX_DRAFT_CAP_BYTES);
            draft_bytes <= max_aux
        }
    }
}

/// Finds and ranks compatible local draft models gated by the machine's `HardwareClass`.
pub fn match_compatible_drafters_for_hardware(
    target: &GgufMetadata,
    candidates: &[DraftCandidateInput],
    hw_class: Option<HardwareClass>,
) -> Vec<DraftPairCandidate> {
    let target_path_norm = target.file_path.replace('\\', "/").to_ascii_lowercase();
    let target_fam = target_family_hint(target);
    let mut out = Vec::new();

    for cand in candidates {
        let cand_path_norm = cand.path.replace('\\', "/").to_ascii_lowercase();
        if cand_path_norm == target_path_norm || is_disallowed_auxiliary(&cand_path_norm) {
            continue;
        }

        if let Some(method) = classify_drafter_method(&cand.path, &cand.architecture) {
            let cand_fam = family_token(&cand.display_name)
                .or_else(|| family_token(&cand.path))
                .or_else(|| family_token(&cand.architecture));
            let fam_ok = matches!((target_fam, cand_fam), (Some(t), Some(c)) if t == c);
            if fam_ok
                && passes_auxiliary_hardware_gate(
                    method,
                    target.total_file_bytes,
                    cand.size_bytes,
                    hw_class,
                )
            {
                out.push(DraftPairCandidate {
                    path: cand.path.clone(),
                    display_name: cand.display_name.clone(),
                    method,
                    suggested_draft_n_max: method.default_draft_n_max(),
                    size_bytes: cand.size_bytes,
                });
            }
            continue;
        }

        // Regular standalone small draft model (`draft-simple`): strict compatibility & size guard.
        // Real Zenbook benchmark showed Qwen3-0.6B drafting Qwen3-4B dropped throughput (22.1 -> 5.94 t/s).
        if target.total_file_bytes < MIN_SIMPLE_TARGET_BYTES {
            continue;
        }
        if !cand.architecture.eq_ignore_ascii_case(&target.architecture) {
            continue;
        }
        if let (Some(tm), Some(cm)) = (&target.tokenizer_model, &cand.tokenizer_model) {
            if !tm.eq_ignore_ascii_case(cm) {
                continue;
            }
        }
        if let (Some(tv), Some(cv)) = (target.vocab_size, cand.vocab_size) {
            if tv != cv {
                continue;
            }
        }
        if cand.size_bytes > target.total_file_bytes / 4 || cand.size_bytes > MAX_SIMPLE_DRAFT_BYTES {
            continue;
        }

        out.push(DraftPairCandidate {
            path: cand.path.clone(),
            display_name: cand.display_name.clone(),
            method: SpeculativeMethod::DraftSimple,
            suggested_draft_n_max: SpeculativeMethod::DraftSimple.default_draft_n_max(),
            size_bytes: cand.size_bytes,
        });
    }

    out.sort_by(|a, b| {
        b.method
            .priority()
            .cmp(&a.method.priority())
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    out
}

#[cfg(test)]
mod tests {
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
        assert_eq!(classify_drafter_method("Qwen3-0.6B-Q8_0.gguf", "qwen3"), None);
    }

    #[test]
    fn matches_compatible_drafters_and_rejects_mismatches() {
        let target = target_qwen3_14b();
        let candidates = vec![
            // Self — rejected
            DraftCandidateInput {
                path: target.file_path.clone(),
                display_name: "Qwen3-14B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: Some("gpt2".to_string()),
                vocab_size: Some(151936),
                size_bytes: 9 * GIB,
            },
            // Vocab mismatch — rejected
            DraftCandidateInput {
                path: "C:/models/Qwen3-0.6B-badvocab.gguf".to_string(),
                display_name: "Qwen3-0.6B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: Some("gpt2".to_string()),
                vocab_size: Some(128256),
                size_bytes: 600 * 1024 * 1024,
            },
            // Tokenizer mismatch — rejected
            DraftCandidateInput {
                path: "C:/models/Qwen3-0.6B-badtok.gguf".to_string(),
                display_name: "Qwen3-0.6B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: Some("llama".to_string()),
                vocab_size: Some(151936),
                size_bytes: 600 * 1024 * 1024,
            },
            // Oversized standalone (> target/4) — rejected
            DraftCandidateInput {
                path: "C:/models/Qwen3-4B-Q4_K_M.gguf".to_string(),
                display_name: "Qwen3-4B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: Some("gpt2".to_string()),
                vocab_size: Some(151936),
                size_bytes: (2.5 * GIB as f64) as u64,
            },
            // Compatible standalone — kept
            DraftCandidateInput {
                path: "C:/models/Qwen3-0.6B-Q8_0.gguf".to_string(),
                display_name: "Qwen3-0.6B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: Some("gpt2".to_string()),
                vocab_size: Some(151936),
                size_bytes: 640 * 1024 * 1024,
            },
            // Wrong family auxiliary drafter — rejected
            DraftCandidateInput {
                path: "C:/models/Llama3-8B-Dflash2-Q8_0.gguf".to_string(),
                display_name: "Llama3-8B-Dflash2".to_string(),
                architecture: "dflash".to_string(),
                tokenizer_model: None,
                vocab_size: None,
                size_bytes: 900 * 1024 * 1024,
            },
            // Compatible MTP — kept
            DraftCandidateInput {
                path: "C:/models/mtp-Qwen3-14B-Q8_0.gguf".to_string(),
                display_name: "mtp-Qwen3-14B".to_string(),
                architecture: "qwen3".to_string(),
                tokenizer_model: None,
                vocab_size: None,
                size_bytes: 800 * 1024 * 1024,
            },
            // Compatible DFlash2 — top priority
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
        // Phase 0 P0-2 empirical guard: rejected on UMA 4B (draft is 23% of target).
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
}
