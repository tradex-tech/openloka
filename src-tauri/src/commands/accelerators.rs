use std::sync::Arc;

use openloka_core::{AppError, IoRingMoeStatus, MirrorId, NpuAcceleratorStatus};
use openloka_runtime::engine::ioring_moe::{
    get_ioring_moe_status as query_ioring_status, run_ioring_moe_micro_benchmark,
    set_ioring_moe_enabled as apply_ioring_enabled,
};
use openloka_runtime::fabric::npu_openvino::{
    get_npu_accelerator_status as query_npu_status, install_and_precompile_npu_accelerator,
    set_npu_accelerator_enabled as apply_npu_enabled,
};
use serde_json::json;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn get_npu_accelerator_status() -> Result<NpuAcceleratorStatus, AppError> {
    Ok(query_npu_status())
}

#[tauri::command]
pub async fn install_npu_accelerator(
    mirror: Option<MirrorId>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NpuAcceleratorStatus, AppError> {
    let effective_mirror = mirror.unwrap_or_else(|| state.store.get_download_mirror());
    let hf_token = state.store.get_hf_token();
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    let status =
        install_and_precompile_npu_accelerator(effective_mirror, hf_token.as_deref(), sink).await?;
    let _ = state.store.set_setting("npu_accelerator_enabled", &json!(true));
    Ok(status)
}

#[tauri::command]
pub async fn set_npu_accelerator_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<NpuAcceleratorStatus, AppError> {
    apply_npu_enabled(enabled);
    let _ = state
        .store
        .set_setting("npu_accelerator_enabled", &json!(enabled));
    Ok(query_npu_status())
}

#[tauri::command]
pub async fn get_ioring_moe_status() -> Result<IoRingMoeStatus, AppError> {
    Ok(query_ioring_status())
}

#[tauri::command]
pub async fn set_ioring_moe_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<IoRingMoeStatus, AppError> {
    apply_ioring_enabled(enabled);
    let _ = state
        .store
        .set_setting("ioring_moe_enabled", &json!(enabled));
    Ok(query_ioring_status())
}

#[tauri::command]
pub async fn benchmark_ioring_moe() -> Result<IoRingMoeStatus, AppError> {
    run_ioring_moe_micro_benchmark().await
}
