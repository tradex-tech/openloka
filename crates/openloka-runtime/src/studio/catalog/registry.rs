use openloka_core::{
    estimate_studio_model_fit, match_studio_model_profile, HardwareSnapshot,
    StudioCatalogComponent, StudioCatalogItem, StudioEngineKind, StudioModelRecord,
    StudioModelRole,
};

use super::MIB;

pub(super) struct CatalogBlueprint {
    pub(super) id: &'static str,
    pub(super) display_name: &'static str,
    pub(super) family: &'static str,
    pub(super) role: StudioModelRole,
    pub(super) description_key: &'static str,
    pub(super) quant_label: &'static str,
    pub(super) components: Vec<StudioCatalogComponent>,
}

pub(super) fn catalog_blueprints() -> Vec<CatalogBlueprint> {
    vec![
        CatalogBlueprint {
            id: "qwen-image-2.1-q4",
            display_name: "Qwen-Image-2.1 (GGUF Q4_K)",
            family: "qwen-image-2.1",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage21",
            quant_label: "Q4_K",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "leejet/Qwen-Image-2.1-GGUF".to_string(),
                    remote_path: "qwen_image_2.1-Q4_K.gguf".to_string(),
                    local_filename: "qwen_image_2.1-Q4_K.gguf".to_string(),
                    size_bytes: 4_003 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_795 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                    local_filename: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                    size_bytes: 1_105 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image-2.1".to_string(),
                    remote_path: "vae/qwen_image_2.1_vae_bf16.safetensors".to_string(),
                    local_filename: "qwen_image_2.1_vae_bf16.safetensors".to_string(),
                    size_bytes: 644 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-edit-2511-q4",
            display_name: "Qwen-Image-Edit 2511 (GGUF Q4_K_M)",
            family: "qwen-image-edit-2511",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.qwenImageEdit2511",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/Qwen-Image-Edit-2511-GGUF".to_string(),
                    remote_path: "qwen-image-edit-2511-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-edit-2511-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_248 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-F16.gguf".to_string(),
                    local_filename: "mmproj-F16.gguf".to_string(),
                    size_bytes: 1_350 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-2512-q4",
            display_name: "Qwen-Image 2512 (GGUF Q4_K_M)",
            family: "qwen-image-2512",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage2512",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/Qwen-Image-2512-GGUF".to_string(),
                    remote_path: "qwen-image-2512-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-2512-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_683 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-klein-4b-q4",
            display_name: "FLUX.2 [klein] 4B (GGUF Q4_K_M)",
            family: "flux2-klein-4b",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Klein4b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-klein-4B-GGUF".to_string(),
                    remote_path: "flux-2-klein-4b-Q4_K_M.gguf".to_string(),
                    local_filename: "flux-2-klein-4b-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_484 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                    remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_382 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-klein-9b-q4",
            display_name: "FLUX.2 [klein] 9B (GGUF Q4_K_M)",
            family: "flux2-klein-9b",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Klein9b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-klein-9B-GGUF".to_string(),
                    remote_path: "flux-2-klein-9b-Q4_K_M.gguf".to_string(),
                    local_filename: "flux-2-klein-9b-Q4_K_M.gguf".to_string(),
                    size_bytes: 5_411 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen3-8B-GGUF".to_string(),
                    remote_path: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_795 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-dev-q4",
            display_name: "FLUX.2 [dev] (GGUF Q4_K_S)",
            family: "flux2-dev",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Dev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-dev-GGUF".to_string(),
                    remote_path: "flux2-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux2-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 18_873 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF".to_string(),
                    remote_path: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                    local_filename: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                    size_bytes: 13_670 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-dev".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-kontext-dev-q4",
            display_name: "FLUX.1 Kontext [dev] (GGUF Q4_K_S)",
            family: "flux1-kontext-dev",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.flux1KontextDev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/FLUX.1-Kontext-dev-GGUF".to_string(),
                    remote_path: "flux1-kontext-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-kontext-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_482 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-dev-q4",
            display_name: "FLUX.1 [dev] (GGUF Q4_K_S)",
            family: "flux1-dev",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux1Dev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/FLUX.1-dev-gguf".to_string(),
                    remote_path: "flux1-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_491 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-schnell-q4",
            display_name: "FLUX.1-schnell (GGUF Q4_K_S)",
            family: "flux1-schnell",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux1Schnell",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/FLUX.1-schnell-gguf".to_string(),
                    remote_path: "flux1-schnell-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-schnell-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_470 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-q4",
            display_name: "Qwen-Image (GGUF Q4_K_M)",
            family: "qwen-image",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/Qwen-Image-gguf".to_string(),
                    remote_path: "qwen-image-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_800 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-edit-q4",
            display_name: "Qwen-Image-Edit (GGUF Q4_K_M)",
            family: "qwen-image-edit",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.qwenImageEdit",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/Qwen-Image-Edit-GGUF".to_string(),
                    remote_path: "Qwen_Image_Edit-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen_Image_Edit-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_800 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-F16.gguf".to_string(),
                    local_filename: "mmproj-F16.gguf".to_string(),
                    size_bytes: 1_350 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "z-image-turbo-q4",
            display_name: "Z-Image-Turbo (GGUF Q4_K_M)",
            family: "z-image-turbo",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.zImageTurbo",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "jayn7/Z-Image-Turbo-GGUF".to_string(),
                    remote_path: "z_image_turbo-Q4_K_M.gguf".to_string(),
                    local_filename: "z_image_turbo-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_200 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                    remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_500 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "sdxl-turbo-fp16",
            display_name: "SDXL Turbo (FP16)",
            family: "sdxl-turbo",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.sdxlTurbo",
            quant_label: "FP16",
            components: vec![StudioCatalogComponent {
                role: "checkpoint".to_string(),
                repo_id: "stabilityai/sdxl-turbo".to_string(),
                remote_path: "sd_xl_turbo_1.0_fp16.safetensors".to_string(),
                local_filename: "sd_xl_turbo_1.0_fp16.safetensors".to_string(),
                size_bytes: 6_940 * MIB,
            }],
        },
        CatalogBlueprint {
            id: "sdxl-base-1.0",
            display_name: "SDXL 1.0 Base",
            family: "sdxl",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.sdxlBase",
            quant_label: "FP16",
            components: vec![StudioCatalogComponent {
                role: "checkpoint".to_string(),
                repo_id: "stabilityai/stable-diffusion-xl-base-1.0".to_string(),
                remote_path: "sd_xl_base_1.0.safetensors".to_string(),
                local_filename: "sd_xl_base_1.0.safetensors".to_string(),
                size_bytes: 6_940 * MIB,
            }],
        },
        CatalogBlueprint {
            id: "wan2.2-ti2v-5b-q4",
            display_name: "Wan 2.2 TI2V 5B (GGUF Q4_K_M)",
            family: "wan2.2-ti2v-5b",
            role: StudioModelRole::Video,
            description_key: "studio.catalog.wan22Ti2v5b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/Wan2.2-TI2V-5B-GGUF".to_string(),
                    remote_path: "Wan2.2-TI2V-5B-Q4_K_M.gguf".to_string(),
                    local_filename: "Wan2.2-TI2V-5B-Q4_K_M.gguf".to_string(),
                    size_bytes: 3_433_116_000,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                    remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    size_bytes: 3_655_145_312,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "QuantStack/Wan2.2-TI2V-5B-GGUF".to_string(),
                    remote_path: "VAE/Wan2.2_VAE.safetensors".to_string(),
                    local_filename: "wan2.2_vae.safetensors".to_string(),
                    size_bytes: 1_409_400_960,
                },
            ],
        },
        CatalogBlueprint {
            id: "wan2.2-t2v-a14b-q4",
            display_name: "Wan 2.2 A14B MoE (GGUF Q4_K_M)",
            family: "wan2.2-t2v-a14b",
            role: StudioModelRole::Video,
            description_key: "studio.catalog.wan22A14b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/Wan2.2-T2V-A14B-GGUF".to_string(),
                    remote_path: "LowNoise/Wan2.2-T2V-A14B-LowNoise-Q4_K_M.gguf".to_string(),
                    local_filename: "Wan2.2-T2V-A14B-LowNoise-Q4_K_M.gguf".to_string(),
                    size_bytes: 9_650_090_496,
                },
                StudioCatalogComponent {
                    role: "high_noise_diffusion".to_string(),
                    repo_id: "QuantStack/Wan2.2-T2V-A14B-GGUF".to_string(),
                    remote_path: "HighNoise/Wan2.2-T2V-A14B-HighNoise-Q4_K_M.gguf".to_string(),
                    local_filename: "Wan2.2-T2V-A14B-HighNoise-Q4_K_M.gguf".to_string(),
                    size_bytes: 9_650_090_496,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                    remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    size_bytes: 3_655_145_312,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                    remote_path: "split_files/vae/wan_2.1_vae.safetensors".to_string(),
                    local_filename: "wan_2.1_vae.safetensors".to_string(),
                    size_bytes: 253_815_318,
                },
            ],
        },
        CatalogBlueprint {
            id: "wan2.1-i2v-14b-q4",
            display_name: "Wan 2.1 I2V 14B 480P (GGUF Q4_K_M)",
            family: "wan2.1-i2v-14b",
            role: StudioModelRole::Video,
            description_key: "studio.catalog.wan21I2v14b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/Wan2.1-I2V-14B-480P-gguf".to_string(),
                    remote_path: "wan2.1-i2v-14b-480p-Q4_K_M.gguf".to_string(),
                    local_filename: "wan2.1-i2v-14b-480p-Q4_K_M.gguf".to_string(),
                    size_bytes: 11_341_184_384,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                    remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                    size_bytes: 3_655_145_312,
                },
                StudioCatalogComponent {
                    role: "clip_vision".to_string(),
                    repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                    remote_path: "split_files/clip_vision/clip_vision_h.safetensors".to_string(),
                    local_filename: "clip_vision_h.safetensors".to_string(),
                    size_bytes: 1_264_219_396,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                    remote_path: "split_files/vae/wan_2.1_vae.safetensors".to_string(),
                    local_filename: "wan_2.1_vae.safetensors".to_string(),
                    size_bytes: 253_815_318,
                },
            ],
        },
    ]
}

