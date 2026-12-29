use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use openloka_core::{match_studio_model_profile, MirrorId, StudioModelRecord};
use serde::{Deserialize, Serialize};

use super::download::{find_existing_companion, sanitize_repo_dir};
use super::registry::{
    catalog_blueprints, remote_companion_filenames, shared_companions_for_family,
};


/// Returns `<managed_models_dir>/studio/shared`, where shared companion files
/// (VAE / text & vision encoders) are stored once and reused across models of the same family.
pub fn shared_companions_dir(managed_models_dir: &Path) -> PathBuf {
    managed_models_dir.join("studio").join("shared")
}

/// Returns the `.part` and `.part.meta.json` paths matching `onnx_runtime.rs`.
pub fn studio_part_paths(dest: &Path) -> (PathBuf, PathBuf) {
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    let sidecar = PathBuf::from(format!("{}.meta.json", part.display()));
    (part, sidecar)
}

fn cleanup_studio_targets(
    primary_dest: &Path,
    companion_dir: &Path,
    companion_filenames: &[String],
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    // Clean primary temp files and primary incomplete file if not installed.
    let (p_part, p_sc) = studio_part_paths(primary_dest);
    let _ = fs::remove_file(&p_part);
    let _ = fs::remove_file(&p_sc);
    let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();
    let primary_installed = installed_models
        .iter()
        .any(|m| m.primary_path.to_ascii_lowercase() == primary_str);
    if !primary_installed {
        let _ = fs::remove_file(primary_dest);
        if let Some(parent) = primary_dest.parent() {
            let _ = fs::remove_dir(parent); // succeeds only when directory is empty
        }
    }

    // Clean shared companion temp files, and delete downloaded shared companions
    // if neither any installed model nor any other active/paused download needs them.
    for cname in companion_filenames {
        let c_dest = companion_dir.join(cname);
        let (c_part, c_sc) = studio_part_paths(&c_dest);
        let _ = fs::remove_file(&c_part);
        let _ = fs::remove_file(&c_sc);
        let cname_lower = cname.to_ascii_lowercase();
        let used_by_installed = installed_models.iter().any(|m| {
            m.components_json
                .to_ascii_lowercase()
                .contains(&cname_lower)
        });
        let used_by_other = other_active_filenames.contains(&cname_lower);
        if !used_by_installed && !used_by_other {
            let _ = fs::remove_file(&c_dest);
        }
    }
}

/// Removes `.part`, `.part.meta.json`, incomplete primary file, and unreferenced shared
/// companions for a cancelled or removed Studio catalog download.
pub fn cleanup_incomplete_catalog_download(
    managed_models_dir: &Path,
    catalog_id: &str,
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    let Some(bp) = catalog_blueprints().into_iter().find(|b| b.id == catalog_id) else {
        return;
    };
    let target_dir = managed_models_dir.join("studio").join(bp.id);
    let shared_dir = shared_companions_dir(managed_models_dir);
    let Some(primary_comp) = bp
        .components
        .iter()
        .find(|c| c.role == "diffusion" || c.role == "checkpoint")
    else {
        return;
    };
    let primary_dest = target_dir.join(&primary_comp.local_filename);
    let companions: Vec<String> = bp
        .components
        .iter()
        .filter(|c| c.role != "diffusion" && c.role != "checkpoint")
        .map(|c| c.local_filename.clone())
        .collect();
    cleanup_studio_targets(
        &primary_dest,
        &shared_dir,
        &companions,
        installed_models,
        other_active_filenames,
    );
}

/// Removes `.part`, `.part.meta.json`, incomplete primary file, and unreferenced shared
/// companions for a cancelled or removed remote Studio download.
pub fn cleanup_incomplete_remote_download(
    managed_models_dir: &Path,
    repo_id: &str,
    filename: &str,
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let target_dir = managed_models_dir
        .join("studio")
        .join("remote")
        .join(sanitize_repo_dir(repo_id));
    let manifest_path = target_dir.join(REMOTE_MANIFEST_FILENAME);
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(m) = serde_json::from_str::<RemoteDownloadManifest>(&raw) {
            if m.filename == filename {
                let _ = fs::remove_file(&manifest_path);
            }
        }
    }
    let shared_dir = shared_companions_dir(managed_models_dir);
    let primary_dest = target_dir.join(basename);
    let companions = remote_companion_filenames(repo_id, filename);
    cleanup_studio_targets(
        &primary_dest,
        &shared_dir,
        &companions,
        installed_models,
        other_active_filenames,
    );
}

