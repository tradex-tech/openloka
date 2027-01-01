use serde::{Deserialize, Serialize};

use crate::planner::kv_cache::estimate_kv_cache_bytes;
use crate::planner::{build_llama_cli_args, COMPUTE_BUFFER_OVERHEAD, DEFAULT_INTERNAL_PORT};
use crate::types::{BackendKind, GgufMetadata, KvCacheType, LaunchPlan, PlanOverrides};

const GENEROUS_HEADROOM_FACTOR: f64 = 1.25;
const SIGNIFICANT_TPS_DELTA_RATIO: f64 = 0.02;

/// Persisted per-machine `llama-bench` speed profile used to optimize KV cache and FA defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct HardwareCalibrationProfile {
    pub cpu_brand: String,
    pub gpu_name: String,
    pub backend: BackendKind,
    pub prefer_f16_kv_when_generous: bool,
    pub prefer_fa_off_for_f16: bool,
    pub fa0_f16_tps: f64,
    pub fa1_f16_tps: f64,
    pub fa1_q8_tps: f64,
    pub model_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub calibrated_at_ms: i64,
}

impl HardwareCalibrationProfile {
    /// Builds a profile from measured token-generation speeds.
    #[allow(clippy::too_many_arguments)]
    pub fn from_measurements(
        cpu_brand: String,
        gpu_name: String,
        backend: BackendKind,
        model_name: String,
        fa0_f16_tps: f64,
        fa1_f16_tps: f64,
        fa1_q8_tps: f64,
        calibrated_at_ms: i64,
    ) -> Self {
        let best_f16_tps = fa0_f16_tps.max(fa1_f16_tps);
        let prefer_f16_kv_when_generous = fa1_q8_tps > 0.0
            && best_f16_tps > fa1_q8_tps * (1.0 + SIGNIFICANT_TPS_DELTA_RATIO);
        let prefer_fa_off_for_f16 =
            fa0_f16_tps > 0.0 && fa0_f16_tps > fa1_f16_tps * (1.0 + SIGNIFICANT_TPS_DELTA_RATIO);

        Self {
            cpu_brand,
            gpu_name,
            backend,
            prefer_f16_kv_when_generous,
            prefer_fa_off_for_f16,
            fa0_f16_tps,
            fa1_f16_tps,
            fa1_q8_tps,
            model_name,
            calibrated_at_ms,
        }
    }
}

/// Parses `avg_ts` from the JSON array printed by `llama-bench -o json` (zero extra deps).
pub fn parse_llama_bench_avg_ts(json_output: &str) -> Option<f64> {
    let key = "\"avg_ts\"";
    let key_pos = json_output.find(key)?;
    let after_key = &json_output[key_pos + key.len()..];
    let colon_pos = after_key.find(':')?;
    let rest = after_key[colon_pos + 1..].trim_start();
    let num_end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E'))
        .unwrap_or(rest.len());
    let num_str = &rest[..num_end];
    let ts: f64 = num_str.parse().ok()?;
    if ts.is_finite() && ts > 0.0 {
        Some(ts)
    } else {
        None
    }
}

