use super::types::{
    classify_studio_capability, StudioEngineKind, StudioModelCapability, StudioModelProfile,
    StudioModelRole,
};

/// Returns golden default parameters for a Studio model family or filename.
pub fn match_studio_model_profile(family_or_name: &str) -> StudioModelProfile {
    let mut profile = match_studio_model_profile_inner(family_or_name);
    profile.capability = classify_studio_capability(&profile.family, profile.role);
    profile
}

fn match_studio_model_profile_inner(family_or_name: &str) -> StudioModelProfile {
    let key = family_or_name.to_ascii_lowercase();

    // Video generation families (Wan 2.2 / Wan 2.1 / LTX-2).
    if (key.contains("wan2.2") || key.contains("wan-2.2") || key.contains("wan_2.2"))
        && (key.contains("5b") || key.contains("ti2v"))
    {
        return StudioModelProfile {
            family: "wan2.2-ti2v-5b".to_string(),
            role: StudioModelRole::Video,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 5.0,
            default_width: 832,
            default_height: 480,
            supports_negative_prompt: true,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::Hybrid,
            default_frames: Some(33),
            default_fps: Some(16),
            max_safe_frames_uma: Some(33),
            default_flow_shift: Some(5.0),
        };
    }

    if (key.contains("wan2.2") || key.contains("wan-2.2") || key.contains("wan_2.2"))
        && (key.contains("14b") || key.contains("a14b"))
    {
        return StudioModelProfile {
            family: "wan2.2-t2v-a14b".to_string(),
            role: StudioModelRole::Video,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 3.5,
            default_width: 832,
            default_height: 480,
            supports_negative_prompt: true,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 16,
            capability: StudioModelCapability::T2i,
            default_frames: Some(33),
            default_fps: Some(16),
            max_safe_frames_uma: Some(25),
            default_flow_shift: Some(5.0),
        };
    }

    if (key.contains("wan2.1") || key.contains("wan-2.1") || key.contains("wan_2.1"))
        && key.contains("i2v")
    {
        return StudioModelProfile {
            family: "wan2.1-i2v-14b".to_string(),
            role: StudioModelRole::Video,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 5.0,
            default_width: 832,
            default_height: 480,
            supports_negative_prompt: true,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 16,
            capability: StudioModelCapability::Edit,
            default_frames: Some(33),
            default_fps: Some(16),
            max_safe_frames_uma: Some(25),
            default_flow_shift: Some(3.0),
        };
    }

    if key.contains("ltx-2") || key.contains("ltx2") || key.contains("ltx-video") || key.contains("ltx_video") {
        return StudioModelProfile {
            family: "ltx-2".to_string(),
            role: StudioModelRole::Video,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 3.0,
            default_width: 768,
            default_height: 512,
            supports_negative_prompt: true,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 16,
            capability: StudioModelCapability::Hybrid,
            default_frames: Some(41),
            default_fps: Some(24),
            max_safe_frames_uma: Some(25),
            default_flow_shift: None,
        };
    }

    if key.contains("qwen-image-2.1") || key.contains("qwen_image_2.1") {
        return StudioModelProfile {
            family: "qwen-image-2.1".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 6.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::Hybrid,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("qwen-image-edit-2511") || key.contains("qwen_image_edit_2511") {
        return StudioModelProfile {
            family: "qwen-image-edit-2511".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 2.5,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("qwen-image-edit") || key.contains("qwen_image_edit") {
        return StudioModelProfile {
            family: "qwen-image-edit".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("qwen-image-2512") || key.contains("qwen_image_2512") {
        return StudioModelProfile {
            family: "qwen-image-2512".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("qwen-image") || key.contains("qwen_image") {
        return StudioModelProfile {
            family: "qwen-image".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("flux2-klein-4b")
        || key.contains("flux-2-klein-4b")
        || key.contains("flux2_klein_4b")
    {
        return StudioModelProfile {
            family: "flux2-klein-4b".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 6,
            capability: StudioModelCapability::Hybrid,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("flux2-klein-9b")
        || key.contains("flux-2-klein-9b")
        || key.contains("flux2_klein_9b")
    {
        return StudioModelProfile {
            family: "flux2-klein-9b".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::Hybrid,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("flux2-dev") || key.contains("flux-2-dev") || key.contains("flux2_dev") {
        return StudioModelProfile {
            family: "flux2-dev".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 24,
            capability: StudioModelCapability::Hybrid,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("kontext") {
        return StudioModelProfile {
            family: "flux1-kontext-dev".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("flux") && key.contains("schnell") {
        return StudioModelProfile {
            family: "flux1-schnell".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("flux1-dev")
        || key.contains("flux1_dev")
        || key.contains("flux-1-dev")
        || key.contains("flux.1-dev")
    {
        return StudioModelProfile {
            family: "flux1-dev".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("z-image-turbo") || key.contains("z_image_turbo") {
        return StudioModelProfile {
            family: "z-image-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 8,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 8,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("sdxl") && key.contains("turbo") {
        return StudioModelProfile {
            family: "sdxl-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler_a".to_string(),
            recommended_vram_gb: 6,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("sdxl") {
        return StudioModelProfile {
            family: "sdxl".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 25,
            default_cfg: 6.5,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: true,
            default_sampler: "euler_a".to_string(),
            recommended_vram_gb: 8,
            capability: StudioModelCapability::T2i,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("rmbg") || key.contains("birefnet") {
        return StudioModelProfile {
            family: if key.contains("birefnet") {
                "birefnet"
            } else {
                "rmbg-1.4"
            }
            .to_string(),
            role: StudioModelRole::BgRemove,
            engine_kind: StudioEngineKind::Onnx,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("lama") {
        return StudioModelProfile {
            family: "lama".to_string(),
            role: StudioModelRole::Erase,
            engine_kind: StudioEngineKind::Onnx,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 512,
            default_height: 512,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    if key.contains("realesrgan") || key.contains("esrgan") {
        return StudioModelProfile {
            family: "realesrgan".to_string(),
            role: StudioModelRole::Upscale,
            engine_kind: StudioEngineKind::RealEsrgan,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
            capability: StudioModelCapability::Edit,
            default_frames: None,
            default_fps: None,
            max_safe_frames_uma: None,
            default_flow_shift: None,
        };
    }

    StudioModelProfile {
        family: "default".to_string(),
        role: StudioModelRole::T2i,
        engine_kind: StudioEngineKind::SdCpp,
        default_steps: 20,
        default_cfg: 4.0,
        default_width: 1024,
        default_height: 1024,
        supports_negative_prompt: true,
        default_sampler: "euler".to_string(),
        recommended_vram_gb: 8,
        capability: StudioModelCapability::T2i,
        default_frames: None,
        default_fps: None,
        max_safe_frames_uma: None,
        default_flow_shift: None,
    }
}

