use super::*;
use crate::planner::GIB;
use crate::types::{BackendKind, ExperienceRating, HardwareSnapshot};

    use crate::types::GpuAdapter;

    fn intel_arc_32gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU".to_string(),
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

    fn rtx_4090() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "AMD Ryzen 9".to_string(),
            physical_cores: 16,
            p_core_count: 16,
            logical_cores: 32,
            total_ram_bytes: 64 * GIB,
            free_ram_bytes: 48 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4090".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x2684,
                dedicated_vram_bytes: 24 * GIB,
                shared_system_memory_bytes: 32 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn rtx_4060_laptop() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Core i7".to_string(),
            physical_cores: 14,
            p_core_count: 6,
            logical_cores: 20,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 10 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4060 Laptop".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x28A0,
                dedicated_vram_bytes: 8 * GIB,
                shared_system_memory_bytes: 8 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn cpu_only_16gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Generic CPU".to_string(),
            physical_cores: 8,
            p_core_count: 8,
            logical_cores: 16,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 10 * GIB,
            gpus: vec![],
            selected_gpu_index: None,
            available_backends: vec![BackendKind::Cpu],
            recommended_backend: BackendKind::Cpu,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    #[test]
    fn profile_matching_covers_all_studio_families() {
        let flux = match_studio_model_profile("flux1-schnell-Q4_K_M.gguf");
        assert_eq!(flux.family, "flux1-schnell");
        assert_eq!(flux.default_steps, 4);
        assert!((flux.default_cfg - 1.0).abs() < 0.01);
        assert!(!flux.supports_negative_prompt);

        let qwen_t2i = match_studio_model_profile("Qwen-Image-Q4_K_M.gguf");
        assert_eq!(qwen_t2i.family, "qwen-image");
        assert_eq!(qwen_t2i.role, StudioModelRole::T2i);
        assert_eq!(qwen_t2i.default_steps, 20);
        assert!(!qwen_t2i.supports_negative_prompt);

        let qwen_edit = match_studio_model_profile("Qwen-Image-Edit-2509-Q4_K_M.gguf");
        assert_eq!(qwen_edit.family, "qwen-image-edit");
        assert_eq!(qwen_edit.role, StudioModelRole::Edit);
        assert_eq!(qwen_edit.default_steps, 20);
        assert!((qwen_edit.default_cfg - 4.0).abs() < 0.01);
        assert!(!qwen_edit.supports_negative_prompt);

        let qwen21 = match_studio_model_profile("qwen_image_2.1-Q4_K.gguf");
        assert_eq!(qwen21.family, "qwen-image-2.1");
        assert_eq!(qwen21.role, StudioModelRole::T2i);
        assert!((qwen21.default_cfg - 6.0).abs() < 0.01);

        let qwen_edit_2511 = match_studio_model_profile("qwen-image-edit-2511-Q4_K_M.gguf");
        assert_eq!(qwen_edit_2511.family, "qwen-image-edit-2511");
        assert_eq!(qwen_edit_2511.role, StudioModelRole::Edit);
        assert!((qwen_edit_2511.default_cfg - 2.5).abs() < 0.01);

        let qwen_2512 = match_studio_model_profile("qwen-image-2512-Q4_K_M.gguf");
        assert_eq!(qwen_2512.family, "qwen-image-2512");
        assert_eq!(qwen_2512.role, StudioModelRole::T2i);

        let f2_4b = match_studio_model_profile("flux-2-klein-4b-Q4_K_M.gguf");
        assert_eq!(f2_4b.family, "flux2-klein-4b");
        assert_eq!(f2_4b.default_steps, 4);
        assert_eq!(f2_4b.recommended_vram_gb, 6);

        let f2_9b = match_studio_model_profile("flux-2-klein-9b-Q4_K_M.gguf");
        assert_eq!(f2_9b.family, "flux2-klein-9b");
        assert_eq!(f2_9b.default_steps, 4);

        let f2_dev = match_studio_model_profile("flux2-dev-Q4_K_S.gguf");
        assert_eq!(f2_dev.family, "flux2-dev");
        assert_eq!(f2_dev.default_steps, 20);
        assert_eq!(f2_dev.recommended_vram_gb, 24);

        let kontext = match_studio_model_profile("flux1-kontext-dev-Q4_K_S.gguf");
        assert_eq!(kontext.family, "flux1-kontext-dev");
        assert_eq!(kontext.role, StudioModelRole::Edit);

        let f1_dev = match_studio_model_profile("flux1-dev-Q4_K_S.gguf");
        assert_eq!(f1_dev.family, "flux1-dev");
        assert_eq!(f1_dev.role, StudioModelRole::T2i);
        assert_eq!(f1_dev.default_steps, 20);

        let z_turbo = match_studio_model_profile("Z-Image-Turbo-Q4_K_M.gguf");
        assert_eq!(z_turbo.family, "z-image-turbo");
        assert_eq!(z_turbo.default_steps, 8);

        let sdxl_turbo = match_studio_model_profile("sdxl-turbo.safetensors");
        assert_eq!(sdxl_turbo.family, "sdxl-turbo");
        assert_eq!(sdxl_turbo.default_steps, 4);
        assert!(!sdxl_turbo.supports_negative_prompt);

        let sdxl = match_studio_model_profile("sdxl-base-1.0.safetensors");
        assert_eq!(sdxl.family, "sdxl");
        assert_eq!(sdxl.default_steps, 25);
        assert!(sdxl.supports_negative_prompt);

        let rmbg = match_studio_model_profile("rmbg-1.4.onnx");
        assert_eq!(rmbg.role, StudioModelRole::BgRemove);
        assert_eq!(rmbg.engine_kind, StudioEngineKind::Onnx);

        let lama = match_studio_model_profile("lama_fp32.onnx");
        assert_eq!(lama.role, StudioModelRole::Erase);
        assert_eq!(lama.engine_kind, StudioEngineKind::Onnx);

        let esr = match_studio_model_profile("realesrgan-x4plus");
        assert_eq!(esr.role, StudioModelRole::Upscale);
        assert_eq!(esr.engine_kind, StudioEngineKind::RealEsrgan);

        let wan22_5b = match_studio_model_profile("Wan2.2-TI2V-5B-Q4_K_M.gguf");
        assert_eq!(wan22_5b.family, "wan2.2-ti2v-5b");
        assert_eq!(wan22_5b.role, StudioModelRole::Video);
        assert_eq!(wan22_5b.default_frames, Some(33));
        assert_eq!(wan22_5b.default_fps, Some(16));

        let wan22_14b = match_studio_model_profile("Wan2.2-T2V-A14B-LowNoise-Q4_K_M.gguf");
        assert_eq!(wan22_14b.family, "wan2.2-t2v-a14b");
        assert_eq!(wan22_14b.role, StudioModelRole::Video);
        assert_eq!(wan22_14b.max_safe_frames_uma, Some(25));

        let wan21_i2v = match_studio_model_profile("wan2.1-i2v-14b-480p-Q4_K_M.gguf");
        assert_eq!(wan21_i2v.family, "wan2.1-i2v-14b");
        assert_eq!(wan21_i2v.role, StudioModelRole::Video);
        assert_eq!(wan21_i2v.default_flow_shift, Some(3.0));

        let ltx2 = match_studio_model_profile("ltx-2-19b-dev-Q4_K_M.gguf");
        assert_eq!(ltx2.family, "ltx-2");
        assert_eq!(ltx2.role, StudioModelRole::Video);
        assert_eq!(ltx2.default_fps, Some(24));
    }

    #[test]
    fn studio_fit_rates_lightweight_image_and_video_models() {
        let arc = intel_arc_32gb();
        let d4090 = rtx_4090();
        let d4060 = rtx_4060_laptop();
        let cpu = cpu_only_16gb();

        // Lightweight tools run fast on all profiles with >= 4 GiB free RAM.
        assert_eq!(
            estimate_studio_model_fit(&cpu, 200 * 1024 * 1024, StudioModelRole::BgRemove).rating,
            ExperienceRating::Fast
        );
        assert_eq!(
            estimate_studio_model_fit(&arc, 200 * 1024 * 1024, StudioModelRole::Erase).rating,
            ExperienceRating::Fast
        );

        // Image diffusion: 7 GiB fits in Intel Arc safe_gpu (~14.5 GiB).
        let img_fit_arc = estimate_studio_model_fit(&arc, 7 * GIB, StudioModelRole::T2i);
        assert_eq!(img_fit_arc.rating, ExperienceRating::Fast);

        // Huge 24 GiB image model does not fit in Intel Arc 22 GiB free RAM.
        let huge_arc = estimate_studio_model_fit(&arc, 24 * GIB, StudioModelRole::T2i);
        assert_eq!(huge_arc.rating, ExperienceRating::NotRecommended);

        // 3-tier honest video compatibility.
        let vid_4090 = estimate_studio_model_fit(&d4090, 8 * GIB, StudioModelRole::Video);
        assert_eq!(vid_4090.rating, ExperienceRating::Smooth);
        assert!(vid_4090.warning_code.is_none());

        let vid_arc = estimate_studio_model_fit(&arc, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_arc.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            vid_arc.warning_code.as_deref(),
            Some("WARN_VIDEO_USE_QUANTIZED_1B_2B")
        );

        let vid_4060 = estimate_studio_model_fit(&d4060, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_4060.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            vid_4060.warning_code.as_deref(),
            Some("WARN_VIDEO_USE_QUANTIZED_1B_2B")
        );

        let vid_cpu = estimate_studio_model_fit(&cpu, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_cpu.rating, ExperienceRating::NotRecommended);
        assert_eq!(
            vid_cpu.warning_code.as_deref(),
            Some("WARN_VIDEO_LOW_HARDWARE")
        );
    }

    #[test]
    fn classifies_studio_model_capabilities_accurately() {
        assert_eq!(
            classify_studio_capability("qwen-image-2.1", StudioModelRole::T2i),
            StudioModelCapability::Hybrid
        );
        assert_eq!(
            classify_studio_capability("flux2-klein-4b", StudioModelRole::T2i),
            StudioModelCapability::Hybrid
        );
        assert_eq!(
            classify_studio_capability("qwen-image-edit-2511", StudioModelRole::Edit),
            StudioModelCapability::Edit
        );
        assert_eq!(
            classify_studio_capability("flux1-kontext-dev", StudioModelRole::Edit),
            StudioModelCapability::Edit
        );
        assert_eq!(
            classify_studio_capability("z-image-turbo", StudioModelRole::T2i),
            StudioModelCapability::T2i
        );
        assert_eq!(
            classify_studio_capability("qwen-image-2512", StudioModelRole::T2i),
            StudioModelCapability::T2i
        );
    }

    #[test]
    fn resolves_studio_edit_strategy_by_model_capability() {
        assert_eq!(
            resolve_studio_edit_strategy("qwen-image-2.1", StudioModelRole::T2i),
            StudioEditStrategy::InstructionRefFullCanvas
        );
        assert_eq!(
            resolve_studio_edit_strategy("qwen-image-edit-2511", StudioModelRole::Edit),
            StudioEditStrategy::InstructionRefFullCanvas
        );
        assert_eq!(
            resolve_studio_edit_strategy("flux2-klein-4b", StudioModelRole::T2i),
            StudioEditStrategy::InstructionRefFullCanvas
        );
        assert_eq!(
            resolve_studio_edit_strategy("flux1-kontext-dev", StudioModelRole::Edit),
            StudioEditStrategy::InstructionRefFullCanvas
        );
        assert_eq!(
            resolve_studio_edit_strategy("z-image-turbo", StudioModelRole::T2i),
            StudioEditStrategy::DiffusionMaskRoi
        );
        assert_eq!(
            resolve_studio_edit_strategy("sdxl", StudioModelRole::Inpaint),
            StudioEditStrategy::DiffusionMaskRoi
        );
    }
