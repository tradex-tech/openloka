use std::path::Path;
use std::time::Duration;

use futures_util::stream::{self, StreamExt};
use openloka_core::{
    estimate_studio_model_fit, match_studio_model_profile, AppError, ExperienceRating,
    HardwareSnapshot, MirrorId, StudioRemoteModelResult,
};
use serde::Deserialize;
use serde_json::json;

use crate::hub::search::{build_repo_files_url, parse_search_repos_json};
use crate::hub::{encode_path_segment, mirror_base_url};

use super::download::companion_pairing_info;
use super::scanner::{contains_lora_token, extract_quant_label};
use super::MIB;


const MIN_STUDIO_MODEL_BYTES: u64 = 200 * MIB;

const STUDIO_AUX_KEYWORDS: &[&str] = &[
    "mmproj",
    "vae",
    "clip_l",
    "clip-l",
    "t5xxl",
    "t5-xxl",
    "text_encoder",
    "text-encoder",
    "tokenizer",
    "imatrix",
    "projector",
    "ae.safetensors",
];

#[derive(Debug, Deserialize)]
struct HfStudioTreeEntry {
    #[serde(rename = "type", default)]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct MsStudioFilesResp {
    #[serde(rename = "Data")]
    data: Option<MsStudioFilesData>,
}

#[derive(Debug, Deserialize)]
struct MsStudioFilesData {
    #[serde(rename = "Files", default)]
    files: Vec<MsStudioFile>,
}

#[derive(Debug, Deserialize)]
struct MsStudioFile {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Size", default)]
    size: u64,
    #[serde(rename = "Type", default)]
    kind: String,
}

/// Builds the remote search URL for image/edit diffusion models (no hardware info sent outbound).
pub fn build_studio_search_url(mirror: MirrorId, query: &str, limit: usize) -> String {
    let q = encode_path_segment(query.trim());
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!("{base}/api/models?search={q}&sort=downloads&direction=-1&limit={limit}")
        }
        MirrorId::ModelScope => format!("{base}/api/v1/dolphin/models"),
    }
}

/// Builds the ModelScope search body without restricting to LLM-only tags.
pub fn build_studio_modelscope_body(query: &str, limit: usize) -> serde_json::Value {
    json!({
        "PageSize": limit,
        "PageNumber": 1,
        "SortBy": "Default",
        "Target": "",
        "Criterion": [],
        "Name": query.trim(),
    })
}

fn is_selectable_studio_file(path: &str, size_bytes: u64) -> bool {
    if size_bytes < MIN_STUDIO_MODEL_BYTES {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".gguf") && !lower.ends_with(".safetensors") {
        return false;
    }
    let basename = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    !STUDIO_AUX_KEYWORDS.iter().any(|k| basename.contains(k)) && !contains_lora_token(&lower)
}

/// Parses repo file listings into selectable Studio `.gguf` / `.safetensors` candidates.
pub fn parse_studio_repo_files_json(
    mirror: MirrorId,
    json_str: &str,
) -> Result<Vec<(String, u64)>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfStudioTreeEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF tree JSON: {e}")))?;
            Ok(entries
                .into_iter()
                .filter(|e| e.kind == "file" && is_selectable_studio_file(&e.path, e.size))
                .map(|e| (e.path, e.size))
                .collect())
        }
        MirrorId::ModelScope => {
            let resp: MsStudioFilesResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope files JSON: {e}"))
            })?;
            let files = resp.data.map(|d| d.files).unwrap_or_default();
            Ok(files
                .into_iter()
                .filter(|f| f.kind != "tree" && is_selectable_studio_file(&f.path, f.size))
                .map(|f| (f.path, f.size))
                .collect())
        }
    }
}

/// Maps common Chinese keywords and bare family names into high-signal diffusion search queries.
pub fn normalize_studio_search_query(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();

    // Common Traditional & Simplified Chinese intent mappings.
    if trimmed.contains("千問改圖")
        || trimmed.contains("千问改图")
        || trimmed.contains("千問修圖")
        || trimmed.contains("千问修图")
        || trimmed.contains("改圖")
        || trimmed.contains("改图")
        || trimmed.contains("修圖")
        || trimmed.contains("修图")
    {
        return "Qwen-Image-Edit GGUF".to_string();
    }
    if trimmed.contains("千問生圖")
        || trimmed.contains("千问生图")
        || trimmed.contains("千問")
        || trimmed.contains("千问")
        || trimmed.contains("海報")
        || trimmed.contains("海报")
    {
        return "Qwen-Image GGUF".to_string();
    }
    if trimmed.contains("極速") || trimmed.contains("极速") || trimmed.contains("文生圖") || trimmed.contains("文生图") {
        return "FLUX.1-schnell GGUF".to_string();
    }
    if trimmed.contains("輕量") || trimmed.contains("轻量") || trimmed.contains("核顯") || trimmed.contains("核显") {
        return "Z-Image-Turbo GGUF".to_string();
    }
    if trimmed.contains("動漫") || trimmed.contains("动漫") {
        return "animagine sdxl".to_string();
    }
    if lower == "image" || lower == "img" || lower == "t2i" {
        return "FLUX.1-schnell GGUF".to_string();
    }

    // For modular diffusion families, bias toward GGUF repos unless user already specified format.
    let mentions_format = lower.contains("gguf") || lower.contains("safetensors") || lower.contains("fp16");
    let mentions_modular_family = lower.contains("flux") || lower.contains("qwen-image") || lower.contains("qwen_image") || lower.contains("z-image") || lower.contains("z_image");
    if mentions_modular_family && !mentions_format {
        format!("{trimmed} GGUF")
    } else {
        trimmed.to_string()
    }
}

