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
        // Phase 0 (`V5-003`) Zenbook benchmark proved Sparse MoE targets regress under batch draft
        // verification due to union-of-experts memory bandwidth amplification, and small <7 GiB Dense
        // models regress when paired with 0.5B–1B standalone drafters.
        if target.is_moe || target.total_file_bytes < MIN_SIMPLE_TARGET_BYTES {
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
#[path = "speculative_tests.rs"]
mod tests;
