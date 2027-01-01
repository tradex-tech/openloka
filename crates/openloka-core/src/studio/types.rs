use serde::{Deserialize, Serialize};

use crate::types::{BackendKind, DownloadStatus, ExperienceRating, MirrorId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioMediaType {
    Image,
    Video,
}

impl StudioMediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioMediaType::Image => "image",
            StudioMediaType::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "video" => StudioMediaType::Video,
            _ => StudioMediaType::Image,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioModelRole {
    T2i,
    Edit,
    Inpaint,
    BgRemove,
    Erase,
    Upscale,
    Video,
}

impl StudioModelRole {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioModelRole::T2i => "t2i",
            StudioModelRole::Edit => "edit",
            StudioModelRole::Inpaint => "inpaint",
            StudioModelRole::BgRemove => "bg_remove",
            StudioModelRole::Erase => "erase",
            StudioModelRole::Upscale => "upscale",
            StudioModelRole::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "edit" => StudioModelRole::Edit,
            "inpaint" => StudioModelRole::Inpaint,
            "bg_remove" => StudioModelRole::BgRemove,
            "erase" => StudioModelRole::Erase,
            "upscale" => StudioModelRole::Upscale,
            "video" => StudioModelRole::Video,
            _ => StudioModelRole::T2i,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
pub enum StudioEngineKind {
    #[serde(rename = "sd.cpp")]
    SdCpp,
    #[serde(rename = "onnx")]
    Onnx,
    #[serde(rename = "realesrgan")]
    RealEsrgan,
}

impl StudioEngineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioEngineKind::SdCpp => "sd.cpp",
            StudioEngineKind::Onnx => "onnx",
            StudioEngineKind::RealEsrgan => "realesrgan",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "onnx" => StudioEngineKind::Onnx,
            "realesrgan" => StudioEngineKind::RealEsrgan,
            _ => StudioEngineKind::SdCpp,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioModelSource {
    Downloaded,
    Custom,
    Imported,
}

impl StudioModelSource {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioModelSource::Downloaded => "downloaded",
            StudioModelSource::Custom => "custom",
            StudioModelSource::Imported => "imported",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "downloaded" => StudioModelSource::Downloaded,
            "imported" => StudioModelSource::Imported,
            _ => StudioModelSource::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioOperation {
    Import,
    T2i,
    I2i,
    Edit,
    Inpaint,
    Erase,
    Outpaint,
    BgRemove,
    Upscale,
    QuickEdit,
    Video,
}

impl StudioOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioOperation::Import => "import",
            StudioOperation::T2i => "t2i",
            StudioOperation::I2i => "i2i",
            StudioOperation::Edit => "edit",
            StudioOperation::Inpaint => "inpaint",
            StudioOperation::Erase => "erase",
            StudioOperation::Outpaint => "outpaint",
            StudioOperation::BgRemove => "bg_remove",
            StudioOperation::Upscale => "upscale",
            StudioOperation::QuickEdit => "quick_edit",
            StudioOperation::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "import" => StudioOperation::Import,
            "t2i" => StudioOperation::T2i,
            "i2i" => StudioOperation::I2i,
            "edit" => StudioOperation::Edit,
            "inpaint" => StudioOperation::Inpaint,
            "erase" => StudioOperation::Erase,
            "outpaint" => StudioOperation::Outpaint,
            "bg_remove" => StudioOperation::BgRemove,
            "upscale" => StudioOperation::Upscale,
            "quick_edit" => StudioOperation::QuickEdit,
            "video" => StudioOperation::Video,
            _ => StudioOperation::Import,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioQualityPreset {
    Fast,
    Balanced,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCollection {
    pub id: String,
    pub name: String,
    pub folder_name: String,
    pub sort_order: i64,
    pub asset_count: u64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioModelRecord {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub source_type: StudioModelSource,
    pub primary_path: String,
    pub components_json: String,
    pub total_size_bytes: u64,
    pub quant_label: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioModelCapability {
    T2i,
    Edit,
    Hybrid,
}

/// Pure classifier mapping a Studio model family & role to its user-facing capability.
pub fn classify_studio_capability(family: &str, role: StudioModelRole) -> StudioModelCapability {
    let key = family.to_ascii_lowercase();
    if key.contains("qwen-image-2.1")
        || key.contains("qwen_image_2.1")
        || key.contains("flux2")
        || key.contains("flux-2")
    {
        StudioModelCapability::Hybrid
    } else if role == StudioModelRole::Edit
        || key.contains("qwen-image-edit")
        || key.contains("qwen_image_edit")
        || key.contains("kontext")
    {
        StudioModelCapability::Edit
    } else {
        StudioModelCapability::T2i
    }
}

/// Execution strategy for image editing, masked inpainting, and outpainting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioEditStrategy {
    /// Vision-guided instruction edit / hybrid models (`Qwen-Image-2.1`,
    /// `Qwen-Image-Edit`, `FLUX.2`, `Kontext`). Always receive full canvas
    /// context via `-r` with NO `--mask`.
    InstructionRefFullCanvas,
    /// Diffusion inpainting / img2img models (`SDXL`, `Z-Image-Turbo`, etc.)
    /// that consume `-i` plus optional `--mask` on the ROI or padded canvas.
    DiffusionMaskRoi,
}

/// Pure resolver mapping a Studio model family & role to its edit execution strategy.
pub fn resolve_studio_edit_strategy(family: &str, role: StudioModelRole) -> StudioEditStrategy {
    match classify_studio_capability(family, role) {
        StudioModelCapability::Edit | StudioModelCapability::Hybrid => {
            StudioEditStrategy::InstructionRefFullCanvas
        }
        StudioModelCapability::T2i => StudioEditStrategy::DiffusionMaskRoi,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioSession {
    pub id: String,
    pub title: String,
    pub asset_count: u64,
    pub cover_path: Option<String>,
    pub latest_prompt: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioRuntimeStatus {
    pub active: bool,
    pub busy: bool,
    pub model_id: Option<String>,
    pub model_name: Option<String>,
    pub idle_seconds_remaining: Option<u64>,
    pub backend: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioAsset {
    pub id: String,
    pub collection_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    pub media_type: StudioMediaType,
    pub root_asset_id: String,
    pub parent_asset_id: Option<String>,
    pub version_index: i64,
    pub operation: StudioOperation,
    pub file_path: String,
    pub thumb_path: Option<String>,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: u64,
    pub model_id: Option<String>,
    pub prompt: Option<String>,
    pub enhanced_prompt: Option<String>,
    pub negative_prompt: Option<String>,
    pub params_json: String,
    pub elapsed_ms: Option<i64>,
    pub is_favorite: bool,
    pub tags: Vec<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct OutpaintSpec {
    pub target_width: u32,
    pub target_height: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub overlap_px: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioGenerateRequest {
    pub model_id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub reference_asset_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub sampler: Option<String>,
    pub seed: Option<i64>,
    pub batch_count: Option<u32>,
    pub denoise_strength: Option<f32>,
    pub collection_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub use_accelerator_lora: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioGenerateVideoRequest {
    pub model_id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub source_asset_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub seed: Option<i64>,
    pub collection_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub interpolate_factor: Option<u8>,
    #[serde(default)]
    pub use_accelerator_lora: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioEditRequest {
    pub asset_id: String,
    pub model_id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub reference_asset_id: Option<String>,
    pub mask_base64: Option<String>,
    pub outpaint: Option<OutpaintSpec>,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub denoise_strength: Option<f32>,
    pub seed: Option<i64>,
    pub feather_px: Option<u32>,
    #[serde(default)]
    pub use_accelerator_lora: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct QuickEditOps {
    pub crop_x: Option<u32>,
    pub crop_y: Option<u32>,
    pub crop_width: Option<u32>,
    pub crop_height: Option<u32>,
    pub resize_width: Option<u32>,
    pub resize_height: Option<u32>,
    pub bg_fill_hex: Option<String>,
    pub output_format: Option<String>,
    pub quality: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioModelProfile {
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub default_steps: u32,
    pub default_cfg: f32,
    pub default_width: u32,
    pub default_height: u32,
    pub supports_negative_prompt: bool,
    pub default_sampler: String,
    pub recommended_vram_gb: u32,
    pub capability: StudioModelCapability,
    #[serde(default)]
    pub default_frames: Option<u32>,
    #[serde(default)]
    pub default_fps: Option<u32>,
    #[serde(default)]
    pub max_safe_frames_uma: Option<u32>,
    #[serde(default)]
    pub default_flow_shift: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioHardwareFit {
    pub rating: ExperienceRating,
    pub estimated_seconds: Option<u32>,
    pub warning_code: Option<String>,
    pub recommended_quant: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioPromptMode {
    T2i,
    Edit,
    Outpaint,
    Video,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCatalogComponent {
    pub role: String, // "diffusion" | "checkpoint" | "vae" | "clip_l" | "t5xxl" | "llm" | "llm_vision"
    pub repo_id: String,
    pub remote_path: String,
    pub local_filename: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCatalogItem {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub description_key: String,
    pub quant_label: Option<String>,
    pub total_size_bytes: u64,
    pub components: Vec<StudioCatalogComponent>,
    pub profile: StudioModelProfile,
    pub fit: StudioHardwareFit,
    pub installed: bool,
    pub installed_model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioRemoteModelResult {
    pub repo_id: String,
    pub filename: String,
    pub size_bytes: u64,
    pub quant_label: Option<String>,
    pub downloads: u64,
    pub mirror: MirrorId,
    pub family: String,
    pub role: StudioModelRole,
    pub fit: StudioHardwareFit,
    pub is_best_for_hardware: bool,
    pub auto_pair_mode: String, // "self_contained" | "auto_paired" | "manual_required"
    pub missing_companion_bytes: u64,
    pub companion_count: u32,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioDownloadTask {
    pub job_id: String,
    pub display_name: String,
    pub repo_id: String,
    pub status: DownloadStatus,
    pub phase: String,
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioEngineStatus {
    pub kind: String,
    pub installed: bool,
    pub version: Option<String>,
    pub backend: Option<BackendKind>,
    pub binary_path: Option<String>,
}

