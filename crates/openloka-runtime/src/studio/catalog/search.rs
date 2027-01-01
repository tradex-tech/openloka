use std::path::Path;
use std::time::Duration;

use futures_util::stream::{self, StreamExt};
use openloka_core::{
    compute_latest_batch_flags, estimate_studio_model_fit, match_studio_model_profile, AppError,
    ExperienceRating, HardwareSnapshot, MirrorId, RemoteSortBy, StudioRemoteModelResult,
};
use serde_json::json;

use crate::hub::search::{
    fetch_repo_files_pages, parse_all_repo_files_json, parse_search_repos_json, RawRepoFile,
};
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

/// Builds the remote search URL for image/edit diffusion models (no hardware info sent outbound).
pub fn build_studio_search_url(
    mirror: MirrorId,
    query: &str,
    limit: usize,
    sort_by: RemoteSortBy,
) -> String {
    let q = encode_path_segment(query.trim());
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let sort_param = match sort_by {
                RemoteSortBy::Recent => "lastModified",
                RemoteSortBy::BestFit | RemoteSortBy::Downloads => "downloads",
            };
            format!(
                "{base}/api/models?search={q}&sort={sort_param}&direction=-1&limit={limit}&full=true"
            )
        }
        MirrorId::ModelScope => format!("{base}/api/v1/dolphin/models"),
    }
}

/// Builds the ModelScope search body without restricting to LLM-only tags.
pub fn build_studio_modelscope_body(
    query: &str,
    limit: usize,
    sort_by: RemoteSortBy,
) -> serde_json::Value {
    let ms_sort = match sort_by {
        RemoteSortBy::Recent => "GmtModified",
        RemoteSortBy::BestFit | RemoteSortBy::Downloads => "Default",
    };
    json!({
        "PageSize": limit,
        "PageNumber": 1,
        "SortBy": ms_sort,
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

/// Parses repo file listings into selectable Studio `.gguf` / `.safetensors` candidates
/// preserving normalized timestamps and commit summaries.
pub fn parse_studio_repo_files_json(
    mirror: MirrorId,
    json_str: &str,
) -> Result<Vec<RawRepoFile>, AppError> {
    Ok(parse_all_repo_files_json(mirror, json_str)?
        .into_iter()
        .filter(|f| is_selectable_studio_file(&f.filename, f.size_bytes))
        .collect())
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
/// companion auto-pairing status, variant freshness, and pinning `is_best_for_hardware`.
#[allow(clippy::too_many_arguments)]
pub fn build_scored_studio_repo_results(
    hw: &HardwareSnapshot,
    managed_models_dir: &Path,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    repo_updated_at_ms: Option<i64>,
    files: Vec<RawRepoFile>,
    only_fitting: bool,
) -> Vec<StudioRemoteModelResult> {
    let max_variant_ts = files.iter().filter_map(|f| f.updated_at_ms).max();
    let effective_repo_ts = match (repo_updated_at_ms, max_variant_ts) {
        (Some(r), Some(v)) => Some(r.max(v)),
        (Some(r), None) => Some(r),
        (None, Some(v)) => Some(v),
        (None, None) => None,
    };
    let variant_timestamps: Vec<Option<i64>> = files.iter().map(|f| f.updated_at_ms).collect();
    let latest_flags = compute_latest_batch_flags(&variant_timestamps);

    let mut items: Vec<StudioRemoteModelResult> = files
        .into_iter()
        .zip(latest_flags)
        .map(|(f, is_latest_update)| {
            let profile = match_studio_model_profile(&format!("{repo_id}/{}", f.filename));
            let (auto_pair_mode, companion_count, missing_companion_bytes) =
                companion_pairing_info(managed_models_dir, &profile.family, &f.filename);
            let fit = estimate_studio_model_fit(
                hw,
                f.size_bytes + missing_companion_bytes.min(f.size_bytes / 2),
                profile.role,
            );
            let quant_label = extract_quant_label(&f.filename);
            StudioRemoteModelResult {
                repo_id: repo_id.to_string(),
                filename: f.filename,
                size_bytes: f.size_bytes,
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
                repo_updated_at_ms: effective_repo_ts,
                updated_at_ms: f.updated_at_ms,
                update_summary: f.update_summary,
                is_latest_update,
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
            .then_with(|| {
                quant_rank(a.quant_label.as_deref()).cmp(&quant_rank(b.quant_label.as_deref()))
            })
            .then_with(|| a.is_latest_update.cmp(&b.is_latest_update))
            .then_with(|| a.updated_at_ms.unwrap_or(0).cmp(&b.updated_at_ms.unwrap_or(0)))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
    }) {
        items[best_idx].is_best_for_hardware = true;
    }

    items.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| rating_rank(b.fit.rating).cmp(&rating_rank(a.fit.rating)))
            .then_with(|| b.is_latest_update.cmp(&a.is_latest_update))
            .then_with(|| b.updated_at_ms.unwrap_or(0).cmp(&a.updated_at_ms.unwrap_or(0)))
            .then_with(|| {
                quant_rank(b.quant_label.as_deref()).cmp(&quant_rank(a.quant_label.as_deref()))
            })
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
    sort_by: RemoteSortBy,
    hf_token: Option<&str>,
) -> Result<Vec<StudioRemoteModelResult>, AppError> {
    let normalized = normalize_studio_search_query(query);
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let ua = crate::paths::AppPaths::global()
        .brand()
        .http_user_agent(env!("CARGO_PKG_VERSION"));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(ua)
        .pool_max_idle_per_host(6)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let token = hf_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

    let cap = limit.clamp(1, 15);
    let url = build_studio_search_url(mirror, &normalized, cap, sort_by);
    let req = if mirror == MirrorId::ModelScope {
        client
            .put(&url)
            .json(&build_studio_modelscope_body(&normalized, cap, sort_by))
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
        .map(|repo| {
            let client = client.clone();
            let token_owned = token_owned.clone();
            let managed_owned = managed_owned.clone();
            async move {
                let Ok(pages) = fetch_repo_files_pages(
                    &client,
                    mirror,
                    &repo.repo_id,
                    token_owned.as_deref(),
                )
                .await
                else {
                    return Vec::new();
                };
                let mut files = Vec::new();
                for page_body in &pages {
                    let Ok(page_files) = parse_studio_repo_files_json(mirror, page_body) else {
                        return Vec::new();
                    };
                    files.extend(page_files);
                }
                build_scored_studio_repo_results(
                    hw,
                    &managed_owned,
                    mirror,
                    &repo.repo_id,
                    repo.downloads,
                    repo.updated_at_ms,
                    files,
                    only_fitting,
                )
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;

    let mut out: Vec<StudioRemoteModelResult> = per_repo.into_iter().flatten().collect();
    out.sort_by(|a, b| match sort_by {
        RemoteSortBy::Recent => b
            .repo_updated_at_ms
            .unwrap_or(0)
            .cmp(&a.repo_updated_at_ms.unwrap_or(0))
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| rating_rank(b.fit.rating).cmp(&rating_rank(a.fit.rating)))
            .then_with(|| b.downloads.cmp(&a.downloads)),
        RemoteSortBy::Downloads => b
            .downloads
            .cmp(&a.downloads)
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes)),
        RemoteSortBy::BestFit => rating_rank(b.fit.rating)
            .cmp(&rating_rank(a.fit.rating))
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| b.downloads.cmp(&a.downloads))
            .then_with(|| {
                b.repo_updated_at_ms
                    .unwrap_or(0)
                    .cmp(&a.repo_updated_at_ms.unwrap_or(0))
            }),
    });
    Ok(out)
}