/// Applies a saved calibration profile to a `LaunchPlan` only when safe and un-overridden.
pub fn apply_calibration_to_plan(
    plan: &mut LaunchPlan,
    cal: &HardwareCalibrationProfile,
    meta: &GgufMetadata,
    overrides: Option<&PlanOverrides>,
) {
    if plan.backend != cal.backend || plan.gpu_layers == 0 {
        return;
    }
    if overrides.is_some_and(|o| o.kv_cache_type.is_some() || o.flash_attention.is_some()) {
        return;
    }
    if !cal.prefer_f16_kv_when_generous {
        return;
    }

    let f16_kv_bytes = estimate_kv_cache_bytes(meta, plan.context_length, KvCacheType::F16);
    let f16_full_need = meta
        .total_file_bytes
        .saturating_add(f16_kv_bytes)
        .saturating_add(COMPUTE_BUFFER_OVERHEAD);
    let required_budget = (f16_full_need as f64 * GENEROUS_HEADROOM_FACTOR) as u64;

    if plan.safe_gpu_budget_bytes < required_budget {
        return;
    }

    plan.kv_cache_type = KvCacheType::F16;
    plan.kv_cache_type_v = None;
    plan.flash_attention = !cal.prefer_fa_off_for_f16;
    plan.estimated_kv_cache_bytes = f16_kv_bytes;
    plan.estimated_gpu_bytes = f16_full_need;
    plan.cli_args = build_llama_cli_args(plan, &meta.file_path, "127.0.0.1", DEFAULT_INTERNAL_PORT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::{compute_launch_plan, GIB};
    use crate::types::{GpuAdapter, HardwareSnapshot, QuantQualityTier};

    fn sample_hw(free_ram_gb: u64, shared_gb: u64) -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: free_ram_gb * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: shared_gb * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn sample_meta(total_bytes: u64) -> GgufMetadata {
        GgufMetadata {
            file_path: "qwen3-4b.gguf".to_string(),
            general_name: Some("Qwen3-4B".to_string()),
            architecture: "qwen3".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 200,
            metadata_kv_count: 20,
            block_count: 36,
            context_length: 32768,
            embedding_length: 2560,
            head_count: Some(32),
            head_count_kv: Some(8),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: None,
            expert_used_count: None,
            is_moe: false,
            total_file_bytes: total_bytes,
            shard_count: 1,
            non_expert_bytes: total_bytes,
            expert_bytes_total: 0,
            embedding_and_output_bytes: 300_000_000,
            per_layer_expert_bytes: 0,
            per_layer_total_bytes: total_bytes / 36,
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
    fn parses_llama_bench_json_with_banner_noise() {
        let raw = "ggml_vulkan: Found 1 device\n[{\"model_filename\":\"m.gguf\",\"avg_ts\":24.62}]\n";
        assert_eq!(parse_llama_bench_avg_ts(raw), Some(24.62));
        assert_eq!(parse_llama_bench_avg_ts("no json here"), None);
        assert_eq!(parse_llama_bench_avg_ts("[{\"avg_ts\":0.0}]"), None);
    }

    #[test]
    fn applies_calibration_only_when_headroom_generous_and_not_overridden() {
        let cal = HardwareCalibrationProfile::from_measurements(
            "Ultra 9 285H".to_string(),
            "Intel Arc 140T".to_string(),
            BackendKind::Vulkan,
            "Qwen3-4B".to_string(),
            24.62,
            22.90,
            21.50,
            1000,
        );
        assert!(cal.prefer_f16_kv_when_generous);
        assert!(cal.prefer_fa_off_for_f16);

        // Generous headroom: switches to F16 + -fa off.
        let meta_small = sample_meta(2_500_000_000);
        let hw = sample_hw(24, 16);
        let mut plan = compute_launch_plan(&hw, &meta_small, None);
        apply_calibration_to_plan(&mut plan, &cal, &meta_small, None);
        assert_eq!(plan.kv_cache_type, KvCacheType::F16);
        assert!(!plan.flash_attention);
        assert!(plan.cli_args.windows(2).any(|w| w == ["-fa", "off"]));

        // Explicit user override blocks calibration override.
        let ov = PlanOverrides {
            kv_cache_type: Some(KvCacheType::Q8_0),
            ..Default::default()
        };
        let mut overridden = compute_launch_plan(&hw, &meta_small, Some(&ov));
        apply_calibration_to_plan(&mut overridden, &cal, &meta_small, Some(&ov));
        assert_eq!(overridden.kv_cache_type, KvCacheType::Q8_0);

        // Tight VRAM: keeps Q8_0 + FA on.
        let meta_big = sample_meta(12 * GIB);
        let mut tight = compute_launch_plan(&hw, &meta_big, None);
        apply_calibration_to_plan(&mut tight, &cal, &meta_big, None);
        assert_eq!(tight.kv_cache_type, KvCacheType::Q8_0);
        assert!(tight.flash_attention);
    }
}
