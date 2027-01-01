use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::planner::GIB;

/// Metadata for a standalone Engram per-layer lookup table GGUF (`--ple`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramCandidate {
    pub path: String,
    pub precision: String,
    pub size_bytes: u64,
}

const IGNORED_STEM_TOKENS: &[&str] = &[
    "engram",
    "gguf",
    "file",
    "instruct",
    "chat",
    "it",
    "ud",
    "model",
    "f32",
    "f16",
    "bf16",
    "q8",
    "q6",
    "q5",
    "q4",
    "q3",
    "q2",
    "iq4",
    "iq3",
    "iq2",
    "iq1",
    "nl",
    "xxs",
    "xs",
    "s",
    "m",
    "l",
    "xl",
    "k",
    "0",
    "1",
    "of",
];

/// Extracts the precision tag (e.g. `"IQ4_NL"`, `"Q2_K"`, `"Q8_0"`, `"BF16"`) from a standalone
/// Engram GGUF filename (`*-engram-<PRECISION>.gguf` or `engram/*-engram-<PRECISION>.gguf`).
pub fn extract_engram_precision(path: &str) -> Option<String> {
    let norm = path.trim().replace('\\', "/");
    let base = norm.rsplit('/').next().unwrap_or(&norm);
    let lower_base = base.to_ascii_lowercase();
    let stem_orig = if lower_base.ends_with(".gguf") {
        &base[..base.len() - 5]
    } else if lower_base.ends_with(".gguf_file") {
        &base[..base.len() - 10]
    } else {
        return None;
    };

    let lower_stem = stem_orig.to_ascii_lowercase();
    if let Some(pos) = lower_stem.rfind("-engram-") {
        let prec = &stem_orig[pos + 8..];
        if !prec.is_empty() && prec.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Some(prec.to_ascii_uppercase());
        }
    }
    if let Some(pos) = lower_stem.rfind("_engram_") {
        let prec = &stem_orig[pos + 8..];
        if !prec.is_empty() && prec.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Some(prec.to_ascii_uppercase());
        }
    }
    None
}

/// Returns `true` if `path` is a standalone Engram lookup-table GGUF rather than a base model.
pub fn is_engram_filename(path: &str) -> bool {
    if extract_engram_precision(path).is_some() {
        return true;
    }
    let norm = path.trim().replace('\\', "/").to_ascii_lowercase();
    if !norm.ends_with(".gguf") {
        return false;
    }
    norm.split('/').any(|seg| seg == "engram")
}

fn stem_tokens(path: &str) -> HashSet<String> {
    let norm = path.replace('\\', "/");
    let base = norm.rsplit('/').next().unwrap_or(&norm).to_ascii_lowercase();
    let trimmed = base
        .strip_suffix(".gguf")
        .or_else(|| base.strip_suffix(".gguf_file"))
        .unwrap_or(&base);
    // Strip `-00001-of-00002` shard suffixes before tokenizing.
    let without_shard = if let Some(pos) = trimmed.rfind("-of-") {
        if pos >= 6 && trimmed[pos - 5..pos].chars().all(|c| c.is_ascii_digit()) {
            &trimmed[..pos - 6]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let without_engram = if let Some(pos) = without_shard.rfind("-engram-") {
        &without_shard[..pos]
    } else if let Some(pos) = without_shard.rfind("_engram_") {
        &without_shard[..pos]
    } else {
        without_shard
    };
    without_engram
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| {
            !t.is_empty()
                && !IGNORED_STEM_TOKENS.contains(t)
                && !t.chars().all(|c| c.is_ascii_digit() && t.len() == 5)
        })
        .map(str::to_string)
        .collect()
}

/// Assigns a hardware-aware preference score to an Engram precision tag.
fn precision_preference_score(
    precision: &str,
    size_bytes: u64,
    total_ram_bytes: u64,
    free_ram_bytes: u64,
) -> i32 {
    let p = precision.to_ascii_uppercase();
    let tier = if p.contains("BF16") || p.contains("F16") {
        6
    } else if p.starts_with("Q8") {
        5
    } else if p.starts_with("Q6") || p.starts_with("Q5") {
        4
    } else if p.starts_with("IQ4") || p.starts_with("Q4") {
        3
    } else if p.starts_with("IQ3") || p.starts_with("Q3") {
        2
    } else if p.starts_with("IQ2") || p.starts_with("Q2") {
        1
    } else {
        2
    };

    if total_ram_bytes <= 24 * GIB || free_ram_bytes < 10 * GIB {
        // Compact 16–24 GB laptop: strongly prefer <= 7 GiB compact tables (Q3/IQ3/Q2/Q4_0).
        let size_bonus = if size_bytes > 0 && size_bytes <= 7 * GIB {
            40
        } else if size_bytes > 12 * GIB {
            -40
        } else {
            0
        };
        let tier_score = match tier {
            2 => 30, // Q3 / IQ3 sweet spot
            1 => 26, // Q2 / IQ2 ultra-compact
            3 => 22, // Q4 / IQ4
            4 => 10,
            _ => 0,
        };
        size_bonus + tier_score
    } else if total_ram_bytes <= 36 * GIB {
        // 32 GB laptop: prefer balanced IQ4_NL / Q4_K / Q4_0, then Q3, avoiding huge BF16/Q8_0.
        let size_penalty = if size_bytes > 14 * GIB { -25 } else { 0 };
        let tier_score = match tier {
            3 => 35, // IQ4_NL / Q4
            2 => 28, // Q3 / IQ3
            4 => 24, // Q5 / Q6
            1 => 18, // Q2
            5 => 12, // Q8
            _ => 5,
        };
        tier_score + size_penalty
    } else {
        // 48–64 GB+ workstation: prefer highest fidelity.
        tier * 10
    }
}

/// Selects the best matching standalone Engram lookup table (`--ple`) for `model_filename`
/// given the host's RAM budget, rejecting unrelated model families.
pub fn match_best_engram_candidate(
    model_filename: &str,
    candidates: &[EngramCandidate],
    total_ram_bytes: u64,
    free_ram_bytes: u64,
) -> Option<EngramCandidate> {
    if candidates.is_empty() {
        return None;
    }
    let model_tokens = stem_tokens(model_filename);
    candidates
        .iter()
        .filter_map(|cand| {
            let cand_tokens = stem_tokens(&cand.path);
            let overlap = model_tokens.intersection(&cand_tokens).count();
            if overlap == 0 && !cand_tokens.is_empty() {
                return None;
            }
            let pref = precision_preference_score(
                &cand.precision,
                cand.size_bytes,
                total_ram_bytes,
                free_ram_bytes,
            );
            Some((cand, overlap, pref))
        })
        .max_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| b.0.size_bytes.cmp(&a.0.size_bytes))
        })
        .map(|(c, _, _)| c.clone())
}

