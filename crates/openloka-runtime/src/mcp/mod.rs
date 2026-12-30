pub mod client;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use openloka_core::{
    AppError, AuditEvent, AuditEventKind, McpPolicyMode, McpServerConfig, McpServerStatus,
    McpToolApprovalRequest, McpToolCallRecord, McpToolInfo, PolicyAction,
};
use serde_json::Value;
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

use crate::events::EventSink;
use crate::extensions::PolicyEngine;
use crate::hardware::current_timestamp_ms;
use crate::mcp::client::McpStdioClient;
use crate::store::Store;

const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);

/// Manages connected sandboxed stdio MCP servers and explicit tool-call approvals.
#[derive(Clone, Default)]
pub struct McpManager {
    clients: Arc<Mutex<HashMap<String, Arc<McpStdioClient>>>>,
    last_errors: Arc<Mutex<HashMap<String, String>>>,
    pending_approvals: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
    policy: PolicyEngine,
}

impl McpManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_policy(mut self, policy: PolicyEngine) -> Self {
        self.policy = policy;
        self
    }

    pub async fn connect_server(&self, config: &McpServerConfig) -> Result<McpServerStatus, AppError> {
        self.policy.enforce(
            None,
            &PolicyAction::ConnectMcpServer {
                command: config.command.clone(),
            },
            "mcpPolicy",
        )?;
        self.disconnect_server(&config.id).await;
        match McpStdioClient::connect(config).await {
            Ok(client) => {
                let tool_count = client.tools().await.len();
                self.clients
                    .lock()
                    .await
                    .insert(config.id.clone(), client);
                self.last_errors.lock().await.remove(&config.id);
                Ok(McpServerStatus {
                    id: config.id.clone(),
                    name: config.name.clone(),
                    connected: true,
                    enabled: config.enabled,
                    tool_count,
                    last_error: None,
                })
            }
            Err(err) => {
                self.last_errors
                    .lock()
                    .await
                    .insert(config.id.clone(), err.to_string());
                Err(err)
            }
        }
    }

    pub async fn disconnect_server(&self, server_id: &str) {
        if let Some(client) = self.clients.lock().await.remove(server_id) {
            client.shutdown().await;
        }
    }

    pub async fn disconnect_all(&self) {
        let clients: Vec<Arc<McpStdioClient>> = {
            let mut guard = self.clients.lock().await;
            guard.drain().map(|(_, c)| c).collect()
        };
        for c in clients {
            c.shutdown().await;
        }
        let mut approvals = self.pending_approvals.lock().await;
        for (_, tx) in approvals.drain() {
            let _ = tx.send(false);
        }
    }

    pub async fn list_statuses(&self, store: &Store) -> Result<Vec<McpServerStatus>, AppError> {
        let configs = store.list_mcp_servers()?;
        let clients = self.clients.lock().await.clone();
        let errors = self.last_errors.lock().await.clone();

        let mut out = Vec::with_capacity(configs.len());
        for cfg in configs {
            let (connected, tool_count) = match clients.get(&cfg.id) {
                Some(c) => (true, c.tools().await.len()),
                None => (false, 0),
            };
            out.push(McpServerStatus {
                id: cfg.id.clone(),
                name: cfg.name,
                connected,
                enabled: cfg.enabled,
                tool_count,
                last_error: errors.get(&cfg.id).cloned(),
            });
        }
        Ok(out)
    }

    pub async fn list_all_tools(&self) -> Vec<McpToolInfo> {
        if self.policy.resolve(None).0.mcp_policy == McpPolicyMode::Disabled {
            return Vec::new();
        }
        let clients: Vec<Arc<McpStdioClient>> = self.clients.lock().await.values().cloned().collect();
        let mut all = Vec::new();
        for client in clients {
            all.extend(client.tools().await);
        }
        all
    }

    /// Resolves a qualified OpenAI tool call name back to `(client, tool_info)`.
    pub async fn find_tool_by_qualified(
        &self,
        qualified_name: &str,
    ) -> Option<(Arc<McpStdioClient>, McpToolInfo)> {
        let clients: Vec<Arc<McpStdioClient>> = self.clients.lock().await.values().cloned().collect();
        for client in clients {
            for tool in client.tools().await {
                if tool.qualified_name == qualified_name {
                    return Some((client, tool));
                }
            }
        }
        None
    }

    pub async fn resolve_approval(&self, approval_id: &str, approved: bool) -> bool {
        if let Some(tx) = self.pending_approvals.lock().await.remove(approval_id) {
            tx.send(approved).is_ok()
        } else {
            false
        }
    }

    /// Resolves a tool and requests explicit user approval (unless `auto_approve` is true).
    /// Returns `Err(record)` when the tool is not found so callers can record the error directly.
    pub async fn request_approval_only(
        &self,
        request_id: &str,
        qualified_name: &str,
        arguments_json: &str,
        sink: &Arc<dyn EventSink>,
    ) -> Result<(Arc<McpStdioClient>, McpToolInfo, bool), McpToolCallRecord> {
        self.request_approval_with_policy(request_id, qualified_name, arguments_json, false, sink)
            .await
    }

    /// Risk-coupled approval variant: when `force_explicit` is `true`, overrides server
    /// `auto_approve` so unverified or flagged models can never invoke tools silently.
    pub async fn request_approval_with_policy(
        &self,
        request_id: &str,
        qualified_name: &str,
        arguments_json: &str,
        force_explicit: bool,
        sink: &Arc<dyn EventSink>,
    ) -> Result<(Arc<McpStdioClient>, McpToolInfo, bool), McpToolCallRecord> {
        let (eff_policy, _) = self.policy.resolve(None);
        if eff_policy.mcp_policy == McpPolicyMode::Disabled {
            self.policy.record_audit(
                None,
                AuditEvent {
                    timestamp_ms: current_timestamp_ms(),
                    kind: AuditEventKind::PolicyBlocked,
                    actor_hash: None,
                    model_id: None,
                    model_sha256: None,
                    knowledge_sources: Vec::new(),
                    document_names: Vec::new(),
                    prompt_tokens: None,
                    completion_tokens: None,
                    duration_ms: None,
                    policy_key: Some("mcpPolicy".to_string()),
                    detail: Some(format!("Blocked MCP tool call: {qualified_name}")),
                    prompt_content: None,
                    response_content: None,
                },
            );
            return Err(McpToolCallRecord {
                server_name: "policy".to_string(),
                tool_name: qualified_name.to_string(),
                arguments_json: arguments_json.to_string(),
                result_text: "External MCP tools are disabled by organization policy.".to_string(),
                is_error: true,
                approved: false,
            });
        }

        let Some((client, tool)) = self.find_tool_by_qualified(qualified_name).await else {
            return Err(McpToolCallRecord {
                server_name: "unknown".to_string(),
                tool_name: qualified_name.to_string(),
                arguments_json: arguments_json.to_string(),
                result_text: format!("Tool not found: {qualified_name}"),
                is_error: true,
                approved: false,
            });
        };

        let effective_force_explicit =
            force_explicit || eff_policy.mcp_policy == McpPolicyMode::ForceManualApproval;

        let approved = if client.auto_approve() && !effective_force_explicit {
            true
        } else {
            let approval_id = Uuid::new_v4().to_string();
            let (tx, rx) = oneshot::channel();
            self.pending_approvals
                .lock()
                .await
                .insert(approval_id.clone(), tx);

            let req = McpToolApprovalRequest {
                approval_id: approval_id.clone(),
                request_id: request_id.to_string(),
                server_id: client.server_id().to_string(),
                server_name: client.server_name().to_string(),
                tool_name: tool.name.clone(),
                arguments_json: arguments_json.to_string(),
            };
            if let Ok(val) = serde_json::to_value(&req) {
                sink.emit_json("mcp://approval-needed", val);
            }

            match tokio::time::timeout(APPROVAL_TIMEOUT, rx).await {
                Ok(Ok(allowed)) => allowed,
                _ => {
                    self.pending_approvals.lock().await.remove(&approval_id);
                    false
                }
            }
        };

        Ok((client, tool, approved))
    }

    /// Executes an already-approved (or records a denied) MCP tool call.
    pub async fn execute_approved_call(
        &self,
        client: Arc<McpStdioClient>,
        tool: McpToolInfo,
        arguments_json: &str,
        approved: bool,
    ) -> McpToolCallRecord {
        if !approved {
            return McpToolCallRecord {
                server_name: client.server_name().to_string(),
                tool_name: tool.name,
                arguments_json: arguments_json.to_string(),
                result_text: "Tool call denied by user.".to_string(),
                is_error: true,
                approved: false,
            };
        }

        let parsed_args: Value = serde_json::from_str(arguments_json)
            .unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
        match client.call_tool(&tool.name, parsed_args).await {
            Ok((result_text, is_error)) => McpToolCallRecord {
                server_name: client.server_name().to_string(),
                tool_name: tool.name,
                arguments_json: arguments_json.to_string(),
                result_text,
                is_error,
                approved: true,
            },
            Err(err) => McpToolCallRecord {
                server_name: client.server_name().to_string(),
                tool_name: tool.name,
                arguments_json: arguments_json.to_string(),
                result_text: err.to_string(),
                is_error: true,
                approved: true,
            },
        }
    }

    /// Executes an MCP tool call with explicit user approval unless `auto_approve` is true.
    pub async fn request_approval_and_call(
        &self,
        request_id: &str,
        qualified_name: &str,
        arguments_json: &str,
        sink: &Arc<dyn EventSink>,
    ) -> McpToolCallRecord {
        match self
            .request_approval_only(request_id, qualified_name, arguments_json, sink)
            .await
        {
            Ok((client, tool, approved)) => {
                self.execute_approved_call(client, tool, arguments_json, approved)
                    .await
            }
            Err(err_record) => err_record,
        }
    }
}
