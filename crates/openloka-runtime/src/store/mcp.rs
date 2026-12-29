use std::collections::HashMap;

use openloka_core::mcp::validate_mcp_server_command;
use openloka_core::{AppError, McpServerConfig};
use rusqlite::OptionalExtension;
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

fn map_mcp_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<McpServerConfig> {
    let args_json: String = row.get(3)?;
    let env_json: String = row.get(4)?;
    let args: Vec<String> = serde_json::from_str(&args_json).unwrap_or_default();
    let env: HashMap<String, String> = serde_json::from_str(&env_json).unwrap_or_default();
    Ok(McpServerConfig {
        id: row.get(0)?,
        name: row.get(1)?,
        command: row.get(2)?,
        args,
        env,
        enabled: row.get::<_, i64>(5)? != 0,
        auto_approve: row.get::<_, i64>(6)? != 0,
    })
}

impl Store {
    pub fn list_mcp_servers(&self) -> Result<Vec<McpServerConfig>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, command, args_json, env_json, enabled, auto_approve
                     FROM mcp_servers
                     ORDER BY name ASC, created_at ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_mcp_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn get_mcp_server(&self, id: &str) -> Result<McpServerConfig, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, command, args_json, env_json, enabled, auto_approve
                 FROM mcp_servers WHERE id = ?1",
                [id],
                map_mcp_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("MCP server not found: {id}")))
        })
    }

    pub fn upsert_mcp_server(&self, mut config: McpServerConfig) -> Result<McpServerConfig, AppError> {
        let trimmed_name = config.name.trim().to_string();
        if trimmed_name.is_empty() {
            return Err(AppError::InvalidArgument(
                "MCP server name cannot be empty".to_string(),
            ));
        }
        validate_mcp_server_command(&config.command)?;

        config.name = trimmed_name;
        config.command = config.command.trim().to_string();
        if config.id.trim().is_empty() {
            config.id = Uuid::new_v4().to_string();
        }

        let args_json = serde_json::to_string(&config.args)
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?;
        let env_json = serde_json::to_string(&config.env)
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?;
        let now = current_timestamp_ms();
        let enabled = i64::from(config.enabled);
        let auto_approve = i64::from(config.auto_approve);

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO mcp_servers (
                    id, name, command, args_json, env_json, enabled, auto_approve, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    command = excluded.command,
                    args_json = excluded.args_json,
                    env_json = excluded.env_json,
                    enabled = excluded.enabled,
                    auto_approve = excluded.auto_approve,
                    updated_at = excluded.updated_at",
                rusqlite::params![
                    config.id,
                    config.name,
                    config.command,
                    args_json,
                    env_json,
                    enabled,
                    auto_approve,
                    now,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(config)
        })
    }

    pub fn delete_mcp_server(&self, id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM mcp_servers WHERE id = ?1", [id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }
}
