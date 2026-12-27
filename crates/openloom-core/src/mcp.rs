use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// Configuration for a local sandboxed stdio MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub enabled: bool,
    pub auto_approve: bool,
}

/// Discovered tool exposed by a connected MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct McpToolInfo {
    pub server_id: String,
    pub server_name: String,
    pub name: String,
    pub qualified_name: String,
    pub description: String,
    pub input_schema_json: String,
}

/// Live connection state of an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub enabled: bool,
    pub tool_count: usize,
    pub last_error: Option<String>,
}

/// Event payload emitted to Chat when a tool call requires explicit user approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct McpToolApprovalRequest {
    pub approval_id: String,
    pub request_id: String,
    pub server_id: String,
    pub server_name: String,
    pub tool_name: String,
    pub arguments_json: String,
}

/// Recorded outcome of a single MCP tool execution during chat streaming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct McpToolCallRecord {
    pub server_name: String,
    pub tool_name: String,
    pub arguments_json: String,
    pub result_text: String,
    pub is_error: bool,
    pub approved: bool,
}

fn sanitize_slug(input: &str, max_len: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_len));
    for ch in input.chars() {
        if out.len() >= max_len {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed
    }
}

/// Builds an OpenAI-safe qualified tool identifier `mcp__<server_slug>__<tool_slug>` (<= 64 chars).
pub fn qualify_mcp_tool_name(server_id: &str, tool_name: &str) -> String {
    let s = sanitize_slug(server_id, 24);
    let t = sanitize_slug(tool_name, 33);
    format!("mcp__{s}__{t}")
}

/// Splits a qualified MCP tool identifier back into `(server_slug, tool_slug)`.
pub fn parse_qualified_mcp_tool_name(qualified: &str) -> Option<(String, String)> {
    let rest = qualified.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    Some((server.to_string(), tool.to_string()))
}

/// Validates an MCP server executable command against empty inputs and shell metacharacters.
pub fn validate_mcp_server_command(command: &str) -> Result<(), AppError> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidArgument(
            "MCP server command cannot be empty".to_string(),
        ));
    }
    const FORBIDDEN: &[char] = &[';', '|', '&', '>', '<', '`', '$', '\n', '\r'];
    if trimmed.chars().any(|c| FORBIDDEN.contains(&c)) {
        return Err(AppError::InvalidArgument(
            "MCP server command contains disallowed shell control characters".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualifies_and_parses_mcp_tool_names() {
        let q = qualify_mcp_tool_name("fs-server", "read_file");
        assert_eq!(q, "mcp__fs-server__read_file");
        assert!(q.len() <= 64);
        assert_eq!(
            parse_qualified_mcp_tool_name(&q),
            Some(("fs-server".to_string(), "read_file".to_string()))
        );
        assert_eq!(parse_qualified_mcp_tool_name("plain_tool"), None);

        let long_q = qualify_mcp_tool_name(
            "very_long_server_identifier_1234567890",
            "extremely_long_tool_name_abcdefghijklmnopqrstuvwxyz",
        );
        assert!(long_q.len() <= 64);
    }

    #[test]
    fn validates_mcp_commands_against_shell_injection() {
        assert!(validate_mcp_server_command("npx").is_ok());
        assert!(validate_mcp_server_command(r"C:\Program Files\nodejs\node.exe").is_ok());
        assert!(validate_mcp_server_command("   ").is_err());
        assert!(validate_mcp_server_command("node; rm -rf /").is_err());
        assert!(validate_mcp_server_command("node && echo hi").is_err());
        assert!(validate_mcp_server_command("$(whoami)").is_err());
    }
}
