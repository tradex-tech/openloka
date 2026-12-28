use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use openloom_core::security::{validate_artifact_filename, ModelArtifactKind};
use openloom_core::{
    builtin_studio_accelerator_packs, AppError, MirrorId, StudioAcceleratorPack,
};
use serde_json::json;

use crate::events::EventSink;
use crate::hub::build_remote_file_url;
use crate::hub::security::SecurityGate;
use crate::studio::lora::resolve_studio_loras_dir;
use crate::studio::onnx_runtime::download_stream_to_file_controllable;

/// Checks whether every weight file of an accelerator pack exists and is non-empty on disk.
pub fn is_accelerator_pack_installed(loras_dir: &Path, pack: &StudioAcceleratorPack) -> bool {
    !pack.files.is_empty()
        && pack.files.iter().all(|f| {
            let p = loras_dir.join(&f.local_filename);
            fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
        })
}

/// Lists curated 4-step accelerator packs with their live installation status on disk.
pub fn list_accelerator_packs(loras_dir: &Path) -> Vec<StudioAcceleratorPack> {
    builtin_studio_accelerator_packs()
        .into_iter()
        .map(|mut pack| {
            pack.installed = is_accelerator_pack_installed(loras_dir, &pack);
            pack
        })
        .collect()
}

/// Resolves a `.safetensors` path safely inside `loras_dir` after format-gate validation.
fn safe_lora_target(loras_dir: &Path, local_filename: &str) -> Result<PathBuf, AppError> {
    if let Err(finding) = validate_artifact_filename(local_filename, ModelArtifactKind::StudioLora)
    {
        return Err(AppError::InvalidArgument(format!(
            "ERR_SECURITY_FORMAT_BLOCKED: {}",
            finding.detail
        )));
    }
    Ok(loras_dir.join(local_filename))
}

/// Verifies an already-downloaded `.part` file against its pinned Git LFS SHA-256 digest.
/// Deletes the file immediately if the digest does not match.
pub fn verify_and_finalize_lora_file(
    part_path: &Path,
    final_path: &Path,
    expected_sha256: &str,
) -> Result<String, AppError> {
    let computed = SecurityGate::compute_file_sha256(part_path)?;
    if !computed.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = fs::remove_file(part_path);
        return Err(AppError::InvalidArgument(format!(
            "ERR_SECURITY_SHA256_MISMATCH: expected {expected_sha256}, got {computed}"
        )));
    }
    if final_path.exists() {
        let _ = fs::remove_file(final_path);
    }
    fs::rename(part_path, final_path)?;
    Ok(computed)
}

/// Downloads and SHA-256 verifies all files for a curated 4-step accelerator pack.
#[allow(clippy::too_many_arguments)]
pub async fn install_accelerator_pack(
    loras_dir: &Path,
    pack_id: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    concurrency: usize,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioAcceleratorPack, AppError> {
    let mut pack = builtin_studio_accelerator_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown accelerator pack: {pack_id}")))?;

    fs::create_dir_all(loras_dir)?;
    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    let total_bytes = pack.total_size_bytes.max(1);
    let mut done_before = 0u64;

    for file in &pack.files {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Internal("Accelerator pack install cancelled".to_string()));
        }
        let final_path = safe_lora_target(loras_dir, &file.local_filename)?;
        if fs::metadata(&final_path).is_ok_and(|m| m.is_file() && m.len() > 0) {
            let existing_hash = SecurityGate::compute_file_sha256(&final_path)?;
            if existing_hash.eq_ignore_ascii_case(&file.expected_sha256) {
                done_before = done_before.saturating_add(file.size_bytes);
                continue;
            }
            let _ = fs::remove_file(&final_path);
        }

        let part_path = loras_dir.join(format!("{}.part", file.local_filename));
        let url = build_remote_file_url(mirror, &file.repo_id, &file.remote_path);
        let sink_p = Arc::clone(sink);
        let jid = job_id.to_string();
        let file_label = file.local_filename.clone();
        let prior = done_before;
        download_stream_to_file_controllable(
            &url,
            &part_path,
            auth,
            job_id,
            "downloading_model",
            Some(cancel),
            None,
            concurrency,
            sink,
            move |cur_done, _cur_total, _speed| {
                let pct = ((prior.saturating_add(cur_done) as f64 / total_bytes as f64) * 95.0)
                    .clamp(0.0, 95.0) as u32;
                sink_p.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": jid,
                        "phase": "downloading_accelerator",
                        "percent": pct,
                        "message": file_label,
                    }),
                );
            },
        )
        .await?;

        sink.emit_json(
            "studio://job-progress",
            json!({
                "jobId": job_id,
                "phase": "verifying_sha256",
                "percent": 97,
                "message": file.local_filename,
            }),
        );
        verify_and_finalize_lora_file(&part_path, &final_path, &file.expected_sha256)?;
        done_before = done_before.saturating_add(file.size_bytes);
    }

    pack.installed = true;
    sink.emit_json(
        "studio://job-done",
        json!({
            "jobId": job_id,
            "kind": "accelerator_install",
            "packId": pack.id,
        }),
    );
    sink.emit_json(
        "studio://assets-updated",
        json!({ "acceleratorPackId": pack.id }),
    );
    Ok(pack)
}

