use serde::{Deserialize, Serialize};

use crate::acceleration::HardwareClass;
use crate::planner::GIB;
use crate::types::{HardwareSnapshot, KvCacheType};

/// Warning emitted when a model's memory footprint exceeds available Windows commit limit
/// minus safety headroom.
pub const WARN_COMMIT_LIMIT: &str = "WARN_COMMIT_LIMIT";

/// Hint emitted when an ultra-large sparse MoE model streams cold experts from NVMe SSD
/// while keeping attention/router/shared tensors hot in GPU/RAM.
pub const HINT_NVME_STRETCH_MOE: &str = "HINT_NVME_STRETCH_MOE";

/// Memory tiering mode selected for LLM execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum MemoryTierMode {
    GpuResident,
    HybridRamMoE,
    NvmeStretchMoE,
}

/// Selects the memory tier, optional tensor overrides (`-ot`), optional asymmetric V-cache type,
/// and loading mode (`--load-mode`) for MoE models that exceed physical RAM (`NvmeStretchMoE`).
///
/// Empirical Zenbook verification (Gemma-4-26B-A4B-it-UD-IQ4_XS, llama-server b13638 Vulkan)
/// showed `--load-mode mmap` + `--cpu-moe` outperforms `dio` and `-ot`:
/// - `mmap` keeps experts file-backed (+3.38 GiB Windows Commit Charge vs +11.28 GiB with `dio`)
/// - `--cpu-moe` avoids regex fragility and loads 38% faster (13.72s vs 22.28s) with 5.5× faster prefill.
pub fn plan_moe_tiering(
    is_moe: bool,
    full_need_bytes: u64,
    safe_gpu_bytes: u64,
    safe_ram_bytes: u64,
) -> (MemoryTierMode, Vec<String>, Option<KvCacheType>, Option<String>) {
    plan_moe_tiering_for_uma(
        is_moe,
        false,
        0,
        is_moe && full_need_bytes > safe_ram_bytes,
        full_need_bytes,
        safe_gpu_bytes,
    )
}

/// UMA-aware memory tier and `--load-mode` resolver.
///
/// Phase 0 (`V5-003`) empirical Zenbook benchmark (`Gemma-4-26B-A4B 12.97 GiB` on `32 GB` Arc 140T UMA):
/// - Default `--load-mode auto` (`mmap`) with `-ngl 99` duplicates the 13 GiB GGUF across both the
///   OS file cache and Vulkan UMA `DEVICE_LOCAL` RAM (`26 GiB` total), causing a `69.60s` page-fault storm.
/// - `--load-mode none` reads weights directly into UMA Vulkan buffers once (`19.60s` load, `281.5 t/s`
///   Code Prefill = `5.91x`, `14.12 t/s` Decode = `+63%`).
/// - True `NvmeStretchMoE` (`nvme_stretch_active == true`, where model exceeds physical RAM) continues
///   using `--load-mode mmap` so cold experts page cleanly from NVMe without exhausting Commit Limit.
pub fn plan_moe_tiering_for_uma(
    is_moe: bool,
    is_unified_memory: bool,
    gpu_layers: u32,
    nvme_stretch_active: bool,
    full_need_bytes: u64,
    safe_gpu_bytes: u64,
) -> (MemoryTierMode, Vec<String>, Option<KvCacheType>, Option<String>) {
    if is_moe && nvme_stretch_active {
        (
            MemoryTierMode::NvmeStretchMoE,
            Vec::new(),
            Some(KvCacheType::Q4_0),
            Some("mmap".to_string()),
        )
    } else {
        let direct_uma_load =
            (is_unified_memory && gpu_layers > 0).then(|| "none".to_string());
        if full_need_bytes <= safe_gpu_bytes && safe_gpu_bytes > 0 {
            (MemoryTierMode::GpuResident, Vec::new(), None, direct_uma_load)
        } else {
            (MemoryTierMode::HybridRamMoE, Vec::new(), None, direct_uma_load)
        }
    }
}

const MIN_MOE_CACHE_HEADROOM_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
const MOE_CACHE_STEP_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB granularity
const MAX_MOE_CACHE_MIB: u32 = 2048;
const COMMIT_SAFETY_RESERVE_BYTES: u64 = 2 * GIB;

/// Dynamic GPU expert-cache configuration for `llama.cpp` when MoE layers run partially on CPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoeHybridCacheConfig {
    pub cache_mib: u32,
    pub cpu_share: f32,
}

