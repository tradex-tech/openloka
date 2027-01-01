use std::collections::BTreeMap;

use futures_util::stream::{self, StreamExt};
use openloka_core::fit::{estimate_remote_fit, pick_best_quant_for_repo};
use openloka_core::quant::extract_quant_label;
use openloka_core::{
    compute_latest_batch_flags, normalize_commit_summary, normalize_unix_timestamp_ms,
    parse_iso8601_to_unix_ms, AppError, HardwareSnapshot, MirrorId, QuantQualityTier,
    RemoteFitFilter, RemoteModelResult, RemoteSortBy,
};
use serde::Deserialize;

use crate::hub::{encode_path_segment, mirror_base_url, parse_shard_info};

const MAX_REPO_TREE_PAGES: usize = 5;

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub query: String,
    pub mirror: MirrorId,
    pub limit: usize,
    pub fit_filter: RemoteFitFilter,
    pub hide_degraded: bool,
    pub sort_by: RemoteSortBy,
    pub hf_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchedRepo {
    pub repo_id: String,
    pub downloads: u64,
    pub updated_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawRepoFile {
    pub filename: String,
    pub size_bytes: u64,
    pub updated_at_ms: Option<i64>,
    pub update_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedRepoFile {
    pub filename: String,
    pub size_bytes: u64,
    pub shard_count: u32,
    pub updated_at_ms: Option<i64>,
    pub update_summary: Option<String>,
}

/// Builds the search API URL for the selected mirror.
/// NEVER includes any hardware specs in outbound requests.
pub fn build_search_url(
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
                "{base}/api/models?search={q}&filter=gguf&sort={sort_param}&direction=-1&limit={limit}&full=true"
            )
        }
        MirrorId::ModelScope => format!("{base}/api/v1/dolphin/models"),
    }
}

/// Builds the JSON request body for ModelScope's Dolphin search endpoint (`PUT /api/v1/dolphin/models`).
/// NEVER includes any hardware specs.
pub fn build_modelscope_search_body(
    query: &str,
    limit: usize,
    sort_by: RemoteSortBy,
) -> serde_json::Value {
    let ms_sort = match sort_by {
        RemoteSortBy::Recent => "GmtModified",
        RemoteSortBy::BestFit | RemoteSortBy::Downloads => "Default",
    };
    serde_json::json!({
        "PageSize": limit,
        "PageNumber": 1,
        "SortBy": ms_sort,
        "Target": "",
        "Criterion": [{
            "category": "libraries",
            "predicate": "contains",
            "values": ["gguf"],
        }],
        "Name": query.trim(),
    })
}

/// Builds the per-repo file listing API URL for the selected mirror, requesting per-file
/// commit metadata (`expand=true`) where supported.
pub fn build_repo_files_url(mirror: MirrorId, repo_id: &str) -> String {
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!("{base}/api/models/{repo_id}/tree/main?recursive=true&expand=true&limit=100")
        }
        MirrorId::ModelScope => {
            format!("{base}/api/v1/models/{repo_id}/repo/files?Revision=master&Recursive=True")
        }
    }
}

fn build_repo_files_unexpanded_url(mirror: MirrorId, repo_id: &str) -> String {
    let base = mirror_base_url(mirror);
    format!("{base}/api/models/{repo_id}/tree/main?recursive=true")
}

/// Extracts and mirror-normalizes a `rel="next"` pagination URL from an HTTP `Link` header.
/// Guarantees the returned URL stays pinned to `mirror_base_url(mirror)` (rewriting upstream
/// `https://huggingface.co` links when browsing through `hf-mirror.com`).
pub fn extract_next_page_url(link_header: &str, mirror: MirrorId) -> Option<String> {
    let expected_base = mirror_base_url(mirror);
    for part in link_header.split(',') {
        let segments: Vec<&str> = part.split(';').map(str::trim).collect();
        let is_next = segments
            .iter()
            .skip(1)
            .any(|s| s.eq_ignore_ascii_case("rel=\"next\"") || s.eq_ignore_ascii_case("rel=next"));
        if !is_next {
            continue;
        }
        let raw_url = segments
            .first()?
            .strip_prefix('<')?
            .strip_suffix('>')?
            .trim();
        let normalized = if mirror == MirrorId::HfMirror {
            if let Some(rest) = raw_url.strip_prefix("https://huggingface.co") {
                format!("{expected_base}{rest}")
            } else {
                raw_url.to_string()
            }
        } else {
            raw_url.to_string()
        };
        if normalized.starts_with(expected_base) {
            return Some(normalized);
        }
    }
    None
}

/// Fetches all tree listing pages (up to [`MAX_REPO_TREE_PAGES`]) for a repository,
/// gracefully falling back to unexpanded `/tree/main?recursive=true` if a mirror proxy
/// rejects `expand=true` with HTTP 400.
pub async fn fetch_repo_files_pages(
    client: &reqwest::Client,
    mirror: MirrorId,
    repo_id: &str,
    token: Option<&str>,
) -> Result<Vec<String>, AppError> {
    let mut pages = Vec::new();
    let mut next_url = Some(build_repo_files_url(mirror, repo_id));
    let mut page_idx = 0usize;

    while let Some(url) = next_url.take() {
        if page_idx >= MAX_REPO_TREE_PAGES {
            break;
        }
        let mut req = client.get(&url);
        if let Some(tok) = token {
            req = req.bearer_auth(tok);
        }
        let mut resp = req
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Repo files request failed: {e}")))?;

        if page_idx == 0
            && resp.status() == reqwest::StatusCode::BAD_REQUEST
            && matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror)
        {
            let fallback_url = build_repo_files_unexpanded_url(mirror, repo_id);
            let mut fb_req = client.get(&fallback_url);
            if let Some(tok) = token {
                fb_req = fb_req.bearer_auth(tok);
            }
            resp = fb_req
                .send()
                .await
                .map_err(|e| AppError::Network(format!("Repo files fallback failed: {e}")))?;
        }

        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "Repo files returned HTTP {}",
                resp.status()
            )));
        }

        if matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror) {
            next_url = resp
                .headers()
                .get(reqwest::header::LINK)
                .and_then(|v| v.to_str().ok())
                .and_then(|h| extract_next_page_url(h, mirror));
        }

        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Network(e.to_string()))?;
        pages.push(body);
        page_idx += 1;
    }

    Ok(pages)
}

