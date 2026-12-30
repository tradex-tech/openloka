use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::{AppError, BackendKind, EngineKind, EngineReleaseInfo, StudioEngineStatus};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::events::EventSink;
use crate::fabric::onnx_installer::download_stream_to_file;

const SDCPP_RELEASES_URL: &str =
    "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases?per_page=10";
const META_FILENAME: &str = "sdcpp_meta.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SdCppMeta {
    version: String,
    backend: BackendKind,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// Resolves `engines/sd.cpp` (checking writable user dir then preloaded seed).
pub fn resolve_sdcpp_dir() -> PathBuf {
    crate::paths::AppPaths::global().resolve_overlay_subdir("engines/sd.cpp")
}

/// Recursively locates `sd-cli.exe` / `sd-cli` (falling back to `sd.exe` / `sd`).
pub fn find_sdcpp_binary(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let mut fallback: Option<PathBuf> = None;
    for entry in WalkDir::new(dir).max_depth(4).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "sd-cli.exe" || name == "sd-cli" {
            return Some(entry.into_path());
        }
        if fallback.is_none() && (name == "sd.exe" || name == "sd") {
            fallback = Some(entry.into_path());
        }
    }
    fallback
}

/// Recursively locates `sd-server.exe` / `sd-server` inside `dir`.
pub fn find_sd_server_binary(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    for entry in WalkDir::new(dir).max_depth(4).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "sd-server.exe" || name == "sd-server" {
            return Some(entry.into_path());
        }
    }
    None
}

/// Reads installed `stable-diffusion.cpp` status from `install_dir`.
pub fn get_sdcpp_status(install_dir: &Path) -> StudioEngineStatus {
    let bin = find_sdcpp_binary(install_dir);
    let meta = fs::read_to_string(install_dir.join(META_FILENAME))
        .ok()
        .and_then(|s| serde_json::from_str::<SdCppMeta>(&s).ok());
    StudioEngineStatus {
        kind: "sd.cpp".to_string(),
        installed: bin.is_some(),
        version: meta.as_ref().map(|m| m.version.clone()),
        backend: meta.as_ref().map(|m| m.backend),
        binary_path: bin.map(|p| p.to_string_lossy().into_owned()),
    }
}

/// Parses GitHub Releases JSON from `leejet/stable-diffusion.cpp` into Windows x64 entries.
pub fn parse_sdcpp_releases_json(json_str: &str) -> Result<Vec<EngineReleaseInfo>, AppError> {
    let releases: Vec<GithubRelease> = serde_json::from_str(json_str)
        .map_err(|e| AppError::Network(format!("Failed to parse sd.cpp releases JSON: {e}")))?;

    let mut out = Vec::new();
    for rel in releases {
        if rel.draft {
            continue;
        }
        for asset in rel.assets {
            let Some(backend) = classify_windows_sdcpp_asset(&asset.name) else {
                continue;
            };
            let sha256 = asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_ascii_lowercase());
            let backend_str = backend.as_str();
            out.push(EngineReleaseInfo {
                release_id: format!("sd.cpp:{}:{backend_str}", rel.tag_name),
                kind: EngineKind::SdCpp,
                version: rel.tag_name.clone(),
                backend,
                asset_name: asset.name,
                download_url: asset.browser_download_url,
                size_bytes: asset.size,
                sha256,
                published_at: rel.published_at.clone(),
            });
        }
    }
    Ok(out)
}

fn classify_windows_sdcpp_asset(name: &str) -> Option<BackendKind> {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".zip") || !lower.contains("win") || !lower.contains("x64") {
        return None;
    }
    if lower.contains("cudart") {
        return None;
    }
    if lower.contains("vulkan") {
        Some(BackendKind::Vulkan)
    } else if lower.contains("cuda") {
        Some(BackendKind::Cuda)
    } else if lower.contains("avx2") || lower.contains("cpu") || lower.contains("noavx") {
        Some(BackendKind::Cpu)
    } else {
        None
    }
}

/// Safely extracts a `sd.cpp` zip archive (zip-slip guarded) and writes `sdcpp_meta.json`.
pub fn import_sdcpp_zip(
    install_dir: &Path,
    zip_path: &Path,
    backend: BackendKind,
    version: &str,
) -> Result<StudioEngineStatus, AppError> {
    let writable_dir = crate::paths::AppPaths::global().redirect_to_writable_if_seed(install_dir);
    let install_dir = writable_dir.as_path();
    fs::create_dir_all(install_dir)?;
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid sd.cpp zip: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(e.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let rel: PathBuf = enclosed
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = install_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
            out.flush()?;
        }
    }

    if find_sdcpp_binary(install_dir).is_none() {
        return Err(AppError::ArchiveInvalid(
            "Archive did not contain sd-cli.exe or sd.exe".to_string(),
        ));
    }

    let meta = SdCppMeta {
        version: version.to_string(),
        backend,
    };
    fs::write(
        install_dir.join(META_FILENAME),
        serde_json::to_string_pretty(&meta).unwrap_or_else(|_| "{}".to_string()),
    )?;
    Ok(get_sdcpp_status(install_dir))
}