/// Computes an optional `--moe-cache-mib` + `--moe-cache-cpu-share` configuration.
///
/// Only activates when routed experts are spilled to CPU (`has_cpu_moe == true`),
/// the GPU has dedicated VRAM separate from system RAM (discrete GPUs only — on
/// unified-memory iGPUs, RAM-to-RAM caching regresses prefill by 20–25%), and at
/// least 512 MiB of safe GPU headroom remains.
pub fn compute_moe_hybrid_cache(
    class: HardwareClass,
    safe_gpu_bytes: u64,
    estimated_gpu_bytes: u64,
    has_cpu_moe: bool,
) -> Option<MoeHybridCacheConfig> {
    if !has_cpu_moe || matches!(class, HardwareClass::CpuOnly | HardwareClass::UnifiedMemoryIgpu) {
        return None;
    }

    let headroom = safe_gpu_bytes.saturating_sub(estimated_gpu_bytes);
    if headroom < MIN_MOE_CACHE_HEADROOM_BYTES {
        return None;
    }

    let half_headroom = headroom / 2;
    let cache_mib = ((half_headroom / MOE_CACHE_STEP_BYTES) * 256)
        .clamp(256, MAX_MOE_CACHE_MIB as u64) as u32;

    Some(MoeHybridCacheConfig {
        cache_mib,
        cpu_share: 0.35,
    })
}

/// Checks whether a model's required footprint exceeds available OS commit charge (RAM + pagefile)
/// minus a 2 GiB safety reserve.
pub fn check_commit_guard(hw: &HardwareSnapshot, full_need_bytes: u64) -> Option<&'static str> {
    let avail = hw.commit_available_bytes?;
    if full_need_bytes > avail.saturating_sub(COMMIT_SAFETY_RESERVE_BYTES) {
        Some(WARN_COMMIT_LIMIT)
    } else {
        None
    }
}

