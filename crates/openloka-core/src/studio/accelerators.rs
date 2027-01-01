use serde::{Deserialize, Serialize};

use crate::security::TrustTier;

/// A single verified weight file belonging to a Studio 4-step accelerator LoRA pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioAcceleratorFile {
    pub repo_id: String,
    pub remote_path: String,
    pub local_filename: String,
    pub size_bytes: u64,
    pub expected_sha256: String,
    /// `"lora"` for single-stage image models, or `"low_noise"` / `"high_noise"` for dual-expert video models.
    pub role: String,
}

/// Curated, official SHA-256-pinned 4-step Lightning / LightX2V LoRA accelerator pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioAcceleratorPack {
    pub id: String,
    pub display_name: String,
    pub target_family: String,
    /// `"image"` or `"video"`.
    pub domain: String,
    pub publisher: String,
    pub trust_tier: TrustTier,
    pub recommended_steps: u32,
    pub recommended_high_noise_steps: Option<u32>,
    pub recommended_cfg: f32,
    pub recommended_flow_shift: Option<f32>,
    pub total_size_bytes: u64,
    pub speedup_hint: String,
    pub files: Vec<StudioAcceleratorFile>,
    pub installed: bool,
}

/// Returns the curated built-in catalog of verified 4-step Lightning LoRA packs.
/// Every entry is pinned to its official Git LFS SHA-256 digest and verified publishers.
pub fn builtin_studio_accelerator_packs() -> Vec<StudioAcceleratorPack> {
    vec![
        StudioAcceleratorPack {
            id: "qwen-image-2.1-lightning-4step".to_string(),
            display_name: "Qwen-Image-2.1 Lightning (4-step)".to_string(),
            target_family: "qwen-image-2.1".to_string(),
            domain: "image".to_string(),
            publisher: "lightx2v".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 4,
            recommended_high_noise_steps: None,
            recommended_cfg: 1.0,
            recommended_flow_shift: None,
            total_size_bytes: 67_144_280,
            speedup_hint: "~5.5x T2I / ~2.6x Edit".to_string(),
            files: vec![StudioAcceleratorFile {
                repo_id: "lightx2v/Qwen-Image-2.1-Lightning".to_string(),
                remote_path: "pytorch_lora_weights.safetensors".to_string(),
                local_filename: "qwen-image-2.1-lightning-4step.safetensors".to_string(),
                size_bytes: 67_144_280,
                expected_sha256: "53c69320d4163da51032f90275074028cb098556039c72b45f8dce9f0f9e34a3"
                    .to_string(),
                role: "lora".to_string(),
            }],
            installed: false,
        },
        StudioAcceleratorPack {
            id: "qwen-image-edit-2511-lightning-4step".to_string(),
            display_name: "Qwen-Image-Edit 2511 Lightning (4-step)".to_string(),
            target_family: "qwen-image-edit-2511".to_string(),
            domain: "image".to_string(),
            publisher: "lightx2v".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 4,
            recommended_high_noise_steps: None,
            recommended_cfg: 1.0,
            recommended_flow_shift: None,
            total_size_bytes: 849_549_312,
            speedup_hint: "~4x".to_string(),
            files: vec![StudioAcceleratorFile {
                repo_id: "lightx2v/Qwen-Image-Edit-2511-Lightning".to_string(),
                remote_path: "Qwen-Image-Edit-2511-Lightning-4steps-V1.0-bf16.safetensors"
                    .to_string(),
                local_filename: "qwen-image-edit-2511-lightning-4step.safetensors".to_string(),
                size_bytes: 849_549_312,
                expected_sha256: "22226e8d05d354bb356627d428809f5afd7819399b077238a2b70a82883a904f"
                    .to_string(),
                role: "lora".to_string(),
            }],
            installed: false,
        },
        StudioAcceleratorPack {
            id: "qwen-image-2512-lightning-4step".to_string(),
            display_name: "Qwen-Image 2512 Lightning (4-step)".to_string(),
            target_family: "qwen-image-2512".to_string(),
            domain: "image".to_string(),
            publisher: "lightx2v".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 4,
            recommended_high_noise_steps: None,
            recommended_cfg: 1.0,
            recommended_flow_shift: None,
            total_size_bytes: 849_549_312,
            speedup_hint: "~4x".to_string(),
            files: vec![StudioAcceleratorFile {
                repo_id: "lightx2v/Qwen-Image-2512-Lightning".to_string(),
                remote_path: "Qwen-Image-2512-Lightning-4steps-V1.0-bf16.safetensors".to_string(),
                local_filename: "qwen-image-2512-lightning-4step.safetensors".to_string(),
                size_bytes: 849_549_312,
                expected_sha256: "de0d236e54ecf2c43b32447d13478c6eae0d361b1fed48c69675b084fa240d87"
                    .to_string(),
                role: "lora".to_string(),
            }],
            installed: false,
        },
        StudioAcceleratorPack {
            id: "sdxl-lightning-4step".to_string(),
            display_name: "SDXL Lightning (4-step)".to_string(),
            target_family: "sdxl".to_string(),
            domain: "image".to_string(),
            publisher: "ByteDance".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 4,
            recommended_high_noise_steps: None,
            recommended_cfg: 1.0,
            recommended_flow_shift: None,
            total_size_bytes: 393_846_784,
            speedup_hint: "~4x".to_string(),
            files: vec![StudioAcceleratorFile {
                repo_id: "ByteDance/SDXL-Lightning".to_string(),
                remote_path: "sdxl_lightning_4step_lora.safetensors".to_string(),
                local_filename: "sdxl-lightning-4step.safetensors".to_string(),
                size_bytes: 393_846_784,
                expected_sha256: "bf56cf2657efb15e465d81402ed481d1e11c4677e4bcce1bc11fe71ad8506b79"
                    .to_string(),
                role: "lora".to_string(),
            }],
            installed: false,
        },
        StudioAcceleratorPack {
            id: "wan2.2-t2v-a14b-lightning-4step".to_string(),
            display_name: "Wan 2.2 T2V A14B LightX2V (4-step)".to_string(),
            target_family: "wan2.2-t2v-a14b".to_string(),
            domain: "video".to_string(),
            publisher: "lightx2v".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 2,
            recommended_high_noise_steps: Some(2),
            recommended_cfg: 1.0,
            recommended_flow_shift: Some(5.0),
            total_size_bytes: 613_518_320 + 613_518_320,
            speedup_hint: "~4x".to_string(),
            files: vec![
                StudioAcceleratorFile {
                    repo_id: "lightx2v/Wan2.2-Distill-Loras".to_string(),
                    remote_path: "wan2.2_t2v_A14b_high_noise_lora_rank64_lightx2v_4step_1217.safetensors".to_string(),
                    local_filename: "wan2.2_t2v_A14b_high_noise_lora_rank64_lightx2v_4step_1217.safetensors".to_string(),
                    size_bytes: 613_518_320,
                    expected_sha256: "89003385f8a9d53ba58fd6ede647fdc90292e8568a54683fcfe6db5556a31769".to_string(),
                    role: "high_noise".to_string(),
                },
                StudioAcceleratorFile {
                    repo_id: "lightx2v/Wan2.2-Distill-Loras".to_string(),
                    remote_path: "wan2.2_t2v_A14b_low_noise_lora_rank64_lightx2v_4step_1217.safetensors".to_string(),
                    local_filename: "wan2.2_t2v_A14b_low_noise_lora_rank64_lightx2v_4step_1217.safetensors".to_string(),
                    size_bytes: 613_518_320,
                    expected_sha256: "4df7c206f3189472da2f92c0a42dcf308f04433d9c14302d08d56e99a3f51322".to_string(),
                    role: "low_noise".to_string(),
                },
            ],
            installed: false,
        },
        StudioAcceleratorPack {
            id: "wan2.2-i2v-a14b-lightning-4step".to_string(),
            display_name: "Wan 2.2 I2V A14B LightX2V (4-step)".to_string(),
            target_family: "wan2.2-i2v-a14b".to_string(),
            domain: "video".to_string(),
            publisher: "lightx2v".to_string(),
            trust_tier: TrustTier::Verified,
            recommended_steps: 2,
            recommended_high_noise_steps: Some(2),
            recommended_cfg: 1.0,
            recommended_flow_shift: Some(5.0),
            total_size_bytes: 634_597_376 + 739_454_976,
            speedup_hint: "~4x".to_string(),
            files: vec![
                StudioAcceleratorFile {
                    repo_id: "lightx2v/Wan2.2-Distill-Loras".to_string(),
                    remote_path: "wan2.2_i2v_A14b_high_noise_lora_rank64_lightx2v_4step_1022.safetensors".to_string(),
                    local_filename: "wan2.2_i2v_A14b_high_noise_lora_rank64_lightx2v_4step_1022.safetensors".to_string(),
                    size_bytes: 634_597_376,
                    expected_sha256: "887c3bdeb74e83859c920438e16ca31f39ab18ce189abc5f0e36f8348c5bbb19".to_string(),
                    role: "high_noise".to_string(),
                },
                StudioAcceleratorFile {
                    repo_id: "lightx2v/Wan2.2-Distill-Loras".to_string(),
                    remote_path: "wan2.2_i2v_A14b_low_noise_lora_rank64_lightx2v_4step_1022.safetensors".to_string(),
                    local_filename: "wan2.2_i2v_A14b_low_noise_lora_rank64_lightx2v_4step_1022.safetensors".to_string(),
                    size_bytes: 739_454_976,
                    expected_sha256: "8833bd4fd7c8eabebf0bc8ee5cfaf47f4f310ce116928a02c1adf8941dd4b0f1".to_string(),
                    role: "low_noise".to_string(),
                },
            ],
            installed: false,
        },
    ]
}

