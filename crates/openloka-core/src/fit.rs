use std::cmp::Ordering;

use crate::acceleration::prefers_linear_quants;
pub use crate::planner::moe_tier::HINT_NVME_STRETCH_MOE;
use crate::planner::{
    COMPUTE_BUFFER_OVERHEAD, DGPU_VRAM_RESERVE, GIB, HINT_INTEL_SHARED_MEM_OVERRIDE,
    IGPU_SHARED_RESERVE, OS_RAM_RESERVE, WARN_LOW_MEMORY,
};
use crate::quant::{classify_quant_tier, extract_quant_label};
use crate::types::{
    BackendKind, ExperienceRating, GpuAdapter, HardwareBudgetSummary, HardwareSnapshot,
    QuantQualityTier, RemoteFitEstimate, RemoteModelResult,
};

const FAST_BUDGET_OVERHEAD: u64 = (1.5 * GIB as f64) as u64; // ~1 GiB 8K q8_0 KV + 0.5 GiB compute
const MIN_KV_ESTIMATE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
const RECLAIMABLE_OS_RESERVE: u64 = 5 * GIB;

pub const HINT_STRETCH_RAM_OR_MMAP: &str = "HINT_STRETCH_RAM_OR_MMAP";

pub const BEST_LINEAR_KQUANT_VULKAN: &str = "BEST_LINEAR_KQUANT_VULKAN";
pub const BEST_LOSSLESS_HEADROOM: &str = "BEST_LOSSLESS_HEADROOM";
pub const BEST_DYNAMIC_IMATRIX_GPU: &str = "BEST_DYNAMIC_IMATRIX_GPU";
pub const BEST_LATEST_UPDATED_BUILD: &str = "BEST_LATEST_UPDATED_BUILD";
pub const BEST_COMPACT_FIT: &str = "BEST_COMPACT_FIT";
pub const BEST_BALANCED_FIT: &str = "BEST_BALANCED_FIT";

struct BudgetPool<'a> {
    selected_gpu: Option<&'a GpuAdapter>,
    is_unified_memory: bool,
    safe_gpu: u64,
    safe_ram: u64,
    max_total_need: u64,
    reclaimable_ram: u64,
    reclaimable_total: u64,
    moe_mmap_ceiling: u64,
}

fn resolve_budget_pool(hw: &HardwareSnapshot) -> BudgetPool<'_> {
    let backend = hw.recommended_backend;
    let selected_gpu = if backend == BackendKind::Cpu {
        None
    } else {
        hw.selected_gpu_index
            .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
            .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter))
    };

    let is_unified_memory = selected_gpu.is_some_and(|g| g.is_integrated);
    let safe_ram = hw.free_ram_bytes.saturating_sub(OS_RAM_RESERVE);
    let reclaimable_ram = hw
        .total_ram_bytes
        .saturating_sub(RECLAIMABLE_OS_RESERVE)
        .max(safe_ram);
    let ram_mmap = (hw.total_ram_bytes as f64 * 2.5) as u64;

    let (safe_gpu, max_total_need, reclaimable_total, moe_mmap_ceiling) = match (backend, selected_gpu) {
        (BackendKind::Cpu, _) | (_, None) => (0u64, safe_ram, reclaimable_ram, ram_mmap),
        (_, Some(gpu)) if gpu.is_integrated => {
            let sg = gpu
                .shared_system_memory_bytes
                .saturating_sub(IGPU_SHARED_RESERVE)
                .min(safe_ram);
            (sg, safe_ram, reclaimable_ram, ram_mmap)
        }
        (_, Some(gpu)) => {
            let sg = gpu.dedicated_vram_bytes.saturating_sub(DGPU_VRAM_RESERVE);
            (
                sg,
                sg.saturating_add(safe_ram),
                sg.saturating_add(reclaimable_ram),
                sg.saturating_add(ram_mmap),
            )
        }
    };

    BudgetPool {
        selected_gpu,
        is_unified_memory,
        safe_gpu,
        safe_ram,
        max_total_need,
        reclaimable_ram,
        reclaimable_total,
        moe_mmap_ceiling,
    }
}

