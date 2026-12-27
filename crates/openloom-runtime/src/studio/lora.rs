use std::path::{Path, PathBuf};

use crate::store::resolve_managed_models_dir;

/// Metadata for an installed 4-step Lightning / LCM / Turbo acceleration LoRA.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledLightningLora {
    pub name: String,
    pub path: PathBuf,
    pub recommended_steps: u32,
    pub recommended_cfg: f32,
    pub weight: f32,
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\models\studio\loras`.
pub fn resolve_studio_loras_dir() -> PathBuf {
    resolve_managed_models_dir().join("studio").join("loras")
}

/// Scans `loras_dir` for a matching 4-step Lightning/LCM LoRA for `family`.
pub fn detect_matching_lightning_lora(
    loras_dir: &Path,
    family: &str,
) -> Option<InstalledLightningLora> {
    let entries = std::fs::read_dir(loras_dir).ok()?;
    let fam_lower = family.trim().to_ascii_lowercase();
    let fam_key = if fam_lower.contains("qwen-image") || fam_lower.contains("qwen_image") {
        "qwen"
    } else if fam_lower.contains("flux") {
        "flux"
    } else if fam_lower.contains("sdxl") {
        "sdxl"
    } else {
        return None;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let is_safetensors = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("safetensors"));
        if !is_safetensors {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str())?;
        let lower = stem.to_ascii_lowercase();
        let is_accel = lower.contains("lightning")
            || lower.contains("lcm")
            || lower.contains("hyper")
            || lower.contains("4step")
            || lower.contains("4-step");
        if is_accel && lower.contains(fam_key) {
            return Some(InstalledLightningLora {
                name: stem.to_string(),
                path,
                recommended_steps: 4,
                recommended_cfg: 1.0,
                weight: 1.0,
            });
        }
    }
    None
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

        let matched = detect_matching_lightning_lora(&tmp, "qwen-image-2.1")
            .expect("expected qwen lightning lora");
        assert_eq!(matched.name, "qwen-image-lightning-4step");
        assert_eq!(matched.recommended_steps, 4);
        assert!(detect_matching_lightning_lora(&tmp, "sdxl").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
