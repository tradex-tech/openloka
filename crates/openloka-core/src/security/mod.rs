pub mod format_gate;
pub mod gguf_audit;
pub mod onnx_audit;
pub mod trust;

pub use format_gate::{
    classify_repo_filename, validate_artifact_filename, ModelArtifactKind, RepoFileRisk,
};
pub use gguf_audit::{
    audit_chat_template, audit_gguf_header_bounds, safe_builtin_template_for_arch,
    GGUF_MAX_KV_PAIRS, GGUF_MAX_TEMPLATE_BYTES, GGUF_MAX_TENSORS,
};
pub use onnx_audit::{audit_onnx_bytes, audit_onnx_file};
pub use trust::{evaluate_repo_trust, levenshtein_distance, normalize_org_token, VERIFIED_ORGS};

use serde::{Deserialize, Serialize};

/// Trust classification for a model repository or local model artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum TrustTier {
    Verified,
    Community,
    HighRisk,
}

impl TrustTier {
    pub fn as_str(self) -> &'static str {
        match self {
            TrustTier::Verified => "verified",
            TrustTier::Community => "community",
            TrustTier::HighRisk => "high_risk",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "verified" => TrustTier::Verified,
            "high_risk" => TrustTier::HighRisk,
            _ => TrustTier::Community,
        }
    }
}

/// Severity of an individual static security audit finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Info,
    Warning,
    Critical,
}

/// A single structured finding emitted by OpenLoka's zero-telemetry security scanners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AuditFinding {
    pub code: String,
    pub severity: AuditSeverity,
    pub detail: String,
}

/// Unified security audit summary attached to remote search, preflight, and download verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct SecurityAuditReport {
    pub trust_tier: TrustTier,
    pub publisher: String,
    pub is_verified_publisher: bool,
    pub sha256_expected: Option<String>,
    pub sha256_verified: bool,
    pub template_audit_status: String,
    pub findings: Vec<AuditFinding>,
    pub blocked_by_default: bool,
    pub suggested_safe_template: Option<String>,
}

/// User-configurable security & publisher trust preferences (`Option A` secure by default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct SecuritySettings {
    pub block_high_risk: bool,
    pub trusted_publishers: Vec<String>,
    pub built_in_publishers: Vec<String>,
}

impl Default for SecuritySettings {
    fn default() -> Self {
        Self {
            block_high_risk: true,
            trusted_publishers: Vec::new(),
            built_in_publishers: VERIFIED_ORGS.iter().map(|s| s.to_string()).collect(),
        }
    }
}
