use std::path::{Path, PathBuf};

use openloom_core::{accelerator_pack_matches_family, builtin_studio_accelerator_packs};

use crate::store::resolve_managed_models_dir;

/// Metadata for an installed 4-step Lightning / LCM / LightX2V / Turbo acceleration LoRA.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledLightningLora {
    pub name: String,
    pub path: PathBuf,
    pub recommended_steps: u32,
    pub recommended_cfg: f32,
    pub weight: f32,
}

/// Universal acceleration LoRA slot covering both single-stage image models
/// (`qwen-image`, `flux`, `sdxl`) and dual-expert video models (`wan2.2`).
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledTurboLora {
    pub low_noise: InstalledLightningLora,
    pub high_noise: Option<InstalledLightningLora>,
    pub recommended_steps: u32,
    pub recommended_high_noise_steps: Option<u32>,
    pub recommended_cfg: f32,
    pub recommended_flow_shift: Option<f32>,
}

impl InstalledTurboLora {
    /// Formats `sd.cpp` LoRA prompt tags (`<lora:low:1.00>` or dual `<lora:low:1.00><lora:|high_noise|high:1.00>`).
    pub fn format_prompt_tags(&self) -> String {
        match &self.high_noise {
            Some(hi) => format!(
                "<lora:{}:{:.2}><lora:|high_noise|{}:{:.2}>",
                self.low_noise.name, self.low_noise.weight, hi.name, hi.weight
            ),
            None => format!("<lora:{}:{:.2}>", self.low_noise.name, self.low_noise.weight),
        }
    }
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\models\studio\loras`.
pub fn resolve_studio_loras_dir() -> PathBuf {
    resolve_managed_models_dir().join("studio").join("loras")
}

fn family_match_key(family: &str) -> Option<(&'static str, bool)> {
    let f = family.trim().to_ascii_lowercase();
    if f.contains("qwen-image") || f.contains("qwen_image") {
        Some(("qwen", false))
    } else if f.contains("flux") {
        Some(("flux", false))
    } else if f.contains("sdxl") {
        Some(("sdxl", false))
    } else if f.contains("wan2.2") || f.contains("wan-2.2") || f.contains("wan22") {
        Some(("wan", true))
    } else if f.contains("wan") {
        Some(("wan", false))
    } else if f.contains("ltx") {
        Some(("ltx", false))
    } else {
        None
    }
}

fn is_accel_lora_stem(lower: &str) -> bool {
    lower.contains("lightning")
        || lower.contains("lcm")
        || lower.contains("hyper")
        || lower.contains("lightx2v")
        || lower.contains("causvid")
        || lower.contains("4step")
        || lower.contains("4-step")
        || lower.contains("distill")
        || lower.contains("turbo")
}

fn collect_matching_safetensors(loras_dir: &Path, fam_key: &str) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(loras_dir) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_safetensors = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("safetensors"));
        if !is_safetensors {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = stem.to_ascii_lowercase();
        if is_accel_lora_stem(&lower) && lower.contains(fam_key) {
            hits.push((stem.to_string(), path));
        }
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0));
    hits
}

fn detect_from_builtin_packs(loras_dir: &Path, family: &str) -> Option<InstalledTurboLora> {
    for pack in builtin_studio_accelerator_packs() {
        if !accelerator_pack_matches_family(&pack.target_family, family) {
            continue;
        }
        let all_exist = pack
            .files
            .iter()
            .all(|f| std::fs::metadata(loras_dir.join(&f.local_filename)).is_ok_and(|m| m.is_file() && m.len() > 0));
        if !all_exist {
            continue;
        }
        let low_file = pack
            .files
            .iter()
            .find(|f| f.role == "low_noise" || f.role == "lora")?;
        let low_path = loras_dir.join(&low_file.local_filename);
        let low_stem = low_path.file_stem()?.to_str()?.to_string();
        let high_noise = pack
            .files
            .iter()
            .find(|f| f.role == "high_noise")
            .and_then(|f| {
                let hp = loras_dir.join(&f.local_filename);
                let hstem = hp.file_stem()?.to_str()?.to_string();
                Some(InstalledLightningLora {
                    name: hstem,
                    path: hp,
                    recommended_steps: pack.recommended_steps,
                    recommended_cfg: pack.recommended_cfg,
                    weight: 1.0,
                })
            });
        return Some(InstalledTurboLora {
            low_noise: InstalledLightningLora {
                name: low_stem,
                path: low_path,
                recommended_steps: pack.recommended_steps,
                recommended_cfg: pack.recommended_cfg,
                weight: 1.0,
            },
            high_noise,
            recommended_steps: pack.recommended_steps,
            recommended_high_noise_steps: pack.recommended_high_noise_steps,
            recommended_cfg: pack.recommended_cfg,
            recommended_flow_shift: pack.recommended_flow_shift,
        });
    }
    None
}

fn stem_matches_family_strict(lower_stem: &str, family: &str, fam_key: &str) -> bool {
    if !lower_stem.contains(fam_key) {
        return false;
    }
    let f = family.trim().to_ascii_lowercase().replace('_', "-");
    if f.contains("qwen-image-2.1") || f.contains("qwen-image-2-1") {
        return lower_stem.contains("2.1") || lower_stem.contains("2_1") || lower_stem.contains("2-1");
    }
    if f.contains("qwen-image-edit-2511") {
        return lower_stem.contains("2511");
    }
    if f.contains("qwen-image-2512") {
        return lower_stem.contains("2512");
    }
    true
}

/// Scans `loras_dir` for a matching single-stage or dual-expert acceleration LoRA.
/// Prefers curated SHA-256-pinned built-in packs and strictly isolates Qwen sub-families.
pub fn detect_matching_turbo_lora(
    loras_dir: &Path,
    family: &str,
) -> Option<InstalledTurboLora> {
    if let Some(pack_match) = detect_from_builtin_packs(loras_dir, family) {
        return Some(pack_match);
    }
    let (fam_key, is_dual_expert_wan) = family_match_key(family)?;
    let hits: Vec<(String, PathBuf)> = collect_matching_safetensors(loras_dir, fam_key)
        .into_iter()
        .filter(|(stem, _)| stem_matches_family_strict(&stem.to_ascii_lowercase(), family, fam_key))
        .collect();
    if hits.is_empty() {
        return None;
    }

    if is_dual_expert_wan {
        let low = hits.iter().find(|(stem, _)| {
            let l = stem.to_ascii_lowercase();
            l.contains("low_noise") || l.contains("low-noise") || l.contains("_low") || l.contains("-low")
        });
        let high = hits.iter().find(|(stem, _)| {
            let l = stem.to_ascii_lowercase();
            l.contains("high_noise") || l.contains("high-noise") || l.contains("_high") || l.contains("-high")
        });
        if let (Some((lo_name, lo_path)), Some((hi_name, hi_path))) = (low, high) {
            return Some(InstalledTurboLora {
                low_noise: InstalledLightningLora {
                    name: lo_name.clone(),
                    path: lo_path.clone(),
                    recommended_steps: 2,
                    recommended_cfg: 1.0,
                    weight: 1.0,
                },
                high_noise: Some(InstalledLightningLora {
                    name: hi_name.clone(),
                    path: hi_path.clone(),
                    recommended_steps: 2,
                    recommended_cfg: 1.0,
                    weight: 1.0,
                }),
                recommended_steps: 2,
                recommended_high_noise_steps: Some(2),
                recommended_cfg: 1.0,
                recommended_flow_shift: Some(5.0),
            });
        }
    }

    let (stem, path) = hits.into_iter().next()?;
    let cfg = if fam_key == "wan" { 3.5 } else { 1.0 };
    Some(InstalledTurboLora {
        low_noise: InstalledLightningLora {
            name: stem,
            path,
            recommended_steps: 4,
            recommended_cfg: cfg,
            weight: 1.0,
        },
        high_noise: None,
        recommended_steps: 4,
        recommended_high_noise_steps: None,
        recommended_cfg: cfg,
        recommended_flow_shift: (fam_key == "wan").then_some(3.0),
    })
}

/// Scans `loras_dir` for a matching 4-step Lightning/LCM LoRA for `family`.
pub fn detect_matching_lightning_lora(
    loras_dir: &Path,
    family: &str,
) -> Option<InstalledLightningLora> {
    detect_matching_turbo_lora(loras_dir, family).map(|t| t.low_noise)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_matching_lightning_lora_by_family() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_lora_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("qwen-image-lightning-4step.safetensors"), b"ok").unwrap();
        std::fs::write(tmp.join("sdxl-detail-enhancer.safetensors"), b"ok").unwrap();

        let matched = detect_matching_lightning_lora(&tmp, "qwen-image")
            .expect("expected qwen lightning lora");
        assert_eq!(matched.name, "qwen-image-lightning-4step");
        assert_eq!(matched.recommended_steps, 4);
        assert!(detect_matching_lightning_lora(&tmp, "qwen-image-2.1").is_none());
        assert!(detect_matching_lightning_lora(&tmp, "sdxl").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn isolates_qwen_subfamilies_strictly() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_qwen_iso_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("qwen-image-2.1-lightning-4step.safetensors"), b"ok").unwrap();

        let q21 = detect_matching_turbo_lora(&tmp, "qwen-image-2.1")
            .expect("expected qwen-image-2.1 match");
        assert_eq!(q21.recommended_steps, 4);
        assert_eq!(q21.recommended_cfg, 1.0);
        assert!(detect_matching_turbo_lora(&tmp, "qwen-image-edit-2511").is_none());
        assert!(detect_matching_turbo_lora(&tmp, "qwen-image-2512").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn detects_dual_expert_wan22_lightx2v_lora_and_formats_tags() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_wan_lora_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("wan22-lightx2v-low_noise-4step.safetensors"), b"ok").unwrap();
        std::fs::write(tmp.join("wan22-lightx2v-high_noise-4step.safetensors"), b"ok").unwrap();

        let turbo = detect_matching_turbo_lora(&tmp, "wan2.2-t2v-a14b")
            .expect("expected wan2.2 dual-expert turbo lora");
        assert_eq!(turbo.recommended_steps, 2);
        assert_eq!(turbo.recommended_high_noise_steps, Some(2));
        assert_eq!(turbo.recommended_flow_shift, Some(5.0));
        assert_eq!(
            turbo.format_prompt_tags(),
            "<lora:wan22-lightx2v-low_noise-4step:1.00><lora:|high_noise|wan22-lightx2v-high_noise-4step:1.00>"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
