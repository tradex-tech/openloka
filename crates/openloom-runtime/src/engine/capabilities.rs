use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use openloom_core::backend::SmokeProbeResult;
use openloom_core::capabilities::{
    parse_llama_help_capabilities, parse_sd_help_capabilities, LlamaCliCapabilities,
    SdCliCapabilities,
};
use openloom_core::BackendKind;

type CacheKey = (PathBuf, u64, u128);

static LLAMA_CAP_CACHE: OnceLock<Mutex<HashMap<CacheKey, LlamaCliCapabilities>>> = OnceLock::new();
static SD_CAP_CACHE: OnceLock<Mutex<HashMap<CacheKey, SdCliCapabilities>>> = OnceLock::new();

fn file_cache_key(path: &Path) -> Option<CacheKey> {
    let meta = std::fs::metadata(path).ok()?;
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((path.to_path_buf(), len, mtime))
}

fn capture_help_text(binary_path: &Path) -> Option<String> {
    let mut cmd = Command::new(binary_path);
    cmd.arg("--help");
    if let Some(parent) = binary_path.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    let mut combined = String::with_capacity(output.stdout.len() + output.stderr.len());
    combined.push_str(&String::from_utf8_lossy(&output.stdout));
    combined.push('\n');
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(combined)
}

/// Probes `llama-server --help` once per `(path, size, mtime)` and caches the parsed flags.
/// Returns `all_enabled()` when the binary does not exist on disk (e.g. mock unit tests).
pub fn probe_llama_capabilities(binary_path: &Path) -> LlamaCliCapabilities {
    if !binary_path.exists() {
        return LlamaCliCapabilities::all_enabled();
    }
    let key = file_cache_key(binary_path);
    if let Some(ref k) = key {
        let cache = LLAMA_CAP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock() {
            if let Some(hit) = guard.get(k) {
                return hit.clone();
            }
        }
    }
    let caps = capture_help_text(binary_path)
        .map(|text| parse_llama_help_capabilities(&text))
        .unwrap_or_else(LlamaCliCapabilities::all_enabled);
    if let Some(k) = key {
        let cache = LLAMA_CAP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = cache.lock() {
            guard.insert(k, caps.clone());
        }
    }
    caps
}

/// Probes `sd-cli --help` once per `(path, size, mtime)` and caches the parsed flags.
/// Returns `all_enabled()` when the binary does not exist on disk.
pub fn probe_sd_capabilities(binary_path: &Path) -> SdCliCapabilities {
    if !binary_path.exists() {
        return SdCliCapabilities::all_enabled();
    }
    let key = file_cache_key(binary_path);
    if let Some(ref k) = key {
        let cache = SD_CAP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock() {
            if let Some(hit) = guard.get(k) {
                return hit.clone();
            }
        }
    }
    let caps = capture_help_text(binary_path)
        .map(|text| parse_sd_help_capabilities(&text))
        .unwrap_or_else(SdCliCapabilities::all_enabled);
    if let Some(k) = key {
        let cache = SD_CAP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = cache.lock() {
            guard.insert(k, caps.clone());
        }
    }
    caps
}

/// Builds a DLL-isolated `PATH` string with `binary_dir` prepended so portable green
/// engine bundles resolve their own runtime DLLs ahead of system-wide versions.
pub fn build_isolated_path(binary_dir: &Path) -> String {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let existing = std::env::var("PATH").unwrap_or_default();
    if existing.is_empty() {
        binary_dir.to_string_lossy().into_owned()
    } else {
        format!("{}{sep}{existing}", binary_dir.to_string_lossy())
    }
}

