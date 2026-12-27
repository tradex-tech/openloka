use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use openloom_core::mcp::{qualify_mcp_tool_name, validate_mcp_server_command};
use openloom_core::{AppError, McpServerConfig, McpToolInfo};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

use crate::engine::job::ChildJobGuard;

const INIT_TIMEOUT: Duration = Duration::from_secs(20);
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

type PendingMap = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Value, AppError>>>>>;

/// Minimal, zero-dependency JSON-RPC 2.0 stdio client for local MCP servers.
pub struct McpStdioClient {
    server_id: String,
    server_name: String,
    auto_approve: bool,
    stdin: Mutex<ChildStdin>,
    pending: PendingMap,
    next_id: AtomicI64,
    child: Mutex<Option<Child>>,
    _job_guard: Option<ChildJobGuard>,
    tools: Mutex<Vec<McpToolInfo>>,
}

impl McpStdioClient {
    pub async fn connect(config: &McpServerConfig) -> Result<Arc<Self>, AppError> {
        validate_mcp_server_command(&config.command)?;

        let mut cmd = Command::new(config.command.trim());
        cmd.args(&config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|e| {
            AppError::EngineStartFailed(format!(
                "Failed spawning MCP server '{}' ({}): {e}",
                config.name, config.command
            ))
        })?;
        let job_guard = child.id().and_then(ChildJobGuard::attach);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::Internal("MCP stdin pipe unavailable".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Internal("MCP stdout pipe unavailable".to_string()))?;

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = Arc::clone(&pending);

        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                if let Some(id) = val.get("id").and_then(|v| v.as_i64()) {
                    let tx = pending_reader.lock().await.remove(&id);
                    if let Some(sender) = tx {
                        if let Some(err) = val.get("error") {
                            let msg = err
                                .get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("MCP JSON-RPC error");
                            let _ = sender.send(Err(AppError::Internal(msg.to_string())));
                        } else {
                            let result = val.get("result").cloned().unwrap_or(Value::Null);
                            let _ = sender.send(Ok(result));
                        }
                    }
                }
            }
            // Fail all still-waiting requests on EOF.
            let mut map = pending_reader.lock().await;
            for (_, sender) in map.drain() {
                let _ = sender.send(Err(AppError::Internal("MCP server closed stdout".to_string())));
            }
        });

        let client = Arc::new(Self {
            server_id: config.id.clone(),
            server_name: config.name.clone(),
            auto_approve: config.auto_approve,
            stdin: Mutex::new(stdin),
            pending,
            next_id: AtomicI64::new(1),
            child: Mutex::new(Some(child)),
            _job_guard: job_guard,
            tools: Mutex::new(Vec::new()),
        });

        // 1. initialize handshake
        let _init_res = client
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "OpenLoom", "version": "0.3.0" }
                }),
                INIT_TIMEOUT,
            )
            .await?;

        // 2. notifications/initialized
        client
            .notify("notifications/initialized", json!({}))
            .await?;

        // 3. tools/list
        let tools_res = client.request("tools/list", json!({}), INIT_TIMEOUT).await?;
        let discovered = parse_tools_list(&client.server_id, &client.server_name, &tools_res);
        *client.tools.lock().await = discovered;

        Ok(client)
    }

    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    pub fn auto_approve(&self) -> bool {
        self.auto_approve
    }

    pub async fn tools(&self) -> Vec<McpToolInfo> {
        self.tools.lock().await.clone()
    }

    async fn write_json_line(&self, payload: &Value) -> Result<(), AppError> {
        let mut line = serde_json::to_string(payload)
            .map_err(|e| AppError::Internal(format!("MCP serialize error: {e}")))?;
        line.push('\n');
        let mut stdin = self.stdin.lock().await;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| AppError::Internal(format!("MCP write error: {e}")))?;
        stdin
            .flush()
            .await
            .map_err(|e| AppError::Internal(format!("MCP flush error: {e}")))?;
        Ok(())
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), AppError> {
        self.write_json_line(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))
        .await
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, AppError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);

        if let Err(err) = self
            .write_json_line(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            }))
            .await
        {
            self.pending.lock().await.remove(&id);
            return Err(err);
        }

        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(AppError::Internal("MCP response channel dropped".to_string())),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(AppError::Internal(format!("MCP request '{method}' timed out")))
            }
        }
    }

    /// Calls a tool on this MCP server, returning `(result_text, is_error)`.
    pub async fn call_tool(
        &self,
        tool_name: &str,
        arguments: Value,
    ) -> Result<(String, bool), AppError> {
        let res = self
            .request(
                "tools/call",
                json!({ "name": tool_name, "arguments": arguments }),
                CALL_TIMEOUT,
            )
            .await?;

        let is_error = res
            .get("isError")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut parts: Vec<String> = Vec::new();
        if let Some(arr) = res.get("content").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                    parts.push(text.to_string());
                }
            }
        }
        let text = if parts.is_empty() {
            res.to_string()
        } else {
            parts.join("\n")
        };
        Ok((text, is_error))
    }

    pub async fn shutdown(&self) {
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }
}

fn parse_tools_list(server_id: &str, server_name: &str, res: &Value) -> Vec<McpToolInfo> {
    let Some(arr) = res.get("tools").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let input_schema_json = item
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({ "type": "object", "properties": {} }))
                .to_string();
            Some(McpToolInfo {
                server_id: server_id.to_string(),
                server_name: server_name.to_string(),
                qualified_name: qualify_mcp_tool_name(server_id, &name),
                name,
                description,
                input_schema_json,
            })
        })
        .collect()
}