fn contains_token_any(text: &str, tokens: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    for &token in tokens {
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

fn contains_versioned_token_any(text: &str, tokens: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for &token in tokens {
        for (idx, _) in lower.match_indices(token) {
            let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
            if !before_ok {
                continue;
            }
            let mut end = idx + token.len();
            if end < bytes.len() && bytes[end] == b'v' {
                let mut v_end = end + 1;
                let mut saw_digit = false;
                while v_end < bytes.len() && bytes[v_end].is_ascii_digit() {
                    saw_digit = true;
                    v_end += 1;
                }
                if saw_digit {
                    end = v_end;
                }
            } else {
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
            }
            let after_ok = end >= bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if after_ok {
                return true;
            }
        }
    }
    false
}

/// Returns true if a GGUF path is a non-standalone auxiliary file (LoRA adapter,
/// speculative-decoding drafter like `dflash` / `dflash2` / `draft` / `eagle` / `medusa`,
/// `mtp` head, `engram` table, weight `patch`, or `DenseOnly` stub).
pub fn contains_auxiliary_token(path: &str) -> bool {
    contains_token_any(
        path,
        &[
            "lora",
            "loras",
            "adapter",
            "engram",
            "patch",
            "patches",
            "denseonly",
            "dense_only",
            "dense-only",
        ],
    ) || contains_versioned_token_any(path, &["dflash", "mtp", "draft", "eagle", "medusa"])
}

fn is_auxiliary_drafter_repo(repo_id: &str) -> bool {
    contains_versioned_token_any(repo_id, &["dflash", "mtp", "eagle", "medusa"])
}

fn is_selectable_gguf(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return false;
    }
    if contains_auxiliary_token(&lower) {
        return false;
    }
    let basename = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    !(basename.contains("mmproj")
        || basename.contains("imatrix")
        || basename.contains("projector")
        || basename.contains("clip-model")
        || basename.contains("clip_model")
        || basename.starts_with("vocab-")
        || basename.starts_with("vocab_"))
}

/// Returns true if a repo ID or filename clearly belongs to an image/video diffusion
/// model rather than a text LLM, keeping `LLM -> Discover` focused.
pub fn is_likely_diffusion_model(repo_id: &str, filename: &str) -> bool {
    let combined = format!("{repo_id}/{filename}").to_ascii_lowercase();
    const DIFFUSION_MARKERS: &[&str] = &[
        "flux1-",
        "flux.1",
        "flux-",
        "qwen-image",
        "qwen_image",
        "z-image",
        "z_image",
        "sdxl",
        "sd_xl",
        "stable-diffusion",
        "sd3.5",
        "wan2.",
        "wan-2",
        "ltx-video",
        "hunyuanvideo",
        "kontext",
        "chroma-",
        "hidream",
    ];
    DIFFUSION_MARKERS.iter().any(|m| combined.contains(m))
}

#[derive(Debug, Deserialize)]
struct HfModelEntry {
    id: String,
    #[serde(default)]
    downloads: u64,
    #[serde(rename = "lastModified", default)]
    last_modified: Option<String>,
    #[serde(rename = "createdAt", default)]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HfLfsInfo {
    #[serde(default)]
    oid: String,
}

#[derive(Debug, Deserialize)]
struct HfLastCommit {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HfTreeEntry {
    #[serde(rename = "type", default)]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    lfs: Option<HfLfsInfo>,
    #[serde(rename = "lastCommit", default)]
    last_commit: Option<HfLastCommit>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeSearchResp {
    #[serde(rename = "Data")]
    data: Option<ModelScopeData>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeData {
    #[serde(rename = "Model")]
    model: Option<ModelScopeModelContainer>,
    #[serde(rename = "Models", default)]
    models: Vec<ModelScopeModel>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeModelContainer {
    #[serde(rename = "Models", default)]
    models: Vec<ModelScopeModel>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeModel {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Downloads", default)]
    downloads: u64,
    #[serde(rename = "LastUpdatedTime", default)]
    last_updated_time: Option<i64>,
    #[serde(rename = "CreatedTime", default)]
    created_time: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFilesResp {
    #[serde(rename = "Data")]
    data: Option<ModelScopeFilesData>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFilesData {
    #[serde(rename = "Files", default)]
    files: Vec<ModelScopeFile>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFile {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Size", default)]
    size: u64,
    #[serde(rename = "Type", default)]
    kind: String,
    #[serde(rename = "CommittedDate", default)]
    committed_date: Option<i64>,
    #[serde(rename = "CommitMessage", default)]
    commit_message: Option<String>,
}

/// Parses search results JSON for any supported mirror into [`SearchedRepo`] entries.
pub fn parse_search_repos_json(
    mirror: MirrorId,
    json_str: &str,
) -> Result<Vec<SearchedRepo>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfModelEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF search JSON: {e}")))?;
            Ok(entries
                .into_iter()
                .map(|e| {
                    let updated_at_ms = e
                        .last_modified
                        .as_deref()
                        .and_then(parse_iso8601_to_unix_ms)
                        .or_else(|| e.created_at.as_deref().and_then(parse_iso8601_to_unix_ms));
                    SearchedRepo {
                        repo_id: e.id,
                        downloads: e.downloads,
                        updated_at_ms,
                    }
                })
                .collect())
        }
        MirrorId::ModelScope => {
            let resp: ModelScopeSearchResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope search JSON: {e}"))
            })?;
            let models = resp
                .data
                .map(|d| d.model.map(|m| m.models).unwrap_or(d.models))
                .unwrap_or_default();
            Ok(models
                .into_iter()
                .filter(|m| !m.path.is_empty() && !m.name.is_empty())
                .map(|m| {
                    let updated_at_ms = m
                        .last_updated_time
                        .and_then(normalize_unix_timestamp_ms)
                        .or_else(|| m.created_time.and_then(normalize_unix_timestamp_ms));
                    SearchedRepo {
                        repo_id: format!("{}/{}", m.path, m.name),
                        downloads: m.downloads,
                        updated_at_ms,
                    }
                })
                .collect())
        }
    }
}

/// Parses all non-directory files from a single repo tree page JSON, normalizing timestamps
/// and release/commit summaries across HuggingFace, `hf-mirror`, and ModelScope.
pub fn parse_all_repo_files_json(
    mirror: MirrorId,
    json_str: &str,
) -> Result<Vec<RawRepoFile>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfTreeEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF tree JSON: {e}")))?;
            Ok(entries
                .into_iter()
                .filter(|e| e.kind == "file")
                .map(|e| {
                    let updated_at_ms = e
                        .last_commit
                        .as_ref()
                        .and_then(|c| c.date.as_deref())
                        .and_then(parse_iso8601_to_unix_ms);
                    let update_summary = e
                        .last_commit
                        .as_ref()
                        .and_then(|c| c.title.as_deref())
                        .and_then(normalize_commit_summary);
                    RawRepoFile {
                        filename: e.path,
                        size_bytes: e.size,
                        updated_at_ms,
                        update_summary,
                    }
                })
                .collect())
        }
        MirrorId::ModelScope => {
            let resp: ModelScopeFilesResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope files JSON: {e}"))
            })?;
            let files = resp.data.map(|d| d.files).unwrap_or_default();
            Ok(files
                .into_iter()
                .filter(|f| f.kind != "tree")
                .map(|f| RawRepoFile {
                    filename: f.path,
                    size_bytes: f.size,
                    updated_at_ms: f.committed_date.and_then(normalize_unix_timestamp_ms),
                    update_summary: f.commit_message.as_deref().and_then(normalize_commit_summary),
                })
                .collect())
        }
    }
}