/// Strictly matches a curated accelerator pack's `target_family` against a model's `family`,
/// guaranteeing zero cross-architecture bleed (e.g., `qwen-image-2.1` never matches `qwen-image-edit-2511`).
pub fn accelerator_pack_matches_family(pack_target_family: &str, model_family: &str) -> bool {
    let p = pack_target_family.trim().to_ascii_lowercase().replace('_', "-");
    let m = model_family.trim().to_ascii_lowercase().replace('_', "-");
    if p == m {
        return true;
    }
    match p.as_str() {
        "qwen-image-2.1" => m.contains("qwen-image-2.1") || m.contains("qwen-image-2-1"),
        "qwen-image-edit-2511" => m.contains("qwen-image-edit-2511"),
        "qwen-image-2512" => m.contains("qwen-image-2512"),
        "sdxl" => {
            m == "sdxl"
                || m.starts_with("sdxl-")
                || m.contains("juggernaut-xl")
                || m.contains("realvisxl")
        }
        "wan2.2-t2v-a14b" => {
            (m.contains("wan2.2") || m.contains("wan-2.2"))
                && (m.contains("t2v") || (m.contains("a14b") && !m.contains("i2v")))
        }
        "wan2.2-i2v-a14b" => {
            (m.contains("wan2.2") || m.contains("wan-2.2")) && m.contains("i2v")
        }
        _ => false,
    }
}