/// Computes human-readable hardware budget ceilings per `docs/03-AUTO-TIERING-SPEC.md` §7.1.
pub fn compute_hardware_budget(hw: &HardwareSnapshot) -> HardwareBudgetSummary {
    let pool = resolve_budget_pool(hw);
    let max_fast_model_bytes = if hw.recommended_backend == BackendKind::Cpu {
        0
    } else {
        pool.safe_gpu.saturating_sub(FAST_BUDGET_OVERHEAD)
    };
    let max_smooth_moe_bytes = if hw.recommended_backend == BackendKind::Cpu || pool.safe_gpu == 0 {
        0
    } else {
        pool.max_total_need.saturating_sub(FAST_BUDGET_OVERHEAD)
    };

    HardwareBudgetSummary {
        recommended_backend: hw.recommended_backend,
        is_unified_memory: pool.is_unified_memory,
        safe_gpu_bytes: pool.safe_gpu,
        safe_ram_bytes: pool.safe_ram,
        max_fast_model_bytes,
        max_smooth_moe_bytes,
    }
}

/// Heuristic check for MoE filenames (e.g., `Qwen3-30B-A3B`, `Mixtral`, `DeepSeek-MoE`, `gpt-oss-120b`).
pub fn is_likely_moe_filename(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    if lower.contains("moe")
        || lower.contains("mixtral")
        || lower.contains("gpt-oss-120b")
        || lower.contains("gpt-oss-20b")
        || lower.contains("deepseek-r1")
        || lower.contains("deepseek-v3")
    {
        return true;
    }
    // Look for "-a<digits>b" or "_a<digits>b" active-parameter tags (e.g., 30b-a3b, 235b-a22b)
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if (bytes[i] == b'-' || bytes[i] == b'_')
            && i + 3 < bytes.len()
            && bytes[i + 1] == b'a'
        {
            let mut j = i + 2;
            let mut saw_digit = false;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                if bytes[j].is_ascii_digit() {
                    saw_digit = true;
                }
                j += 1;
            }
            if saw_digit && j < bytes.len() && bytes[j] == b'b' {
                let after_ok = j + 1 == bytes.len() || !bytes[j + 1].is_ascii_alphanumeric();
                if after_ok {
                    return true;
                }
            }
        }
    }
    false
}

/// Returns `true` when an MoE model is large enough (>= 20 GiB) that modern dynamic 3-bit
/// quantizations (`UD-IQ3_*`, `UD-Q3_K_*`, `Q3_K_M`, `Q3_K_S`) retain strong quality while
/// unlocking memory-constrained machines.
pub fn is_ultra_large_moe(is_likely_moe: bool, size_bytes: u64) -> bool {
    is_likely_moe && size_bytes >= 20 * GIB
}

fn estimate_l1_full_need(size_bytes: u64) -> (u64, u64) {
    let kv_est = (size_bytes / 16).max(MIN_KV_ESTIMATE_BYTES);
    let fixed_cost = kv_est.saturating_add(COMPUTE_BUFFER_OVERHEAD);
    (fixed_cost, size_bytes.saturating_add(fixed_cost))
}