fn rating_rank(r: ExperienceRating) -> u8 {
    match r {
        ExperienceRating::Fast => 4,
        ExperienceRating::Smooth => 3,
        ExperienceRating::UsableSlow => 2,
        ExperienceRating::NvmeStretch => 1,
        ExperienceRating::NotRecommended => 0,
    }
}

fn quant_rank(q: Option<&str>) -> u8 {
    match q.unwrap_or("").to_ascii_uppercase().as_str() {
        "Q4_K_M" => 6,
        "Q4_K_S" | "Q4_0" => 5,
        "Q5_K_M" | "FP8" => 4,
        "Q8_0" | "FP16" => 3,
        "Q6_K" | "BF16" => 2,
        "Q3_K_M" | "Q4_1" => 1,
        _ => 0,
    }
}

/// Scores candidate files from a single repo against local hardware, annotating shared
/// companion auto-pairing status and pinning exactly one `is_best_for_hardware` variant.
pub fn build_scored_studio_repo_results(
    hw: &HardwareSnapshot,
    managed_models_dir: &Path,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    files: Vec<(String, u64)>,
    only_fitting: bool,
) -> Vec<StudioRemoteModelResult> {
    let mut items: Vec<StudioRemoteModelResult> = files
        .into_iter()
        .map(|(filename, size_bytes)| {
            let profile = match_studio_model_profile(&format!("{repo_id}/{filename}"));
            let (auto_pair_mode, companion_count, missing_companion_bytes) =
                companion_pairing_info(managed_models_dir, &profile.family, &filename);
            let fit = estimate_studio_model_fit(hw, size_bytes + missing_companion_bytes.min(size_bytes / 2), profile.role);
            let quant_label = extract_quant_label(&filename);
            StudioRemoteModelResult {
                repo_id: repo_id.to_string(),
                filename,
                size_bytes,
                quant_label,
                downloads,
                mirror,
                family: profile.family,
                role: profile.role,
                fit,
                is_best_for_hardware: false,
                auto_pair_mode,
                missing_companion_bytes,
                companion_count,
            }
        })
        .collect();

    if only_fitting {
        items.retain(|i| {
            matches!(
                i.fit.rating,
                ExperienceRating::Fast | ExperienceRating::Smooth
            )
        });
    }

    if let Some((best_idx, _)) = items.iter().enumerate().max_by(|(_, a), (_, b)| {
        rating_rank(a.fit.rating)
            .cmp(&rating_rank(b.fit.rating))
            .then_with(|| quant_rank(a.quant_label.as_deref()).cmp(&quant_rank(b.quant_label.as_deref())))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
    }) {
        items[best_idx].is_best_for_hardware = true;
    }

    items.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| rating_rank(b.fit.rating).cmp(&rating_rank(a.fit.rating)))
            .then_with(|| quant_rank(b.quant_label.as_deref()).cmp(&quant_rank(a.quant_label.as_deref())))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    items
}

/// Live online search for image/edit diffusion models across HuggingFace / `hf-mirror` / ModelScope.
/// Hardware specs NEVER leave the local machine.
#[allow(clippy::too_many_arguments)]
pub async fn search_remote_studio_models(
    hw: &HardwareSnapshot,
    managed_models_dir: &Path,
    query: &str,
    mirror: MirrorId,
    limit: usize,
    only_fitting: bool,
    hf_token: Option<&str>,
) -> Result<Vec<StudioRemoteModelResult>, AppError> {
    let normalized = normalize_studio_search_query(query);
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("OpenLoka/0.2")
        .pool_max_idle_per_host(6)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let token = hf_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

    let cap = limit.clamp(1, 15);
    let url = build_studio_search_url(mirror, &normalized, cap);
    let req = if mirror == MirrorId::ModelScope {
        client
            .put(&url)
            .json(&build_studio_modelscope_body(&normalized, cap))
    } else {
        let mut r = client.get(&url);
        if let Some(tok) = token {
            r = r.bearer_auth(tok);
        }
        r
    };

    let body = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Studio model search failed: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::Network(format!("Studio model search returned error: {e}")))?
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    let repos = parse_search_repos_json(mirror, &body)?;
    let token_owned = token.map(str::to_string);
    let managed_owned = managed_models_dir.to_path_buf();

    let per_repo: Vec<Vec<StudioRemoteModelResult>> = stream::iter(repos.into_iter().take(cap))
        .map(|(repo_id, downloads)| {
            let client = client.clone();
            let token_owned = token_owned.clone();
            let managed_owned = managed_owned.clone();
            async move {
                let files_url = build_repo_files_url(mirror, &repo_id);
                let mut r = client.get(&files_url);
                if let Some(ref tok) = token_owned {
                    r = r.bearer_auth(tok);
                }
                let Ok(resp) = r.send().await else {
                    return Vec::new();
                };
                if !resp.status().is_success() {
                    return Vec::new();
                }
                let Ok(files_body) = resp.text().await else {
                    return Vec::new();
                };
                let Ok(files) = parse_studio_repo_files_json(mirror, &files_body) else {
                    return Vec::new();
                };
                build_scored_studio_repo_results(
                    hw,
                    &managed_owned,
                    mirror,
                    &repo_id,
                    downloads,
                    files,
                    only_fitting,
                )
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;

    let mut out: Vec<StudioRemoteModelResult> = per_repo.into_iter().flatten().collect();
    out.sort_by(|a, b| {
        b.downloads
            .cmp(&a.downloads)
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    Ok(out)
}
