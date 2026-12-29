use openloka_core::{AppError, McpServerConfig, McpServerStatus, McpToolInfo};
use tauri::State;

use crate::AppState;

#[tauri::command]
pub async fn mcp_list_servers(state: State<'_, AppState>) -> Result<Vec<McpServerConfig>, AppError> {
    state.store.list_mcp_servers()
}

#[tauri::command]
pub async fn mcp_upsert_server(
    config: McpServerConfig,
    state: State<'_, AppState>,
) -> Result<McpServerConfig, AppError> {
    state.store.upsert_mcp_server(config)
}

#[tauri::command]
pub async fn mcp_delete_server(
    server_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.mcp.disconnect_server(&server_id).await;
    state.store.delete_mcp_server(&server_id)
}

#[tauri::command]
pub async fn mcp_connect_server(
    server_id: String,
    state: State<'_, AppState>,
) -> Result<McpServerStatus, AppError> {
    let cfg = state.store.get_mcp_server(&server_id)?;
    state.mcp.connect_server(&cfg).await
}

#[tauri::command]
pub async fn mcp_disconnect_server(
    server_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.mcp.disconnect_server(&server_id).await;
    Ok(())
}

#[tauri::command]
pub async fn mcp_list_statuses(
    state: State<'_, AppState>,
) -> Result<Vec<McpServerStatus>, AppError> {
    state.mcp.list_statuses(&state.store).await
}

#[tauri::command]
pub async fn mcp_list_tools(state: State<'_, AppState>) -> Result<Vec<McpToolInfo>, AppError> {
    Ok(state.mcp.list_all_tools().await)
}

#[tauri::command]
pub async fn mcp_resolve_tool_approval(
    approval_id: String,
    approved: bool,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    Ok(state.mcp.resolve_approval(&approval_id, approved).await)
}
