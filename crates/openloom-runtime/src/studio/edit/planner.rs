use std::path::PathBuf;

use openloom_core::{
    match_studio_model_profile, resolve_studio_acceleration, resolve_studio_edit_strategy,
    AppError, HardwareSnapshot, StudioEditStrategy, StudioModelRecord, StudioModelRole,
};

use crate::studio::generate::parse_components_map;
use crate::studio::sdcpp::{
    find_sdcpp_binary, resolve_sd_attn_type, resolve_sdcpp_dir, SdCppInvocation,
};

pub const AUTO_OUTPAINT_PROMPT: &str =
    "seamless natural continuation of the surrounding scene, matching lighting, perspective, colors, and textures";

pub const AUTO_OUTPAINT_INSTRUCTION_PROMPT: &str =
    "seamlessly extend the central photo outward to replace the softly blurred outer border regions, continuing the natural scene, lighting, perspective, colors, and textures without duplicating objects; keep the central subject unchanged";

pub fn is_instruction_edit_model(model: &StudioModelRecord) -> bool {
    matches!(
        resolve_studio_edit_strategy(&model.family, model.role),
        StudioEditStrategy::InstructionRefFullCanvas
    )
}

pub fn align_dim(value: u32, multiple: u32) -> u32 {
    let m = multiple.max(1);
    let rounded = ((value + m / 2) / m) * m;
    rounded.clamp(64, 2048)
}

/// Pure builder constructing the exact `sd-cli` / `sd-server` invocation for full-image
/// instruction edits, masked ROI local editing, and AI outpainting.
#[allow(clippy::too_many_arguments)]
pub fn build_edit_invocation(
    model: &StudioModelRecord,
    prompt: &str,
    negative_prompt: Option<String>,
    input_path: PathBuf,
    mask_path: Option<PathBuf>,
    second_ref_path: Option<PathBuf>,
    output_path: PathBuf,
    width: u32,
    height: u32,
    steps: u32,
    cfg_scale: f32,
    denoise_strength: f32,
    seed: i64,
) -> SdCppInvocation {
    let profile = match_studio_model_profile(&model.family);
    let comp = parse_components_map(&model.components_json);
    let is_modular = comp
        .get("is_modular")
        .map(|v| v == "true")
        .unwrap_or_else(|| model.primary_path.to_ascii_lowercase().ends_with(".gguf"));

    let strategy = resolve_studio_edit_strategy(&model.family, model.role);
    let (init_image, effective_mask, reference_images) = match strategy {
        StudioEditStrategy::InstructionRefFullCanvas => {
            let mut refs = vec![input_path];
            if let Some(r2) = second_ref_path {
                refs.push(r2);
            }
            (None, None, refs)
        }
        StudioEditStrategy::DiffusionMaskRoi => {
            let refs = second_ref_path.into_iter().collect();
            (Some(input_path), mask_path, refs)
        }
    };

    SdCppInvocation {
        primary_path: PathBuf::from(&model.primary_path),
        is_modular_diffusion: is_modular,
        vae_path: comp.get("vae").map(PathBuf::from),
        clip_l_path: comp.get("clip_l").map(PathBuf::from),
        t5xxl_path: comp.get("t5xxl").map(PathBuf::from),
        llm_path: comp.get("llm").map(PathBuf::from),
        llm_vision_path: comp.get("llm_vision").map(PathBuf::from),
        prompt: prompt.to_string(),
        negative_prompt: if profile.supports_negative_prompt {
            negative_prompt
        } else {
            None
        },
        width: align_dim(width, 16),
        height: align_dim(height, 16),
        steps: steps.max(1),
        cfg_scale,
        sampler: Some(profile.default_sampler),
        seed: Some(seed),
        strength: init_image.as_ref().map(|_| denoise_strength.clamp(0.05, 1.0)),
        init_image,
        mask_image: effective_mask,
        reference_images,
        output_path,
        flash_attention: true,
        attn_type: None,
        offload_to_cpu: comp.contains_key("llm"),
        backend_override: None,
        cache_mode: None,
        cache_option: None,
        model_args: None,
        lora_model_dir: None,
        vae_tiling: false,
        threads: None,
        preview_path: None,
    }
}

