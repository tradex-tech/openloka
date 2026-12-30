use serde::{Deserialize, Serialize};

use crate::planner::moe_tier::MemoryTierMode;
use crate::planner::{DGPU_VRAM_RESERVE, IGPU_SHARED_RESERVE, OS_RAM_RESERVE};
use crate::types::{BackendKind, HardwareSnapshot, LaunchPlan};

/// Unified snapshot of the 3 physical compute lanes exposed to the desktop readout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ComputeLanesSnapshot {
    pub gpu_device_name: String,
    pub gpu_short_name: String,
    pub gpu_unified_memory: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub gpu_budget_bytes: u64,
    pub gpu_holder: Option<String>,
    pub gpu_active_label: Option<String>,
    pub gpu_placement_mode: Option<String>,
    pub gpu_backend: Option<String>,
    pub pcore_count: u32,
    #[serde(default)]
    pub aux_accelerator_kind: crate::accelerators_v07::AuxAcceleratorKind,
    #[serde(default)]
    pub npu_device_name: Option<String>,
    pub aux_active: bool,
    pub aux_active_task: Option<String>,
    pub aux_last_task: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub aux_last_elapsed_ms: Option<u64>,
    pub nvme_stream_active: bool,
    #[serde(default)]
    pub ioring_moe_active: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ram_total_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ram_available_bytes: u64,
    pub kv_cached_count: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub kv_cached_bytes: u64,
}

/// Strips trademark noise, vendor prefixes, and parenthetical suffixes for compact titlebar display.
pub fn shorten_gpu_name(raw: &str) -> String {
    let mut s = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(r)", "")
        .replace("(tm)", "");

    // Strip parenthetical suffixes such as "(16GB)".
    while let (Some(start), Some(end)) = (s.find('('), s.find(')')) {
        if end >= start {
            s.replace_range(start..=end, " ");
        } else {
            break;
        }
    }

    let tokens: Vec<&str> = s
        .split_whitespace()
        .filter(|tok| {
            let low = tok.to_ascii_lowercase();
            !matches!(
                low.as_str(),
                "intel" | "nvidia" | "geforce" | "amd" | "gpu" | "graphics"
            )
        })
        .collect();

    let compact = tokens.join(" ");
    if compact.is_empty() {
        "CPU".to_string()
    } else {
        compact
    }
}

/// Classifies an active `LaunchPlan` into a compact physical placement mode key.
pub fn classify_gpu_placement_mode(plan: &LaunchPlan) -> &'static str {
    if plan.backend == BackendKind::Cpu || plan.gpu_layers == 0 {
        "cpu_only"
    } else if plan.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE) {
        "nvme_stretch"
    } else if plan.cpu_moe_all || plan.n_cpu_moe.is_some() {
        "hybrid_moe"
    } else if plan.is_unified_memory && plan.load_mode.as_deref() == Some("none") {
        "uma_direct"
    } else {
        "full_gpu"
    }
}

/// Returns the safe direct GPU budget (bytes) for single-model placement.
pub fn compute_gpu_direct_budget(hw: &HardwareSnapshot) -> u64 {
    if hw.recommended_backend == BackendKind::Cpu {
        return 0;
    }
    let selected = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
        .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter));

    match selected {
        None => 0,
        Some(gpu) if gpu.is_integrated => gpu
            .shared_system_memory_bytes
            .saturating_sub(IGPU_SHARED_RESERVE)
            .min(hw.total_ram_bytes.saturating_sub(OS_RAM_RESERVE)),
        Some(gpu) => gpu.dedicated_vram_bytes.saturating_sub(DGPU_VRAM_RESERVE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::GIB;
    use crate::types::GpuAdapter;

    #[test]
    fn shortens_common_gpu_names() {
        assert_eq!(
            shorten_gpu_name("Intel(R) Arc(TM) 140T GPU (16GB)"),
            "Arc 140T"
        );
        assert_eq!(shorten_gpu_name("NVIDIA GeForce RTX 4090"), "RTX 4090");
        assert_eq!(
            shorten_gpu_name("AMD Radeon(TM) 780M Graphics"),
            "Radeon 780M"
        );
        assert_eq!(shorten_gpu_name("   "), "CPU");
    }

    #[test]
    fn computes_gpu_direct_budget_for_uma_and_discrete() {
        let uma_hw = HardwareSnapshot {
            os: "Windows 11".into(),
            arch: "x86_64".into(),
            cpu_brand: "Ultra 9".into(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 20 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU (16GB)".into(),
                vendor_id: 0x8086,
                device_id: 1,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 18 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        };
        assert_eq!(
            compute_gpu_direct_budget(&uma_hw),
            18 * GIB - IGPU_SHARED_RESERVE
        );

        let dgpu_hw = HardwareSnapshot {
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4090".into(),
                vendor_id: 0x10DE,
                device_id: 2,
                dedicated_vram_bytes: 24 * GIB,
                shared_system_memory_bytes: 16 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            ..uma_hw
        };
        assert_eq!(
            compute_gpu_direct_budget(&dgpu_hw),
            24 * GIB - DGPU_VRAM_RESERVE
        );
    }
}
