use serde::{Deserialize, Serialize};

use super::brand::BrandManifest;
use super::license::Entitlements;
use super::policy::{EffectivePolicy, PolicyLockEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum AuditEventKind {
    ModelStarted,
    ChatTurnCompleted,
    RagRetrieved,
    McpToolInvoked,
    GatewayRequest,
    PolicyBlocked,
    LicenseStateChanged,
}

/// Compliance audit event. Under `AuditDetailLevel::MetadataOnly` (Enterprise default),
/// `prompt_content` and `response_content` MUST remain `None` so audit logs never leak raw text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub timestamp_ms: i64,
    pub kind: AuditEventKind,
    pub actor_hash: Option<String>,
    pub model_id: Option<String>,
    pub model_sha256: Option<String>,
    #[serde(default)]
    pub knowledge_sources: Vec<String>,
    #[serde(default)]
    pub document_names: Vec<String>,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub duration_ms: Option<u64>,
    pub policy_key: Option<String>,
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_content: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeSourceKind {
    LocalProject,
    SharedReadOnly,
    OemPreloaded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeSourceCompatibility {
    Compatible,
    FtsOnlyDimensionMismatch,
    UnsupportedSchema,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeSourceDescriptor {
    pub source_id: String,
    pub label: String,
    pub kind: KnowledgeSourceKind,
    pub doc_count: u32,
    pub total_estimated_tokens: u32,
    pub embedding_model_id: String,
    pub embedding_dim: u32,
    pub compatibility: KnowledgeSourceCompatibility,
    pub version: Option<String>,
    pub read_only: bool,
    pub origin_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RuntimeContextSnapshot {
    pub brand: BrandManifest,
    pub entitlements: Entitlements,
    pub effective_policy: EffectivePolicy,
    pub locked_keys: Vec<PolicyLockEntry>,
    pub knowledge_sources: Vec<KnowledgeSourceDescriptor>,
}