/// Resolves the recommended verified 4-step accelerator pack for a Studio model family, if any.
pub fn find_recommended_studio_accelerator(model_family: &str) -> Option<StudioAcceleratorPack> {
    builtin_studio_accelerator_packs()
        .into_iter()
        .find(|pack| accelerator_pack_matches_family(&pack.target_family, model_family))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::{validate_artifact_filename, ModelArtifactKind};

    #[test]
    fn builtin_packs_have_valid_sha256_and_safe_filenames() {
        let packs = builtin_studio_accelerator_packs();
        assert_eq!(packs.len(), 6);
        for pack in &packs {
            assert!(!pack.files.is_empty());
            assert_eq!(pack.trust_tier, TrustTier::Verified);
            let sum: u64 = pack.files.iter().map(|f| f.size_bytes).sum();
            assert_eq!(sum, pack.total_size_bytes);
            for f in &pack.files {
                assert_eq!(f.expected_sha256.len(), 64, "pack {} file {}", pack.id, f.local_filename);
                assert!(f.expected_sha256.chars().all(|c| c.is_ascii_hexdigit()));
                assert!(f.local_filename.ends_with(".safetensors"));
                assert!(
                    validate_artifact_filename(&f.local_filename, ModelArtifactKind::StudioLora).is_ok()
                );
            }
        }
    }

    #[test]
    fn accelerator_family_matching_prevents_cross_architecture_bleed() {
        assert!(accelerator_pack_matches_family("qwen-image-2.1", "qwen-image-2.1"));
        assert!(!accelerator_pack_matches_family("qwen-image-2.1", "qwen-image-edit-2511"));
        assert!(!accelerator_pack_matches_family("qwen-image-2.1", "qwen-image-2512"));
        assert!(!accelerator_pack_matches_family("qwen-image-2.1", "z-image-turbo"));

        assert!(accelerator_pack_matches_family("qwen-image-edit-2511", "qwen-image-edit-2511"));
        assert!(!accelerator_pack_matches_family("qwen-image-edit-2511", "qwen-image-2.1"));

        assert!(accelerator_pack_matches_family("sdxl", "sdxl-turbo"));
        assert!(accelerator_pack_matches_family("sdxl", "juggernaut-xl-v9"));
        assert!(!accelerator_pack_matches_family("sdxl", "sd15"));

        assert!(accelerator_pack_matches_family("wan2.2-t2v-a14b", "wan2.2-t2v-a14b"));
        assert!(!accelerator_pack_matches_family("wan2.2-t2v-a14b", "wan2.2-i2v-a14b"));
        assert!(accelerator_pack_matches_family("wan2.2-i2v-a14b", "wan2.2-i2v-a14b"));
        assert!(!accelerator_pack_matches_family("wan2.2-i2v-a14b", "wan2.2-t2v-a14b"));
    }

    #[test]
    fn finds_recommended_studio_accelerator_by_family() {
        assert_eq!(
            find_recommended_studio_accelerator("qwen-image-2.1").map(|p| p.id),
            Some("qwen-image-2.1-lightning-4step".to_string())
        );
        assert_eq!(
            find_recommended_studio_accelerator("wan2.2-t2v-a14b").map(|p| p.id),
            Some("wan2.2-t2v-a14b-lightning-4step".to_string())
        );
        assert!(find_recommended_studio_accelerator("z-image-turbo").is_none());
    }
}
