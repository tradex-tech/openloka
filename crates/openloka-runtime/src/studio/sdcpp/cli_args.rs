use std::path::{Path, PathBuf};

use openloka_core::{BackendKind, HardwareSnapshot};

#[derive(Debug, Clone, Default)]
pub struct SdCppInvocation {
    pub primary_path: PathBuf,
    pub is_modular_diffusion: bool,
    pub vae_path: Option<PathBuf>,
    pub clip_l_path: Option<PathBuf>,
    pub t5xxl_path: Option<PathBuf>,
    pub llm_path: Option<PathBuf>,
    pub llm_vision_path: Option<PathBuf>,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    pub sampler: Option<String>,
    pub seed: Option<i64>,
    pub init_image: Option<PathBuf>,
    pub strength: Option<f32>,
    pub mask_image: Option<PathBuf>,
    pub reference_images: Vec<PathBuf>,
    pub output_path: PathBuf,
    pub flash_attention: bool,
    pub attn_type: Option<String>,
    pub offload_to_cpu: bool,
    pub backend_override: Option<String>,
    pub cache_mode: Option<String>,
    pub cache_option: Option<String>,
    pub model_args: Option<String>,
    pub lora_model_dir: Option<PathBuf>,
    pub vae_tiling: bool,
    pub threads: Option<usize>,
    pub preview_path: Option<PathBuf>,
}

/// Resolves the optimal `--attn-type` value for `sd-cli` / `sd-server` based on probed
/// capabilities and real-hardware verification.
pub fn resolve_sd_attn_type(binary: &Path, backend: BackendKind) -> Option<String> {
    let caps = crate::engine::capabilities::probe_sd_capabilities(binary);
    if !caps.attn_type_sage {
        return None;
    }
    match backend {
        BackendKind::Cuda | BackendKind::Rocm => Some("diffusion=sage".to_string()),
        BackendKind::Vulkan => Some("off,diffusion=flash".to_string()),
        BackendKind::Metal | BackendKind::OpenVino | BackendKind::Cpu => None,
    }
}

/// Returns `true` when `sd-cli` should pass `--offload-to-cpu` for LLM-encoded models.
pub fn should_offload_to_cpu(
    has_llm_encoder: bool,
    total_model_bytes: u64,
    hw: Option<&HardwareSnapshot>,
) -> bool {
    openloka_core::resolve_studio_acceleration(
        hw,
        "",
        has_llm_encoder,
        false,
        total_model_bytes,
        512,
        512,
        8,
    )
    .placement
    .offload_to_cpu()
}

