use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use openloka_core::{
    AppError, DirectorySourceType, DownloadTask, MirrorId, ModelDirectory, ModelRecord,
    PreFlightResult, RankingsSnapshot, RemoteModelResult, ScanSummary, SecuritySettings,
};
use openloka_runtime::hub::rankings::load_evaluated_rankings;
use openloka_runtime::{create_hardware_probe, EventSink};
use openloka_runtime::hub::preflight::preflight_remote_gguf_with_token;
use openloka_runtime::hub::scanner::scan_all_models;
use openloka_runtime::hub::search::SearchOptions;
use serde_json::json;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> Result<Vec<ModelRecord>, AppError> {
    state.store.list_models()
}

#[tauri::command]
pub async fn list_model_directories(
    state: State<'_, AppState>,
) -> Result<Vec<ModelDirectory>, AppError> {
    state.store.list_model_directories()
}

#[tauri::command]
pub async fn add_model_directory(
    path: String,
    state: State<'_, AppState>,
) -> Result<ModelDirectory, AppError> {
    state
        .store
        .add_model_directory(&path, DirectorySourceType::Custom, true)
}

#[tauri::command]
pub async fn remove_model_directory(
    id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.remove_model_directory(&id)
}

#[tauri::command]
pub async fn delete_model(
    model_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let active_id = state.runtime.get_status().await.active_model_id;
    let deleted_meta = state
        .store
        .get_model(&model_id)
        .ok()
        .and_then(|m| m.metadata);
    let sink: Arc<dyn EventSink> = Arc::new(TauriEventSink::new(app));
    if active_id.as_deref() == Some(model_id.as_str()) {
        let _ = state.runtime.stop_model(Arc::clone(&sink)).await;
    }

    let paths = state.store.delete_downloaded_model(&model_id)?;
    for p in paths {
        if p.exists() {
            let _ = fs::remove_file(&p);
        }
    }
    if let Some(pack) = deleted_meta
        .as_ref()
        .and_then(openloka_core::find_recommended_llm_accelerator)
    {
        let remaining = state.store.list_models().unwrap_or_default();
        let still_used = remaining.iter().any(|rec| {
            rec.metadata
                .as_ref()
                .is_some_and(|m| openloka_core::llm_accelerator_matches_model(&pack, m))
        });
        if !still_used {
            let _ = openloka_runtime::engine::llm_accelerators::remove_llm_accelerator_pack(
                &openloka_runtime::engine::llm_accelerators::resolve_llm_drafters_dir(),
                &pack.id,
            );
        }
    }
    sink.emit_json("hub://models-updated", json!({ "deletedModelId": model_id }));
    Ok(())
}

#[tauri::command]
pub async fn scan_models(
    detect_external: bool,
    state: State<'_, AppState>,
) -> Result<ScanSummary, AppError> {
    let dirs = state.store.list_model_directories()?;
    let custom_dirs: Vec<(String, PathBuf)> = dirs
        .into_iter()
        .filter(|d| d.enabled)
        .map(|d| (d.id, PathBuf::from(d.path)))
        .collect();
    let summary =
        tokio::task::spawn_blocking(move || scan_all_models(&custom_dirs, detect_external))
            .await
            .map_err(|e| AppError::Internal(format!("Join error: {e}")))?;
    state.store.upsert_scanned_models(&summary.models)?;
    Ok(summary)
}

#[tauri::command]
pub async fn search_remote_models(
    query: String,
    mirror: MirrorId,
    limit: Option<usize>,
    fit_filter: Option<openloka_core::RemoteFitFilter>,
    hide_degraded: Option<bool>,
    sort_by: Option<openloka_core::RemoteSortBy>,
    state: State<'_, AppState>,
) -> Result<Vec<RemoteModelResult>, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let opts = SearchOptions {
        query,
        mirror,
        limit: limit.unwrap_or(10),
        fit_filter: fit_filter.unwrap_or_default(),
        hide_degraded: hide_degraded.unwrap_or(false),
        sort_by: sort_by.unwrap_or_default(),
        hf_token: state.store.get_hf_token(),
    };
    openloka_runtime::hub::search::search_remote_models_with_store(&hw, &opts, Some(&state.store))
        .await
}

