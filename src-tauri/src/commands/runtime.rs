use std::path::Path;
use std::sync::Arc;

use openloom_core::gguf::parse_gguf_file;
use openloom_core::planner::{build_llama_cli_args, compute_launch_plan as core_compute_plan};
use openloom_core::{
    AppError, BenchmarkResult, DraftPairCandidate, DualBrainConfig, LaunchPlan, PlanOverrides,
    RuntimeStatus,
};
use openloom_runtime::create_hardware_probe;
use openloom_runtime::engine::controller::{
    apply_saved_calibration, resolve_auto_overrides_for_hw,
};
use openloom_runtime::engine::speculative::find_compatible_drafters_for_model;
use openloom_runtime::store::resolve_slot_cache_dir;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_compatible_drafters(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<DraftPairCandidate>, AppError> {
    let model = state.store.get_model(&model_id)?;
    let meta = match model.metadata {
        Some(m) => m,
        None => parse_gguf_file(Path::new(&model.path))?,
    };
    Ok(find_compatible_drafters_for_model(&state.store, &meta))
}

#[tauri::command]
pub async fn get_dual_brain_config(
    state: State<'_, AppState>,
) -> Result<DualBrainConfig, AppError> {
    Ok(state.store.get_dual_brain_config())
}

#[tauri::command]
pub async fn set_dual_brain_config(
    config: DualBrainConfig,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.set_dual_brain_config(&config)
}

#[tauri::command]
pub async fn compute_launch_plan(
    model_id: String,
    overrides: Option<PlanOverrides>,
    state: State<'_, AppState>,
) -> Result<LaunchPlan, AppError> {
    let model = state.store.get_model(&model_id)?;
    let hw = create_hardware_probe().snapshot().await?;
    let meta = match &model.metadata {
        Some(m) => m.clone(),
        None => parse_gguf_file(Path::new(&model.path))?,
    };
    let hw_class = openloom_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let effective_ov = resolve_auto_overrides_for_hw(&state.store, &model, overrides.as_ref(), Some(hw_class));
    let mut plan = core_compute_plan(&hw, &meta, effective_ov.as_ref());
    apply_saved_calibration(&state.store, &mut plan, &meta, effective_ov.as_ref());
    let slot_dir = resolve_slot_cache_dir();
    plan.slot_save_path = Some(slot_dir.to_string_lossy().to_string());
    plan.cli_args = build_llama_cli_args(
        &plan,
        &model.path,
        "127.0.0.1",
        state.runtime.internal_port(),
    );
    Ok(plan)
}

#[tauri::command]
pub async fn start_model(
    model_id: String,
    overrides: Option<PlanOverrides>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let model = state.store.get_model(&model_id)?;
    let engine = state.store.get_active_engine()?.ok_or_else(|| {
        AppError::EngineNotFound("No active inference engine installed".to_string())
    })?;
    let hw = create_hardware_probe().snapshot().await?;
    let hw_class = openloom_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let effective_ov = resolve_auto_overrides_for_hw(&state.store, &model, overrides.as_ref(), Some(hw_class));
    let sink = Arc::new(TauriEventSink::new(app));
    let status = state
        .runtime
        .start_model(&model, &engine, &hw, effective_ov.as_ref(), sink)
        .await?;
    let _ = state.store.touch_model_used(&model_id);
    Ok(status)
}

#[tauri::command]
pub async fn stop_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state.runtime.stop_model(sink).await
}

#[tauri::command]
pub async fn get_runtime_status(state: State<'_, AppState>) -> Result<RuntimeStatus, AppError> {
    Ok(state.runtime.get_status().await)
}

#[tauri::command]
pub async fn get_engine_logs(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    Ok(state.runtime.get_engine_logs().await)
}

#[tauri::command]
pub async fn run_quick_benchmark(
    state: State<'_, AppState>,
) -> Result<BenchmarkResult, AppError> {
    state.chat.run_quick_benchmark(&state.runtime).await
}
