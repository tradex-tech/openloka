use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use openloka_core::fit::compute_hardware_budget;
use openloka_core::gguf::parse_gguf_file;
use openloka_core::planner::compute_launch_plan;
use openloka_core::{
    AppError, HardwareBudgetSummary, HardwareCalibrationProfile, HardwareSnapshot,
    InspectAndPlanResult, MemoryReading, MemoryUsageReport, PlanOverrides,
};
use openloka_runtime::create_hardware_probe;
use openloka_runtime::engine::calibrate::run_llama_bench_calibration;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn get_hardware_calibration(
    state: State<'_, AppState>,
) -> Result<Option<HardwareCalibrationProfile>, AppError> {
    Ok(state.store.get_hardware_calibration())
}

#[tauri::command]
pub async fn run_hardware_calibration(
    model_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<HardwareCalibrationProfile, AppError> {
    let hw_boot = create_hardware_probe().snapshot().await?;
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    let engine = state
        .engine_manager
        .ensure_recommended_llama_engine(&state.store, &hw_boot, Arc::clone(&sink))
        .await?;
    let (model_path, model_name) = if let Some(id) = model_id.as_deref().filter(|s| !s.trim().is_empty()) {
        let m = state.store.get_model(id)?;
        (PathBuf::from(m.path), m.display_name)
    } else if let Some(smallest) = state
        .store
        .list_models()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| openloka_runtime::engine::controller::detect_non_standalone_model(&m.path, m.architecture.as_deref().unwrap_or("")).is_none())
        .min_by_key(|m| m.file_size_bytes)
    {
        (PathBuf::from(smallest.path), smallest.display_name)
    } else {
        let fallback = state
            .store
            .get_managed_models_dir()?
            .join("studio")
            .join("shared")
            .join("Qwen3-4B-Q4_K_M.gguf");
        if fallback.exists() {
            (fallback, "Qwen3-4B-Q4_K_M".to_string())
        } else {
            return Err(AppError::NotFound(
                "No local GGUF model found for hardware calibration.".to_string(),
            ));
        }
    };

    state.studio.unload_runtime(&sink).await;
    let _ = state.runtime.stop_model(sink).await;

    let hw = create_hardware_probe().snapshot().await?;
    let profile = run_llama_bench_calibration(
        Path::new(&engine.binary_path),
        &model_path,
        &model_name,
        &hw,
    )
    .await?;
    state.store.set_hardware_calibration(&profile)?;
    Ok(profile)
}

#[tauri::command]
pub async fn get_hardware_snapshot() -> Result<HardwareSnapshot, AppError> {
    create_hardware_probe().snapshot().await
}

#[tauri::command]
pub async fn get_hardware_budget() -> Result<HardwareBudgetSummary, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    Ok(compute_hardware_budget(&hw))
}

#[tauri::command]
pub async fn refresh_memory() -> Result<MemoryReading, AppError> {
    create_hardware_probe().refresh_memory().await
}

#[tauri::command]
pub async fn get_top_memory_processes(
    limit: Option<usize>,
) -> Result<MemoryUsageReport, AppError> {
    openloka_runtime::get_top_memory_processes(limit.unwrap_or(8)).await
}

#[tauri::command]
pub async fn inspect_gguf_and_plan(
    path: String,
    overrides: Option<PlanOverrides>,
) -> Result<InspectAndPlanResult, AppError> {
    let trimmed = path.trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        return Err(AppError::InvalidArgument("GGUF path cannot be empty".to_string()));
    }

    let hw = create_hardware_probe().snapshot().await?;
    let (metadata, parse_ms) = tokio::task::spawn_blocking(move || -> Result<_, AppError> {
        let start = Instant::now();
        let meta = parse_gguf_file(Path::new(&trimmed))?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok((meta, elapsed_ms))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Join error: {e}")))??;

    let plan = compute_launch_plan(&hw, &metadata, overrides.as_ref());
    Ok(InspectAndPlanResult {
        metadata,
        plan,
        parse_ms,
    })
}
