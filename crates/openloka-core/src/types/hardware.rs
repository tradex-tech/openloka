use serde::{Deserialize, Serialize};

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