/// Parses `--list-devices` stdout/stderr into clean device description lines.
pub fn parse_list_devices_output(text: &str) -> Vec<String> {
    let mut devices = Vec::new();
    let mut in_section = false;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("available devices:") {
            in_section = true;
            continue;
        }
        let looks_like_device = lower.starts_with("vulkan")
            || lower.starts_with("cuda")
            || lower.starts_with("sycl")
            || lower.starts_with("openvino")
            || lower.starts_with("rocm")
            || lower.starts_with("hip")
            || lower.starts_with("metal")
            || lower.starts_with("cpu");
        if (in_section && raw.starts_with(' ')) || looks_like_device {
            devices.push(trimmed.to_string());
        }
    }
    devices
}

/// Configures persistent GPU shader / compiled-graph cache directories on a spawned engine
/// process so repeated model loads avoid redundant 5–15s shader/graph recompilation.
pub fn apply_compiled_cache_env(cmd: &mut tokio::process::Command) {
    let base = crate::store::resolve_compiled_cache_dir();
    let ov_dir = base.join("openvino");
    let cuda_dir = base.join("cuda");
    let vk_dir = base.join("vulkan");
    if std::fs::create_dir_all(&ov_dir).is_ok() {
        cmd.env("GGML_OPENVINO_CACHE_DIR", &ov_dir);
        cmd.env("OV_CACHE_DIR", &ov_dir);
    }
    if std::fs::create_dir_all(&cuda_dir).is_ok() {
        cmd.env("CUDA_CACHE_PATH", &cuda_dir);
    }
    if std::fs::create_dir_all(&vk_dir).is_ok() {
        cmd.env("MESA_SHADER_CACHE_DIR", &vk_dir);
    }
}

/// Runs a bounded 5-second `--list-devices` smoke probe with DLL isolation.
pub async fn smoke_probe_binary(
    binary_path: &Path,
    backend: BackendKind,
    timeout: Duration,
) -> SmokeProbeResult {
    let started = Instant::now();
    if !binary_path.exists() {
        return SmokeProbeResult {
            passed: false,
            elapsed_ms: 0,
            detected_devices: Vec::new(),
            error: Some(format!("Binary not found: {}", binary_path.display())),
            suggested_fallback: backend.fallback(),
        };
    }

    let mut cmd = tokio::process::Command::new(binary_path);
    cmd.arg("--list-devices")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = binary_path.parent() {
        cmd.current_dir(dir);
        cmd.env("PATH", build_isolated_path(dir));
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = match tokio::time::timeout(timeout, cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(err)) => {
            return SmokeProbeResult {
                passed: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                detected_devices: Vec::new(),
                error: Some(format!("Failed spawning smoke probe: {err}")),
                suggested_fallback: backend.fallback(),
            };
        }
        Err(_) => {
            return SmokeProbeResult {
                passed: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                detected_devices: Vec::new(),
                error: Some(format!("Smoke probe timed out after {} ms", timeout.as_millis())),
                suggested_fallback: backend.fallback(),
            };
        }
    };

    let mut combined = String::with_capacity(output.stdout.len() + output.stderr.len());
    combined.push_str(&String::from_utf8_lossy(&output.stdout));
    combined.push('\n');
    combined.push_str(&String::from_utf8_lossy(&output.stderr));

    let devices = parse_list_devices_output(&combined);
    let passed = output.status.success();
    let error = if passed {
        None
    } else {
        let tail = combined
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("non-zero exit code")
            .to_string();
        Some(tail)
    };
    SmokeProbeResult {
        passed,
        elapsed_ms: started.elapsed().as_millis() as u64,
        detected_devices: devices,
        error,
        suggested_fallback: (!passed).then(|| backend.fallback()).flatten(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_devices_from_vulkan_and_openvino() {
        let text = "\
Available devices:
  Vulkan0: Intel(R) Arc(TM) 140T GPU (16GB) (18309 MiB, 17541 MiB free)
  OPENVINO2: GGML_OPENVINO_DEVICE=NPU - Intel(R) AI Boost (NPU 3720)
";
        let devs = parse_list_devices_output(text);
        assert_eq!(devs.len(), 2);
        assert!(devs[0].starts_with("Vulkan0:"));
        assert!(devs[1].starts_with("OPENVINO2:"));
    }
}
