use std::path::PathBuf;
use std::sync::Arc;

use openloka_core::{
    AppError, MirrorId, RagDocumentRecord, RagEngineStatus, RagProjectSummary,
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
    state.store.clear_project_rag(&project_id)?;
    state.rag.project_summary(&state.store, &project_id)
}