/// Parses repo file list JSON into selectable standalone LLM `.gguf` raw file entries.
pub fn parse_repo_files_json(mirror: MirrorId, json_str: &str) -> Result<Vec<RawRepoFile>, AppError> {
    Ok(parse_all_repo_files_json(mirror, json_str)?
        .into_iter()
        .filter(|f| is_selectable_gguf(&f.filename))
        .collect())
}

const MIN_STANDALONE_LLM_GGUF_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB

struct ShardGroupAcc {
    first_name: Option<String>,
    total_bytes: u64,
    shard_count: u32,
    found_count: u32,
    updated_at_ms: Option<i64>,
    update_summary: Option<String>,
}

/// Groups multi-shard GGUF files (`*-00001-of-0000N.gguf`) by prefix, summing byte sizes
/// and propagating the latest commit timestamp/summary across shards.
/// Drops incomplete shard sets where fewer than `N` shards are present.
pub fn group_sharded_files(files: Vec<RawRepoFile>) -> Vec<GroupedRepoFile> {
    let mut grouped: BTreeMap<String, ShardGroupAcc> = BTreeMap::new();
    let mut singles = Vec::new();

    for f in files {
        if !f.filename.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        if let Some((prefix, idx, total)) = parse_shard_info(&f.filename) {
            let entry = grouped
                .entry(prefix.to_string())
                .or_insert_with(|| ShardGroupAcc {
                    first_name: None,
                    total_bytes: 0,
                    shard_count: total,
                    found_count: 0,
                    updated_at_ms: None,
                    update_summary: None,
                });
            entry.total_bytes = entry.total_bytes.saturating_add(f.size_bytes);
            entry.shard_count = entry.shard_count.max(total);
            entry.found_count = entry.found_count.saturating_add(1);
            if idx == 1 || entry.first_name.is_none() {
                entry.first_name = Some(f.filename);
            }
            match (entry.updated_at_ms, f.updated_at_ms) {
                (None, Some(ts)) => {
                    entry.updated_at_ms = Some(ts);
                    if f.update_summary.is_some() {
                        entry.update_summary = f.update_summary;
                    }
                }
                (Some(cur), Some(ts)) if ts > cur => {
                    entry.updated_at_ms = Some(ts);
                    if f.update_summary.is_some() {
                        entry.update_summary = f.update_summary;
                    }
                }
                _ => {
                    if entry.update_summary.is_none() && f.update_summary.is_some() {
                        entry.update_summary = f.update_summary;
                    }
                }
            }
        } else {
            singles.push(GroupedRepoFile {
                filename: f.filename,
                size_bytes: f.size_bytes,
                shard_count: 1,
                updated_at_ms: f.updated_at_ms,
                update_summary: f.update_summary,
            });
        }
    }

    for (_, acc) in grouped {
        if acc.found_count >= acc.shard_count {
            if let Some(name) = acc.first_name {
                singles.push(GroupedRepoFile {
                    filename: name,
                    size_bytes: acc.total_bytes,
                    shard_count: acc.shard_count,
                    updated_at_ms: acc.updated_at_ms,
                    update_summary: acc.update_summary,
                });
            }
        }
    }
    singles
}

/// Extracts `(repo_file_risk, expected_sha256_by_filename)` from a mirror tree JSON.
pub fn parse_repo_security_metadata(
    mirror: MirrorId,
    json_str: &str,
) -> (
    openloka_core::security::RepoFileRisk,
    std::collections::HashMap<String, String>,
) {
    let mut repo_file_risk = openloka_core::security::RepoFileRisk::Clean;
    let mut hashes = std::collections::HashMap::new();
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            if let Ok(entries) = serde_json::from_str::<Vec<HfTreeEntry>>(json_str) {
                for e in entries {
                    if e.kind == "file" {
                        repo_file_risk = repo_file_risk.merge(
                            openloka_core::security::classify_repo_filename(&e.path),
                        );
                        if let Some(oid) = e
                            .lfs
                            .map(|l| l.oid.trim().to_ascii_lowercase())
                            .filter(|s| s.len() == 64)
                        {
                            hashes.insert(e.path, oid);
                        }
                    }
                }
            }
        }
        MirrorId::ModelScope => {
            if let Ok(resp) = serde_json::from_str::<ModelScopeFilesResp>(json_str) {
                if let Some(files) = resp.data.map(|d| d.files) {
                    for f in files {
                        if f.kind != "tree" {
                            repo_file_risk = repo_file_risk.merge(
                                openloka_core::security::classify_repo_filename(&f.path),
                            );
                        }
                    }
                }
            }
        }
    }
    (repo_file_risk, hashes)
}

