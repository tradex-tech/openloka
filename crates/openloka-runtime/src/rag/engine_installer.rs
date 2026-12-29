use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::security::ModelArtifactKind;
use openloka_core::{
    builtin_rag_engine_manifest, AppError, MirrorId, RagEngineFileSpec, RagEngineManifest,
    RagEngineStatus,
};
use serde_json::json;

use crate::events::EventSink;
use crate::fabric::onnx_installer::download_stream_to_file_tracked;
use crate::fabric::{ensure_onnx_dylib, ensure_onnx_initialized, resolve_onnx_dir};
use crate::hub::security::SecurityGate;
use crate::store::resolve_managed_models_dir;

pub fn current_rag_manifest() -> RagEngineManifest {
    builtin_rag_engine_manifest(cfg!(target_arch = "aarch64"))
}

pub fn resolve_rag_models_dir() -> PathBuf {
    resolve_managed_models_dir().join("rag")
}

pub(super) fn local_path_for(root: &Path, spec: &RagEngineFileSpec) -> PathBuf {
    root.join(spec.local_subdir).join(spec.local_filename)
}

pub fn is_rag_engine_installed() -> bool {
    let root = resolve_rag_models_dir();
    let manifest = current_rag_manifest();
    manifest
        .files()
        .iter()
        .all(|f| local_path_for(&root, f).exists())
}

pub fn get_rag_engine_status() -> RagEngineStatus {
    let manifest = current_rag_manifest();
    RagEngineStatus {
        installed: is_rag_engine_installed(),
        embedding_model_name: manifest.embedding_model_name.to_string(),
        reranker_model_name: manifest.reranker_model_name.to_string(),
        embedding_dim: manifest.embedding_dim as u32,
        license: manifest.license.to_string(),
        device_lane: "AuxCpuPcore".to_string(),
        total_size_bytes: manifest.total_size_bytes(),
    }
}

fn resolve_rag_download_url(spec: &RagEngineFileSpec, mirror: MirrorId) -> String {
    let base = match mirror {
        MirrorId::HfMirror => "https://hf-mirror.com",
        MirrorId::HuggingFace | MirrorId::ModelScope => "https://huggingface.co",
    };
    format!("{base}/{}/resolve/main/{}", spec.repo_id, spec.remote_path)
}

/// Ensures `onnxruntime.dll` and all 4 SHA-256-pinned `Apache-2.0` RAG ONNX files exist on disk.
pub async fn ensure_rag_engine_installed(
    mirror: MirrorId,
    hf_token: Option<&str>,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    let onnx_dir = resolve_onnx_dir();
    let dylib = ensure_onnx_dylib(&onnx_dir, "rag-engine", sink).await?;
    ensure_onnx_initialized(&dylib)?;

    let root = resolve_rag_models_dir();
    let manifest = current_rag_manifest();
    let files = manifest.files();

    for (idx, spec) in files.iter().enumerate() {
        let dest = local_path_for(&root, spec);
        if dest.exists() {
            if let Ok(actual_sha) = SecurityGate::compute_file_sha256(&dest) {
                if actual_sha == spec.expected_sha256 {
                    continue;
                }
            }
            let _ = fs::remove_file(&dest);
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        let url = resolve_rag_download_url(spec, mirror);
        let part_path = dest.with_extension("onnx_dl.part");
        let file_label = format!("{}/{}", spec.local_subdir, spec.local_filename);
        let total_files = files.len() as f64;

        let token = if matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror) {
            hf_token
        } else {
            None
        };
        let sink_p1 = Arc::clone(sink);
        let label_p1 = file_label.clone();
        let dl_res = download_stream_to_file_tracked(
            &url,
            &part_path,
            token,
            "rag-engine",
            "downloading_rag_model",
            None,
            sink,
            move |done, total, speed_bps| {
                let frac = if total > 0 {
                    done as f64 / total as f64
                } else {
                    0.0
                };
                sink_p1.emit_json(
                    "rag://engine-progress",
                    json!({
                        "phase": "downloading",
                        "file": label_p1,
                        "percent": ((idx as f64 + frac * 0.94) / total_files) * 100.0,
                        "speedBps": speed_bps,
                    }),
                );
            },
        )
        .await;
        if dl_res.is_err() && mirror != MirrorId::HuggingFace {
            let fallback_url = resolve_rag_download_url(spec, MirrorId::HuggingFace);
            let sink_p2 = Arc::clone(sink);
            let label_p2 = file_label.clone();
            download_stream_to_file_tracked(
                &fallback_url,
                &part_path,
                hf_token,
                "rag-engine",
                "downloading_rag_model",
                None,
                sink,
                move |done, total, speed_bps| {
                    let frac = if total > 0 {
                        done as f64 / total as f64
                    } else {
                        0.0
                    };
                    sink_p2.emit_json(
                        "rag://engine-progress",
                        json!({
                            "phase": "downloading",
                            "file": label_p2,
                            "percent": ((idx as f64 + frac * 0.94) / total_files) * 100.0,
                            "speedBps": speed_bps,
                        }),
                    );
                },
            )
            .await?;
        } else {
            dl_res?;
        }

        sink.emit_json(
            "rag://engine-progress",
            json!({
                "phase": "verifying_sha256",
                "file": file_label,
                "percent": ((idx + 1) as f64 / total_files) * 96.0,
            }),
        );

        if spec.local_filename.ends_with(".onnx") {
            SecurityGate::verify_finalized_artifact(
                &part_path,
                Some(spec.expected_sha256),
                ModelArtifactKind::StudioOnnx,
                "onnx",
            )?;
        } else {
            let sha = SecurityGate::compute_file_sha256(&part_path)?;
            if sha != spec.expected_sha256 {
                let _ = fs::remove_file(&part_path);
                return Err(AppError::InvalidArgument(format!(
                    "ERR_SECURITY_SHA256_MISMATCH: expected {}, got {sha}",
                    spec.expected_sha256
                )));
            }
        }

        fs::rename(&part_path, &dest)?;
    }

    sink.emit_json(
        "rag://engine-progress",
        json!({ "phase": "ready", "file": "complete", "percent": 100.0 }),
    );
    Ok(root)
}