/// Builds the curated Studio model catalog annotated with local hardware fit and install state.
pub fn build_studio_catalog(
    hw: &HardwareSnapshot,
    installed: &[StudioModelRecord],
) -> Vec<StudioCatalogItem> {
    catalog_blueprints()
        .into_iter()
        .map(|bp| {
            let total_size_bytes: u64 = bp.components.iter().map(|c| c.size_bytes).sum();
            let profile = match_studio_model_profile(bp.family);
            let fit = estimate_studio_model_fit(hw, total_size_bytes, bp.role);
            let matched = installed.iter().find(|m| {
                m.family.eq_ignore_ascii_case(bp.family)
                    || m.primary_path.to_ascii_lowercase().contains(
                        &bp.components[0].local_filename.to_ascii_lowercase(),
                    )
            });
            StudioCatalogItem {
                id: bp.id.to_string(),
                display_name: bp.display_name.to_string(),
                family: bp.family.to_string(),
                role: bp.role,
                engine_kind: StudioEngineKind::SdCpp,
                description_key: bp.description_key.to_string(),
                quant_label: Some(bp.quant_label.to_string()),
                total_size_bytes,
                components: bp.components,
                profile,
                fit,
                installed: matched.is_some(),
                installed_model_id: matched.map(|m| m.id.clone()),
            }
        })
        .collect()
}

