use serde::{Deserialize, Serialize};

use crate::fit::compute_hardware_budget;
use crate::planner::GIB;
use crate::types::{BackendKind, HardwareSnapshot};

const STUDIO_WORKING_HEADROOM: u64 = 2_560 * 1024 * 1024; // 2.5 GiB for activations & VAE decode
const HIGH_VRAM_THRESHOLD: u64 = 15 * GIB; // >= 16 GiB nominal cards (some report 15.6–15.9 GiB)
const TIGHT_DGPU_SAFE_THRESHOLD: u64 = 7 * GIB; // ~8 GiB cards after OS reserve
const VAE_TILING_PIXEL_THRESHOLD: u64 = 1024 * 1024; // 1 MP+
/// Empirically verified `TaylorSeer` DiT feature-cache sweet spot (`V5-002` Zenbook benchmark:
/// skips 4/14 steps = `1.40x–1.44x` speedup at `PSNR = 30.85 dB`, `+4.52 dB` cleaner than `EasyCache`).
pub const TAYLORSEER_DEFAULT_OPTION: &str = "threshold=0.16,warmup=3";

/// Broad hardware class driving universal acceleration defaults across all PCs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum HardwareClass {
    DiscreteCudaHigh,
    DiscreteGpuMid,
    UnifiedMemoryIgpu,
    CpuOnly,
}

/// Caching strategy supported by `stable-diffusion.cpp` (`--cache-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioCacheMode {
    None,
    EasyCache,
    TaylorSeer,
    UCache,
}

impl StudioCacheMode {
    pub fn as_cli_value(self) -> Option<&'static str> {
        match self {
            StudioCacheMode::None => None,
            StudioCacheMode::EasyCache => Some("easycache"),
            StudioCacheMode::TaylorSeer => Some("taylorseer"),
            StudioCacheMode::UCache => Some("ucache"),
        }
    }
}

/// Weight placement strategy for `stable-diffusion.cpp` components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioPlacementMode {
    /// Keep all model weights on the GPU backend.
    AllGpu,
    /// Keep diffusion & VAE on GPU; place lightweight non-VL text encoder on CPU (`--backend te=cpu`).
    TextEncoderCpu,
    /// Offload weights to RAM and stream layers as needed (`--offload-to-cpu`).
    FullOffloadToCpu,
}

impl StudioPlacementMode {
    pub fn backend_override(self) -> Option<&'static str> {
        match self {
            StudioPlacementMode::TextEncoderCpu => Some("te=cpu"),
            StudioPlacementMode::AllGpu | StudioPlacementMode::FullOffloadToCpu => None,
        }
    }

    pub fn offload_to_cpu(self) -> bool {
        matches!(self, StudioPlacementMode::FullOffloadToCpu)
    }
}

/// Pure acceleration plan resolved for a Studio generation or edit request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioAccelerationPlan {
    pub hardware_class: HardwareClass,
    pub cache_mode: StudioCacheMode,
    #[serde(default)]
    pub cache_option: Option<String>,
    pub placement: StudioPlacementMode,
    pub vae_tiling: bool,
    pub model_args: Option<String>,
    pub reason: String,
}

/// Classifies a machine into a universal `HardwareClass` for a chosen backend.
pub fn classify_hardware(hw: &HardwareSnapshot, backend: BackendKind) -> HardwareClass {
    if backend == BackendKind::Cpu {
        return HardwareClass::CpuOnly;
    }

    let selected_gpu = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
        .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter));

    match selected_gpu {
        None => HardwareClass::CpuOnly,
        Some(gpu) if gpu.is_integrated => HardwareClass::UnifiedMemoryIgpu,
        Some(gpu) if backend == BackendKind::Cuda && gpu.dedicated_vram_bytes >= HIGH_VRAM_THRESHOLD => {
            HardwareClass::DiscreteCudaHigh
        }
        Some(_) => HardwareClass::DiscreteGpuMid,
    }
}

/// Returns default `(batch_size, ubatch_size)` tuned per hardware class.
pub fn default_batch_for_hardware(class: HardwareClass) -> (u32, u32) {
    match class {
        HardwareClass::DiscreteCudaHigh => (2048, 512),
        HardwareClass::DiscreteGpuMid => (1024, 256),
        HardwareClass::UnifiedMemoryIgpu => (1024, 256),
        HardwareClass::CpuOnly => (512, 128),
    }
}

/// Returns `true` when linear K-quants (`Q4_K_M`, `Q5_K_M`, `Q6_K`) are preferred over
/// lookup-table quants (`IQ4_XS`, `IQ4_NL`) due to shader/SIMD bandwidth efficiency.
pub fn prefers_linear_quants(backend: BackendKind) -> bool {
    matches!(backend, BackendKind::Vulkan | BackendKind::Cpu)
}