/// Decides whether to attach a matched standalone Engram table via `--ple`:
/// - Always attach if a multi-shard model is missing its table shard on disk (`has_missing_shard`).
/// - Always attach if the primary GGUF has no embedded `per_layer_embd_bytes == 0` (backbone-only GGUF).
/// - On `<= 32 GiB` laptops, attach if the standalone table saves at least `512 MiB` vs the bundled table.
pub fn should_attach_engram_table(
    has_missing_shard: bool,
    current_per_layer_embd_bytes: u64,
    candidate: &EngramCandidate,
    total_ram_bytes: u64,
) -> bool {
    if has_missing_shard || current_per_layer_embd_bytes == 0 {
        return true;
    }
    let min_savings = 512 * 1024 * 1024;
    total_ram_bytes <= 32 * GIB
        && candidate.size_bytes > 0
        && candidate.size_bytes.saturating_add(min_savings) < current_per_layer_embd_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_engram_filenames_and_precisions_without_brand_hardcoding() {
        assert_eq!(
            extract_engram_precision("engram/Qwen4-35B-A3B-engram-IQ4_NL.gguf"),
            Some("IQ4_NL".to_string())
        );
        assert_eq!(
            extract_engram_precision("C:\\models\\ModelX-20B-engram-q2_k.gguf"),
            Some("Q2_K".to_string())
        );
        assert!(is_engram_filename("engram/any_table.gguf"));
        assert!(!is_engram_filename("Qwen4-35B-A3B-UD-Q3_K_XL-00001-of-00002.gguf"));
        assert!(!is_engram_filename("README.md"));
    }

    #[test]
    fn selects_hardware_appropriate_engram_and_rejects_unrelated_family() {
        let candidates = vec![
            EngramCandidate {
                path: "C:/m/engram/OtherArch-70B-engram-Q2_K.gguf".to_string(),
                precision: "Q2_K".to_string(),
                size_bytes: 4 * GIB,
            },
            EngramCandidate {
                path: "C:/m/engram/Qwen4-35B-A3B-engram-Q2_K.gguf".to_string(),
                precision: "Q2_K".to_string(),
                size_bytes: 6 * GIB,
            },
            EngramCandidate {
                path: "C:/m/engram/Qwen4-35B-A3B-engram-IQ4_NL.gguf".to_string(),
                precision: "IQ4_NL".to_string(),
                size_bytes: 11 * GIB,
            },
            EngramCandidate {
                path: "C:/m/engram/Qwen4-35B-A3B-engram-BF16.gguf".to_string(),
                precision: "BF16".to_string(),
                size_bytes: 38 * GIB,
            },
        ];

        // 16 GB laptop -> picks compact 6 GiB Q2_K table
        let pick_16 = match_best_engram_candidate(
            "Qwen4-35B-A3B-UD-Q3_K_XL-00001-of-00002.gguf",
            &candidates,
            16 * GIB,
            9 * GIB,
        )
        .unwrap();
        assert_eq!(pick_16.precision, "Q2_K");

        // 32 GB laptop -> picks balanced 11 GiB IQ4_NL table
        let pick_32 = match_best_engram_candidate(
            "Qwen4-35B-A3B-UD-Q3_K_XL-00001-of-00002.gguf",
            &candidates,
            32 * GIB,
            20 * GIB,
        )
        .unwrap();
        assert_eq!(pick_32.precision, "IQ4_NL");

        // 64 GB workstation -> picks highest-precision BF16 table
        let pick_64 = match_best_engram_candidate(
            "Qwen4-35B-A3B-UD-Q3_K_XL-00001-of-00002.gguf",
            &candidates,
            64 * GIB,
            48 * GIB,
        )
        .unwrap();
        assert_eq!(pick_64.precision, "BF16");

        // Unrelated model does not pair with Qwen4 tables
        let unrelated = match_best_engram_candidate(
            "Llama-3.3-8B-Instruct-Q4_K_M.gguf",
            &candidates[1..],
            32 * GIB,
            20 * GIB,
        );
        assert!(unrelated.is_none());

        // Attach policy: lighter 6 GiB Q2_K swaps over bundled 10.73 GiB shard on 32 GB laptop,
        // while equal-size 11 GiB IQ4_NL is not redundantly attached unless shard is missing.
        let bundled_bytes = (10.73 * GIB as f64) as u64;
        assert!(should_attach_engram_table(false, bundled_bytes, &pick_16, 32 * GIB));
        assert!(!should_attach_engram_table(false, bundled_bytes, &pick_32, 32 * GIB));
        assert!(should_attach_engram_table(true, bundled_bytes, &pick_32, 32 * GIB));
    }
}
