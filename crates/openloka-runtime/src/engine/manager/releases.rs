use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};

use openloka_core::{AppError, BackendKind, EngineKind, EngineReleaseInfo};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;
use zip::ZipArchive;

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    published_at: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    prerelease: bool,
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

/// Parses GitHub Releases JSON into Windows x64 `EngineReleaseInfo` entries.
pub fn parse_llama_cpp_releases_json(json_str: &str) -> Result<Vec<EngineReleaseInfo>, AppError> {
    let releases: Vec<GithubRelease> = serde_json::from_str(json_str)
        .map_err(|e| AppError::Network(format!("Failed to parse GitHub releases JSON: {e}")))?;

    let mut out = Vec::new();
    for rel in releases {
        if rel.draft {
            continue;
        }
        for asset in rel.assets {
            let Some(backend) = classify_windows_llamacpp_asset(&asset.name) else {
                continue;
            };
            let sha256 = asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_ascii_lowercase());
            let backend_str = backend.as_str();
            out.push(EngineReleaseInfo {
                release_id: format!("llama.cpp:{}:{backend_str}", rel.tag_name),
                kind: EngineKind::LlamaCpp,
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

fn classify_windows_llamacpp_asset(name: &str) -> Option<BackendKind> {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".zip") || !lower.contains("win") || !lower.contains("x64") {
        return None;
    }
    if lower.contains("cudart-") {
        return None;
    }
    if lower.contains("vulkan") {
        Some(BackendKind::Vulkan)
    } else if lower.contains("cuda") {
        Some(BackendKind::Cuda)
    } else if lower.contains("cpu") || lower.contains("avx2") {
        Some(BackendKind::Cpu)
    } else {
        None
    }
}

pub(super) fn sanitize_dir_name(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub(super) fn compute_file_sha256(path: &Path) -> Result<String, AppError> {
    let bytes = fs::read(path)?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

pub(super) fn extract_zip_and_locate_binary(
    zip_path: &Path,
    dest_dir: &Path,
) -> Result<PathBuf, AppError> {
    if dest_dir.exists() {
        let _ = fs::remove_dir_all(dest_dir);
    }
    fs::create_dir_all(dest_dir)?;

    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid zip archive: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| {
            AppError::ArchiveInvalid(format!("Failed reading zip entry {i}: {e}"))
        })?;

        let Some(rel_path) = entry.enclosed_name() else {
            return Err(AppError::ArchiveInvalid(
                "Zip contains unsafe path traversal entry".to_string(),
            ));
        };
        if rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(AppError::ArchiveInvalid(
                "Zip contains parent directory reference".to_string(),
            ));
        }

        let out_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    for entry in WalkDir::new(dest_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "llama-server.exe" || name == "llama-server" {
            return Ok(entry.into_path());
        }
    }

    Err(AppError::ArchiveInvalid(
        "Archive does not contain llama-server binary".to_string(),
    ))
}
