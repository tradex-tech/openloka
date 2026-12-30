use std::sync::Arc;

use openloka_core::{
    default_arena_presets, AppError, ArenaPromptPreset, ArenaRun, ArenaRunRequest,
    ArenaScorecardBundle,
};
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub fn arena_get_presets() -> Vec<ArenaPromptPreset> {
    default_arena_presets()
}

#[tauri::command]
pub async fn arena_start_run(
    req: ArenaRunRequest,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ArenaRun, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .arena
        .start_run(req, state.store.clone(), state.runtime.clone(), sink)
        .await
}

#[tauri::command]
pub async fn arena_cancel_run(
    run_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.arena.cancel_run(&run_id).await
}

#[tauri::command]
pub async fn arena_list_runs(
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<ArenaRun>, AppError> {
    state.store.list_arena_runs(limit.unwrap_or(50))
}

#[tauri::command]
pub async fn arena_set_winner(
    run_id: String,
    model_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state
        .store
        .set_arena_winner(&run_id, model_id.as_deref())
}

#[tauri::command]
pub async fn arena_delete_run(
    run_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.delete_arena_run(&run_id)
}

#[tauri::command]
pub async fn arena_build_scorecard(
    run_id: String,
    state: State<'_, AppState>,
) -> Result<ArenaScorecardBundle, AppError> {
    state
        .arena
        .build_scorecard_branded(&state.store, &run_id, &state.brand)
}
