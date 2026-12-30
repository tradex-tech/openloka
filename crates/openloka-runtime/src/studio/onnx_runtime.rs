use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::{AppError, MirrorId};

use crate::events::EventSink;
use crate::hub::build_remote_file_url;

pub use crate::fabric::onnx_installer::{
    download_stream_to_file, download_stream_to_file_accelerated,
    download_stream_to_file_controllable, download_stream_to_file_tracked, ensure_onnx_dylib,
    onnx_dylib_filename, resolve_onnx_dir,
};
pub use crate::fabric::onnx_pool::{
    acquire_cached_session, acquire_onnx_session, cached_onnx_session_count, create_cpu_session,
    create_session, ensure_onnx_initialized, evict_all_onnx_sessions, evict_gpu_onnx_sessions,
    evict_onnx_session, evict_onnx_session_target, reap_idle_onnx_sessions, OnnxDeviceTarget,
};

/// Ensures an ONNX weight file is present under `onnx_dir`, downloading it on demand.
#[allow(clippy::too_many_arguments)]
pub async fn ensure_onnx_model(
    onnx_dir: &Path,
    local_filename: &str,
    repo_id: &str,
    remote_path: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    let existing = onnx_dir.join(local_filename);
    if existing.exists() {
        return Ok(existing);
    }
    let writable_dir = crate::paths::AppPaths::global().redirect_to_writable_if_seed(onnx_dir);
    fs::create_dir_all(&writable_dir)?;
    let target = writable_dir.join(local_filename);
    if target.exists() {
        return Ok(target);
    }

    let url = build_remote_file_url(mirror, repo_id, remote_path);
    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    download_stream_to_file(&url, &target, auth, job_id, "downloading_model", sink).await?;
    Ok(target)
}

/// Ensures an auxiliary non-HF file (e.g., PaddleOCR character dictionary) is present at `dest`.
pub async fn ensure_direct_file(
    dest: &Path,
    url: &str,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    if dest.exists() {
        return Ok(dest.to_path_buf());
    }
    let writable_dest = crate::paths::AppPaths::global().redirect_to_writable_if_seed(dest);
    if let Some(parent) = writable_dest.parent() {
        fs::create_dir_all(parent)?;
    }
    download_stream_to_file(url, &writable_dest, None, job_id, "downloading_model", sink).await?;
    Ok(writable_dest)
}