/// Builds locally scored `RemoteModelResult` list for a single repo, pins best quant, applies filters.
pub fn build_scored_repo_results(
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    raw_files: Vec<RawRepoFile>,
    only_fitting: bool,
    hide_degraded: bool,
) -> Vec<RemoteModelResult> {
    build_scored_repo_results_with_security(
        hw,
        mirror,
        repo_id,
        downloads,
        raw_files,
        only_fitting,
        hide_degraded,
        openloka_core::security::RepoFileRisk::Clean,
        &std::collections::HashMap::new(),
        None,
    )
}

/// Security-aware variant attaching official Git LFS SHA-256, `SecurityAuditReport`,
/// and repository/variant freshness metadata.
#[allow(clippy::too_many_arguments)]
pub fn build_scored_repo_results_with_security(
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    raw_files: Vec<RawRepoFile>,
    only_fitting: bool,
    hide_degraded: bool,
    repo_file_risk: openloka_core::security::RepoFileRisk,
    sha256_map: &std::collections::HashMap<String, String>,
    store: Option<&crate::store::Store>,
) -> Vec<RemoteModelResult> {
    build_scored_repo_results_full(
        hw,
        mirror,
        repo_id,
        downloads,
        None,
        raw_files,
        if only_fitting {
            RemoteFitFilter::FastSmooth
        } else {
            RemoteFitFilter::All
        },
        hide_degraded,
        repo_file_risk,
        sha256_map,
        store,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_scored_repo_results_full(
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    repo_updated_at_ms: Option<i64>,
    raw_files: Vec<RawRepoFile>,
    fit_filter: RemoteFitFilter,
    hide_degraded: bool,
    repo_file_risk: openloka_core::security::RepoFileRisk,
    sha256_map: &std::collections::HashMap<String, String>,
    store: Option<&crate::store::Store>,
) -> Vec<RemoteModelResult> {
    let grouped: Vec<GroupedRepoFile> = group_sharded_files(raw_files)
        .into_iter()
        .filter(|g| {
            g.size_bytes >= MIN_STANDALONE_LLM_GGUF_BYTES
                && !is_likely_diffusion_model(repo_id, &g.filename)
        })
        .collect();

    let max_variant_ts = grouped.iter().filter_map(|g| g.updated_at_ms).max();
    let effective_repo_ts = match (repo_updated_at_ms, max_variant_ts) {
        (Some(r), Some(v)) => Some(r.max(v)),
        (Some(r), None) => Some(r),
        (None, Some(v)) => Some(v),
        (None, None) => None,
    };

    let variant_timestamps: Vec<Option<i64>> = grouped.iter().map(|g| g.updated_at_ms).collect();
    let latest_flags = compute_latest_batch_flags(&variant_timestamps);

    let mut items: Vec<RemoteModelResult> = grouped
        .into_iter()
        .zip(latest_flags)
        .map(|(g, is_latest_update)| {
            let fit = estimate_remote_fit(hw, &g.filename, g.size_bytes);
            let quant_label = extract_quant_label(&g.filename, None);
            let expected_sha256 = (g.shard_count <= 1)
                .then(|| sha256_map.get(&g.filename).cloned())
                .flatten();
            let security = crate::hub::security::SecurityGate::evaluate_remote(
                store,
                repo_id,
                downloads,
                repo_file_risk,
                expected_sha256.clone(),
            );
            let traits = openloka_core::detect_model_traits(&[repo_id, &g.filename]);
            RemoteModelResult {
                repo_id: repo_id.to_string(),
                filename: g.filename,
                size_bytes: g.size_bytes,
                shard_count: g.shard_count,
                quant_label,
                quant_quality_tier: fit.quant_tier,
                downloads,
                mirror,
                fit,
                is_best_for_hardware: false,
                expected_sha256,
                security: Some(security),
                traits,
                repo_updated_at_ms: effective_repo_ts,
                updated_at_ms: g.updated_at_ms,
                update_summary: g.update_summary,
                is_latest_update,
            }
        })
        .collect();

    pick_best_quant_for_repo(hw, &mut items);

    items.retain(|item| {
        if hide_degraded && item.fit.quant_tier == QuantQualityTier::DegradedWarning {
            return false;
        }
        fit_filter.matches(item.fit.rating)
    });

    items.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score))
            .then_with(|| b.is_latest_update.cmp(&a.is_latest_update))
            .then_with(|| b.updated_at_ms.unwrap_or(0).cmp(&a.updated_at_ms.unwrap_or(0)))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    items
}

/// Live fit-aware remote search across HuggingFace / `hf-mirror` / ModelScope.
/// Hardware specs NEVER leave the local machine.
pub async fn search_remote_models(
    hw: &HardwareSnapshot,
    opts: &SearchOptions,
) -> Result<Vec<RemoteModelResult>, AppError> {
    search_remote_models_with_store(hw, opts, None).await
}