/// Millisecond L1 remote model fit estimation using only filename and total byte size (§7.2).
pub fn estimate_remote_fit(
    hw: &HardwareSnapshot,
    filename: &str,
    size_bytes: u64,
) -> RemoteFitEstimate {
    let pool = resolve_budget_pool(hw);
    let is_likely_moe = is_likely_moe_filename(filename);
    let quant_tier = classify_quant_tier(filename);
    let is_unknown_quant = extract_quant_label(filename, None) == "UNKNOWN";
    let (fixed_cost, full_need) = estimate_l1_full_need(size_bytes);

    let non_expert_est = (size_bytes as f64 * 0.20) as u64;
    let mut used_stretch = false;

    let rating = if hw.recommended_backend == BackendKind::Cpu || pool.safe_gpu == 0 {
        if full_need <= pool.safe_ram {
            ExperienceRating::UsableSlow
        } else if full_need <= pool.reclaimable_total {
            used_stretch = true;
            ExperienceRating::UsableSlow
        } else if is_likely_moe
            && non_expert_est.saturating_add(fixed_cost) <= pool.reclaimable_ram
            && full_need <= pool.moe_mmap_ceiling
        {
            ExperienceRating::NvmeStretch
        } else {
            ExperienceRating::NotRecommended
        }
    } else if full_need <= pool.safe_gpu {
        ExperienceRating::Fast
    } else if is_likely_moe {
        if non_expert_est.saturating_add(fixed_cost) <= pool.safe_gpu
            && full_need <= pool.max_total_need
        {
            ExperienceRating::Smooth
        } else if full_need <= pool.max_total_need {
            ExperienceRating::UsableSlow
        } else if non_expert_est.saturating_add(fixed_cost) <= pool.reclaimable_ram
            && full_need <= pool.moe_mmap_ceiling
        {
            ExperienceRating::NvmeStretch
        } else {
            ExperienceRating::NotRecommended
        }
    } else if full_need <= pool.max_total_need {
        ExperienceRating::UsableSlow
    } else if full_need <= pool.reclaimable_total {
        used_stretch = true;
        ExperienceRating::UsableSlow
    } else {
        ExperienceRating::NotRecommended
    };

    let base_score: i16 = match rating {
        ExperienceRating::Fast => 90,
        ExperienceRating::Smooth => 75,
        ExperienceRating::UsableSlow => {
            if used_stretch {
                40
            } else {
                50
            }
        }
        ExperienceRating::NvmeStretch => 35,
        ExperienceRating::NotRecommended => 10,
    };
    let quant_delta: i16 = if is_unknown_quant {
        -10
    } else {
        match quant_tier {
            QuantQualityTier::DynamicImatrix => 10,
            QuantQualityTier::BalancedRecommended => 5,
            QuantQualityTier::Lossless => 3,
            QuantQualityTier::DegradedWarning => -25,
        }
    };
    let fit_score = (base_score + quant_delta).clamp(0, 100) as u8;

    let mut reason_code = None;
    if rating == ExperienceRating::NotRecommended {
        reason_code = Some(WARN_LOW_MEMORY.to_string());
    } else if rating == ExperienceRating::NvmeStretch {
        reason_code = Some(HINT_NVME_STRETCH_MOE.to_string());
    } else if used_stretch {
        reason_code = Some(HINT_STRETCH_RAM_OR_MMAP.to_string());
    } else if let Some(gpu) = pool.selected_gpu {
        let is_intel_igpu = gpu.vendor_id == 0x8086 && gpu.is_integrated;
        let default_wddm_cap = (hw.total_ram_bytes as f64 * 0.55) as u64;
        if is_intel_igpu
            && full_need > pool.safe_gpu
            && full_need <= pool.safe_ram
            && gpu.shared_system_memory_bytes <= default_wddm_cap
        {
            reason_code = Some(HINT_INTEL_SHARED_MEM_OVERRIDE.to_string());
        }
    }

    RemoteFitEstimate {
        rating,
        fit_score,
        quant_tier,
        is_best_for_hardware: false,
        is_likely_moe,
        reason_code,
        best_reason_code: None,
    }
}