pub fn catalog_companion_filenames(catalog_id: &str) -> Vec<String> {
    catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .map(|bp| {
            bp.components
                .into_iter()
                .filter(|c| c.role != "diffusion" && c.role != "checkpoint")
                .map(|c| c.local_filename)
                .collect()
        })
        .unwrap_or_default()
}

/// Returns companion filenames required by a remote Studio model file.
pub fn remote_companion_filenames(repo_id: &str, filename: &str) -> Vec<String> {
    let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let profile = match_studio_model_profile(&format!("{repo_id}/{basename}"));
    if profile.family.to_ascii_lowercase().contains("sdxl") {
        return Vec::new();
    }
    shared_companions_for_family(&profile.family)
        .into_iter()
        .map(|c| c.local_filename)
        .collect()
}


/// Returns the verified shared companion components required for a known Studio model family.
pub fn shared_companions_for_family(family: &str) -> Vec<StudioCatalogComponent> {
    let key = family.to_ascii_lowercase();
    if key.contains("qwen-image-2.1") || key.contains("qwen_image_2.1") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                remote_path: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_795 * MIB,
            },
            StudioCatalogComponent {
                role: "llm_vision".to_string(),
                repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                remote_path: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                local_filename: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                size_bytes: 1_105 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image-2.1".to_string(),
                remote_path: "vae/qwen_image_2.1_vae_bf16.safetensors".to_string(),
                local_filename: "qwen_image_2.1_vae_bf16.safetensors".to_string(),
                size_bytes: 644 * MIB,
            },
        ]
    } else if key.contains("qwen-image-edit") || key.contains("qwen_image_edit") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_680 * MIB,
            },
            StudioCatalogComponent {
                role: "llm_vision".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "mmproj-F16.gguf".to_string(),
                local_filename: "mmproj-F16.gguf".to_string(),
                size_bytes: 1_350 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                local_filename: "qwen_image_vae.safetensors".to_string(),
                size_bytes: 254 * MIB,
            },
        ]
    } else if key.contains("qwen-image") || key.contains("qwen_image") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_680 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                local_filename: "qwen_image_vae.safetensors".to_string(),
                size_bytes: 254 * MIB,
            },
        ]
    } else if key.contains("z-image") || key.contains("z_image") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                size_bytes: 2_500 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                remote_path: "ae.safetensors".to_string(),
                local_filename: "ae.safetensors".to_string(),
                size_bytes: 335 * MIB,
            },
        ]
    } else if key.contains("flux2-klein-4b")
        || key.contains("flux-2-klein-4b")
        || key.contains("flux2_klein_4b")
    {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                size_bytes: 2_382 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux2-klein-9b")
        || key.contains("flux-2-klein-9b")
        || key.contains("flux2_klein_9b")
    {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen3-8B-GGUF".to_string(),
                remote_path: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                size_bytes: 4_795 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux2-dev") || key.contains("flux-2-dev") || key.contains("flux2_dev") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF".to_string(),
                remote_path: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                local_filename: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                size_bytes: 13_670 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-dev".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux") {
        vec![
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                remote_path: "ae.safetensors".to_string(),
                local_filename: "ae.safetensors".to_string(),
                size_bytes: 335 * MIB,
            },
            StudioCatalogComponent {
                role: "clip_l".to_string(),
                repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                remote_path: "clip_l.safetensors".to_string(),
                local_filename: "clip_l.safetensors".to_string(),
                size_bytes: 246 * MIB,
            },
            StudioCatalogComponent {
                role: "t5xxl".to_string(),
                repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                size_bytes: 4_890 * MIB,
            },
        ]
    } else if key.contains("wan2.2-ti2v-5b") || key.contains("wan2.2_ti2v_5b") {
        vec![
            StudioCatalogComponent {
                role: "t5xxl".to_string(),
                repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                size_bytes: 3_655_145_312,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "QuantStack/Wan2.2-TI2V-5B-GGUF".to_string(),
                remote_path: "VAE/Wan2.2_VAE.safetensors".to_string(),
                local_filename: "wan2.2_vae.safetensors".to_string(),
                size_bytes: 1_409_400_960,
            },
        ]
    } else if key.contains("wan2.2-t2v-a14b") || key.contains("wan2.2_t2v_a14b") {
        vec![
            StudioCatalogComponent {
                role: "t5xxl".to_string(),
                repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                size_bytes: 3_655_145_312,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                remote_path: "split_files/vae/wan_2.1_vae.safetensors".to_string(),
                local_filename: "wan_2.1_vae.safetensors".to_string(),
                size_bytes: 253_815_318,
            },
        ]
    } else if key.contains("wan2.1-i2v") || key.contains("wan2.1_i2v") {
        vec![
            StudioCatalogComponent {
                role: "t5xxl".to_string(),
                repo_id: "city96/umt5-xxl-encoder-gguf".to_string(),
                remote_path: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                local_filename: "umt5-xxl-encoder-Q4_K_M.gguf".to_string(),
                size_bytes: 3_655_145_312,
            },
            StudioCatalogComponent {
                role: "clip_vision".to_string(),
                repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                remote_path: "split_files/clip_vision/clip_vision_h.safetensors".to_string(),
                local_filename: "clip_vision_h.safetensors".to_string(),
                size_bytes: 1_264_219_396,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Wan_2.1_ComfyUI_repackaged".to_string(),
                remote_path: "split_files/vae/wan_2.1_vae.safetensors".to_string(),
                local_filename: "wan_2.1_vae.safetensors".to_string(),
                size_bytes: 253_815_318,
            },
        ]
    } else {
        Vec::new()
    }
}


/// Looks up a curated catalog item's display name for task tracking.
pub fn catalog_display_name(catalog_id: &str) -> String {
    catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .map(|b| b.display_name.to_string())
        .unwrap_or_else(|| catalog_id.to_string())
}