/// Fetches the latest matching `stable-diffusion.cpp` release from GitHub and installs it.
pub async fn install_sdcpp_release(
    install_dir: &Path,
    backend: BackendKind,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioEngineStatus, AppError> {
    crate::extensions::ensure_outbound_network_allowed("sd.cpp release")?;
    let writable_dir = crate::paths::AppPaths::global().redirect_to_writable_if_seed(install_dir);
    let install_dir = writable_dir.as_path();
    let ua = crate::paths::AppPaths::global()
        .brand()
        .http_user_agent(env!("CARGO_PKG_VERSION"));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(ua)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let resp = client
        .get(SDCPP_RELEASES_URL)
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Failed fetching sd.cpp releases: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub API returned HTTP {} for sd.cpp releases",
            resp.status()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;
    let releases = parse_sdcpp_releases_json(&body)?;

    let picked = releases
        .iter()
        .find(|r| r.backend == backend)
        .or_else(|| releases.iter().find(|r| r.backend == BackendKind::Vulkan))
        .or_else(|| releases.first())
        .ok_or_else(|| {
            AppError::EngineNotFound("No compatible Windows x64 sd.cpp release found".to_string())
        })?;

    fs::create_dir_all(install_dir)?;
    let tmp_zip = install_dir.join("_sdcpp_download.zip");
    download_stream_to_file(
        &picked.download_url,
        &tmp_zip,
        None,
        job_id,
        "downloading_sdcpp",
        sink,
    )
    .await?;

    if let Some(expected) = &picked.sha256 {
        let actual = compute_sha256(&tmp_zip)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&tmp_zip);
            return Err(AppError::ChecksumMismatch(format!(
                "sd.cpp SHA-256 mismatch (expected {expected}, got {actual})"
            )));
        }
    }

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "extracting",
            "currentStep": 1,
            "totalSteps": 1,
            "percent": 90.0,
        }),
    );

    let result = import_sdcpp_zip(install_dir, &tmp_zip, picked.backend, &picked.version);
    let _ = fs::remove_file(&tmp_zip);
    result
}

fn compute_sha256(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn parses_sdcpp_github_releases_for_vulkan_cuda_cpu() {
        let raw = r#"[
            {
                "tag_name": "master-1234",
                "published_at": "2026-12-01T00:00:00Z",
                "draft": false,
                "assets": [
                    { "name": "sd-master-1234-bin-win-vulkan-x64.zip", "browser_download_url": "https://example.com/vk.zip", "size": 2000, "digest": "sha256:abcd" },
                    { "name": "sd-master-1234-bin-win-cuda12-x64.zip", "browser_download_url": "https://example.com/cu.zip", "size": 3000 },
                    { "name": "cudart-sd-bin-win-cu12-x64.zip", "browser_download_url": "https://example.com/rt.zip", "size": 5000 },
                    { "name": "sd-master-1234-bin-win-avx2-x64.zip", "browser_download_url": "https://example.com/cpu.zip", "size": 1500 }
                ]
            }
        ]"#;
        let list = parse_sdcpp_releases_json(raw).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].backend, BackendKind::Vulkan);
        assert_eq!(list[0].sha256.as_deref(), Some("abcd"));
        assert_eq!(list[1].backend, BackendKind::Cuda);
        assert_eq!(list[2].backend, BackendKind::Cpu);
    }

    #[test]
    fn imports_offline_sdcpp_zip_safely() {
        let tmp = std::env::temp_dir().join(format!(
            "openloka_sdcpp_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let zip_path = tmp.join("sd.zip");
        let install_dir = tmp.join("install");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(file);
            let bin_name = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };
            zw.start_file(bin_name, SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"fake-sd-cli").unwrap();
            zw.finish().unwrap();
        }

        let st = import_sdcpp_zip(&install_dir, &zip_path, BackendKind::Vulkan, "master-1").unwrap();
        assert!(st.installed);
        assert_eq!(st.backend, Some(BackendKind::Vulkan));
        assert_eq!(st.version.as_deref(), Some("master-1"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