pub(super) const REMOTE_MANIFEST_FILENAME: &str = ".openloka_remote.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RemoteDownloadManifest {
    pub(super) repo_id: String,
    pub(super) filename: String,
    pub(super) mirror: MirrorId,
}

#[derive(Debug, Deserialize)]
struct StudioPartSidecarMeta {
    total_bytes: u64,
    chunk_size: u64,
    completed_chunks: Vec<u32>,
}

/// Describes an unfinished Studio model download discovered on disk at startup.
#[derive(Debug, Clone)]
pub struct ResumableStudioDownload {
    pub catalog_id: Option<String>,
    pub repo_id: String,
    pub filename: Option<String>,
    pub display_name: String,
    pub mirror: MirrorId,
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

/// Returns `(downloaded_bytes, total_bytes)` if a `.part` or `.part.meta.json` exists for `dest`.
fn read_studio_part_info(dest: &Path) -> Option<(u64, u64)> {
    let (part, sidecar) = studio_part_paths(dest);
    if !part.exists() && !sidecar.exists() {
        return None;
    }
    if let Ok(raw) = fs::read_to_string(&sidecar) {
        if let Ok(meta) = serde_json::from_str::<StudioPartSidecarMeta>(&raw) {
            let mut seen = HashSet::new();
            let mut done = 0u64;
            for idx in meta.completed_chunks {
                if !seen.insert(idx) {
                    continue;
                }
                let start = (idx as u64).saturating_mul(meta.chunk_size);
                if start < meta.total_bytes {
                    let end = start.saturating_add(meta.chunk_size).min(meta.total_bytes);
                    done = done.saturating_add(end.saturating_sub(start));
                }
            }
            return Some((done, meta.total_bytes));
        }
    }
    let len = fs::metadata(&part).ok().map(|m| m.len())?;
    Some((len, 0))
}

#[cfg(test)]
pub(super) fn read_studio_part_bytes(dest: &Path) -> Option<u64> {
    read_studio_part_info(dest).map(|(dl, _)| dl)
}

/// Discovers unfinished Studio catalog and remote downloads on disk so the Download Queue
/// can restore them as `Paused` after an app restart.
pub fn discover_resumable_studio_downloads(
    managed_models_dir: &Path,
    installed_models: &[StudioModelRecord],
    default_mirror: MirrorId,
) -> Vec<ResumableStudioDownload> {
    let mut found = Vec::new();
    let shared_dir = shared_companions_dir(managed_models_dir);

    // 1. Scan curated catalog blueprints under `<managed>/studio/<bp.id>/`.
    for bp in catalog_blueprints() {
        let Some(primary_comp) = bp
            .components
            .iter()
            .find(|c| c.role == "diffusion" || c.role == "checkpoint")
        else {
            continue;
        };
        let target_dir = managed_models_dir.join("studio").join(bp.id);
        let primary_dest = target_dir.join(&primary_comp.local_filename);
        let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();

        let already_installed = installed_models.iter().any(|m| {
            m.primary_path.to_ascii_lowercase() == primary_str
                || m.family.eq_ignore_ascii_case(bp.family)
        });
        if already_installed {
            continue;
        }

        let primary_part = read_studio_part_info(&primary_dest);
        if !primary_dest.exists() && primary_part.is_none() {
            continue;
        }

        let total_files = bp.components.len() as u32;
        let mut completed_files = 0u32;
        let mut downloaded_bytes = 0u64;
        let mut total_bytes = 0u64;
        let mut current_file = String::new();

        for comp in &bp.components {
            let is_primary = comp.role == "diffusion" || comp.role == "checkpoint";
            if is_primary {
                if primary_dest.exists() {
                    let sz = fs::metadata(&primary_dest)
                        .map(|m| m.len())
                        .unwrap_or(comp.size_bytes);
                    completed_files += 1;
                    downloaded_bytes = downloaded_bytes.saturating_add(sz);
                    total_bytes = total_bytes.saturating_add(sz);
                } else if let Some((dl, tot)) = primary_part {
                    downloaded_bytes = downloaded_bytes.saturating_add(dl);
                    total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                } else {
                    total_bytes = total_bytes.saturating_add(comp.size_bytes);
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                }
            } else if let Some(existing) =
                find_existing_companion(managed_models_dir, &comp.local_filename)
            {
                let sz = fs::metadata(&existing)
                    .map(|m| m.len())
                    .unwrap_or(comp.size_bytes);
                completed_files += 1;
                downloaded_bytes = downloaded_bytes.saturating_add(sz);
                total_bytes = total_bytes.saturating_add(sz);
            } else {
                let c_dest = shared_dir.join(&comp.local_filename);
                if let Some((dl, tot)) = read_studio_part_info(&c_dest) {
                    downloaded_bytes = downloaded_bytes.saturating_add(dl);
                    total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                } else {
                    total_bytes = total_bytes.saturating_add(comp.size_bytes);
                }
                if current_file.is_empty() {
                    current_file = comp.local_filename.clone();
                }
            }
        }

        if current_file.is_empty() {
            current_file = primary_comp.local_filename.clone();
        }
        total_bytes = total_bytes.max(downloaded_bytes);

        found.push(ResumableStudioDownload {
            catalog_id: Some(bp.id.to_string()),
            repo_id: bp.id.to_string(),
            filename: None,
            display_name: bp.display_name.to_string(),
            mirror: default_mirror,
            current_file,
            completed_files,
            total_files,
            downloaded_bytes,
            total_bytes,
        });
    }

    // 2. Scan remote downloads under `<managed>/studio/remote/*/.openloka_remote.json`.
    let remote_root = managed_models_dir.join("studio").join("remote");
    if let Ok(entries) = fs::read_dir(remote_root) {
        for ent in entries.flatten() {
            let dir = ent.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join(REMOTE_MANIFEST_FILENAME);
            let Ok(raw) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<RemoteDownloadManifest>(&raw) else {
                continue;
            };
            let basename = manifest
                .filename
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&manifest.filename);
            if basename.is_empty() {
                continue;
            }
            let primary_dest = dir.join(basename);
            let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();
            let already_installed = installed_models
                .iter()
                .any(|m| m.primary_path.to_ascii_lowercase() == primary_str);
            if already_installed {
                continue;
            }

            let primary_part = read_studio_part_info(&primary_dest);
            if !primary_dest.exists() && primary_part.is_none() {
                continue;
            }

            let profile = match_studio_model_profile(&format!("{}/{basename}", manifest.repo_id));
            let companions = if profile.family.to_ascii_lowercase().contains("sdxl") {
                Vec::new()
            } else {
                shared_companions_for_family(&profile.family)
            };

            let total_files = 1 + companions.len() as u32;
            let mut completed_files = 0u32;
            let mut downloaded_bytes = 0u64;
            let mut total_bytes = 0u64;
            let mut current_file = String::new();

            if primary_dest.exists() {
                let sz = fs::metadata(&primary_dest).map(|m| m.len()).unwrap_or(0);
                completed_files += 1;
                downloaded_bytes = downloaded_bytes.saturating_add(sz);
                total_bytes = total_bytes.saturating_add(sz);
            } else if let Some((dl, tot)) = primary_part {
                downloaded_bytes = downloaded_bytes.saturating_add(dl);
                total_bytes = total_bytes.saturating_add(tot);
                current_file = basename.to_string();
            }

            for comp in &companions {
                if let Some(existing) =
                    find_existing_companion(managed_models_dir, &comp.local_filename)
                {
                    let sz = fs::metadata(&existing)
                        .map(|m| m.len())
                        .unwrap_or(comp.size_bytes);
                    completed_files += 1;
                    downloaded_bytes = downloaded_bytes.saturating_add(sz);
                    total_bytes = total_bytes.saturating_add(sz);
                } else {
                    let c_dest = shared_dir.join(&comp.local_filename);
                    if let Some((dl, tot)) = read_studio_part_info(&c_dest) {
                        downloaded_bytes = downloaded_bytes.saturating_add(dl);
                        total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                    } else {
                        total_bytes = total_bytes.saturating_add(comp.size_bytes);
                    }
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                }
            }

            if current_file.is_empty() {
                current_file = basename.to_string();
            }
            total_bytes = total_bytes.max(downloaded_bytes);

            let display_name = basename.to_string();
            found.push(ResumableStudioDownload {
                catalog_id: None,
                repo_id: manifest.repo_id,
                filename: Some(manifest.filename),
                display_name,
                mirror: manifest.mirror,
                current_file,
                completed_files,
                total_files,
                downloaded_bytes,
                total_bytes,
            });
        }
    }

    found
}

