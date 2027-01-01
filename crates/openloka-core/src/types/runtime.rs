use serde::{Deserialize, Serialize};

use crate::error::AppErrorPayload;

use super::hardware::{BackendKind, ExperienceRating, KvCacheType};
use super::model::{GgufMetadata, ModelProfile};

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
    pub lazy_mode: Option<String>,
    #[serde(default)]
    pub mmproj_path: Option<String>,
    #[serde(default)]
    pub image_max_tokens: Option<u32>,
    #[serde(default)]
    pub chat_template_override: Option<String>,
    #[serde(default)]
    pub ctx_checkpoints: Option<u32>,
    #[serde(default)]
    pub cache_ram_mib: Option<i32>,
    #[serde(default)]
    pub ple_path: Option<String>,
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
    pub lazy_mode: Option<String>,
    #[serde(default)]
    pub mmproj_path: Option<String>,
    #[serde(default)]
    pub image_max_tokens: Option<u32>,
    #[serde(default)]
    pub chat_template_override: Option<String>,
    #[serde(default)]
    pub no_warmup: bool,
    #[serde(default)]
    pub ctx_checkpoints: Option<u32>,
    #[serde(default)]
    pub cache_ram_mib: Option<i32>,
    #[serde(default)]
    pub ple_path: Option<String>,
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
