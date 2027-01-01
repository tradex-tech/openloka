use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use openloka_core::{
    find_recommended_studio_accelerator, match_studio_model_profile, AppError, MirrorId,
    StudioCatalogComponent, StudioEngineKind, StudioModelRecord, StudioModelSource,
};
use serde_json::json;

use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;
use crate::hub::build_remote_file_url;
use crate::studio::accelerators::{is_accelerator_pack_installed, verify_and_finalize_lora_file};
use crate::studio::lora::resolve_studio_loras_dir;
use crate::studio::onnx_runtime::download_stream_to_file_controllable;

use super::cleanup::{shared_companions_dir, RemoteDownloadManifest, REMOTE_MANIFEST_FILENAME};
use super::registry::{catalog_blueprints, shared_companions_for_family};
use super::scanner::{discover_sibling_components, extract_quant_label, sha1_id};
use super::GIB;

/// Looks up an already-downloaded shared companion in `studio/shared/` or legacy `studio/<id>/`.
pub(super) fn find_existing_companion(managed_models_dir: &Path, local_filename: &str) -> Option<PathBuf> {
    let shared_path = shared_companions_dir(managed_models_dir).join(local_filename);
    if shared_path.exists() {
        return Some(shared_path);
    }
    let studio_dir = managed_models_dir.join("studio");
    if let Ok(rd) = fs::read_dir(studio_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let candidate = p.join(local_filename);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub(super) fn companion_pairing_info(
    managed_models_dir: &Path,
    family: &str,
    filename: &str,
) -> (String, u32, u64) {
    let lower_fam = family.to_ascii_lowercase();
    let lower_file = filename.to_ascii_lowercase();
    if lower_fam.contains("sdxl") || lower_fam == "sd15" || lower_fam == "sd" {
        return ("self_contained".to_string(), 0, 0);
    }
    let companions = shared_companions_for_family(family);
    if !companions.is_empty() {
        let missing_bytes: u64 = companions
            .iter()
            .filter(|c| find_existing_companion(managed_models_dir, &c.local_filename).is_none())
            .map(|c| c.size_bytes)
            .sum();
        return (
            "auto_paired".to_string(),
            companions.len() as u32,
            missing_bytes,
        );
    }
    if lower_file.ends_with(".safetensors") {
        ("self_contained".to_string(), 0, 0)
    } else {
        ("manual_required".to_string(), 0, 0)
    }
}

/// Progress snapshot emitted for each file during Studio model download.
#[derive(Debug, Clone)]
pub struct StudioFileProgress {
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
}


/// Best-effort download and SHA-256 verification of the recommended 4-step accelerator
/// LoRA pack for `family` so users get fast generation out of the box without manual pairing.
/// Propagates Pause/Cancel immediately; logs and skips non-fatal network/hash errors so the
/// already-downloaded primary model remains usable.
#[allow(clippy::too_many_arguments)]
async fn download_recommended_studio_accelerator_best_effort<F>(
    family: &str,
    mirror: MirrorId,
    auth: Option<&str>,
    job_id: &str,
    cancel: &Arc<AtomicBool>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress_shared: &Arc<std::sync::Mutex<F>>,
    completed_files_before: u32,
    total_files: u32,
    done_bytes_before: u64,
    total_planned_bytes: u64,
) -> Result<(), AppError>
where
    F: FnMut(StudioFileProgress) + Send + Sync + 'static,
{
    let Some(pack) = find_recommended_studio_accelerator(family) else {
        return Ok(());
    };
    let loras_dir = resolve_studio_loras_dir();
    if is_accelerator_pack_installed(&loras_dir, &pack) {
        return Ok(());
    }
    if let Err(e) = fs::create_dir_all(&loras_dir) {
        tracing::warn!(family = %family, error = %e, "Failed creating Studio loras dir for auto accelerator");
        return Ok(());
    }

    let mut cum_done = done_bytes_before;
    let mut done_files = completed_files_before;
    for file in &pack.files {
        let final_path = loras_dir.join(&file.local_filename);
        if fs::metadata(&final_path).is_ok_and(|m| m.is_file() && m.len() > 0) {
            done_files = done_files.saturating_add(1);
            cum_done = cum_done.saturating_add(file.size_bytes);
            continue;
        }
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let part_path = loras_dir.join(format!("{}.part", file.local_filename));
        let url = build_remote_file_url(mirror, &file.repo_id, &file.remote_path);
        let label = file.local_filename.clone();
        let cb_shared = Arc::clone(on_progress_shared);
        let done_so_far = cum_done;
        let files_so_far = done_files;
        let res = download_stream_to_file_controllable(
            &url,
            &part_path,
            auth,
            job_id,
            "downloading_companion",
            Some(cancel),
            pause,
            concurrency,
            sink,
            move |dl, _tot, speed| {
                if let Ok(mut cb) = cb_shared.lock() {
                    cb(StudioFileProgress {
                        current_file: label.clone(),
                        completed_files: files_so_far,
                        total_files,
                        downloaded_bytes: done_so_far.saturating_add(dl),
                        total_bytes: total_planned_bytes.max(done_so_far.saturating_add(dl)),
                        speed_bps: speed,
                    });
                }
            },
        )
        .await;
        match res {
            Ok(_) => {
                if let Err(err) =
                    verify_and_finalize_lora_file(&part_path, &final_path, &file.expected_sha256)
                {
                    tracing::warn!(
                        pack = %pack.id,
                        file = %file.local_filename,
                        error = %err,
                        "Auto accelerator verification failed; keeping primary model usable"
                    );
                    return Ok(());
                }
                done_files = done_files.saturating_add(1);
                cum_done = cum_done.saturating_add(file.size_bytes);
            }
            Err(err) => {
                let msg = err.to_string().to_ascii_lowercase();
                if msg.contains("cancel") || msg.contains("pause") {
                    return Err(err);
                }
                tracing::warn!(
                    pack = %pack.id,
                    file = %file.local_filename,
                    error = %err,
                    "Auto accelerator download failed; keeping primary model usable"
                );
                return Ok(());
            }
        }
    }
    Ok(())
}

fn missing_accelerator_totals(family: &str) -> (u32, u64) {
    let Some(pack) = find_recommended_studio_accelerator(family) else {
        return (0, 0);
    };
    let loras_dir = resolve_studio_loras_dir();
    if is_accelerator_pack_installed(&loras_dir, &pack) {
        return (0, 0);
    }
    let mut count = 0u32;
    let mut bytes = 0u64;
    for file in &pack.files {
        let p = loras_dir.join(&file.local_filename);
        if !fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0) {
            count = count.saturating_add(1);
            bytes = bytes.saturating_add(file.size_bytes);
        }
    }
    (count, bytes)
}

#[allow(clippy::too_many_arguments)]
pub async fn download_catalog_model<F>(
    managed_models_dir: &Path,
    catalog_id: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    cancel: &Arc<AtomicBool>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<StudioModelRecord, AppError>
where
    F: FnMut(StudioFileProgress) + Send + Sync + 'static,
{
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));
    let bp = catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown Studio catalog item: {catalog_id}")))?;

    let target_dir = managed_models_dir.join("studio").join(bp.id);
    let shared_dir = shared_companions_dir(managed_models_dir);
    fs::create_dir_all(&target_dir)?;
    fs::create_dir_all(&shared_dir)?;

    let (accel_file_count, accel_est_bytes) = missing_accelerator_totals(bp.family);
    let total_files = bp.components.len() as u32 + accel_file_count;
    let total_planned_bytes: u64 = bp
        .components
        .iter()
        .map(|c| c.size_bytes)
        .sum::<u64>()
        .saturating_add(accel_est_bytes);
    let mut cumulative_done = 0u64;
    let mut primary_path: Option<PathBuf> = None;
    let mut components_map: HashMap<String, String> = HashMap::new();
    let mut total_bytes = 0u64;
    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };

    for (idx, comp) in bp.components.iter().enumerate() {
        let is_primary = comp.role == "diffusion" || comp.role == "checkpoint";
        let dest = if is_primary {
            target_dir.join(&comp.local_filename)
        } else if let Some(existing) = find_existing_companion(managed_models_dir, &comp.local_filename) {
            existing
        } else {
            shared_dir.join(&comp.local_filename)
        };

        if !dest.exists() {
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(AppError::Internal("Download cancelled".to_string()));
            }
            if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
                return Err(AppError::Internal("Download paused".to_string()));
            }
            let url = build_remote_file_url(mirror, &comp.repo_id, &comp.remote_path);
            let done_before = cumulative_done;
            let file_label = comp.local_filename.clone();
            let cb_shared = Arc::clone(&on_progress_shared);
            download_stream_to_file_controllable(
                &url,
                &dest,
                auth,
                job_id,
                "downloading_model",
                Some(cancel),
                pause,
                concurrency,
                sink,
                move |dl, _tot, speed| {
                    if let Ok(mut cb) = cb_shared.lock() {
                        cb(StudioFileProgress {
                            current_file: file_label.clone(),
                            completed_files: idx as u32,
                            total_files,
                            downloaded_bytes: done_before.saturating_add(dl),
                            total_bytes: total_planned_bytes.max(done_before.saturating_add(dl)),
                            speed_bps: speed,
                        });
                    }
                },
            )
            .await?;
        }
        let sz = fs::metadata(&dest).map(|m| m.len()).unwrap_or(comp.size_bytes);
        cumulative_done = cumulative_done.saturating_add(sz);
        total_bytes += sz;
        if is_primary {
            primary_path = Some(dest.clone());
            components_map.insert("is_modular".to_string(), (comp.role == "diffusion").to_string());
        } else {
            components_map.insert(comp.role.clone(), dest.to_string_lossy().into_owned());
        }
    }

    if accel_file_count > 0 {
        download_recommended_studio_accelerator_best_effort(
            bp.family,
            mirror,
            auth,
            job_id,
            cancel,
            pause,
            concurrency,
            sink,
            &on_progress_shared,
            bp.components.len() as u32,
            total_files,
            cumulative_done,
            total_planned_bytes,
        )
        .await?;
    }

    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(StudioFileProgress {
            current_file: bp
                .components
                .last()
                .map(|c| c.local_filename.clone())
                .unwrap_or_default(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: total_bytes,
            total_bytes,
            speed_bps: 0,
        });
    }

    let primary = primary_path.ok_or_else(|| {
        AppError::Internal("Catalog blueprint missing primary diffusion/checkpoint file".to_string())
    })?;
    let primary_str = primary.to_string_lossy().into_owned();
    let record = StudioModelRecord {
        id: sha1_id(&primary_str),
        display_name: bp.display_name.to_string(),
        family: bp.family.to_string(),
        role: bp.role,
        engine_kind: StudioEngineKind::SdCpp,
        source_type: StudioModelSource::Downloaded,
        primary_path: primary_str,
        components_json: serde_json::to_string(&components_map).unwrap_or_else(|_| "{}".to_string()),
        total_size_bytes: total_bytes.max(GIB / 10),
        quant_label: Some(bp.quant_label.to_string()),
        created_at_ms: current_timestamp_ms(),
    };
    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "done",
            "currentStep": bp.components.len(),
            "totalSteps": bp.components.len(),
            "percent": 100.0,
        }),
    );
    Ok(record)
}