/// Hard preflight guard returning `Some((available_bytes, min_required_bytes))` when Windows
/// Commit Limit headroom is critically too low to survive `llama-server` initialization.
pub fn check_commit_preflight_block(
    hw: &HardwareSnapshot,
    plan: &crate::types::LaunchPlan,
) -> Option<(u64, u64)> {
    let avail = hw.commit_available_bytes?;
    let floor = (3.5 * GIB as f64) as u64;
    let is_nvme = plan.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE);
    let min_req = if is_nvme {
        plan.estimated_kv_cache_bytes
            .saturating_add(3 * GIB)
            .clamp(floor, 5 * GIB)
    } else {
        let total_est = plan
            .estimated_gpu_bytes
            .saturating_add(plan.estimated_ram_bytes);
        if total_est < 3 * GIB {
            return None;
        }
        total_est.min(floor)
    };
    (avail < min_req).then_some((avail, min_req))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BackendKind, GpuAdapter};

    fn make_hw_with_commit(commit_avail: Option<u64>) -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Test".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 20 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Test GPU".to_string(),
                vendor_id: 0x8086,
                device_id: 0x1,
                dedicated_vram_bytes: 0,
                shared_system_memory_bytes: 16 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
            commit_total_bytes: commit_avail.map(|a| a + 8 * GIB),
            commit_available_bytes: commit_avail,
        }
    }

    #[test]
    fn moe_hybrid_cache_respects_cpu_moe_headroom_and_class() {
        assert_eq!(
            compute_moe_hybrid_cache(HardwareClass::UnifiedMemoryIgpu, 14 * GIB, 10 * GIB, false),
            None
        );
        assert_eq!(
            compute_moe_hybrid_cache(HardwareClass::CpuOnly, 14 * GIB, 10 * GIB, true),
            None
        );
        assert_eq!(
            compute_moe_hybrid_cache(
                HardwareClass::UnifiedMemoryIgpu,
                14 * GIB,
                14 * GIB - 400 * 1024 * 1024,
                true
            ),
            None
        );

        // Disabled on UMA (shared physical RAM makes RAM-to-RAM caching slower by 20–25%).
        assert_eq!(
            compute_moe_hybrid_cache(HardwareClass::UnifiedMemoryIgpu, 14 * GIB, 10 * GIB, true),
            None
        );

        let high = compute_moe_hybrid_cache(HardwareClass::DiscreteCudaHigh, 22 * GIB, 16 * GIB, true)
            .expect("expected discrete CUDA high moe cache");
        assert_eq!(high.cache_mib, 2048);
        assert!((high.cpu_share - 0.35).abs() < 1e-6);

        let mid = compute_moe_hybrid_cache(HardwareClass::DiscreteGpuMid, 8 * GIB, 6 * GIB, true)
            .expect("expected discrete GPU moe cache");
        assert_eq!(mid.cache_mib, 1024);
        assert!((mid.cpu_share - 0.35).abs() < 1e-6);

        let small = compute_moe_hybrid_cache(
            HardwareClass::DiscreteGpuMid,
            10 * GIB,
            10 * GIB - 700 * 1024 * 1024,
            true,
        )
        .expect("expected minimum quantized moe cache");
        assert_eq!(small.cache_mib, 256);
    }

    #[test]
    fn commit_guard_triggers_only_when_exceeding_safe_available_commit() {
        let hw_none = make_hw_with_commit(None);
        assert_eq!(check_commit_guard(&hw_none, 60 * GIB), None);

        let hw_tight = make_hw_with_commit(Some(12 * GIB));
        assert_eq!(check_commit_guard(&hw_tight, 10 * GIB), None);
        assert_eq!(
            check_commit_guard(&hw_tight, 11 * GIB),
            Some(WARN_COMMIT_LIMIT)
        );
    }

    #[test]
    fn plan_moe_tiering_detects_gpu_hybrid_and_nvme_stretch() {
        let (m1, ot1, ctv1, lm1) = plan_moe_tiering(false, 5 * GIB, 14 * GIB, 22 * GIB);
        assert_eq!(m1, MemoryTierMode::GpuResident);
        assert!(ot1.is_empty());
        assert_eq!(ctv1, None);
        assert_eq!(lm1, None);

        let (m2, ot2, ctv2, lm2) = plan_moe_tiering(true, 18 * GIB, 14 * GIB, 22 * GIB);
        assert_eq!(m2, MemoryTierMode::HybridRamMoE);
        assert!(ot2.is_empty());
        assert_eq!(ctv2, None);
        assert_eq!(lm2, None);

        let (m3, ot3, ctv3, lm3) = plan_moe_tiering(true, 45 * GIB, 14 * GIB, 22 * GIB);
        assert_eq!(m3, MemoryTierMode::NvmeStretchMoE);
        assert!(ot3.is_empty());
        assert_eq!(ctv3, Some(KvCacheType::Q4_0));
        assert_eq!(lm3.as_deref(), Some("mmap"));
    }

    #[test]
    fn commit_preflight_block_protects_against_critical_virtual_memory() {
        let mut plan = crate::types::LaunchPlan {
            backend: BackendKind::Vulkan,
            selected_gpu_index: Some(0),
            main_gpu_flag: None,
            is_unified_memory: true,
            context_length: 4096,
            gpu_layers: 999,
            n_cpu_moe: None,
            cpu_moe_all: true,
            flash_attention: true,
            kv_cache_type: KvCacheType::Q8_0,
            threads: 6,
            threads_batch: 16,
            batch_size: 512,
            ubatch_size: 256,
            parallel_slots: 1,
            cache_reuse: 256,
            swa_full: false,
            mmap: true,
            estimated_kv_cache_bytes: 512 * 1024 * 1024,
            estimated_gpu_bytes: 4 * GIB,
            estimated_ram_bytes: 2 * GIB,
            safe_gpu_budget_bytes: 14 * GIB,
            safe_ram_budget_bytes: 20 * GIB,
            os_reserve_bytes: 4 * GIB,
            total_system_ram_bytes: 32 * GIB,
            experience_rating: crate::types::ExperienceRating::NvmeStretch,
            warnings: Vec::new(),
            profile: crate::profiles::match_model_profile("gemma4", ""),
            fallback_level: 0,
            draft_model_path: None,
            moe_cache_fit: false,
            moe_cache_mib: None,
            moe_cache_cpu_share: None,
            spec_type: None,
            spec_draft_n_max: None,
            spec_draft_p_min: None,
            spec_draft_kv_type: None,
            slot_save_path: None,
            memory_tier_mode: Some(MemoryTierMode::NvmeStretchMoE),
            tensor_overrides: Vec::new(),
            kv_cache_type_v: Some(KvCacheType::Q4_0),
            load_mode: Some("mmap".to_string()),
            lazy_mode: None,
            mmproj_path: None,
            image_max_tokens: None,
            chat_template_override: None,
            no_warmup: true,
            ctx_checkpoints: Some(2),
            cache_ram_mib: Some(0),
            ple_path: None,
            cli_args: Vec::new(),
        };

        assert_eq!(check_commit_preflight_block(&make_hw_with_commit(None), &plan), None);
        assert_eq!(
            check_commit_preflight_block(&make_hw_with_commit(Some(6 * GIB)), &plan),
            None
        );
        assert!(check_commit_preflight_block(&make_hw_with_commit(Some(2 * GIB)), &plan).is_some());

        // Non-NVMe tiny model never false-blocks.
        plan.memory_tier_mode = Some(MemoryTierMode::GpuResident);
        plan.estimated_gpu_bytes = GIB;
        plan.estimated_ram_bytes = 512 * 1024 * 1024;
        assert_eq!(
            check_commit_preflight_block(&make_hw_with_commit(Some(2 * GIB)), &plan),
            None
        );
    }
}
