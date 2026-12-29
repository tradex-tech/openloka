use serde::{Deserialize, Serialize};

use crate::error::AppErrorPayload;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    Cuda,
    Vulkan,
    Rocm,
    Metal,
    #[serde(rename = "openvino")]
    OpenVino,
    Cpu,
}

impl BackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BackendKind::Cuda => "cuda",
            BackendKind::Vulkan => "vulkan",
            BackendKind::Rocm => "rocm",
            BackendKind::Metal => "metal",
            BackendKind::OpenVino => "openvino",
            BackendKind::Cpu => "cpu",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "cuda" => BackendKind::Cuda,
            "vulkan" => BackendKind::Vulkan,
            "rocm" | "hip" => BackendKind::Rocm,
            "metal" => BackendKind::Metal,
            "openvino" => BackendKind::OpenVino,
            _ => BackendKind::Cpu,
        }
    }

    /// Returns the safe fallback backend if this backend fails its smoke probe.
    pub fn fallback(self) -> Option<Self> {
        match self {
            BackendKind::Cuda | BackendKind::Rocm | BackendKind::OpenVino => {
                Some(BackendKind::Vulkan)
            }
            BackendKind::Vulkan | BackendKind::Metal => Some(BackendKind::Cpu),
            BackendKind::Cpu => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
pub enum EngineKind {
    #[serde(rename = "llama.cpp")]
    LlamaCpp,
    #[serde(rename = "ik_llama.cpp")]
    IkLlamaCpp,
    #[serde(rename = "sd.cpp")]
    SdCpp,
    #[serde(rename = "realesrgan")]
    RealEsrgan,
    #[serde(rename = "mlx")]
    Mlx,
    #[serde(rename = "strata")]
    Strata,
    #[serde(rename = "edge0")]
    Edge0,
}

impl EngineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EngineKind::LlamaCpp => "llama.cpp",
            EngineKind::IkLlamaCpp => "ik_llama.cpp",
            EngineKind::SdCpp => "sd.cpp",
            EngineKind::RealEsrgan => "realesrgan",
            EngineKind::Mlx => "mlx",
            EngineKind::Strata => "strata",
            EngineKind::Edge0 => "edge0",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum ExperienceRating {
    Fast,
    Smooth,
    UsableSlow,
    NvmeStretch,
    NotRecommended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
pub enum KvCacheType {
    #[serde(rename = "f16")]
    F16,
    #[serde(rename = "q8_0")]
    Q8_0,
    #[serde(rename = "iq4_nl")]
    Iq4Nl,
    #[serde(rename = "q4_0")]
    Q4_0,
}

impl KvCacheType {
    pub fn as_cli_value(self) -> &'static str {
        match self {
            KvCacheType::F16 => "f16",
            KvCacheType::Q8_0 => "q8_0",
            KvCacheType::Iq4Nl => "iq4_nl",
            KvCacheType::Q4_0 => "q4_0",
        }
    }

    pub fn bytes_per_element(self) -> f64 {
        match self {
            KvCacheType::F16 => 2.0,
            KvCacheType::Q8_0 => 1.0625,
            KvCacheType::Iq4Nl => 0.5625,
            KvCacheType::Q4_0 => 0.5625,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum QuantQualityTier {
    Lossless,
    DynamicImatrix,
    BalancedRecommended,
    DegradedWarning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
pub enum MirrorId {
    #[serde(rename = "huggingface")]
    HuggingFace,
    #[serde(rename = "hf-mirror")]
    HfMirror,
    #[serde(rename = "modelscope")]
    ModelScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "lowercase")]
pub enum ModelSourceType {
    Custom,
    Ollama,
    LmStudio,
    Downloaded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapter {
    pub index: usize,
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub dedicated_vram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub shared_system_memory_bytes: u64,
    pub is_integrated: bool,
    pub is_software_adapter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub os: String,
    pub arch: String,
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub p_core_count: usize,
    pub logical_cores: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub free_ram_bytes: u64,
    pub gpus: Vec<GpuAdapter>,
    pub selected_gpu_index: Option<usize>,
    pub available_backends: Vec<BackendKind>,
    pub recommended_backend: BackendKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub captured_at_ms: i64,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub commit_total_bytes: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub commit_available_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct HardwareBudgetSummary {
    pub recommended_backend: BackendKind,
    pub is_unified_memory: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub safe_gpu_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub safe_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub max_fast_model_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub max_smooth_moe_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct MemoryReading {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub free_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub gpu_vram_used_bytes: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub gpu_vram_budget_bytes: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub captured_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct MemoryProcessEntry {
    pub name: String,
    pub process_name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub memory_bytes: u64,
    pub process_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct MemoryUsageReport {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub free_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub used_ram_bytes: u64,
    pub top_processes: Vec<MemoryProcessEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PlanOverrides {
    pub backend: Option<BackendKind>,
    pub context_length: Option<u32>,
    pub gpu_layers: Option<u32>,
    pub n_cpu_moe: Option<Option<u32>>,
    pub cpu_moe_all: Option<bool>,
    pub flash_attention: Option<bool>,
    pub kv_cache_type: Option<KvCacheType>,
    #[serde(default)]
    pub kv_cache_type_v: Option<KvCacheType>,
    pub threads: Option<u32>,
    pub threads_batch: Option<u32>,
    pub batch_size: Option<u32>,
    pub ubatch_size: Option<u32>,
    #[serde(default)]
    pub draft_model_path: Option<String>,
    #[serde(default)]
    pub spec_type: Option<String>,
    #[serde(default)]
    pub spec_draft_n_max: Option<u32>,
    #[serde(default)]
    pub moe_cache_mib: Option<u32>,
    #[serde(default)]
    pub load_mode: Option<String>,
    #[serde(default)]
    pub mmproj_path: Option<String>,
    #[serde(default)]
    pub image_max_tokens: Option<u32>,
    #[serde(default)]
    pub chat_template_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    pub backend: BackendKind,
    pub selected_gpu_index: Option<usize>,
    pub main_gpu_flag: Option<usize>,
    pub is_unified_memory: bool,
    pub context_length: u32,
    pub gpu_layers: u32,
    pub n_cpu_moe: Option<u32>,
    pub cpu_moe_all: bool,
    pub flash_attention: bool,
    pub kv_cache_type: KvCacheType,
    pub threads: u32,
    pub threads_batch: u32,
    pub batch_size: u32,
    pub ubatch_size: u32,
    pub parallel_slots: u32,
    pub cache_reuse: u32,
    #[serde(default)]
    pub swa_full: bool,
    pub mmap: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub estimated_kv_cache_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub estimated_gpu_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub estimated_ram_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub safe_gpu_budget_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub safe_ram_budget_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub os_reserve_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_system_ram_bytes: u64,
    pub experience_rating: ExperienceRating,
    pub warnings: Vec<String>,
    pub profile: ModelProfile,
    pub fallback_level: u8,
    pub draft_model_path: Option<String>,
    #[serde(default)]
    pub moe_cache_fit: bool,
    #[serde(default)]
    pub moe_cache_mib: Option<u32>,
    #[serde(default)]
    pub moe_cache_cpu_share: Option<f32>,
    #[serde(default)]
    pub spec_type: Option<String>,
    #[serde(default)]
    pub spec_draft_n_max: Option<u32>,
    #[serde(default)]
    pub spec_draft_p_min: Option<f32>,
    #[serde(default)]
    pub spec_draft_kv_type: Option<KvCacheType>,
    #[serde(default)]
    pub slot_save_path: Option<String>,
    #[serde(default)]
    pub memory_tier_mode: Option<crate::planner::moe_tier::MemoryTierMode>,
    #[serde(default)]
    pub tensor_overrides: Vec<String>,
    #[serde(default)]
    pub kv_cache_type_v: Option<KvCacheType>,
    #[serde(default)]
    pub load_mode: Option<String>,
    #[serde(default)]
    pub mmproj_path: Option<String>,
    #[serde(default)]
    pub image_max_tokens: Option<u32>,
    #[serde(default)]
    pub chat_template_override: Option<String>,
    #[serde(default)]
    pub no_warmup: bool,
    pub cli_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct InspectAndPlanResult {
    pub metadata: GgufMetadata,
    pub plan: LaunchPlan,
    pub parse_ms: f64,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
#[serde(rename_all = "snake_case")]
pub enum RuntimeStateKind {
    Idle,
    Starting,
    Running,
    FallingBack,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub state: RuntimeStateKind,
    pub active_model_id: Option<String>,
    pub active_model_name: Option<String>,
    pub active_engine_id: Option<String>,
    pub active_profile: Option<ModelProfile>,
    pub plan: Option<LaunchPlan>,
    pub last_error: Option<AppErrorPayload>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub idle_seconds_remaining: Option<u64>,
    #[serde(default)]
    pub supports_vision: bool,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub system_prompt: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub model_id: Option<String>,
    pub system_prompt: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
}

impl MessageRole {
    pub fn as_str(self) -> &'static str {
        match self {
            MessageRole::System => "system",
            MessageRole::User => "user",
            MessageRole::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct ChatMetrics {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ttft_ms: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub duration_ms: u64,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub prompt_tokens_per_sec: Option<f64>,
    pub tokens_per_sec: f64,
    pub peak_vram_mb: Option<u32>,
    pub peak_ram_mb: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct MessageRecord {
    pub id: String,
    pub conversation_id: String,
    pub role: MessageRole,
    pub content: String,
    pub thinking_content: Option<String>,
    pub model_id: Option<String>,
    pub metrics: Option<ChatMetrics>,
    #[serde(default)]
    pub attachments: Vec<crate::vision::ChatImageAttachment>,
    #[serde(default)]
    pub citations: Vec<crate::rag::RagCitation>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum ThinkingBudget {
    #[default]
    Auto,
    Off,
    Concise,
    Deep,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct SamplingOverrides {
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<u32>,
    pub min_p: Option<f32>,
    pub repeat_penalty: Option<f32>,
    pub max_tokens: Option<u32>,
    pub strip_history_thinking: Option<bool>,
    #[serde(default)]
    pub thinking_budget: Option<ThinkingBudget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct GatewayStatus {
    pub running: bool,
    pub bind_host: String,
    pub port: u16,
    pub base_url: String,
    pub auth_required: bool,
    pub idle_unload_minutes: u32,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub idle_seconds_remaining: Option<u64>,
    pub auto_load_enabled: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub request_count: u64,
    pub active_model_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkResult {
    pub model_name: String,
    pub backend: BackendKind,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ttft_ms: u64,
    pub prompt_tokens_per_sec: f64,
    pub decode_tokens_per_sec: f64,
    pub peak_vram_mb: Option<u32>,
    pub peak_ram_mb: Option<u32>,
}