/// Removes all downloaded files belonging to a curated accelerator pack.
pub fn remove_accelerator_pack(loras_dir: &Path, pack_id: &str) -> Result<(), AppError> {
    let pack = builtin_studio_accelerator_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown accelerator pack: {pack_id}")))?;

    for file in &pack.files {
        let target = safe_lora_target(loras_dir, &file.local_filename)?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        let part = loras_dir.join(format!("{}.part", file.local_filename));
        if part.exists() {
            let _ = fs::remove_file(&part);
        }
        let meta = loras_dir.join(format!("{}.part.meta.json", file.local_filename));
        if meta.exists() {
            let _ = fs::remove_file(&meta);
        }
    }
    Ok(())
}

/// Convenience helper returning the default managed Studio LoRA directory.
pub fn default_loras_dir() -> PathBuf {
    resolve_studio_loras_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_and_finalize_rejects_tampered_sha256_and_deletes_part() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_accel_sha_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let part = tmp.join("evil.safetensors.part");
        let final_path = tmp.join("evil.safetensors");
        fs::write(&part, b"tampered payload").unwrap();

        let err = verify_and_finalize_lora_file(
            &part,
            &final_path,
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap_err();
        assert!(err.to_string().contains("ERR_SECURITY_SHA256_MISMATCH"));
        assert!(!part.exists(), "tampered .part file must be deleted");
        assert!(!final_path.exists());

        // Valid SHA-256 succeeds and renames atomically.
        fs::write(&part, b"ok").unwrap();
        let ok_hash = SecurityGate::compute_file_sha256(&part).unwrap();
        let res = verify_and_finalize_lora_file(&part, &final_path, &ok_hash).unwrap();
        assert_eq!(res, ok_hash);
        assert!(final_path.exists());
        assert!(!part.exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn list_and_remove_accelerator_pack_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_accel_rt_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();

        let packs_before = list_accelerator_packs(&tmp);
        assert_eq!(packs_before.len(), 6);
        assert!(packs_before.iter().all(|p| !p.installed));

        let qwen_path = tmp.join("qwen-image-2.1-lightning-4step.safetensors");
        fs::write(&qwen_path, b"dummy").unwrap();
        let packs_after = list_accelerator_packs(&tmp);
        let qwen = packs_after
            .iter()
            .find(|p| p.id == "qwen-image-2.1-lightning-4step")
            .unwrap();
        assert!(qwen.installed);

        remove_accelerator_pack(&tmp, "qwen-image-2.1-lightning-4step").unwrap();
        assert!(!qwen_path.exists());
        let packs_final = list_accelerator_packs(&tmp);
        assert!(packs_final.iter().all(|p| !p.installed));

        let _ = fs::remove_dir_all(&tmp);
    }
}
