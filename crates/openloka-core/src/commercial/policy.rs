use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum McpPolicyMode {
    #[default]
    UserControlled,
    ForceManualApproval,
    AllowlistOnly,
    Disabled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum GatewayPolicyMode {
    #[default]
    LoopbackOptionalKey,
    LoopbackRequireKey,
    AllowLanWithKey,
    Disabled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum AuditDetailLevel {
    #[default]
    Off,
    MetadataOnly,
    FullContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum PolicySourceTier {
    SystemDefault,
    UserPreference,
    EnterprisePolicyFile,
    OsGroupPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PolicyLockEntry {
    pub key: String,
    pub source: PolicySourceTier,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PolicyOverrides {
    pub allow_remote_downloads: Option<bool>,
    pub allowed_publishers: Option<Vec<String>>,
    pub require_sha256: Option<bool>,
    pub allow_unverified_local_models: Option<bool>,
    pub force_rag_strict_grounding: Option<bool>,
    pub mcp_policy: Option<McpPolicyMode>,
    pub mcp_allowed_commands: Option<Vec<String>>,
    pub gateway_policy: Option<GatewayPolicyMode>,
    pub gateway_allowed_cors_origins: Option<Vec<String>>,
    pub audit_detail_level: Option<AuditDetailLevel>,
    pub hidden_nav_tabs: Option<Vec<String>>,
    pub show_community_links: Option<bool>,
    #[serde(default)]
    pub shared_kb_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPolicySettings {
    pub strict_sha256: Option<bool>,
    pub allow_remote_downloads: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct EffectivePolicy {
    pub allow_remote_downloads: bool,
    pub allowed_publishers: Vec<String>,
    pub require_sha256: bool,
    pub allow_unverified_local_models: bool,
    pub force_rag_strict_grounding: bool,
    pub mcp_policy: McpPolicyMode,
    pub mcp_allowed_commands: Vec<String>,
    pub gateway_policy: GatewayPolicyMode,
    pub gateway_allowed_cors_origins: Vec<String>,
    pub audit_detail_level: AuditDetailLevel,
    pub hidden_nav_tabs: Vec<String>,
    pub show_community_links: bool,
    pub shared_kb_paths: Vec<String>,
}

impl Default for EffectivePolicy {
    fn default() -> Self {
        Self::community_default()
    }
}

impl EffectivePolicy {
    pub fn community_default() -> Self {
        Self {
            allow_remote_downloads: true,
            allowed_publishers: Vec::new(),
            require_sha256: false,
            allow_unverified_local_models: true,
            force_rag_strict_grounding: false,
            mcp_policy: McpPolicyMode::UserControlled,
            mcp_allowed_commands: Vec::new(),
            gateway_policy: GatewayPolicyMode::LoopbackOptionalKey,
            gateway_allowed_cors_origins: Vec::new(),
            audit_detail_level: AuditDetailLevel::Off,
            hidden_nav_tabs: Vec::new(),
            show_community_links: true,
            shared_kb_paths: Vec::new(),
        }
    }

    /// Evaluates whether a runtime action is permitted under this resolved policy.
    pub fn evaluate(&self, action: &PolicyAction) -> Result<(), String> {
        match action {
            PolicyAction::RemoteDownload { repo_id, has_sha256 } => {
                if !self.allow_remote_downloads {
                    return Err(
                        "Remote downloads are disabled by organization policy. Please deploy preloaded packages."
                            .to_string(),
                    );
                }
                if let Some(repo) = repo_id.as_deref() {
                    if !self.allowed_publishers.is_empty() {
                        let publisher = repo.split('/').next().unwrap_or(repo).trim();
                        let allowed = self
                            .allowed_publishers
                            .iter()
                            .any(|p| p.trim().eq_ignore_ascii_case(publisher));
                        if !allowed {
                            return Err(format!(
                                "Publisher '{publisher}' is not in the organization's approved model publishers list."
                            ));
                        }
                    }
                }
                if self.require_sha256 && !has_sha256 {
                    return Err(
                        "Organization policy requires verified SHA-256 checksums for all downloads."
                            .to_string(),
                    );
                }
                Ok(())
            }
            PolicyAction::LoadLocalModel {
                is_trusted_dir,
                sha256_verified,
            } => {
                if !self.allow_unverified_local_models && !(*is_trusted_dir || *sha256_verified) {
                    return Err(
                        "Loading unverified external local models is blocked by organization policy."
                            .to_string(),
                    );
                }
                Ok(())
            }
            PolicyAction::DisableRagStrictGrounding => {
                if self.force_rag_strict_grounding {
                    return Err(
                        "RAG strict grounding is enforced by organization policy and cannot be disabled."
                            .to_string(),
                    );
                }
                Ok(())
            }
            PolicyAction::ConnectMcpServer { command } => match self.mcp_policy {
                McpPolicyMode::Disabled => {
                    Err("External MCP servers are disabled by organization policy.".to_string())
                }
                McpPolicyMode::AllowlistOnly => {
                    let cmd_norm = normalize_cmd(command);
                    let ok = self
                        .mcp_allowed_commands
                        .iter()
                        .any(|allowed| normalize_cmd(allowed) == cmd_norm);
                    if ok {
                        Ok(())
                    } else {
                        Err(format!(
                            "MCP server command '{command}' is not in the organization allowlist."
                        ))
                    }
                }
                McpPolicyMode::UserControlled | McpPolicyMode::ForceManualApproval => Ok(()),
            },
            PolicyAction::AutoApproveMcpTool => match self.mcp_policy {
                McpPolicyMode::Disabled => {
                    Err("External MCP servers are disabled by organization policy.".to_string())
                }
                McpPolicyMode::ForceManualApproval => Err(
                    "Automatic MCP tool approval is prohibited by organization policy."
                        .to_string(),
                ),
                McpPolicyMode::UserControlled | McpPolicyMode::AllowlistOnly => Ok(()),
            },
            PolicyAction::StartGateway {
                bind_host,
                has_api_key,
            } => match self.gateway_policy {
                GatewayPolicyMode::Disabled => {
                    Err("Local HTTP API Gateway is disabled by organization policy.".to_string())
                }
                GatewayPolicyMode::LoopbackRequireKey => {
                    if !is_loopback_host(bind_host) {
                        return Err(
                            "Organization policy restricts the HTTP Gateway to 127.0.0.1 loopback."
                                .to_string(),
                        );
                    }
                    if !has_api_key {
                        return Err(
                            "Organization policy requires a non-empty API key for the HTTP Gateway."
                                .to_string(),
                        );
                    }
                    Ok(())
                }
                GatewayPolicyMode::AllowLanWithKey => {
                    if !has_api_key {
                        return Err(
                            "Organization policy requires a non-empty API key when LAN Gateway access is enabled."
                                .to_string(),
                        );
                    }
                    Ok(())
                }
                GatewayPolicyMode::LoopbackOptionalKey => Ok(()),
            },
            PolicyAction::AccessTab { nav_id } => {
                let blocked = self
                    .hidden_nav_tabs
                    .iter()
                    .any(|t| t.trim().eq_ignore_ascii_case(nav_id.trim()));
                if blocked {
                    Err(format!(
                        "Navigation tab '{}' is hidden by organization policy.",
                        nav_id.trim()
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyAction {
    RemoteDownload {
        repo_id: Option<String>,
        has_sha256: bool,
    },
    LoadLocalModel {
        is_trusted_dir: bool,
        sha256_verified: bool,
    },
    DisableRagStrictGrounding,
    ConnectMcpServer {
        command: String,
    },
    AutoApproveMcpTool,
    StartGateway {
        bind_host: String,
        has_api_key: bool,
    },
    AccessTab {
        nav_id: String,
    },
}

/// Pure 4-tier policy resolver (OS GPO > Signed Enterprise File > User Preference > Default).
/// Lower tiers can NEVER override a lock set by `EnterprisePolicyFile` or `OsGroupPolicy`.
pub fn resolve_effective_policy(
    os_gpo: Option<&PolicyOverrides>,
    enterprise_file: Option<&PolicyOverrides>,
    user: &UserPolicySettings,
    brand_default_show_links: bool,
) -> (EffectivePolicy, Vec<PolicyLockEntry>) {
    let mut eff = EffectivePolicy::community_default();
    eff.show_community_links = brand_default_show_links;
    let mut locks: Vec<PolicyLockEntry> = Vec::new();

    // Layer 3: User preferences (unlocked).
    if let Some(v) = user.allow_remote_downloads {
        eff.allow_remote_downloads = v;
    }
    if let Some(v) = user.strict_sha256 {
        eff.require_sha256 = v;
    }

    // Layer 2 (Enterprise file) then Layer 1 (OS GPO — highest priority).
    apply_tier(&mut eff, &mut locks, enterprise_file, PolicySourceTier::EnterprisePolicyFile);
    apply_tier(&mut eff, &mut locks, os_gpo, PolicySourceTier::OsGroupPolicy);

    (eff, locks)
}

fn apply_tier(
    eff: &mut EffectivePolicy,
    locks: &mut Vec<PolicyLockEntry>,
    tier_opt: Option<&PolicyOverrides>,
    source: PolicySourceTier,
) {
    let Some(t) = tier_opt else {
        return;
    };
    if let Some(v) = t.allow_remote_downloads {
        eff.allow_remote_downloads = v;
        upsert_lock(locks, "allowRemoteDownloads", source);
    }
    if let Some(ref v) = t.allowed_publishers {
        eff.allowed_publishers = v.clone();
        upsert_lock(locks, "allowedPublishers", source);
    }
    if let Some(v) = t.require_sha256 {
        eff.require_sha256 = v;
        upsert_lock(locks, "requireSha256", source);
    }
    if let Some(v) = t.allow_unverified_local_models {
        eff.allow_unverified_local_models = v;
        upsert_lock(locks, "allowUnverifiedLocalModels", source);
    }
    if let Some(v) = t.force_rag_strict_grounding {
        eff.force_rag_strict_grounding = v;
        upsert_lock(locks, "forceRagStrictGrounding", source);
    }
    if let Some(v) = t.mcp_policy {
        eff.mcp_policy = v;
        upsert_lock(locks, "mcpPolicy", source);
    }
    if let Some(ref v) = t.mcp_allowed_commands {
        eff.mcp_allowed_commands = v.clone();
        upsert_lock(locks, "mcpAllowedCommands", source);
    }
    if let Some(v) = t.gateway_policy {
        eff.gateway_policy = v;
        upsert_lock(locks, "gatewayPolicy", source);
    }
    if let Some(ref v) = t.gateway_allowed_cors_origins {
        eff.gateway_allowed_cors_origins = v.clone();
        upsert_lock(locks, "gatewayAllowedCorsOrigins", source);
    }
    if let Some(v) = t.audit_detail_level {
        eff.audit_detail_level = v;
        upsert_lock(locks, "auditDetailLevel", source);
    }
    if let Some(ref v) = t.hidden_nav_tabs {
        eff.hidden_nav_tabs = v.clone();
        upsert_lock(locks, "hiddenNavTabs", source);
    }
    if let Some(v) = t.show_community_links {
        eff.show_community_links = v;
        upsert_lock(locks, "showCommunityLinks", source);
    }
    if let Some(ref v) = t.shared_kb_paths {
        eff.shared_kb_paths = v.clone();
        upsert_lock(locks, "sharedKbPaths", source);
    }
}

fn upsert_lock(locks: &mut Vec<PolicyLockEntry>, key: &str, source: PolicySourceTier) {
    if let Some(existing) = locks.iter_mut().find(|e| e.key == key) {
        existing.source = source;
    } else {
        locks.push(PolicyLockEntry {
            key: key.to_string(),
            source,
            reason: None,
        });
    }
}

fn normalize_cmd(cmd: &str) -> String {
    let base = cmd.trim().rsplit(['/', '\\']).next().unwrap_or(cmd.trim());
    base.trim_end_matches(".exe")
        .trim_end_matches(".cmd")
        .to_ascii_lowercase()
}

pub fn is_loopback_host(host: &str) -> bool {
    matches!(host.trim(), "127.0.0.1" | "::1" | "localhost")
}
