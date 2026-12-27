use serde::{Deserialize, Serialize};

/// Role assigned to a model in Fast + Deep Dual-Brain routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum BrainRole {
    Fast,
    Deep,
}

/// Operating mode for Dual-Brain routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum DualBrainMode {
    Manual,
    Auto,
}

/// Persisted configuration for Fast + Deep Dual-Brain routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct DualBrainConfig {
    pub enabled: bool,
    pub fast_model_id: Option<String>,
    pub deep_model_id: Option<String>,
    pub routing_mode: DualBrainMode,
}

impl Default for DualBrainConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            fast_model_id: None,
            deep_model_id: None,
            routing_mode: DualBrainMode::Auto,
        }
    }
}

/// Pluggable trait for classifying whether a prompt should route to the Fast or Deep model.
pub trait BrainRoutingPolicy: Send + Sync {
    fn classify_prompt_complexity(
        &self,
        prompt: &str,
        history_len: usize,
        has_code_or_tools: bool,
    ) -> BrainRole;
}

/// Zero-latency deterministic heuristic router for Fast vs Deep model dispatch.
#[derive(Debug, Default, Clone, Copy)]
pub struct HeuristicRoutingPolicy;

impl BrainRoutingPolicy for HeuristicRoutingPolicy {
    fn classify_prompt_complexity(
        &self,
        prompt: &str,
        history_len: usize,
        has_code_or_tools: bool,
    ) -> BrainRole {
        let trimmed = prompt.trim();
        let lower = trimmed.to_ascii_lowercase();
        let char_count = trimmed.chars().count();

        if has_code_or_tools && char_count >= 180 {
            return BrainRole::Deep;
        }
        if char_count >= 500 || history_len >= 16 {
            return BrainRole::Deep;
        }

        const DEEP_KEYWORDS: &[&str] = &[
            "architect",
            "architecture",
            "refactor",
            "proof",
            "prove ",
            "theorem",
            "root cause",
            "security audit",
            "trade-off",
            "tradeoff",
            "step by step",
            "analyze in depth",
            "comprehensive",
            "重構",
            "架構",
            "底層",
            "根因",
            "證明",
            "深度分析",
            "徹底",
            "完整規劃",
            "系统设计",
            "重构",
            "架构",
            "底层",
            "证明",
        ];

        if DEEP_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
            return BrainRole::Deep;
        }

        BrainRole::Fast
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heuristic_router_splits_simple_vs_complex_prompts() {
        let policy = HeuristicRoutingPolicy;
        assert_eq!(
            policy.classify_prompt_complexity("Summarize this email in 2 sentences.", 2, false),
            BrainRole::Fast
        );
        assert_eq!(
            policy.classify_prompt_complexity("幫我翻譯成英文：今天天氣很好", 0, false),
            BrainRole::Fast
        );
        assert_eq!(
            policy.classify_prompt_complexity(
                "Design a modular architecture and refactor the runtime across 5 crates.",
                4,
                false
            ),
            BrainRole::Deep
        );
        assert_eq!(
            policy.classify_prompt_complexity("請徹底分析這個問題的根因並完整規劃修復方式", 2, false),
            BrainRole::Deep
        );
        assert_eq!(
            policy.classify_prompt_complexity("Prove that sqrt(2) is irrational.", 0, false),
            BrainRole::Deep
        );
        assert_eq!(
            policy.classify_prompt_complexity(&"a".repeat(200), 1, true),
            BrainRole::Deep
        );
        assert_eq!(
            policy.classify_prompt_complexity("short follow up", 18, false),
            BrainRole::Deep
        );
    }
}
