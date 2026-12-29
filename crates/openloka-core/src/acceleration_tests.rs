use super::*;
use crate::types::GpuAdapter;

fn make_hw(
    backend: BackendKind,
    name: &str,
    dedicated_gb: u64,
    shared_gb: u64,
    total_ram_gb: u64,
    free_ram_gb: u64,
    is_integrated: bool,
) -> HardwareSnapshot {
    HardwareSnapshot {
        os: "Windows 11".to_string(),
        arch: "x86_64".to_string(),
        cpu_brand: "Test CPU".to_string(),
        physical_cores: 16,
        p_core_count: 6,
        logical_cores: 24,
        total_ram_bytes: total_ram_gb * GIB,
        free_ram_bytes: free_ram_gb * GIB,
        gpus: if backend == BackendKind::Cpu {
            vec![]
        } else {
            vec![GpuAdapter {
                index: 0,
                name: name.to_string(),
                vendor_id: 0x8086,
                device_id: 0x1,
                dedicated_vram_bytes: dedicated_gb * GIB,
                shared_system_memory_bytes: shared_gb * GIB,
                is_integrated,
                is_software_adapter: false,
            }]
        },
        selected_gpu_index: if backend == BackendKind::Cpu {
            None
        } else {
            Some(0)
        },
        available_backends: vec![backend, BackendKind::Cpu],
        recommended_backend: backend,
        captured_at_ms: 0,
        commit_total_bytes: None,
        commit_available_bytes: None,
    }
}

#[test]
fn classifies_all_hardware_tiers_and_batch_defaults() {
    let rtx4090 = make_hw(BackendKind::Cuda, "RTX 4090", 24, 32, 64, 48, false);
    assert_eq!(
        classify_hardware(&rtx4090, BackendKind::Cuda),
        HardwareClass::DiscreteCudaHigh
    );
    assert_eq!(
        default_batch_for_hardware(HardwareClass::DiscreteCudaHigh),
        (2048, 512)
    );

    let rtx4060 = make_hw(BackendKind::Cuda, "RTX 4060", 8, 8, 16, 12, false);
    assert_eq!(
        classify_hardware(&rtx4060, BackendKind::Cuda),
        HardwareClass::DiscreteGpuMid
    );
    assert_eq!(
        default_batch_for_hardware(HardwareClass::DiscreteGpuMid),
        (1024, 256)
    );

    let arc = make_hw(BackendKind::Vulkan, "Intel Arc 140T", 0, 16, 32, 22, true);
    assert_eq!(
        classify_hardware(&arc, BackendKind::Vulkan),
        HardwareClass::UnifiedMemoryIgpu
    );
    assert_eq!(
        default_batch_for_hardware(HardwareClass::UnifiedMemoryIgpu),
        (1024, 256)
    );

    let amd780m = make_hw(BackendKind::Vulkan, "AMD Radeon 780M", 0, 16, 32, 22, true);
    assert_eq!(
        classify_hardware(&amd780m, BackendKind::Vulkan),
        HardwareClass::UnifiedMemoryIgpu
    );

    let cpu = make_hw(BackendKind::Cpu, "", 0, 0, 16, 10, false);
    assert_eq!(
        classify_hardware(&cpu, BackendKind::Cpu),
        HardwareClass::CpuOnly
    );
    assert_eq!(default_batch_for_hardware(HardwareClass::CpuOnly), (512, 128));
}

#[test]
fn detects_swa_architectures() {
    assert!(is_swa_architecture("gemma2"));
    assert!(is_swa_architecture("gemma3"));
    assert!(is_swa_architecture("Gemma4"));
    assert!(is_swa_architecture("gemma3n"));
    assert!(is_swa_architecture("cohere2"));
    assert!(is_swa_architecture("smollm3"));
    assert!(!is_swa_architecture("qwen3"));
    assert!(!is_swa_architecture("qwen3moe"));
    assert!(!is_swa_architecture("llama"));
}

#[test]
fn resolves_studio_acceleration_across_hardware_and_models() {
    let arc = make_hw(BackendKind::Vulkan, "Intel Arc 140T", 0, 18, 32, 22, true);
    let rtx4090 = make_hw(BackendKind::Cuda, "RTX 4090", 24, 32, 64, 48, false);
    let rtx4060 = make_hw(BackendKind::Cuda, "RTX 4060", 8, 8, 16, 12, false);
    let cpu = make_hw(BackendKind::Cpu, "", 0, 0, 16, 10, false);

    let z_arc = resolve_studio_acceleration(
        Some(&arc),
        "z-image-turbo",
        true,
        false,
        6_500 * 1024 * 1024,
        768,
        768,
        6,
    );
    assert_eq!(z_arc.cache_mode, StudioCacheMode::None);
    assert_eq!(z_arc.placement, StudioPlacementMode::TextEncoderCpu);
    assert!(!z_arc.vae_tiling);

    let q_arc = resolve_studio_acceleration(
        Some(&arc),
        "qwen-image-2.1",
        true,
        true,
        10 * GIB,
        768,
        1024,
        8,
    );
    assert_eq!(q_arc.cache_mode, StudioCacheMode::TaylorSeer);
    assert_eq!(
        q_arc.cache_option.as_deref(),
        Some(TAYLORSEER_DEFAULT_OPTION)
    );
    assert_eq!(q_arc.placement, StudioPlacementMode::AllGpu);
    assert!(!q_arc.vae_tiling);
    assert_eq!(q_arc.model_args, None);

    let sdxl_4060 = resolve_studio_acceleration(
        Some(&rtx4060),
        "sdxl",
        false,
        false,
        6 * GIB,
        1024,
        1024,
        20,
    );
    assert_eq!(sdxl_4060.cache_mode, StudioCacheMode::UCache);
    assert_eq!(sdxl_4060.cache_option, None);
    assert_eq!(sdxl_4060.placement, StudioPlacementMode::AllGpu);
    assert!(sdxl_4060.vae_tiling);

    let q_4090 = resolve_studio_acceleration(
        Some(&rtx4090),
        "qwen-image-2.1",
        true,
        true,
        10 * GIB,
        768,
        1024,
        20,
    );
    assert_eq!(q_4090.cache_mode, StudioCacheMode::TaylorSeer);
    assert_eq!(
        q_4090.cache_option.as_deref(),
        Some(TAYLORSEER_DEFAULT_OPTION)
    );
    assert_eq!(q_4090.placement, StudioPlacementMode::AllGpu);
    assert!(!q_4090.vae_tiling);

    let q_arc_1024 = resolve_studio_acceleration(
        Some(&arc),
        "qwen-image-2.1",
        true,
        true,
        10 * GIB,
        1024,
        1024,
        4,
    );
    assert_eq!(q_arc_1024.cache_mode, StudioCacheMode::None);
    assert!(!q_arc_1024.vae_tiling);

    let big_arc = resolve_studio_acceleration(
        Some(&arc),
        "qwen-image-edit",
        true,
        true,
        18 * GIB,
        768,
        768,
        20,
    );
    assert_eq!(big_arc.placement, StudioPlacementMode::FullOffloadToCpu);
    assert!(big_arc.vae_tiling);

    let cpu_plan = resolve_studio_acceleration(
        Some(&cpu),
        "qwen-image-2.1",
        true,
        true,
        10 * GIB,
        512,
        512,
        8,
    );
    assert_eq!(cpu_plan.cache_mode, StudioCacheMode::None);
    assert_eq!(cpu_plan.placement, StudioPlacementMode::FullOffloadToCpu);
}