/// Resolves a transparent hardware-aware explanation key for the winning quantization variant.
pub fn resolve_optimal_variant_reason(
    hw: &HardwareSnapshot,
    best: &RemoteModelResult,
    all: &[RemoteModelResult],
) -> &'static str {
    let prefer_linear = prefers_linear_quants(hw.recommended_backend);
    let best_label = best.quant_label.to_ascii_uppercase();
    if best.fit.quant_tier == QuantQualityTier::Lossless {
        BEST_LOSSLESS_HEADROOM
    } else if prefer_linear
        && !is_lookup_table_iq_quant(&best_label)
        && all.iter().any(|c| {
            is_lookup_table_iq_quant(&c.quant_label.to_ascii_uppercase())
                && c.fit.rating == best.fit.rating
        })
    {
        BEST_LINEAR_KQUANT_VULKAN
    } else if best.is_latest_update
        && all.iter().any(|c| {
            !c.is_latest_update
                && c.fit.rating == best.fit.rating
                && c.fit.quant_tier == best.fit.quant_tier
        })
    {
        BEST_LATEST_UPDATED_BUILD
    } else if best.fit.quant_tier == QuantQualityTier::DynamicImatrix && !prefer_linear {
        BEST_DYNAMIC_IMATRIX_GPU
    } else if best.fit.rating == ExperienceRating::Fast
        && all
            .iter()
            .any(|c| c.size_bytes > best.size_bytes && c.fit.rating != ExperienceRating::Fast)
    {
        BEST_COMPACT_FIT
    } else {
        BEST_BALANCED_FIT
    }
}

/// Marks the single best quantization file inside a repo result slice (§7.3).
/// Excludes `NotRecommended` and `DegradedWarning` candidates.
pub fn pick_best_quant_for_repo(hw: &HardwareSnapshot, items: &mut [RemoteModelResult]) {
    if !items.iter().any(|i| i.is_latest_update) {
        let ts: Vec<Option<i64>> = items.iter().map(|i| i.updated_at_ms).collect();
        let flags = crate::freshness::compute_latest_batch_flags(&ts);
        for (item, flag) in items.iter_mut().zip(flags) {
            item.is_latest_update = flag;
        }
    }

    for item in items.iter_mut() {
        item.is_best_for_hardware = false;
        item.fit.is_best_for_hardware = false;
        item.fit.best_reason_code = None;
    }

    let pool = resolve_budget_pool(hw);
    let safe_gpu_75 = (pool.safe_gpu as f64 * 0.75) as u64;
    let prefer_linear = prefers_linear_quants(hw.recommended_backend);

    let mut best_idx: Option<usize> = None;
    for (idx, item) in items.iter().enumerate() {
        if item.fit.rating == ExperienceRating::NotRecommended
            || item.fit.quant_tier == QuantQualityTier::DegradedWarning
        {
            continue;
        }
        match best_idx {
            None => best_idx = Some(idx),
            Some(cur) => {
                if compare_candidates(item, &items[cur], safe_gpu_75, prefer_linear)
                    == Ordering::Greater
                {
                    best_idx = Some(idx);
                }
            }
        }
    }

    if let Some(idx) = best_idx {
        let reason = resolve_optimal_variant_reason(hw, &items[idx], items);
        items[idx].is_best_for_hardware = true;
        items[idx].fit.is_best_for_hardware = true;
        items[idx].fit.best_reason_code = Some(reason.to_string());
    }
}

fn rating_rank(r: ExperienceRating) -> u8 {
    match r {
        ExperienceRating::Fast => 4,
        ExperienceRating::Smooth => 3,
        ExperienceRating::UsableSlow => 2,
        ExperienceRating::NvmeStretch => 1,
        ExperienceRating::NotRecommended => 0,
    }
}

fn is_lookup_table_iq_quant(label_upper: &str) -> bool {
    label_upper.contains("IQ4_")
        || label_upper.contains("IQ3_")
        || label_upper.contains("IQ2_")
        || label_upper.contains("IQ1_")
}