/// Detects Sliding-Window Attention (SWA) LLM architectures where `llama.cpp`
/// disables `--cache-reuse` unless `--swa-full` is supplied.
pub fn is_swa_architecture(architecture: &str) -> bool {
    let lower = architecture.trim().to_ascii_lowercase();
    lower.starts_with("gemma2")
        || lower.starts_with("gemma3")
        || lower.starts_with("gemma4")
        || lower == "cohere2"
        || lower == "smollm3"
}

fn is_turbo_family(family_lower: &str) -> bool {
    family_lower.contains("turbo")
        || family_lower.contains("schnell")
        || family_lower.contains("lightning")
        || family_lower.contains("lcm")
        || family_lower.contains("hyper")
}

fn is_unet_family(family_lower: &str) -> bool {
    family_lower.contains("sdxl")
        || family_lower.contains("sd15")
        || family_lower.contains("sd1.5")
        || family_lower.contains("sd-1.5")
        || family_lower.contains("sd2")
        || family_lower.contains("realistic")
        || family_lower.contains("juggernaut")
        || family_lower.contains("pony")
}

/// Resolves universal `sd.cpp` cache, placement, and VAE tiling strategy.
#[allow(clippy::too_many_arguments)]
pub fn resolve_studio_acceleration(
    hw: Option<&HardwareSnapshot>,
    family: &str,
    has_llm_encoder: bool,
    has_vision_encoder: bool,
    total_model_bytes: u64,
    width: u32,
    height: u32,
    steps: u32,
) -> StudioAccelerationPlan {
    let family_lower = family.trim().to_ascii_lowercase();
    let pixels = (width as u64).saturating_mul(height as u64);

    let (hardware_class, safe_gpu_bytes) = match hw {
        Some(snap) => {
            let class = classify_hardware(snap, snap.recommended_backend);
            let budget = compute_hardware_budget(snap);
            (class, budget.safe_gpu_bytes)
        }
        None => (HardwareClass::CpuOnly, 0),
    };

    let exceeds_safe_gpu =
        safe_gpu_bytes > 0 && total_model_bytes.saturating_add(STUDIO_WORKING_HEADROOM) > safe_gpu_bytes;

    let placement = if !has_llm_encoder {
        StudioPlacementMode::AllGpu
    } else if hw.is_none() || safe_gpu_bytes == 0 || exceeds_safe_gpu {
        StudioPlacementMode::FullOffloadToCpu
    } else if has_vision_encoder {
        // Vision-Language encoders (e.g. Qwen3-VL 8B) are severely slower on CPU/UMA.
        StudioPlacementMode::AllGpu
    } else if matches!(
        hardware_class,
        HardwareClass::UnifiedMemoryIgpu | HardwareClass::DiscreteGpuMid
    ) {
        // Lightweight non-VL text encoders (e.g. Qwen3-4B) run cleanly on CPU while freeing GPU headroom.
        StudioPlacementMode::TextEncoderCpu
    } else {
        StudioPlacementMode::AllGpu
    };

    let (cache_mode, cache_option) = if hardware_class == HardwareClass::CpuOnly
        || is_turbo_family(&family_lower)
        || steps <= 6
    {
        (StudioCacheMode::None, None)
    } else if is_unet_family(&family_lower) {
        (StudioCacheMode::UCache, None)
    } else {
        (
            StudioCacheMode::TaylorSeer,
            Some(TAYLORSEER_DEFAULT_OPTION.to_string()),
        )
    };

    let is_qwen_image_21 = family_lower.contains("qwen-image-2.1")
        || family_lower.contains("qwen_image_2.1");
    let vae_tiling = if is_qwen_image_21
        && matches!(hardware_class, HardwareClass::UnifiedMemoryIgpu)
        && pixels <= 1024 * 1024
    {
        // Real-hardware Intel Arc Vulkan A/B proved `--vae-tiling` on Qwen-Image-2.1's BF16 VAE
        // produces 3-column horizontal white stripes and nearly doubles vae_decode time (22.0s -> 11.8s).
        false
    } else {
        pixels >= VAE_TILING_PIXEL_THRESHOLD
            || exceeds_safe_gpu
            || (hardware_class == HardwareClass::DiscreteGpuMid
                && safe_gpu_bytes <= TIGHT_DGPU_SAFE_THRESHOLD)
    };

    // Keep `--model-args` plumbing available, but leave `qwen_image_2_1_prefix_cache` off by
    // default: S2 real-hardware benchmark showed Edit 2 regressed from 322.6s -> 378.0s (+55.4s).
    let model_args = None;

    let reason = format!(
        "class={hardware_class:?} placement={placement:?} cache={cache_mode:?} opt={} tiling={vae_tiling} model_args={}",
        cache_option.as_deref().unwrap_or("none"),
        model_args.as_deref().unwrap_or("none")
    );

    StudioAccelerationPlan {
        hardware_class,
        cache_mode,
        cache_option,
        placement,
        vae_tiling,
        model_args,
        reason,
    }
}

#[cfg(test)]
#[path = "acceleration_tests.rs"]
mod tests;