/// Live fit-aware remote search evaluating publisher trust directly against `store`
/// (custom trusted publishers & Option A policy).
pub async fn search_remote_models_with_store(
    hw: &HardwareSnapshot,
    opts: &SearchOptions,
    store: Option<&crate::store::Store>,
) -> Result<Vec<RemoteModelResult>, AppError> {
    crate::extensions::ensure_outbound_network_allowed("hub_search")?;
    let ua = crate::paths::AppPaths::global()
        .brand()
        .http_user_agent(env!("CARGO_PKG_VERSION"));
    let client = reqwest::Client::builder()
        .user_agent(ua)
        .pool_max_idle_per_host(6)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let token = opts
        .hf_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(opts.mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

    let limit = opts.limit.clamp(1, 20);
    let search_url = build_search_url(opts.mirror, &opts.query, limit, opts.sort_by);
    let search_req = if opts.mirror == MirrorId::ModelScope {
        client
            .put(&search_url)
            .json(&build_modelscope_search_body(&opts.query, limit, opts.sort_by))
    } else {
        let mut req = client.get(&search_url);
        if let Some(tok) = token {
            req = req.bearer_auth(tok);
        }
        req
    };
    let body = search_req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Search request failed: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::Network(format!("Search returned error: {e}")))?
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    let repos = parse_search_repos_json(opts.mirror, &body)?;
    let mirror = opts.mirror;
    let fit_filter = opts.fit_filter;
    let hide_degraded = opts.hide_degraded;
    let sort_by = opts.sort_by;
    let token_owned = token.map(str::to_string);
    let store_owned = store.cloned();

    let per_repo: Vec<Vec<RemoteModelResult>> = stream::iter(
        repos
            .into_iter()
            .filter(|r| {
                !is_likely_diffusion_model(&r.repo_id, "") && !is_auxiliary_drafter_repo(&r.repo_id)
            })
            .take(limit),
    )
        .map(|repo| {
            let client = client.clone();
            let token_owned = token_owned.clone();
            let store_owned = store_owned.clone();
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
                let mut raw_files = Vec::new();
                let mut repo_file_risk = openloka_core::security::RepoFileRisk::Clean;
                let mut sha_map = std::collections::HashMap::new();
                for page_body in &pages {
                    let Ok(page_files) = parse_repo_files_json(mirror, page_body) else {
                        return Vec::new();
                    };
                    raw_files.extend(page_files);
                    let (page_risk, page_shas) = parse_repo_security_metadata(mirror, page_body);
                    repo_file_risk = repo_file_risk.merge(page_risk);
                    sha_map.extend(page_shas);
                }
                build_scored_repo_results_full(
                    hw,
                    mirror,
                    &repo.repo_id,
                    repo.downloads,
                    repo.updated_at_ms,
                    raw_files,
                    fit_filter,
                    hide_degraded,
                    repo_file_risk,
                    &sha_map,
                    store_owned.as_ref(),
                )
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;

    let mut results: Vec<RemoteModelResult> = per_repo.into_iter().flatten().collect();

    results.sort_by(|a, b| match sort_by {
        RemoteSortBy::Recent => b
            .repo_updated_at_ms
            .unwrap_or(0)
            .cmp(&a.repo_updated_at_ms.unwrap_or(0))
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score))
            .then_with(|| b.downloads.cmp(&a.downloads)),
        RemoteSortBy::Downloads => b
            .downloads
            .cmp(&a.downloads)
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score)),
        RemoteSortBy::BestFit => b
            .is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score))
            .then_with(|| b.downloads.cmp(&a.downloads))
            .then_with(|| {
                b.repo_updated_at_ms
                    .unwrap_or(0)
                    .cmp(&a.repo_updated_at_ms.unwrap_or(0))
            }),
    });
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloka_core::planner::GIB;
    use openloka_core::{BackendKind, ExperienceRating, GpuAdapter};

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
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

    #[test]
    fn builds_clean_urls_for_all_three_mirrors_without_hw_info() {
        let hf = build_search_url(MirrorId::HuggingFace, "qwen 3", 10, RemoteSortBy::BestFit);
        let hf_recent =
            build_search_url(MirrorId::HuggingFace, "qwen 4", 10, RemoteSortBy::Recent);
        let hfm = build_search_url(MirrorId::HfMirror, "qwen 3", 10, RemoteSortBy::Downloads);
        let ms = build_search_url(MirrorId::ModelScope, "qwen 3", 10, RemoteSortBy::BestFit);

        assert!(hf.starts_with("https://huggingface.co/api/models?"));
        assert!(hf.contains("sort=downloads") && hf.contains("full=true"));
        assert!(hf_recent.contains("sort=lastModified") && hf_recent.contains("full=true"));
        assert!(hfm.starts_with("https://hf-mirror.com/api/models?"));
        assert_eq!(ms, "https://modelscope.cn/api/v1/dolphin/models");
        let ms_body = build_modelscope_search_body("qwen 3", 10, RemoteSortBy::BestFit).to_string();
        let ms_recent_body =
            build_modelscope_search_body("qwen 4", 10, RemoteSortBy::Recent).to_string();
        assert!(ms_recent_body.contains("\"SortBy\":\"GmtModified\""));
        for payload in [&hf, &hf_recent, &hfm, &ms, &ms_body, &ms_recent_body] {
            assert!(!payload.contains("vram"));
            assert!(!payload.contains("ram"));
            assert!(!payload.contains("gpu"));
        }
    }

    #[test]
    fn groups_shards_scores_pins_best_and_filters() {
        let hw = sample_hw();
        let raw = vec![
            RawRepoFile {
                filename: "Qwen3-14B-Q2_K.gguf".to_string(),
                size_bytes: 5_500_000_000,
                ..Default::default()
            },
            RawRepoFile {
                filename: "Qwen3-14B-UD-Q4_K_M.gguf".to_string(),
                size_bytes: 9_200_000_000,
                ..Default::default()
            },
            RawRepoFile {
                filename: "Qwen3-70B-Q4_K_M-00001-of-00002.gguf".to_string(),
                size_bytes: 21_000_000_000,
                ..Default::default()
            },
            RawRepoFile {
                filename: "Qwen3-70B-Q4_K_M-00002-of-00002.gguf".to_string(),
                size_bytes: 21_000_000_000,
                ..Default::default()
            },
        ];

        // Unfiltered: shard group summed to 42 GB (shard_count = 2)
        let all = build_scored_repo_results(&hw, MirrorId::HuggingFace, "org/repo", 500, raw.clone(), false, false);
        assert_eq!(all.len(), 3);
        assert!(all[0].is_best_for_hardware);
        assert_eq!(all[0].filename, "Qwen3-14B-UD-Q4_K_M.gguf");
        let sharded = all.iter().find(|r| r.shard_count == 2).unwrap();
        assert_eq!(sharded.size_bytes, 42_000_000_000);
        assert_eq!(sharded.fit.rating, ExperienceRating::NotRecommended);

        // Filtered: only fitting + hide degraded
        let filtered = build_scored_repo_results(&hw, MirrorId::HuggingFace, "org/repo", 500, raw, true, true);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].filename, "Qwen3-14B-UD-Q4_K_M.gguf");
    }

    #[test]
    fn parses_hf_and_modelscope_json_with_freshness_and_pagination_links() {
        let hf_repos = parse_search_repos_json(
            MirrorId::HuggingFace,
            r#"[{"id":"unsloth/Qwen4-35B-A3B-GGUF","downloads":1234,"lastModified":"2026-12-29T06:20:50.000Z"}]"#,
        )
        .unwrap();
        assert_eq!(
            hf_repos,
            vec![SearchedRepo {
                repo_id: "unsloth/Qwen4-35B-A3B-GGUF".to_string(),
                downloads: 1234,
                updated_at_ms: parse_iso8601_to_unix_ms("2026-12-29T06:20:50.000Z"),
            }]
        );

        let hf_files = parse_repo_files_json(
            MirrorId::HfMirror,
            r#"[
                {"type":"file","path":"UD-Q3_K_XL/Qwen4-35B-A3B-UD-Q3_K_XL.gguf","size":16000000000,"lastCommit":{"title":"Unsloth Dynamic v3.5","date":"2026-12-28T14:18:33.000Z"}},
                {"type":"file","path":"UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M.gguf","size":21000000000,"lastCommit":{"title":"Official Qwen4 MTP update","date":"2026-12-07T14:04:57.000Z"}},
                {"type":"file","path":"mmproj-BF16.gguf","size":900},
                {"type":"file","path":"Qwen2.5-VL-7B-mmproj-f16.gguf","size":1200},
                {"type":"file","path":"imatrix.gguf","size":200},
                {"type":"file","path":"vocab-llama.gguf","size":150},
                {"type":"file","path":"README.md","size":100}
            ]"#,
        )
        .unwrap();
        assert_eq!(hf_files.len(), 2);
        assert_eq!(hf_files[0].filename, "UD-Q3_K_XL/Qwen4-35B-A3B-UD-Q3_K_XL.gguf");
        assert_eq!(
            hf_files[0].update_summary.as_deref(),
            Some("Unsloth Dynamic v3.5")
        );
        assert_eq!(
            hf_files[0].updated_at_ms,
            parse_iso8601_to_unix_ms("2026-12-28T14:18:33.000Z")
        );
        assert!(
            build_repo_files_url(MirrorId::HuggingFace, "unsloth/Qwen3-8B-GGUF")
                .contains("recursive=true&expand=true")
        );

        // Verify mixed-batch scoring flags Dec 28 build as is_latest_update and leaves Dec 7 false
        let hw = sample_hw();
        let scored = build_scored_repo_results_full(
            &hw,
            MirrorId::HfMirror,
            "unsloth/Qwen4-35B-A3B-GGUF",
            1234,
            None,
            hf_files,
            RemoteFitFilter::All,
            false,
            openloka_core::security::RepoFileRisk::Clean,
            &std::collections::HashMap::new(),
            None,
        );
        let q3_xl = scored
            .iter()
            .find(|r| r.filename.contains("UD-Q3_K_XL"))
            .unwrap();
        let q4_km = scored
            .iter()
            .find(|r| r.filename.contains("UD-Q4_K_M"))
            .unwrap();
        assert!(q3_xl.is_latest_update);
        assert!(!q4_km.is_latest_update);
        assert_eq!(q3_xl.repo_updated_at_ms, q3_xl.updated_at_ms);

        // Verify Link rel="next" mirror rewriting & cross-origin protection
        let raw_link = r#"<https://huggingface.co/api/models/unsloth/Qwen4-35B-A3B-GGUF/tree/main?cursor=abc&expand=true&limit=100&recursive=true>; rel="next""#;
        assert_eq!(
            extract_next_page_url(raw_link, MirrorId::HfMirror).as_deref(),
            Some("https://hf-mirror.com/api/models/unsloth/Qwen4-35B-A3B-GGUF/tree/main?cursor=abc&expand=true&limit=100&recursive=true")
        );
        assert_eq!(
            extract_next_page_url(r#"<https://evil.example.com/api>; rel="next""#, MirrorId::HuggingFace),
            None
        );

        let ms_repos = parse_search_repos_json(
            MirrorId::ModelScope,
            r#"{"Code":200,"Data":{"Model":{"Models":[{"Path":"unsloth","Name":"Qwen3.5-4B-GGUF","Downloads":162398,"LastUpdatedTime":1798741083}]}}}"#,
        )
        .unwrap();
        assert_eq!(
            ms_repos,
            vec![SearchedRepo {
                repo_id: "unsloth/Qwen3.5-4B-GGUF".to_string(),
                downloads: 162398,
                updated_at_ms: Some(1_798_741_083_000),
            }]
        );

        let ms_repos_legacy = parse_search_repos_json(
            MirrorId::ModelScope,
            r#"{"Data":{"Models":[{"Path":"Qwen","Name":"Qwen3-8B-GGUF","Downloads":42}]}}"#,
        )
        .unwrap();
        assert_eq!(
            ms_repos_legacy,
            vec![SearchedRepo {
                repo_id: "Qwen/Qwen3-8B-GGUF".to_string(),
                downloads: 42,
                updated_at_ms: None,
            }]
        );

        let ms_files = parse_repo_files_json(
            MirrorId::ModelScope,
            r#"{"Data":{"Files":[{"Path":"model.gguf","Size":123,"Type":"blob","CommittedDate":1746797585,"CommitMessage":"Upload folder using huggingface_hub"},{"Path":"nested/mmproj-f16.gguf","Size":50,"Type":"blob"},{"Path":"dir","Size":0,"Type":"tree"}]}}"#,
        )
        .unwrap();
        assert_eq!(ms_files.len(), 1);
        assert_eq!(ms_files[0].updated_at_ms, Some(1_746_797_585_000));
        assert_eq!(ms_files[0].update_summary, None);
    }

    #[test]
    fn filters_diffusion_repos_from_llm_search() {
        assert!(!is_likely_diffusion_model("Qwen/Qwen3-8B-GGUF", "Qwen3-8B-Q4_K_M.gguf"));
        assert!(is_likely_diffusion_model("city96/FLUX.1-schnell-gguf", "flux1-schnell-Q4_K_S.gguf"));
        assert!(is_likely_diffusion_model("QuantStack/Qwen-Image-Edit-GGUF", "Qwen_Image_Edit-Q4_K_M.gguf"));
        assert!(is_likely_diffusion_model("jayn7/Z-Image-Turbo-GGUF", "z_image_turbo-Q4_K_M.gguf"));

        let hw = sample_hw();
        let kept = build_scored_repo_results(
            &hw,
            MirrorId::HuggingFace,
            "city96/FLUX.1-schnell-gguf",
            1000,
            vec![RawRepoFile {
                filename: "flux1-schnell-Q4_K_S.gguf".to_string(),
                size_bytes: 6 * 1024 * 1024 * 1024,
                ..Default::default()
            }],
            false,
            false,
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn filters_standalone_lora_and_adapter_gguf_files() {
        assert!(!is_selectable_gguf("foo-lora-Q8_0.gguf"));
        assert!(!is_selectable_gguf("loras/style-Q4_K_M.gguf"));
        assert!(!is_selectable_gguf("my_adapter_q4_k.gguf"));
        assert!(is_selectable_gguf("floral-story-Q4_K.gguf"));
        assert!(is_selectable_gguf("Qwen3-8B-Q4_K_M.gguf"));
    }

    #[test]
    fn filters_speculative_drafter_and_mtp_head_gguf_files() {
        assert!(!is_selectable_gguf("mtp-Qwen4-35B-A3B-Uncensored-Q8_0.gguf"));
        assert!(!is_selectable_gguf("dflash-Muse-Glimmer-1.5-30B-Q8_0.gguf"));
        assert!(!is_selectable_gguf("model-draft-Q4_K_M.gguf"));
        assert!(!is_selectable_gguf("eagle-head-Q8_0.gguf"));
        assert!(!is_selectable_gguf("medusa-Q8_0.gguf"));
        assert!(is_auxiliary_drafter_repo("org/Muse-Glimmer-dflash-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Qwen4-mtp-GGUF"));
        assert!(!is_auxiliary_drafter_repo("Qwen/Qwen3-8B-GGUF"));
        assert!(is_selectable_gguf("granite-3b-code-instruct-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("Hermes-3-Llama-3.1-8B-Q4_K_M.gguf"));
    }

    #[test]
    fn filters_qwen4_versioned_drafters_engram_patches_stubs_and_incomplete_shards() {
        assert!(!is_selectable_gguf("dflash2/Qwen4-35B-A3B-Dflash2-Q8_0.gguf"));
        assert!(!is_selectable_gguf("engram/Qwen4-35B-A3B-engram-IQ4_NL.gguf"));
        assert!(!is_selectable_gguf(
            "patch-unsloth/patch-unsloth-all/Huihui-Qwen4-35B-A3B-patch-all-5.gguf"
        ));
        assert!(!is_selectable_gguf("Qwen4-35B-A3B-Heretic-V2-DenseOnly.gguf"));
        assert!(is_selectable_gguf("Qwen4-35B-A3B-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("Qwen3-8B-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("granite-3b-code-instruct-Q4_K_M.gguf"));

        // Versioned drafter repos
        assert!(is_auxiliary_drafter_repo("org/Qwen4-dflash2-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Model-eagle3-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Model-dflashv2-GGUF"));
        assert!(!is_auxiliary_drafter_repo("dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF"));

        // Tiny stub (< 50 MiB) dropped during repo scoring
        let hw = sample_hw();
        let tiny_filtered = build_scored_repo_results(
            &hw,
            MirrorId::HuggingFace,
            "org/repo",
            100,
            vec![
                RawRepoFile {
                    filename: "Qwen4-35B-A3B-tiny-stub.gguf".to_string(),
                    size_bytes: 1_365_504,
                    ..Default::default()
                },
                RawRepoFile {
                    filename: "Qwen4-35B-A3B-Q4_K_M.gguf".to_string(),
                    size_bytes: 36_000_000_000,
                    ..Default::default()
                },
            ],
            false,
            false,
        );
        assert_eq!(tiny_filtered.len(), 1);
        assert_eq!(tiny_filtered[0].filename, "Qwen4-35B-A3B-Q4_K_M.gguf");

        // Incomplete shard set dropped; complete 2-of-2 set preserved
        let shards = group_sharded_files(vec![
            RawRepoFile {
                filename: "ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-IQ3_S-00001-of-00002.gguf".to_string(),
                size_bytes: 16_613_949_728,
                ..Default::default()
            },
            RawRepoFile {
                filename: "unsloth/UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M-00001-of-00002.gguf".to_string(),
                size_bytes: 23_664_328_800,
                updated_at_ms: Some(1_798_000_000_000),
                update_summary: Some("Unsloth Dynamic v3.5".to_string()),
            },
            RawRepoFile {
                filename: "unsloth/UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M-00002-of-00002.gguf".to_string(),
                size_bytes: 11_520_258_240,
                updated_at_ms: Some(1_798_000_005_000),
                update_summary: None,
            },
        ]);
        assert_eq!(shards.len(), 1);
        assert_eq!(shards[0].shard_count, 2);
        assert!(shards[0].filename.contains("UD-Q4_K_M"));
        assert_eq!(shards[0].updated_at_ms, Some(1_798_000_005_000));
        assert_eq!(
            shards[0].update_summary.as_deref(),
            Some("Unsloth Dynamic v3.5")
        );
    }

    #[test]
    fn separates_uncensored_trait_from_repo_security_risk() {
        let ml_tree = r#"[
            {"type":"file","path":"Qwen4-35B-A3B-Uncensored-Q4_K_M.gguf","size":20000000000},
            {"type":"file","path":"abliterate.py","size":4096},
            {"type":"file","path":"imatrix.bin","size":1024}
        ]"#;
        let (ml_risk, _) = parse_repo_security_metadata(MirrorId::HuggingFace, ml_tree);
        assert_eq!(ml_risk, openloka_core::security::RepoFileRisk::IgnoredMlArtifacts);

        let exe_tree = r#"[
            {"type":"file","path":"Qwen4-35B-A3B-Uncensored-Q4_K_M.gguf","size":20000000000},
            {"type":"file","path":"setup.exe","size":4096}
        ]"#;
        let (exe_risk, _) = parse_repo_security_metadata(MirrorId::HuggingFace, exe_tree);
        assert_eq!(exe_risk, openloka_core::security::RepoFileRisk::ExecutablePayload);

        let hw = sample_hw();
        let raw_files = vec![RawRepoFile {
            filename: "Qwen4-35B-A3B-Uncensored-Q4_K_M.gguf".to_string(),
            size_bytes: 18_000_000_000,
            ..Default::default()
        }];
        let community_results = build_scored_repo_results_with_security(
            &hw,
            MirrorId::HuggingFace,
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            500,
            raw_files.clone(),
            false,
            false,
            ml_risk,
            &std::collections::HashMap::new(),
            None,
        );
        assert_eq!(community_results.len(), 1);
        let c_sec = community_results[0].security.as_ref().unwrap();
        assert_eq!(c_sec.trust_tier, openloka_core::TrustTier::Community);
        assert!(!c_sec.blocked_by_default);
        assert_eq!(community_results[0].traits, vec![openloka_core::ModelTrait::Uncensored]);

        let blocked_results = build_scored_repo_results_with_security(
            &hw,
            MirrorId::HuggingFace,
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            500,
            raw_files,
            false,
            false,
            exe_risk,
            &std::collections::HashMap::new(),
            None,
        );
        assert_eq!(blocked_results.len(), 1);
        let b_sec = blocked_results[0].security.as_ref().unwrap();
        assert_eq!(b_sec.trust_tier, openloka_core::TrustTier::HighRisk);
        assert!(b_sec.blocked_by_default);
        assert_eq!(blocked_results[0].traits, vec![openloka_core::ModelTrait::Uncensored]);
    }

    #[test]
    fn three_tier_fit_filter_distinguishes_fast_smooth_runnable_and_all_on_qwen4() {
        let hw = sample_hw();
        let raw_files = vec![
            RawRepoFile {
                filename: "UD-Q3_K_XL/Qwen4-35B-A3B-UD-Q3_K_XL.gguf".to_string(),
                size_bytes: 28 * GIB,
                ..Default::default()
            },
            RawRepoFile {
                filename: "BF16/Qwen4-35B-A3B-BF16.gguf".to_string(),
                size_bytes: 105 * GIB,
                ..Default::default()
            },
        ];

        // 1. Strict FastSmooth: 28 GiB Qwen4-35B-A3B is NvmeStretch on 32 GB laptop -> 0 results
        let fast_only = build_scored_repo_results_full(
            &hw,
            MirrorId::HuggingFace,
            "unsloth/Qwen4-35B-A3B-GGUF",
            1000,
            None,
            raw_files.clone(),
            RemoteFitFilter::FastSmooth,
            true,
            openloka_core::security::RepoFileRisk::Clean,
            &std::collections::HashMap::new(),
            None,
        );
        assert!(fast_only.is_empty());

        // 2. Runnable: keeps 28 GiB NvmeStretch variant, drops 105 GiB BF16 NotRecommended
        let runnable = build_scored_repo_results_full(
            &hw,
            MirrorId::HuggingFace,
            "unsloth/Qwen4-35B-A3B-GGUF",
            1000,
            None,
            raw_files.clone(),
            RemoteFitFilter::Runnable,
            true,
            openloka_core::security::RepoFileRisk::Clean,
            &std::collections::HashMap::new(),
            None,
        );
        assert_eq!(runnable.len(), 1);
        assert_eq!(runnable[0].fit.rating, ExperienceRating::NvmeStretch);

        // 3. All: keeps both 28 GiB NvmeStretch and 105 GiB BF16 NotRecommended
        let all = build_scored_repo_results_full(
            &hw,
            MirrorId::HuggingFace,
            "unsloth/Qwen4-35B-A3B-GGUF",
            1000,
            None,
            raw_files,
            RemoteFitFilter::All,
            true,
            openloka_core::security::RepoFileRisk::Clean,
            &std::collections::HashMap::new(),
            None,
        );
        assert_eq!(all.len(), 2);
    }

    #[tokio::test]
    #[ignore = "Live ModelScope search + L2 Pre-Flight check"]
    async fn live_modelscope_search_and_preflight() {
        let hw = sample_hw();
        let opts = SearchOptions {
            query: "Qwen2.5-0.5B-Instruct-GGUF".to_string(),
            mirror: MirrorId::ModelScope,
            limit: 5,
            fit_filter: RemoteFitFilter::All,
            hide_degraded: true,
            sort_by: RemoteSortBy::BestFit,
            hf_token: None,
        };
        let results = search_remote_models(&hw, &opts)
            .await
            .expect("ModelScope live search should succeed");
        assert!(!results.is_empty(), "expected non-empty ModelScope GGUF results");
        let pick = results
            .iter()
            .find(|r| r.filename.to_ascii_lowercase().contains("q4_k_m"))
            .unwrap_or(&results[0]);
        println!(
            "ModelScope pick: {}/{} | size={} | rating={:?} | best={}",
            pick.repo_id, pick.filename, pick.size_bytes, pick.fit.rating, pick.is_best_for_hardware
        );

        let pf = crate::hub::preflight::preflight_remote_gguf(
            &hw,
            &pick.repo_id,
            &pick.filename,
            MirrorId::ModelScope,
            pick.size_bytes,
            pick.shard_count,
        )
        .await;
        println!(
            "ModelScope preflight: exact_header={} | bytes_fetched={} | reason={:?}",
            pf.exact_header, pf.bytes_fetched, pf.fallback_reason
        );
        assert!(pf.exact_header, "expected exact GGUF header from ModelScope Range");
    }
}
