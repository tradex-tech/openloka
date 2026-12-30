use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::{
    AppError, KbManifest, MirrorId, RagDocumentRecord, RagEngineStatus, RagProjectSummary,
    RagWatchedFolderRecord,
};
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn rag_get_engine_status(state: State<'_, AppState>) -> Result<RagEngineStatus, AppError> {
    Ok(state.rag.engine_status())
}

#[tauri::command]
pub async fn rag_install_engine(
    mirror: Option<MirrorId>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RagEngineStatus, AppError> {
    let effective_mirror = mirror.unwrap_or_else(|| state.store.get_download_mirror());
    let hf_token = state.store.get_hf_token();
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .rag
        .install_engine(effective_mirror, hf_token.as_deref(), sink)
        .await
}

#[tauri::command]
pub async fn rag_get_project_summary(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<RagProjectSummary, AppError> {
    state.rag.project_summary(&state.store, &project_id)
}

#[tauri::command]
pub async fn rag_set_strict_grounding(
    project_id: String,
    strict: bool,
    state: State<'_, AppState>,
) -> Result<RagProjectSummary, AppError> {
    if !strict {
        state.policy.enforce(
            Some(&state.store),
            &openloka_core::PolicyAction::DisableRagStrictGrounding,
            "forceRagStrictGrounding",
        )?;
    }
    state
        .store
        .set_project_strict_grounding(&project_id, strict)?;
    state.rag.project_summary(&state.store, &project_id)
}

#[tauri::command]
pub async fn rag_list_documents(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<RagDocumentRecord>, AppError> {
    state.store.list_rag_documents(&project_id)
}

#[tauri::command]
pub async fn rag_ingest_paths(
    project_id: String,
    paths: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<RagDocumentRecord>, AppError> {
    let path_bufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .rag
        .ingest_paths(&state.store, &project_id, path_bufs, sink)
        .await
}

#[tauri::command]
pub async fn rag_ingest_bytes(
    project_id: String,
    file_name: String,
    bytes_base64: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<RagDocumentRecord>, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .rag
        .ingest_bytes(&state.store, &project_id, &file_name, &bytes_base64, sink)
        .await
}

#[tauri::command]
pub async fn rag_delete_document(
    project_id: String,
    document_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<RagDocumentRecord>, AppError> {
    state.store.delete_rag_document(&document_id)?;
    state.store.list_rag_documents(&project_id)
}

#[tauri::command]
pub async fn rag_clear_project(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<RagProjectSummary, AppError> {
    state.folder_watch.stop_project_folders(&project_id);
    state.store.clear_project_rag(&project_id)?;
    state.rag.project_summary(&state.store, &project_id)
}

#[tauri::command]
pub async fn rag_list_watched_folders(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<RagWatchedFolderRecord>, AppError> {
    state.store.list_rag_watched_folders(&project_id)
}

#[tauri::command]
pub async fn rag_add_watched_folder(
    project_id: String,
    folder_path: String,
    recursive: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RagWatchedFolderRecord, AppError> {
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .folder_watch
        .bind_and_start_folder(
            &project_id,
            Path::new(&folder_path),
            recursive.unwrap_or(true),
            sink,
        )
        .await
}

#[tauri::command]
pub async fn rag_set_watched_folder_enabled(
    folder_id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RagWatchedFolderRecord, AppError> {
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .folder_watch
        .set_folder_enabled(&folder_id, enabled, sink)
        .await
}

#[tauri::command]
pub async fn rag_rescan_watched_folder(
    folder_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RagWatchedFolderRecord, AppError> {
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state.folder_watch.rescan_folder(&folder_id, sink).await
}

#[tauri::command]
pub async fn rag_remove_watched_folder(
    folder_id: String,
    remove_indexed_docs: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .folder_watch
        .remove_folder(&folder_id, remove_indexed_docs.unwrap_or(true), &sink)
}

#[tauri::command]
pub async fn rag_export_loka_kb(
    project_id: String,
    kb_id: String,
    title: String,
    version: String,
    dest_path: String,
    state: State<'_, AppState>,
) -> Result<KbManifest, AppError> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || {
        openloka_runtime::rag::export_project_to_loka_kb(
            &store,
            &project_id,
            &kb_id,
            &title,
            &version,
            std::path::Path::new(&dest_path),
        )
    })
    .await
    .map_err(|e| AppError::Internal(format!("Export worker join error: {e}")))?
}
