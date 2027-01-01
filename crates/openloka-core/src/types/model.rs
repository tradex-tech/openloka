use serde::{Deserialize, Serialize};

use super::hardware::{BackendKind, EngineKind, ExperienceRating, MirrorId, ModelSourceType, QuantQualityTier};
use super::runtime::LaunchPlan;

/// Schema version for parsed `GgufMetadata`. Bump whenever new structural
/// fields are extracted so stale SQLite rows auto-refresh from disk on use.
pub const GGUF_METADATA_SCHEMA_VERSION: u32 = 2;

/// Sampling defaults embedded directly in a GGUF file's `general.sampling.*` metadata.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct GgufSamplingDefaults {
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<u32>,
    pub min_p: Option<f32>,
    pub repeat_penalty: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct GgufMetadata {
    pub file_path: String,
    pub general_name: Option<String>,
    pub architecture: String,
    pub file_type: Option<u32>,
    pub quant_label: String,
    pub quant_quality_tier: QuantQualityTier,
    pub gguf_version: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub tensor_count: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub metadata_kv_count: u64,
    pub block_count: u32,
    pub context_length: u32,
    pub embedding_length: u32,
    pub head_count: Option<u32>,
    pub head_count_kv: Option<u32>,
    pub key_length: Option<u32>,
    pub value_length: Option<u32>,
    pub expert_count: Option<u32>,
    pub expert_used_count: Option<u32>,
    pub is_moe: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_file_bytes: u64,
    pub shard_count: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub non_expert_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub expert_bytes_total: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub embedding_and_output_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub per_layer_expert_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub per_layer_total_bytes: u64,
    #[serde(default)]
    pub tokenizer_model: Option<String>,
    #[serde(default)]
    pub vocab_size: Option<u32>,
    #[serde(default)]
    pub metadata_schema_version: u32,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub per_layer_embd_bytes: u64,
    #[serde(default)]
    pub kv_attention_layers: Option<u32>,
    #[serde(default)]
    pub sliding_window: Option<u32>,
    #[serde(default)]
    pub nextn_predict_layers: Option<u32>,
    #[serde(default)]
    pub general_type: Option<String>,
    #[serde(default)]
    pub sampling_defaults: Option<GgufSamplingDefaults>,
}

impl GgufMetadata {
    /// Model byte footprint excluding lazy-offloadable per-layer embedding tables (e.g. Engram).
    pub fn resident_model_bytes(&self) -> u64 {
        self.total_file_bytes.saturating_sub(self.per_layer_embd_bytes)
    }

    /// Returns true when this GGUF declares lazy-offloadable per-layer embedding tensors.
    pub fn has_lazy_offloadable_embd(&self) -> bool {
        self.per_layer_embd_bytes > 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ModelProfile {
    pub profile_id: String,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub min_p: f32,
    pub repeat_penalty: f32,
    pub strip_history_thinking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct EngineRecord {
    pub id: String,
    pub kind: EngineKind,
    pub version: String,
    pub backend: BackendKind,
    pub binary_path: String,
    pub sha256: Option<String>,
    pub is_active: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub installed_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct EngineReleaseInfo {
    pub release_id: String,
    pub kind: EngineKind,
    pub version: String,
    pub backend: BackendKind,
    pub asset_name: String,
    pub download_url: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ScannedModel {
    pub id: String,
    pub display_name: String,
    pub path: String,
    pub source_type: ModelSourceType,
    pub directory_id: Option<String>,
    pub metadata: GgufMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub models: Vec<ScannedModel>,
    pub custom_count: usize,
    pub ollama_count: usize,
    pub lmstudio_count: usize,
    pub skipped_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RemoteFitEstimate {
    pub rating: ExperienceRating,
    pub fit_score: u8,
    pub quant_tier: QuantQualityTier,
    pub is_best_for_hardware: bool,
    pub is_likely_moe: bool,
    pub reason_code: Option<String>,
    #[serde(default)]
    pub best_reason_code: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RemoteFitFilter {
    /// Strict `Fast` and `Smooth` tiers only (excludes `UsableSlow`, `NvmeStretch`, and `NotRecommended`).
    FastSmooth,
    /// All tiers runnable on this machine (`Fast`, `Smooth`, `UsableSlow`, `NvmeStretch`), excluding `NotRecommended`.
    #[default]
    Runnable,
    /// Unfiltered across all hardware ratings including `NotRecommended`.
    All,
}

impl RemoteFitFilter {
    /// Returns `true` when `rating` satisfies this hardware fit filter level.
    pub fn matches(self, rating: ExperienceRating) -> bool {
        match self {
            Self::FastSmooth => matches!(rating, ExperienceRating::Fast | ExperienceRating::Smooth),
            Self::Runnable => rating != ExperienceRating::NotRecommended,
            Self::All => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RemoteSortBy {
    #[default]
    BestFit,
    Recent,
    Downloads,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelResult {
    pub repo_id: String,
    pub filename: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
    pub shard_count: u32,
    pub quant_label: String,
    pub quant_quality_tier: QuantQualityTier,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub downloads: u64,
    pub mirror: MirrorId,
    pub fit: RemoteFitEstimate,
    pub is_best_for_hardware: bool,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub security: Option<crate::security::SecurityAuditReport>,
    #[serde(default)]
    pub traits: Vec<crate::ModelTrait>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub repo_updated_at_ms: Option<i64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub updated_at_ms: Option<i64>,
    #[serde(default)]
    pub update_summary: Option<String>,
    #[serde(default)]
    pub is_latest_update: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PreFlightResult {
    pub exact_header: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes_fetched: u64,
    pub fallback_reason: Option<String>,
    pub metadata: Option<GgufMetadata>,
    pub plan: Option<LaunchPlan>,
    pub l1_estimate: RemoteFitEstimate,
    #[serde(default)]
    pub security: Option<crate::security::SecurityAuditReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub task_id: String,
    pub repo_id: String,
    pub filename: String,
    pub mirror: MirrorId,
    pub url: String,
    pub dest_path: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub downloaded_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub speed_bps: u64,
    pub status: DownloadStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "lowercase")]
pub enum DirectorySourceType {
    Custom,
    Ollama,
    LmStudio,
    Managed,
}

impl DirectorySourceType {
    pub fn as_str(self) -> &'static str {
        match self {
            DirectorySourceType::Custom => "custom",
            DirectorySourceType::Ollama => "ollama",
            DirectorySourceType::LmStudio => "lmstudio",
            DirectorySourceType::Managed => "managed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ModelDirectory {
    pub id: String,
    pub path: String,
    pub source_type: DirectorySourceType,
    pub read_only: bool,
    pub enabled: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ModelRecord {
    pub id: String,
    pub display_name: String,
    pub path: String,
    pub source_type: ModelSourceType,
    pub directory_id: Option<String>,
    pub architecture: Option<String>,
    pub quant_label: Option<String>,
    pub quant_quality_tier: QuantQualityTier,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub file_size_bytes: u64,
    pub shard_count: u32,
    pub is_moe: bool,
    pub block_count: Option<u32>,
    pub expert_count: Option<u32>,
    pub max_context_len: Option<u32>,
    pub metadata: Option<GgufMetadata>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_used_at: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[serde(default)]
    pub trust_tier: Option<crate::security::TrustTier>,
    #[serde(default)]
    pub sha256_verified: bool,
    #[serde(default)]
    pub template_audit_status: Option<String>,
    #[serde(default)]
    pub force_safe_template: bool,
    #[serde(default)]
    pub traits: Vec<crate::ModelTrait>,
}
