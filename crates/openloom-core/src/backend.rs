use serde::{Deserialize, Serialize};

use crate::capabilities::{LlamaCliCapabilities, SdCliCapabilities};
use crate::types::{BackendKind, EngineKind, EngineRecord, LaunchPlan};

/// Hardware execution device classes supported by a backend adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "lowercase")]
pub enum ComputeDevice {
    Gpu,
    Cpu,
    Npu,
}

/// Engine-agnostic capability matrix used for scheduling and feature negotiation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct BackendCapabilities {
    pub supports_kv_disk_cache: bool,
    pub supports_incremental_prefill: bool,
    pub supports_vision: bool,
    pub supports_dflash: bool,
    pub supports_mtp: bool,
    pub supports_speculative_draft: bool,
    pub supports_moe_offload: bool,
    pub supports_sage_attention: bool,
    pub supported_devices: Vec<ComputeDevice>,
}

impl BackendCapabilities {
    /// Builds normalized capabilities from probed `llama-server --help` flags.
    pub fn from_llama_cli(caps: &LlamaCliCapabilities, backend: BackendKind) -> Self {
        let mut devices = vec![ComputeDevice::Cpu];
        if backend != BackendKind::Cpu {
            devices.insert(0, ComputeDevice::Gpu);
        }
        if backend == BackendKind::OpenVino {
            devices.push(ComputeDevice::Npu);
        }
        Self {
            supports_kv_disk_cache: caps.slot_save_path,
            supports_incremental_prefill: caps.cache_reuse,
            supports_vision: caps.mmproj,
            supports_dflash: caps.dflash,
            supports_mtp: caps.mtp,
            supports_speculative_draft: caps.speculative,
            supports_moe_offload: caps.tensor_override || caps.moe_cache,
            supports_sage_attention: false,
            supported_devices: devices,
        }
    }

    /// Builds normalized capabilities from probed `sd-cli --help` flags.
    pub fn from_sd_cli(caps: &SdCliCapabilities) -> Self {
        Self {
            supports_kv_disk_cache: false,
            supports_incremental_prefill: false,
            supports_vision: false,
            supports_dflash: false,
            supports_mtp: false,
            supports_speculative_draft: false,
            supports_moe_offload: false,
            supports_sage_attention: caps.attn_type_sage,
            supported_devices: vec![ComputeDevice::Gpu, ComputeDevice::Cpu],
        }
    }
}

/// Declarative manifest describing an isolated portable engine bundle on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct BackendManifest {
    pub id: String,
    pub engine_kind: EngineKind,
    pub backend: BackendKind,
    pub version: String,
    pub platform: String,
    pub binary_rel_path: String,
    pub sha256: Option<String>,
    pub dll_isolated: bool,
    pub smoke_verified: bool,
    pub fallback_backend: Option<BackendKind>,
}

/// Returns the normalized platform identifier (`windows-x64`, `macos-arm64`, `linux-x64`, etc.).
pub fn current_platform_tag() -> &'static str {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        std::env::consts::OS
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        std::env::consts::ARCH
    };
    match (os, arch) {
        ("windows", "x64") => "windows-x64",
        ("windows", "arm64") => "windows-arm64",
        ("macos", "arm64") => "macos-arm64",
        ("macos", "x64") => "macos-x64",
        ("linux", "x64") => "linux-x64",
        ("linux", "arm64") => "linux-arm64",
        _ => "unknown",
    }
}

impl BackendManifest {
    pub fn from_engine_record(rec: &EngineRecord, smoke_verified: bool) -> Self {
        let binary_rel_path = rec
            .binary_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&rec.binary_path)
            .to_string();
        Self {
            id: rec.id.clone(),
            engine_kind: rec.kind,
            backend: rec.backend,
            version: rec.version.clone(),
            platform: current_platform_tag().to_string(),
            binary_rel_path,
            sha256: rec.sha256.clone(),
            dll_isolated: true,
            smoke_verified,
            fallback_backend: rec.backend.fallback(),
        }
    }
}

/// Outcome of a quick 5-second self-check (`--list-devices`) on a backend binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct SmokeProbeResult {
    pub passed: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub elapsed_ms: u64,
    pub detected_devices: Vec<String>,
    pub error: Option<String>,
    pub suggested_fallback: Option<BackendKind>,
}

/// Engine-agnostic launch intent passed to an `ExecutionBackend`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionRequest {
    pub model_path: String,
    pub bind_host: String,
    pub bind_port: u16,
    pub plan: LaunchPlan,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::{parse_llama_help_capabilities, parse_sd_help_capabilities};

    #[test]
    fn backend_kind_fallback_and_parsing() {
        assert_eq!(BackendKind::Cuda.fallback(), Some(BackendKind::Vulkan));
        assert_eq!(BackendKind::Rocm.fallback(), Some(BackendKind::Vulkan));
        assert_eq!(BackendKind::OpenVino.fallback(), Some(BackendKind::Vulkan));
        assert_eq!(BackendKind::Vulkan.fallback(), Some(BackendKind::Cpu));
        assert_eq!(BackendKind::Metal.fallback(), Some(BackendKind::Cpu));
        assert_eq!(BackendKind::Cpu.fallback(), None);

        assert_eq!(BackendKind::from_str_lossy("HIP"), BackendKind::Rocm);
        assert_eq!(BackendKind::from_str_lossy("OpenVINO"), BackendKind::OpenVino);
        assert_eq!(BackendKind::from_str_lossy("unknown"), BackendKind::Cpu);
    }

    #[test]
    fn capabilities_from_llama_and_sd_cli() {
        let llama_caps = parse_llama_help_capabilities(
            "--cache-reuse --slot-save-path --mmproj --spec-type draft-dflash,draft-mtp -ot",
        );
        let bc = BackendCapabilities::from_llama_cli(&llama_caps, BackendKind::OpenVino);
        assert!(bc.supports_kv_disk_cache);
        assert!(bc.supports_incremental_prefill);
        assert!(bc.supports_vision);
        assert!(bc.supports_dflash);
        assert!(bc.supports_mtp);
        assert!(bc.supports_moe_offload);
        assert!(bc.supported_devices.contains(&ComputeDevice::Npu));

        let sd_caps = parse_sd_help_capabilities("--attn-type sage,flash --cache-mode easycache");
        let sd_bc = BackendCapabilities::from_sd_cli(&sd_caps);
        assert!(sd_bc.supports_sage_attention);
        assert!(!sd_bc.supports_vision);
    }

    #[test]
    fn manifest_from_engine_record_sets_isolation_and_fallback() {
        let rec = EngineRecord {
            id: "llama.cpp:b13733:vulkan".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b13733".to_string(),
            backend: BackendKind::Vulkan,
            binary_path: "C:/engines/b13733/llama-server.exe".to_string(),
            sha256: Some("abc".to_string()),
            is_active: true,
            installed_at_ms: 0,
        };
        let manifest = BackendManifest::from_engine_record(&rec, true);
        assert_eq!(manifest.binary_rel_path, "llama-server.exe");
        assert!(manifest.dll_isolated);
        assert!(manifest.smoke_verified);
        assert_eq!(manifest.fallback_backend, Some(BackendKind::Cpu));
    }
}