fn quant_quality_rank(item: &RemoteModelResult, safe_gpu_75: u64, prefer_linear: bool) -> u8 {
    let label = item.quant_label.to_ascii_uppercase();
    if label == "UNKNOWN" {
        return 0;
    }
    let (_, full_need) = estimate_l1_full_need(item.size_bytes);
    match item.fit.quant_tier {
        QuantQualityTier::Lossless => {
            if safe_gpu_75 > 0 && full_need <= safe_gpu_75 {
                6 // Plenty of headroom (>=25%) -> lossless / Q8_0 shines
            } else {
                1 // Avoid squeezing context when headroom < 25%
            }
        }
        QuantQualityTier::DynamicImatrix => {
            // On Vulkan/CPU, lookup-table IQ quants lose ~40% effective bandwidth vs linear K-quants.
            if prefer_linear && is_lookup_table_iq_quant(&label) {
                1
            } else {
                5
            }
        }
        QuantQualityTier::BalancedRecommended => {
            if label.contains("Q6_K") {
                4
            } else if label.contains("Q5_K") {
                3
            } else {
                2
            }
        }
        QuantQualityTier::DegradedWarning => 0,
    }
}

fn compare_candidates(
    a: &RemoteModelResult,
    b: &RemoteModelResult,
    safe_gpu_75: u64,
    prefer_linear: bool,
) -> Ordering {
    rating_rank(a.fit.rating)
        .cmp(&rating_rank(b.fit.rating))
        .then_with(|| {
            quant_quality_rank(a, safe_gpu_75, prefer_linear)
                .cmp(&quant_quality_rank(b, safe_gpu_75, prefer_linear))
        })
        .then_with(|| a.fit.fit_score.cmp(&b.fit.fit_score))
        // Among equally fitting & equally ranked quantizations, prefer the repo's newest build batch
        // before falling back to file size so stale builds don't eclipse fresh re-quantizations.
        .then_with(|| a.is_latest_update.cmp(&b.is_latest_update))
        .then_with(|| a.updated_at_ms.unwrap_or(0).cmp(&b.updated_at_ms.unwrap_or(0)))
        // On tie, prefer leaner file size (b.size_bytes vs a.size_bytes)
        .then_with(|| b.size_bytes.cmp(&a.size_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MirrorId;

    fn hw_intel_arc_32gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU (16GB)".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 16 * GIB,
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

    fn make_remote(filename: &str, size_bytes: u64, hw: &HardwareSnapshot) -> RemoteModelResult {
        let fit = estimate_remote_fit(hw, filename, size_bytes);
        let quant_label = extract_quant_label(filename, None);
        RemoteModelResult {
            repo_id: "unsloth/Qwen3-30B-A3B-GGUF".to_string(),
            filename: filename.to_string(),
            size_bytes,
            shard_count: 1,
            quant_label,
            quant_quality_tier: fit.quant_tier,
            downloads: 1000,
            mirror: MirrorId::HuggingFace,
            fit,
            is_best_for_hardware: false,
            expected_sha256: None,
            security: None,
            traits: Vec::new(),
            repo_updated_at_ms: None,
            updated_at_ms: None,
            update_summary: None,
            is_latest_update: false,
        }
    }

    #[test]
    fn prefers_latest_updated_dynamic_build_over_stale_sibling_at_same_fit_tier() {
        let hw = hw_intel_arc_32gb();
        let dec07 = crate::freshness::parse_iso8601_to_unix_ms("2026-12-07T14:04:57.000Z");
        let dec28 = crate::freshness::parse_iso8601_to_unix_ms("2026-12-28T14:19:19.000Z");

        // Both UD-Q4_K_M (9.0 GiB, Dec 7) and UD-Q4_K_XL (9.4 GiB, Dec 28) fit Fast on 32 GB Arc.
        // Without freshness awareness, UD-Q4_K_M won solely because 9.0 GiB < 9.4 GiB.
        let mut stale = make_remote("Qwen4-35B-A3B-UD-Q4_K_M.gguf", 9_000_000_000, &hw);
        stale.updated_at_ms = dec07;
        stale.update_summary = Some("Official Qwen4 MTP update".to_string());

        let mut fresh = make_remote("Qwen4-35B-A3B-UD-Q4_K_XL.gguf", 9_400_000_000, &hw);
        fresh.updated_at_ms = dec28;
        fresh.update_summary = Some("Unsloth Dynamic v3.5".to_string());

        let mut items = vec![stale, fresh];
        pick_best_quant_for_repo(&hw, &mut items);

        assert!(!items[0].is_latest_update);
        assert!(!items[0].is_best_for_hardware);
        assert!(items[1].is_latest_update);
        assert!(items[1].is_best_for_hardware);
        assert_eq!(
            items[1].fit.best_reason_code.as_deref(),
            Some(BEST_LATEST_UPDATED_BUILD)
        );
    }

    // T10: Hardware budget, L1 remote scoring, and best-quant picker
    #[test]
    fn t10_hardware_budget_l1_fit_and_best_quant_picker() {
        let hw = hw_intel_arc_32gb();

        // 1. Hardware budget summary
        let budget = compute_hardware_budget(&hw);
        assert_eq!(budget.recommended_backend, BackendKind::Vulkan);
        assert!(budget.is_unified_memory);
        assert_eq!(budget.safe_ram_bytes, 18 * GIB);
        assert_eq!(budget.safe_gpu_bytes, (14.5 * GIB as f64) as u64);
        assert_eq!(budget.max_fast_model_bytes, 13 * GIB);
        assert_eq!(budget.max_smooth_moe_bytes, (16.5 * GIB as f64) as u64);

        // 2. L1 estimates for 8B, 14B, 30B-A3B MoE, 70B Dense
        let f8 = estimate_remote_fit(&hw, "Qwen3-8B-Q4_K_M.gguf", 5_000_000_000);
        assert_eq!(f8.rating, ExperienceRating::Fast);
        assert!(!f8.is_likely_moe);

        let f14 = estimate_remote_fit(&hw, "Qwen3-14B-Q4_K_M.gguf", 9_000_000_000);
        assert_eq!(f14.rating, ExperienceRating::Fast);

        let f30_moe = estimate_remote_fit(&hw, "Qwen3-30B-A3B-UD-Q4_K_M.gguf", 17_500_000_000);
        assert!(f30_moe.is_likely_moe);
        assert_eq!(f30_moe.rating, ExperienceRating::Smooth);
        assert_eq!(
            f30_moe.reason_code.as_deref(),
            Some(HINT_INTEL_SHARED_MEM_OVERRIDE)
        );

        let f70 = estimate_remote_fit(&hw, "Llama-3-70B-Q4_K_M.gguf", 42_000_000_000);
        assert_eq!(f70.rating, ExperienceRating::NotRecommended);
        assert_eq!(f70.reason_code.as_deref(), Some(WARN_LOW_MEMORY));

        // 3. Best quant picker: excludes degraded Q2_K & oversized Q8_0, picks UD-Q4_K_M
        let mut repo_files = vec![
            make_remote("Qwen3-14B-Q2_K.gguf", 5_500_000_000, &hw),
            make_remote("Qwen3-14B-Q4_K_M.gguf", 9_000_000_000, &hw),
            make_remote("Qwen3-14B-UD-Q4_K_M.gguf", 9_200_000_000, &hw),
            make_remote("Qwen3-14B-Q6_K.gguf", 12_000_000_000, &hw),
            make_remote("Qwen3-14B-Q8_0.gguf", 15_500_000_000, &hw), // exceeds safe_gpu
        ];
        pick_best_quant_for_repo(&hw, &mut repo_files);

        let best: Vec<&str> = repo_files
            .iter()
            .filter(|r| r.is_best_for_hardware)
            .map(|r| r.filename.as_str())
            .collect();
        assert_eq!(best, vec!["Qwen3-14B-UD-Q4_K_M.gguf"]);
        assert!(repo_files[2].fit.is_best_for_hardware);

        // 4. Q6_K beats Q4_K_M when no Dynamic/imatrix variant exists and fits Fast
        let mut balanced_only = vec![
            make_remote("Model-14B-Q4_K_M.gguf", 9_000_000_000, &hw),
            make_remote("Model-14B-Q6_K.gguf", 12_000_000_000, &hw),
            make_remote("Model-14B-Q2_K.gguf", 5_500_000_000, &hw),
        ];
        pick_best_quant_for_repo(&hw, &mut balanced_only);
        assert!(balanced_only[1].is_best_for_hardware);
        assert!(!balanced_only[0].is_best_for_hardware);
        assert!(!balanced_only[2].is_best_for_hardware);
    }

    #[test]
    fn unknown_quant_is_penalized_and_loses_to_known_q4_k_m() {
        let hw = hw_intel_arc_32gb();
        let unknown = make_remote("mystery-model-custom.gguf", 5_000_000_000, &hw);
        let q4 = make_remote("mystery-model-Q4_K_M.gguf", 5_000_000_000, &hw);
        assert_eq!(unknown.quant_label, "UNKNOWN");
        assert!(unknown.fit.fit_score < q4.fit.fit_score);

        let mut candidates = vec![unknown, q4];
        pick_best_quant_for_repo(&hw, &mut candidates);
        assert!(!candidates[0].is_best_for_hardware);
        assert!(candidates[1].is_best_for_hardware);
    }

    #[test]
    fn tight_ram_laptop_rates_stretch_dense_and_qwen4_moe_as_usable_slow() {
        let mut hw = hw_intel_arc_32gb();
        hw.free_ram_bytes = 15 * GIB;

        let qwen3_8b = estimate_remote_fit(&hw, "Qwen3-8B-Q4_K_M.gguf", 5_000_000_000);
        assert_eq!(qwen3_8b.rating, ExperienceRating::Fast);

        let qwen3_14b = estimate_remote_fit(&hw, "Qwen3-14B-Q4_K_M.gguf", 14_000_000_000);
        assert_eq!(qwen3_14b.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            qwen3_14b.reason_code.as_deref(),
            Some(HINT_STRETCH_RAM_OR_MMAP)
        );

        let qwen4_q4 = estimate_remote_fit(&hw, "Qwen4-35B-A3B-UD-Q4_K_M.gguf", 35_200_000_000);
        assert_eq!(qwen4_q4.rating, ExperienceRating::NvmeStretch);
        assert_eq!(
            qwen4_q4.reason_code.as_deref(),
            Some(HINT_NVME_STRETCH_MOE)
        );

        let qwen4_q6 = estimate_remote_fit(&hw, "Qwen4-35B-A3B-Q6_K.gguf", 51_000_000_000);
        assert_eq!(qwen4_q6.rating, ExperienceRating::NvmeStretch);

        let qwen80b = estimate_remote_fit(&hw, "Qwen3-Next-80B-A3B-Instruct-Q4_K_M.gguf", 45_170_000_000);
        assert!(qwen80b.is_likely_moe);
        assert_eq!(qwen80b.rating, ExperienceRating::NvmeStretch);
        assert_eq!(qwen80b.reason_code.as_deref(), Some(HINT_NVME_STRETCH_MOE));

        let gpt120b = estimate_remote_fit(&hw, "gpt-oss-120b-MXFP4.gguf", 59_030_000_000);
        assert!(gpt120b.is_likely_moe);
        assert_eq!(gpt120b.rating, ExperienceRating::NvmeStretch);
        assert_eq!(gpt120b.reason_code.as_deref(), Some(HINT_NVME_STRETCH_MOE));

        let llama_70b = estimate_remote_fit(&hw, "Llama-3-70B-Q4_K_M.gguf", 42_000_000_000);
        assert_eq!(llama_70b.rating, ExperienceRating::NotRecommended);
        assert!(is_ultra_large_moe(true, 35_670_000_000));
        assert!(!is_ultra_large_moe(false, 42_000_000_000));
    }

    #[test]
    fn vulkan_prefers_linear_q4_k_m_over_lookup_iq4_xs_when_both_fit() {
        let hw = hw_intel_arc_32gb();
        let mut vulkan_both_fit = vec![
            make_remote("Gemma-4-12B-UD-IQ4_XS.gguf", 6_500_000_000, &hw),
            make_remote("Gemma-4-12B-Q4_K_M.gguf", 7_200_000_000, &hw),
        ];
        pick_best_quant_for_repo(&hw, &mut vulkan_both_fit);
        assert!(!vulkan_both_fit[0].is_best_for_hardware);
        assert!(vulkan_both_fit[1].is_best_for_hardware);

        // When only IQ4_XS achieves Fast rating, IQ4_XS still wins via rating_rank.
        let mut only_iq_fast = vec![
            make_remote("Gemma-4-26B-UD-IQ4_XS.gguf", 12_600_000_000, &hw),
            make_remote("Gemma-4-26B-Q4_K_M.gguf", 16_000_000_000, &hw),
        ];
        pick_best_quant_for_repo(&hw, &mut only_iq_fast);
        assert!(only_iq_fast[0].is_best_for_hardware);
        assert!(!only_iq_fast[1].is_best_for_hardware);
        assert_eq!(
            only_iq_fast[0].fit.best_reason_code.as_deref(),
            Some(BEST_COMPACT_FIT)
        );
    }

    #[test]
    fn optimal_variant_reason_covers_linear_vulkan_dynamic_gpu_and_lossless() {
        let vk_hw = hw_intel_arc_32gb();
        let mut vk_items = vec![
            make_remote("Gemma-4-12B-UD-IQ4_XS.gguf", 6_500_000_000, &vk_hw),
            make_remote("Gemma-4-12B-Q4_K_M.gguf", 7_200_000_000, &vk_hw),
        ];
        pick_best_quant_for_repo(&vk_hw, &mut vk_items);
        assert_eq!(
            vk_items[1].fit.best_reason_code.as_deref(),
            Some(BEST_LINEAR_KQUANT_VULKAN)
        );
        assert_eq!(vk_items[0].fit.best_reason_code, None);

        let mut lossless_items = vec![
            make_remote("Qwen3-4B-Q4_K_M.gguf", 2_500_000_000, &vk_hw),
            make_remote("Qwen3-4B-Q8_0.gguf", 4_300_000_000, &vk_hw),
        ];
        pick_best_quant_for_repo(&vk_hw, &mut lossless_items);
        assert_eq!(
            lossless_items[1].fit.best_reason_code.as_deref(),
            Some(BEST_LOSSLESS_HEADROOM)
        );

        let mut cuda_hw = hw_intel_arc_32gb();
        cuda_hw.recommended_backend = BackendKind::Cuda;
        cuda_hw.gpus = vec![GpuAdapter {
            index: 0,
            name: "NVIDIA GeForce RTX 4090".to_string(),
            vendor_id: 0x10DE,
            device_id: 0x2684,
            dedicated_vram_bytes: 24 * GIB,
            shared_system_memory_bytes: 0,
            is_integrated: false,
            is_software_adapter: false,
        }];
        let mut cuda_items = vec![
            make_remote("Qwen3-14B-Q4_K_M.gguf", 9_000_000_000, &cuda_hw),
            make_remote("Qwen3-14B-UD-Q4_K_XL.gguf", 9_300_000_000, &cuda_hw),
        ];
        pick_best_quant_for_repo(&cuda_hw, &mut cuda_items);
        assert!(cuda_items[1].is_best_for_hardware);
        assert_eq!(
            cuda_items[1].fit.best_reason_code.as_deref(),
            Some(BEST_DYNAMIC_IMATRIX_GPU)
        );
    }
}
