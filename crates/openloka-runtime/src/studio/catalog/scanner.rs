use std::collections::HashMap;
use std::fs;
use std::path::Path;

use openloka_core::{
    match_studio_model_profile, AppError, StudioEngineKind, StudioModelRecord, StudioModelSource,
};
use sha1::{Digest, Sha1};
use walkdir::WalkDir;

use crate::hardware::current_timestamp_ms;

const DIFFUSION_KEYWORDS: &[&str] = &[
    "flux",
    "qwen-image",
    "qwen_image",
    "z-image",
    "z_image",
    "sdxl",
    "sd_xl",
    "sd3",
    "sd15",
    "dreamshaper",
    "juggernaut",
    "pony",
    "animagine",
    "inpaint",
    "kontext",
];

const AUXILIARY_KEYWORDS: &[&str] = &[
    "mmproj",
    "vae",
    "clip_l",
    "clip-l",
    "t5xxl",
    "t5-xxl",
    "imatrix",
    "projector",
];

/// Read-only zero-copy scan for local `.gguf` and `.safetensors` image/diffusion models
/// (compatible with ComfyUI / WebUI folders).
pub fn scan_local_studio_models(dir: &Path) -> Result<Vec<StudioModelRecord>, AppError> {
    if !dir.exists() {
        return Err(AppError::NotFound(format!("Directory does not exist: {}", dir.display())));
    }

    let mut found = Vec::new();
    for entry in WalkDir::new(dir).max_depth(5).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "gguf" && ext != "safetensors" {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let lower = name.to_ascii_lowercase();

        if lower == "ae.safetensors"
            || AUXILIARY_KEYWORDS.iter().any(|k| lower.contains(k))
            || contains_lora_token(&path.to_string_lossy())
        {
            continue;
        }
        if !DIFFUSION_KEYWORDS.iter().any(|k| lower.contains(k)) {
            continue;
        }

        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let profile = match_studio_model_profile(&name);
        let path_str = path.to_string_lossy().into_owned();
        let is_modular = ext == "gguf"
            || lower.contains("flux")
            || lower.contains("qwen")
            || lower.contains("z-image")
            || lower.contains("z_image");

        let mut components_map: HashMap<String, String> = HashMap::new();
        components_map.insert("is_modular".to_string(), is_modular.to_string());
        discover_sibling_components(path, &mut components_map);

        let quant_label = extract_quant_label(&name);
        found.push(StudioModelRecord {
            id: sha1_id(&path_str),
            display_name: path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&name)
                .to_string(),
            family: profile.family,
            role: profile.role,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Custom,
            primary_path: path_str,
            components_json: serde_json::to_string(&components_map)
                .unwrap_or_else(|_| "{}".to_string()),
            total_size_bytes: size_bytes,
            quant_label,
            created_at_ms: current_timestamp_ms(),
        });
    }

    Ok(found)
}

pub(super) fn discover_sibling_components(primary: &Path, map: &mut HashMap<String, String>) {
    let Some(parent) = primary.parent() else {
        return;
    };
    let mut dirs = vec![parent.to_path_buf()];
    if let Some(grand) = parent.parent() {
        for sub in ["vae", "text_encoders", "clip"] {
            let p = grand.join(sub);
            if p.exists() {
                dirs.push(p);
            }
        }
    }
    for d in dirs {
        let Ok(rd) = fs::read_dir(&d) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let lower = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let ps = p.to_string_lossy().into_owned();
            if !map.contains_key("vae") && (lower == "ae.safetensors" || lower.contains("vae")) {
                map.insert("vae".to_string(), ps);
            } else if !map.contains_key("clip_l") && lower.contains("clip_l") {
                map.insert("clip_l".to_string(), ps);
            } else if !map.contains_key("t5xxl") && lower.contains("t5xxl") {
                map.insert("t5xxl".to_string(), ps);
            } else if !map.contains_key("llm_vision") && lower.contains("mmproj") {
                map.insert("llm_vision".to_string(), ps);
            } else if !map.contains_key("llm")
                && (lower.contains("qwen2.5-vl") || lower.contains("qwen3-vl"))
            {
                map.insert("llm".to_string(), ps);
            }
        }
    }
}

pub(super) fn contains_lora_token(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    for token in ["lora", "loras", "adapter"] {
        for (idx, _) in lower.match_indices(token) {
            let before_ok = idx == 0 || !lower.as_bytes()[idx - 1].is_ascii_alphanumeric();
            let after = idx + token.len();
            let after_ok =
                after >= lower.len() || !lower.as_bytes()[after].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

pub(super) fn extract_quant_label(filename: &str) -> Option<String> {
    let label = openloka_core::quant::extract_quant_label(filename, None);
    if label == "UNKNOWN" {
        None
    } else {
        Some(label)
    }
}

pub(super) fn sha1_id(normalized: &str) -> String {
    let mut h = Sha1::new();
    h.update(normalized.as_bytes());
    hex::encode(h.finalize())
}

// ── Remote Image & Edit Model Search + Download ──────────────────────────────
