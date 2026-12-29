use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// Image attachment stored alongside a chat message and sent as OpenAI `image_url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ChatImageAttachment {
    pub data_url: String,
    pub mime_type: String,
    #[serde(default)]
    pub name: Option<String>,
}

const IGNORED_TOKENS: &[&str] = &[
    "mmproj",
    "projector",
    "gguf",
    "instruct",
    "chat",
    "it",
    "f16",
    "bf16",
    "f32",
    "q8",
    "q6",
    "q5",
    "q4",
    "q3",
    "q2",
    "0",
    "k",
    "m",
    "s",
    "l",
    "xl",
    "xs",
    "ud",
    "iq4",
    "iq3",
    "iq2",
    "model",
];

/// Returns true if a filename represents a multimodal projector GGUF rather than a standalone LLM.
pub fn is_mmproj_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return false;
    }
    lower.contains("mmproj") || lower.contains("-projector") || lower.contains("_projector")
}

fn stem_tokens(name: &str) -> HashSet<String> {
    let lower = name.to_ascii_lowercase();
    let trimmed = lower.strip_suffix(".gguf").unwrap_or(&lower);
    trimmed
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty() && !IGNORED_TOKENS.contains(t))
        .map(str::to_string)
        .collect()
}

fn precision_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("bf16") {
        3
    } else if lower.contains("f16") {
        2
    } else if lower.contains("q8") {
        1
    } else {
        0
    }
}

/// Automatically pairs a VLM GGUF model filename with its best matching sibling `mmproj` file.
pub fn match_mmproj_candidate(model_filename: &str, sibling_files: &[String]) -> Option<String> {
    let candidates: Vec<&String> = sibling_files
        .iter()
        .filter(|f| is_mmproj_filename(f))
        .collect();
    if candidates.is_empty() {
        return None;
    }

    let model_tokens = stem_tokens(model_filename);
    let scored: Vec<(&String, usize, u8)> = candidates
        .iter()
        .map(|cand| {
            let cand_tokens = stem_tokens(cand);
            let overlap = model_tokens.intersection(&cand_tokens).count();
            (*cand, overlap, precision_rank(cand))
        })
        .collect();

    if scored.len() == 1 {
        let (only, overlap, _) = scored[0];
        // A lone mmproj in a shared folder should match at least one family token
        // unless the folder contains only generic `mmproj.gguf` / `mmproj-model-f16.gguf`.
        let only_tokens = stem_tokens(only);
        if overlap > 0 || only_tokens.is_empty() {
            return Some(only.clone());
        }
        return None;
    }

    let best = scored
        .into_iter()
        .filter(|(_, overlap, _)| *overlap > 0)
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)))?;
    Some(best.0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_mmproj_filenames() {
        assert!(is_mmproj_filename("mmproj-Qwen3VL-8B-Instruct-F16.gguf"));
        assert!(is_mmproj_filename("llava-projector-f16.gguf"));
        assert!(!is_mmproj_filename("Qwen3VL-8B-Instruct-Q4_K_M.gguf"));
        assert!(!is_mmproj_filename("mmproj-notes.txt"));
    }

    #[test]
    fn pairs_matching_mmproj_and_rejects_unrelated() {
        let siblings = vec![
            "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
            "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
            "mmproj-Gemma-4-26B-Q8_0.gguf".to_string(),
        ];
        assert_eq!(
            match_mmproj_candidate("Qwen3VL-8B-Instruct-Q4_K_M.gguf", &siblings),
            Some("mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string())
        );

        let unrelated = vec!["mmproj-Gemma-4-26B-F16.gguf".to_string()];
        assert_eq!(
            match_mmproj_candidate("Qwen3VL-8B-Instruct-Q4_K_M.gguf", &unrelated),
            None
        );

        let generic = vec!["mmproj-model-f16.gguf".to_string()];
        assert_eq!(
            match_mmproj_candidate("CustomVL-7B-Q4_K_M.gguf", &generic),
            Some("mmproj-model-f16.gguf".to_string())
        );
    }

    #[test]
    fn breaks_ties_by_higher_precision_mmproj() {
        let siblings = vec![
            "mmproj-Qwen3VL-8B-Q8_0.gguf".to_string(),
            "mmproj-Qwen3VL-8B-BF16.gguf".to_string(),
            "mmproj-Qwen3VL-8B-F16.gguf".to_string(),
        ];
        assert_eq!(
            match_mmproj_candidate("Qwen3VL-8B-Q4_K_M.gguf", &siblings),
            Some("mmproj-Qwen3VL-8B-BF16.gguf".to_string())
        );
    }
}