pub(crate) fn select_edit_model(
    models: &[StudioModelRecord],
    requested_id: &str,
    prefer_edit: bool,
    is_outpaint: bool,
) -> Result<StudioModelRecord, AppError> {
    if !requested_id.trim().is_empty() {
        if let Some(m) = models
            .iter()
            .find(|m| m.id == requested_id || m.family.eq_ignore_ascii_case(requested_id))
        {
            if is_outpaint && !is_instruction_edit_model(m) {
                if let Some(edit_model) = models.iter().find(|c| is_instruction_edit_model(c)) {
                    tracing::info!(
                        requested = %m.family,
                        upgraded = %edit_model.family,
                        "Auto-upgraded outpaint request from T2I model to instruction-edit/hybrid model"
                    );
                    return Ok(edit_model.clone());
                }
            }
            return Ok(m.clone());
        }
    }
    if prefer_edit {
        if let Some(m) = models.iter().find(|m| is_instruction_edit_model(m)) {
            return Ok(m.clone());
        }
    }
    if let Some(m) = models.iter().find(|m| m.role == StudioModelRole::Inpaint) {
        return Ok(m.clone());
    }
    if let Some(m) = models.iter().find(|m| m.role == StudioModelRole::T2i) {
        return Ok(m.clone());
    }
    Err(AppError::NotFound(
        "No compatible Studio edit/generation model installed. Open Models -> Image to download one."
            .to_string(),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_studio_acceleration(
    inv: &mut SdCppInvocation,
    hw_snap: Option<&HardwareSnapshot>,
    model: &StudioModelRecord,
    width: u32,
    height: u32,
    steps: u32,
    threads: Option<usize>,
    preview_path: Option<PathBuf>,
) {
    let accel = resolve_studio_acceleration(
        hw_snap,
        &model.family,
        inv.llm_path.is_some(),
        inv.llm_vision_path.is_some(),
        model.total_size_bytes,
        width,
        height,
        steps,
    );
    tracing::debug!(reason = %accel.reason, model = %model.family, "Resolved Studio edit acceleration plan");
    inv.offload_to_cpu = accel.placement.offload_to_cpu();
    inv.backend_override = accel.placement.backend_override().map(str::to_string);
    inv.cache_mode = accel.cache_mode.as_cli_value().map(str::to_string);
    inv.cache_option = accel.cache_option.clone();
    inv.model_args = accel.model_args.clone();
    if inv.prompt.contains("<lora:") {
        inv.lora_model_dir = Some(crate::studio::lora::resolve_studio_loras_dir());
    }
    inv.vae_tiling = accel.vae_tiling;
    inv.threads = threads;
    inv.preview_path = preview_path;
    if inv.attn_type.is_none() {
        let backend = hw_snap
            .map(|h| h.recommended_backend)
            .unwrap_or(openloom_core::BackendKind::Vulkan);
        if let Some(bin) = find_sdcpp_binary(&resolve_sdcpp_dir()) {
            inv.attn_type = resolve_sd_attn_type(&bin, backend);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::{StudioEngineKind, StudioModelSource};

    pub(crate) fn fake_qwen_edit_model() -> StudioModelRecord {
        StudioModelRecord {
            id: "qe1".to_string(),
            display_name: "Qwen-Image-Edit".to_string(),
            family: "qwen-image-edit".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/qwen_edit.gguf".to_string(),
            components_json: r#"{"is_modular":"true","llm":"C:/m/qwen2.5-vl.gguf","llm_vision":"C:/m/mmproj.gguf","vae":"C:/m/qwen_vae.safetensors"}"#.to_string(),
            total_size_bytes: 12_000_000_000,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 0,
        }
    }

    #[test]
    fn builds_qwen_image_edit_dual_ref_and_diffusion_mask_invocations() {
        let model = fake_qwen_edit_model();
        let inv = build_edit_invocation(
            &model,
            "把招牌字改成躍創科技",
            None,
            PathBuf::from("C:/in.png"),
            None,
            Some(PathBuf::from("C:/style.png")),
            PathBuf::from("C:/out.png"),
            1024,
            1024,
            20,
            4.0,
            0.8,
            7,
        );
        assert!(inv.is_modular_diffusion);
        assert!(inv.init_image.is_none());
        assert!(inv.mask_image.is_none());
        assert_eq!(inv.reference_images.len(), 2);
        assert!(inv.llm_path.is_some());
        assert!(inv.llm_vision_path.is_some());
        assert!(inv.vae_path.is_some());

        let sdxl = StudioModelRecord {
            id: "sdxl1".to_string(),
            display_name: "SDXL".to_string(),
            family: "sdxl".to_string(),
            role: StudioModelRole::Inpaint,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/sdxl.safetensors".to_string(),
            components_json: "{}".to_string(),
            total_size_bytes: 6_000_000_000,
            quant_label: None,
            created_at_ms: 0,
        };
        let out_inv = build_edit_invocation(
            &sdxl,
            AUTO_OUTPAINT_PROMPT,
            None,
            PathBuf::from("C:/canvas.png"),
            Some(PathBuf::from("C:/mask.png")),
            None,
            PathBuf::from("C:/out2.png"),
            1340,
            770,
            20,
            4.0,
            1.0,
            9,
        );
        assert!(out_inv.init_image.is_some());
        assert!(out_inv.mask_image.is_some());
        assert_eq!(out_inv.width % 16, 0);
        assert_eq!(out_inv.height % 16, 0);
    }

    #[test]
    fn instruction_edit_masked_inpaint_never_passes_mask_flag() {
        let qwen21 = StudioModelRecord {
            id: "q21".to_string(),
            display_name: "Qwen-Image-2.1".to_string(),
            family: "qwen-image-2.1".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/qwen21.gguf".to_string(),
            components_json: r#"{"is_modular":"true","llm":"C:/m/qwen3vl.gguf","llm_vision":"C:/m/mmproj.gguf","vae":"C:/m/vae.safetensors"}"#.to_string(),
            total_size_bytes: 4_200_000_000,
            quant_label: Some("Q4_K".to_string()),
            created_at_ms: 0,
        };
        let inv = build_edit_invocation(
            &qwen21,
            "add black-rimmed eyeglasses",
            None,
            PathBuf::from("C:/full.png"),
            Some(PathBuf::from("C:/should_be_ignored_mask.png")),
            None,
            PathBuf::from("C:/out.png"),
            576,
            768,
            8,
            6.0,
            0.9,
            42,
        );
        assert!(inv.init_image.is_none());
        assert!(inv.mask_image.is_none());
        assert_eq!(inv.reference_images, vec![PathBuf::from("C:/full.png")]);
        assert!(inv.strength.is_none());
    }

    #[test]
    fn outpaint_auto_upgrades_t2i_selection_to_instruction_edit_model() {
        let z_image = StudioModelRecord {
            id: "z1".to_string(),
            display_name: "Z-Image-Turbo".to_string(),
            family: "z-image-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/z.gguf".to_string(),
            components_json: "{}".to_string(),
            total_size_bytes: 1,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 0,
        };
        let qwen21 = fake_qwen_edit_model();

        let picked =
            select_edit_model(&[z_image.clone(), qwen21.clone()], "z1", true, true).unwrap();
        assert_eq!(picked.id, qwen21.id);

        let kept = select_edit_model(&[z_image.clone(), qwen21], "z1", true, false).unwrap();
        assert_eq!(kept.id, "z1");

        let fallback = select_edit_model(&[z_image], "z1", true, true).unwrap();
        assert_eq!(fallback.id, "z1");
    }

    #[test]
    fn dual_role_instruction_edit_families_are_recognized() {
        for (fam, role) in [
            ("qwen-image-2.1", StudioModelRole::T2i),
            ("qwen-image-edit-2511", StudioModelRole::Edit),
            ("flux2-klein-4b", StudioModelRole::T2i),
            ("flux2-klein-9b", StudioModelRole::T2i),
            ("flux2-dev", StudioModelRole::T2i),
            ("flux1-kontext-dev", StudioModelRole::Edit),
        ] {
            let rec = StudioModelRecord {
                id: fam.to_string(),
                display_name: fam.to_string(),
                family: fam.to_string(),
                role,
                engine_kind: StudioEngineKind::SdCpp,
                source_type: StudioModelSource::Downloaded,
                primary_path: format!("C:/m/{fam}.gguf"),
                components_json: "{}".to_string(),
                total_size_bytes: 1,
                quant_label: Some("Q4_K_M".to_string()),
                created_at_ms: 0,
            };
            assert!(
                is_instruction_edit_model(&rec),
                "expected {fam} to support instruction edit"
            );
        }
    }
}