/// Pure CLI argument builder for `sd-cli` supporting SDXL, FLUX, Z-Image, Qwen-Image,
/// Qwen-Image-Edit, Img2Img, Inpainting, and Outpainting.
pub fn build_sdcpp_args(inv: &SdCppInvocation) -> Vec<String> {
    let mut args = Vec::new();

    if inv.is_modular_diffusion {
        args.push("--diffusion-model".to_string());
    } else {
        args.push("-m".to_string());
    }
    args.push(inv.primary_path.to_string_lossy().into_owned());

    if let Some(p) = &inv.vae_path {
        args.push("--vae".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.clip_l_path {
        args.push("--clip_l".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.t5xxl_path {
        args.push("--t5xxl".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_path {
        args.push("--llm".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_vision_path {
        args.push("--llm_vision".to_string());
        args.push(p.to_string_lossy().into_owned());
    }

    args.push("-p".to_string());
    args.push(inv.prompt.clone());

    if let Some(neg) = inv
        .negative_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("-n".to_string());
        args.push(neg.to_string());
    }

    args.push("-W".to_string());
    args.push(inv.width.max(64).to_string());
    args.push("-H".to_string());
    args.push(inv.height.max(64).to_string());

    args.push("--steps".to_string());
    args.push(inv.steps.max(1).to_string());
    args.push("--cfg-scale".to_string());
    args.push(format!("{:.2}", inv.cfg_scale));

    if let Some(s) = inv
        .sampler
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none")
    {
        args.push("--sampling-method".to_string());
        args.push(s.to_string());
    }

    if let Some(seed) = inv.seed {
        args.push("-s".to_string());
        args.push(seed.to_string());
    }

    if let Some(img) = &inv.init_image {
        args.push("-i".to_string());
        args.push(img.to_string_lossy().into_owned());
        if let Some(st) = inv.strength {
            args.push("--strength".to_string());
            args.push(format!("{:.2}", st.clamp(0.05, 1.0)));
        }
    }

    if let Some(mask) = &inv.mask_image {
        args.push("--mask".to_string());
        args.push(mask.to_string_lossy().into_owned());
    }

    for r in &inv.reference_images {
        args.push("-r".to_string());
        args.push(r.to_string_lossy().into_owned());
    }

    if let Some(attn) = inv
        .attn_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--attn-type".to_string());
        args.push(attn.to_string());
    } else if inv.flash_attention {
        args.push("--diffusion-fa".to_string());
    }

    if inv.offload_to_cpu {
        args.push("--offload-to-cpu".to_string());
    }

    if let Some(backend) = inv
        .backend_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--backend".to_string());
        args.push(backend.to_string());
    }

    if let Some(cache) = inv
        .cache_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--cache-mode".to_string());
        args.push(cache.to_string());
    }
    if let Some(opt) = inv
        .cache_option
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--cache-option".to_string());
        args.push(opt.to_string());
    }

    if let Some(model_args) = inv
        .model_args
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--model-args".to_string());
        args.push(model_args.to_string());
    }

    if let Some(lora_dir) = &inv.lora_model_dir {
        args.push("--lora-model-dir".to_string());
        args.push(lora_dir.to_string_lossy().into_owned());
        args.push("--lora-apply-mode".to_string());
        args.push("auto".to_string());
    }

    if inv.vae_tiling {
        args.push("--vae-tiling".to_string());
    }

    args.push("--mmap".to_string());
    args.push("--conv-direct".to_string());
    args.push("auto".to_string());

    if let Some(threads) = inv.threads.filter(|&t| t > 0) {
        args.push("-t".to_string());
        args.push(threads.to_string());
    }

    if let Some(preview) = &inv.preview_path {
        args.push("--preview".to_string());
        args.push("proj".to_string());
        args.push("--preview-interval".to_string());
        args.push("1".to_string());
        args.push("--preview-path".to_string());
        args.push(preview.to_string_lossy().into_owned());
    }

    args.push("-o".to_string());
    args.push(inv.output_path.to_string_lossy().into_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_args_for_sdxl_flux_qwen_edit_and_i2i() {
        let inv = SdCppInvocation {
            primary_path: PathBuf::from("C:/m/qwen-edit.gguf"),
            is_modular_diffusion: true,
            vae_path: Some(PathBuf::from("C:/m/vae.safetensors")),
            llm_path: Some(PathBuf::from("C:/m/qwen2.5-vl.gguf")),
            llm_vision_path: Some(PathBuf::from("C:/m/mmproj.gguf")),
            prompt: "change coat to beige".to_string(),
            negative_prompt: None,
            width: 1024,
            height: 1024,
            steps: 20,
            cfg_scale: 4.0,
            sampler: Some("euler".to_string()),
            seed: Some(42),
            init_image: Some(PathBuf::from("C:/in.png")),
            strength: Some(0.75),
            mask_image: Some(PathBuf::from("C:/mask.png")),
            reference_images: vec![PathBuf::from("C:/ref.png")],
            output_path: PathBuf::from("C:/out.png"),
            flash_attention: true,
            offload_to_cpu: true,
            backend_override: Some("te=cpu".to_string()),
            cache_mode: Some("easycache".to_string()),
            vae_tiling: true,
            ..Default::default()
        };
        let args = build_sdcpp_args(&inv);
        assert!(args.contains(&"--diffusion-model".to_string()));
        assert!(args.contains(&"--llm".to_string()));
        assert!(args.contains(&"--llm_vision".to_string()));
        assert!(args.contains(&"--mask".to_string()));
        assert!(args.contains(&"-r".to_string()));
        assert!(args.contains(&"--diffusion-fa".to_string()));
        assert!(args.contains(&"--offload-to-cpu".to_string()));
        assert!(args.windows(2).any(|w| w == ["--backend", "te=cpu"]));
        assert!(args.windows(2).any(|w| w == ["--cache-mode", "easycache"]));
        assert!(args.contains(&"--vae-tiling".to_string()));
        assert!(!args.contains(&"-n".to_string()));

        let mut modern = inv;
        modern.attn_type = Some("off,diffusion=flash".to_string());
        let modern_args = build_sdcpp_args(&modern);
        assert!(modern_args
            .windows(2)
            .any(|w| w == ["--attn-type", "off,diffusion=flash"]));
        assert!(!modern_args.contains(&"--diffusion-fa".to_string()));
    }

    #[test]
    fn smart_offload_keeps_compact_llm_models_on_arc_igpu() {
        use openloka_core::GpuAdapter;
        const GIB: u64 = 1024 * 1024 * 1024;
        let arc_hw = HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Ultra 9".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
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
        assert!(!should_offload_to_cpu(
            true,
            6_500 * 1024 * 1024,
            Some(&arc_hw)
        ));
        assert!(should_offload_to_cpu(true, 18 * GIB, Some(&arc_hw)));
        assert!(!should_offload_to_cpu(false, 18 * GIB, Some(&arc_hw)));
    }
}
