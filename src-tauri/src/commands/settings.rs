use std::collections::HashMap;
use std::fs;

use openloka_core::{AppError, RuntimeContextSnapshot};
use openloka_runtime::resolve_logs_dir;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

#[tauri::command]
pub async fn get_runtime_context(
    project_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<RuntimeContextSnapshot, AppError> {
    Ok(state
        .policy
        .snapshot(&state.store, &state.kb_registry, project_id.as_deref()))
}

#[tauri::command]
pub async fn activate_license(
    license_payload: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeContextSnapshot, AppError> {
    state
        .policy
        .reload_or_activate_license(license_payload.as_deref())?;
    state.policy.sync_process_network_gate(Some(&state.store));
    let snap = state
        .policy
        .snapshot(&state.store, &state.kb_registry, None);
    let _ = app.emit("runtime://context-changed", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn export_compliance_audit_bundle(
    dest_path: String,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let dest = std::path::PathBuf::from(dest_path.trim());
    state
        .policy
        .export_compliance_bundle(&dest)?
        .ok_or_else(|| {
            AppError::PolicyBlocked(
                "Compliance audit export requires an active Enterprise audit sink.".to_string(),
            )
        })
}

#[tauri::command]
pub async fn get_all_settings(
    state: State<'_, AppState>,
) -> Result<HashMap<String, Value>, AppError> {
    state.store.get_all_settings()
}

#[tauri::command]
pub async fn set_setting(
    key: String,
    value: Value,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.set_setting(&key, &value)?;
    state.policy.sync_process_network_gate(Some(&state.store));
    Ok(())
}

#[tauri::command]
pub async fn open_logs_dir() -> Result<(), AppError> {
    let dir = resolve_logs_dir();
    fs::create_dir_all(&dir)?;

    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    Ok(())
}
