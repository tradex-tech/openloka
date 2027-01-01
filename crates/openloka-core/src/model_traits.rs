use serde::{Deserialize, Serialize};

/// Neutral, alignment- or capability-related traits detected from repository/model names.
/// Completely orthogonal to `TrustTier` (supply-chain / file / system security).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum ModelTrait {
    Uncensored,
}

const UNCENSORED_TOKENS: &[&str] = &[
    "uncensored",
    "abliterated",
    "abliteration",
    "gabliterated",
    "obliterated",
    "heretic",
    "dealigned",
    "unaligned",
    "unfiltered",
    "unrestricted",
];

/// Detects neutral `ModelTrait` markers from one or more source strings (repo ID, filename, display name).
/// Uses ASCII non-alphanumeric token boundaries to avoid substring false positives and never hardcodes model brands.
pub fn detect_model_traits(sources: &[&str]) -> Vec<ModelTrait> {
    let mut traits = Vec::new();
    for source in sources {
        let lower = source.to_ascii_lowercase();
        for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
            if token.is_empty() {
                continue;
            }
            if UNCENSORED_TOKENS.contains(&token) && !traits.contains(&ModelTrait::Uncensored) {
                traits.push(ModelTrait::Uncensored);
            }
        }
    }
    traits.sort();
    traits.dedup();
    traits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_uncensored_alignment_variants_by_token_boundary() {
        for sample in [
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            "Qwen3-8B-abliterated-Q4_K_M.gguf",
            "Qwen4-35B-A3B-Heretic-SMX4_L.gguf",
            "some-org/model-dealigned-v2.gguf",
            "org/model_unfiltered_Q4_K_M.gguf",
            "org/model.gabliterated.gguf",
            "org/model-obliterated-gguf",
            "org/model-unaligned",
            "org/model-unrestricted",
            "org/abliteration-test",
        ] {
            assert_eq!(
                detect_model_traits(&[sample]),
                vec![ModelTrait::Uncensored],
                "expected Uncensored trait for {sample}"
            );
        }
    }

    #[test]
    fn avoids_false_positives_on_standard_models_and_substrings() {
        for sample in [
            "unsloth/Qwen4-35B-A3B-UD-Q3_K_XL.gguf",
            "meta-llama/Llama-3.3-70B-Instruct",
            "org/censored-model-v1.gguf",
            "org/myuncensoredword-Q4_K_M.gguf",
            "org/nonheretic-Q4_K_M.gguf",
            "org/aligned-v2.gguf",
        ] {
            assert!(
                detect_model_traits(&[sample]).is_empty(),
                "expected no traits for {sample}"
            );
        }
    }

    #[test]
    fn deduplicates_across_multiple_sources() {
        assert_eq!(
            detect_model_traits(&[
                "author/Model-Uncensored-GGUF",
                "Model-Abliterated-Q4_K_M.gguf",
                "Model Uncensored",
            ]),
            vec![ModelTrait::Uncensored]
        );
    }
}