pub(super) fn sanitize_repo_dir(repo_id: &str) -> String {
    repo_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Downloads a remote image/edit model file into `<managed_dir>/studio/remote/<repo>/<file>`
/// and automatically downloads any missing shared companion files (stored once under
/// `<managed_dir>/studio/shared/`) for known families so the model works out of the box.
#[allow(clippy::too_many_arguments)]
pub async fn download_remote_studio_model<F>(
    managed_models_dir: &Path,
    repo_id: &str,
    filename: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    cancel: &Arc<AtomicBool>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<StudioModelRecord, AppError>
where
    F: FnMut(StudioFileProgress) + Send + Sync + 'static,
{
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));
    let basename = filename
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::InvalidArgument("Invalid remote model filename".to_string()))?;
    let target_dir = managed_models_dir
        .join("studio")
        .join("remote")
        .join(sanitize_repo_dir(repo_id));
    let shared_dir = shared_companions_dir(managed_models_dir);
    fs::create_dir_all(&target_dir)?;
    fs::create_dir_all(&shared_dir)?;

    let manifest_path = target_dir.join(REMOTE_MANIFEST_FILENAME);
    if let Ok(manifest_json) = serde_json::to_string(&RemoteDownloadManifest {
        repo_id: repo_id.to_string(),
        filename: filename.to_string(),
        mirror,
    }) {
        let _ = fs::write(&manifest_path, manifest_json);
    }

    let profile = match_studio_model_profile(&format!("{repo_id}/{basename}"));
    let companions = if profile.family.to_ascii_lowercase().contains("sdxl") {
        Vec::new()
    } else {
        shared_companions_for_family(&profile.family)
    };
    let missing_companions: Vec<StudioCatalogComponent> = companions
        .iter()
        .filter(|c| find_existing_companion(managed_models_dir, &c.local_filename).is_none())
        .cloned()
        .collect();

    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    let (accel_file_count, accel_est_bytes) = missing_accelerator_totals(&profile.family);
    let dest = target_dir.join(basename);
    let total_files = 1 + missing_companions.len() as u32 + accel_file_count;
    let total_est_bytes: u64 = missing_companions
        .iter()
        .map(|c| c.size_bytes)
        .sum::<u64>()
        .saturating_add(accel_est_bytes);
    let mut cumulative_done = 0u64;

    if !dest.exists() {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let url = build_remote_file_url(mirror, repo_id, filename);
        let label = basename.to_string();
        let cb_shared = Arc::clone(&on_progress_shared);
        download_stream_to_file_controllable(
            &url,
            &dest,
            auth,
            job_id,
            "downloading_model",
            Some(cancel),
            pause,
            concurrency,
            sink,
            move |dl, tot, speed| {
                if let Ok(mut cb) = cb_shared.lock() {
                    cb(StudioFileProgress {
                        current_file: label.clone(),
                        completed_files: 0,
                        total_files,
                        downloaded_bytes: dl,
                        total_bytes: tot.saturating_add(total_est_bytes),
                        speed_bps: speed,
                    });
                }
            },
        )
        .await?;
    }

    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    cumulative_done = cumulative_done.saturating_add(size_bytes);
    let total_planned = size_bytes.saturating_add(total_est_bytes);

    let dest_str = dest.to_string_lossy().into_owned();
    let lower = basename.to_ascii_lowercase();
    let is_modular = lower.ends_with(".gguf")
        || lower.contains("flux")
        || lower.contains("qwen")
        || lower.contains("z-image")
        || lower.contains("z_image");

    let mut components_map: HashMap<String, String> = HashMap::new();
    components_map.insert("is_modular".to_string(), is_modular.to_string());

    let mut missing_idx = 0u32;
    for comp in &companions {
        if let Some(existing) = find_existing_companion(managed_models_dir, &comp.local_filename) {
            components_map.insert(comp.role.clone(), existing.to_string_lossy().into_owned());
            continue;
        }
        missing_idx += 1;
        let comp_dest = shared_dir.join(&comp.local_filename);
        let url = build_remote_file_url(mirror, &comp.repo_id, &comp.remote_path);
        let label = comp.local_filename.clone();
        let done_before = cumulative_done;
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let cb_shared = Arc::clone(&on_progress_shared);
        download_stream_to_file_controllable(
            &url,
            &comp_dest,
            auth,
            job_id,
            "downloading_companion",
            Some(cancel),
            pause,
            concurrency,
            sink,
            move |dl, _tot, speed| {
                if let Ok(mut cb) = cb_shared.lock() {
                    cb(StudioFileProgress {
                        current_file: label.clone(),
                        completed_files: missing_idx,
                        total_files,
                        downloaded_bytes: done_before.saturating_add(dl),
                        total_bytes: total_planned.max(done_before.saturating_add(dl)),
                        speed_bps: speed,
                    });
                }
            },
        )
        .await?;
        let csz = fs::metadata(&comp_dest).map(|m| m.len()).unwrap_or(comp.size_bytes);
        cumulative_done = cumulative_done.saturating_add(csz);
        components_map.insert(comp.role.clone(), comp_dest.to_string_lossy().into_owned());
    }

    discover_sibling_components(&dest, &mut components_map);

    if accel_file_count > 0 {
        download_recommended_studio_accelerator_best_effort(
            &profile.family,
            mirror,
            auth,
            job_id,
            cancel,
            pause,
            concurrency,
            sink,
            &on_progress_shared,
            1 + missing_companions.len() as u32,
            total_files,
            cumulative_done,
            total_planned,
        )
        .await?;
    }

    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(StudioFileProgress {
            current_file: basename.to_string(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: cumulative_done,
            total_bytes: cumulative_done,
            speed_bps: 0,
        });
    }

    let record = StudioModelRecord {
        id: sha1_id(&dest_str),
        display_name: dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(basename)
            .to_string(),
        family: profile.family,
        role: profile.role,
        engine_kind: StudioEngineKind::SdCpp,
        source_type: StudioModelSource::Downloaded,
        primary_path: dest_str,
        components_json: serde_json::to_string(&components_map).unwrap_or_else(|_| "{}".to_string()),
        total_size_bytes: size_bytes.max(GIB / 10),
        quant_label: extract_quant_label(basename),
        created_at_ms: current_timestamp_ms(),
    };
    let _ = fs::remove_file(&manifest_path);
    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "done",
            "currentStep": total_files,
            "totalSteps": total_files,
            "percent": 100.0,
        }),
    );
    Ok(record)
}
