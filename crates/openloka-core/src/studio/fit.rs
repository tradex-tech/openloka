use crate::fit::compute_hardware_budget;
use crate::planner::GIB;
use crate::types::{BackendKind, ExperienceRating, HardwareSnapshot};

use super::types::{StudioHardwareFit, StudioModelRole};

const DIFFUSION_OVERHEAD_BYTES: u64 = 2 * GIB;

/// Estimates hardware compatibility and honest generation time for a Studio model.
pub fn estimate_studio_model_fit(
    hw: &HardwareSnapshot,
    model_size_bytes: u64,
    role: StudioModelRole,
) -> StudioHardwareFit {
    let budget = compute_hardware_budget(hw);
    let primary_gpu = hw.selected_gpu_index.and_then(|idx| hw.gpus.get(idx));
    let is_dgpu = primary_gpu.is_some_and(|g| !g.is_integrated && !g.is_software_adapter);
    let dgpu_vram = if is_dgpu {
        primary_gpu.map_or(0, |g| g.dedicated_vram_bytes)
    } else {
        0
    };

    // Lightweight ONNX & Real-ESRGAN utilities run quickly on almost all modern PCs.
    if matches!(
        role,
        StudioModelRole::BgRemove | StudioModelRole::Erase | StudioModelRole::Upscale
    ) {
        if hw.free_ram_bytes >= 4 * GIB {
            let est = match role {
                StudioModelRole::Erase => 1,
                StudioModelRole::BgRemove => 2,
                StudioModelRole::Upscale => 4,
                _ => 2,
            };
            return StudioHardwareFit {
                rating: ExperienceRating::Fast,
                estimated_seconds: Some(est),
                warning_code: None,
                recommended_quant: None,
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::UsableSlow,
            estimated_seconds: Some(8),
            warning_code: Some("WARN_LOW_MEMORY".to_string()),
            recommended_quant: None,
        };
    }

    // Video generation uses the 3-tier honest rule (warn, never hard-lock).
    if role == StudioModelRole::Video {
        if budget.recommended_backend == BackendKind::Cpu || hw.total_ram_bytes < 16 * GIB {
            return StudioHardwareFit {
                rating: ExperienceRating::NotRecommended,
                estimated_seconds: Some(600),
                warning_code: Some("WARN_VIDEO_LOW_HARDWARE".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        if is_dgpu && dgpu_vram >= 16 * GIB {
            return StudioHardwareFit {
                rating: ExperienceRating::Smooth,
                estimated_seconds: Some(45),
                warning_code: None,
                recommended_quant: None,
            };
        }
        if (budget.is_unified_memory && hw.total_ram_bytes >= 28 * GIB)
            || (is_dgpu && dgpu_vram >= 8 * GIB)
        {
            return StudioHardwareFit {
                rating: ExperienceRating::UsableSlow,
                estimated_seconds: Some(240),
                warning_code: Some("WARN_VIDEO_USE_QUANTIZED_1B_2B".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::NotRecommended,
            estimated_seconds: Some(600),
            warning_code: Some("WARN_VIDEO_LOW_HARDWARE".to_string()),
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    // Image diffusion (t2i / edit / inpaint).
    let needed = model_size_bytes.saturating_add(DIFFUSION_OVERHEAD_BYTES);
    let total_budget = if budget.is_unified_memory {
        budget.safe_ram_bytes
    } else {
        budget.safe_gpu_bytes.saturating_add(budget.safe_ram_bytes)
    };

    if budget.recommended_backend == BackendKind::Cpu {
        if needed <= budget.safe_ram_bytes {
            return StudioHardwareFit {
                rating: ExperienceRating::UsableSlow,
                estimated_seconds: Some(120),
                warning_code: Some("WARN_CPU_ONLY_SLOW".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::NotRecommended,
            estimated_seconds: None,
            warning_code: Some("WARN_LOW_MEMORY".to_string()),
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    if needed <= budget.safe_gpu_bytes {
        let est = if is_dgpu {
            ((model_size_bytes / GIB).max(2) as u32) * 2
        } else {
            // Unified memory iGPU (e.g., Intel Arc 32GB).
            ((model_size_bytes / GIB).max(2) as u32) * 5
        };
        return StudioHardwareFit {
            rating: ExperienceRating::Fast,
            estimated_seconds: Some(est.max(4)),
            warning_code: None,
            recommended_quant: None,
        };
    }

    if needed <= total_budget {
        let est = if budget.is_unified_memory {
            ((model_size_bytes / GIB).max(2) as u32) * 8
        } else {
            ((model_size_bytes / GIB).max(2) as u32) * 10
        };
        let warning_code = if primary_gpu.is_some_and(|g| {
            g.vendor_id == 0x8086
                && g.is_integrated
                && g.shared_system_memory_bytes as f64 <= hw.total_ram_bytes as f64 * 0.55
        }) {
            Some("HINT_INTEL_SHARED_MEM_OVERRIDE".to_string())
        } else {
            None
        };
        return StudioHardwareFit {
            rating: ExperienceRating::Smooth,
            estimated_seconds: Some(est),
            warning_code,
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    StudioHardwareFit {
        rating: ExperienceRating::NotRecommended,
        estimated_seconds: None,
        warning_code: Some("WARN_LOW_MEMORY".to_string()),
        recommended_quant: Some("Q4_K_M".to_string()),
    }
}