#[tauri::command]
pub async fn preflight_remote_gguf(
    repo_id: String,
    filename: String,
    mirror: MirrorId,
    total_size_bytes: u64,
    shard_count: Option<u32>,
    state: State<'_, AppState>,
) -> Result<PreFlightResult, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let hf_token = state.store.get_hf_token();
    let mut res = preflight_remote_gguf_with_token(
        &hw,
        &repo_id,
        &filename,
        mirror,
        total_size_bytes,
        shard_count.unwrap_or(1),
        hf_token.as_deref(),
    )
    .await;
    // Merge publisher trust evaluation from user's persisted SecuritySettings with template audit.
    let mut repo_sec = openloka_runtime::hub::security::SecurityGate::evaluate_remote(
        Some(&state.store),
        &repo_id,
        0,
        openloka_core::security::RepoFileRisk::Clean,
        None,
    );
    if let Some(prev) = res.security {
        repo_sec.template_audit_status = prev.template_audit_status;
        repo_sec.suggested_safe_template = prev.suggested_safe_template;
        repo_sec.findings.extend(
            prev.findings
                .into_iter()
                .filter(|f| f.code.starts_with("TEMPLATE_")),
        );
    }
    res.security = Some(repo_sec);
    Ok(res)
}

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, AppError> {
    Ok(state.downloader.list_tasks().await)
}

#[tauri::command]
pub async fn start_download(
    repo_id: String,
    filename: String,
    mirror: MirrorId,
    expected_sha256: Option<String>,
    include_accelerator: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DownloadTask, AppError> {
    state.policy.enforce(
        Some(&state.store),
        &openloka_core::PolicyAction::RemoteDownload {
            repo_id: Some(repo_id.clone()),
            has_sha256: expected_sha256
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
        },
        "allowRemoteDownloads",
    )?;
    let dest_dir = state.store.get_managed_models_dir()?;
    let hf_token = state.store.get_hf_token();
    let concurrency = state.store.get_download_concurrency();
    let sink: Arc<dyn EventSink> = Arc::new(TauriEventSink::new(app));

    // Pre-warm the recommended llama.cpp engine in the background on first LLM model download
    // so beginners never have to visit Hardware & Engines before launching their model.
    let needs_engine = state
        .store
        .get_active_engine()
        .ok()
        .flatten()
        .filter(|e| std::path::Path::new(&e.binary_path).exists())
        .is_none();
    if needs_engine {
        let store_bg = state.store.clone();
        let sink_bg = Arc::clone(&sink);
        tokio::spawn(async move {
            if let Ok(hw) = create_hardware_probe().snapshot().await {
                if let Err(err) = openloka_runtime::engine::manager::EngineManager::new()
                    .ensure_recommended_llama_engine(&store_bg, &hw, sink_bg)
                    .await
                {
                    tracing::warn!(error = %err, "Background llama.cpp auto-bootstrap skipped");
                }
            }
        });
    }

    state
        .downloader
        .start_download_with_security_and_accelerator(
            repo_id,
            filename,
            mirror,
            dest_dir,
            hf_token,
            Some(state.store.clone()),
            concurrency,
            expected_sha256,
            include_accelerator.unwrap_or(true),
            sink,
        )
        .await
}

#[tauri::command]
pub async fn get_security_settings(
    state: State<'_, AppState>,
) -> Result<SecuritySettings, AppError> {
    Ok(state.store.get_security_settings())
}

#[tauri::command]
pub async fn set_security_settings(
    block_high_risk: bool,
    trusted_publishers: Vec<String>,
    state: State<'_, AppState>,
) -> Result<SecuritySettings, AppError> {
    state
        .store
        .set_security_settings(block_high_risk, &trusted_publishers)
}

#[tauri::command]
pub async fn set_model_force_safe_template(
    model_id: String,
    force: bool,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.set_model_force_safe_template(&model_id, force)
}

#[tauri::command]
pub async fn pause_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.pause_download(&task_id).await
}

#[tauri::command]
pub async fn resume_download(
    task_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let hf_token = state.store.get_hf_token();
    let concurrency = state.store.get_download_concurrency();
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .downloader
        .resume_download_with_options(
            &task_id,
            hf_token,
            Some(state.store.clone()),
            concurrency,
            sink,
        )
        .await
}

#[tauri::command]
pub async fn cancel_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.cancel_download(&task_id).await
}

#[tauri::command]
pub async fn remove_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.remove_download(&task_id).await
}

#[tauri::command]
pub async fn get_model_rankings(
    mirror: Option<MirrorId>,
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<RankingsSnapshot, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let active_mirror = mirror.unwrap_or(MirrorId::HuggingFace);
    let installed_llm = state.store.list_models().unwrap_or_default();
    let installed_studio = state.store.list_studio_models(None).unwrap_or_default();
    load_evaluated_rankings(
        &hw,
        active_mirror,
        force_refresh.unwrap_or(false),
        &installed_llm,
        &installed_studio,
    )
    .await
}
