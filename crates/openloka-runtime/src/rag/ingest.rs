use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use base64::Engine;
use openloka_core::{
    chunk_document_sections, AppError, RagDocumentKind, RagDocumentRecord, RagDocumentStatus,
};
use serde_json::json;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::events::EventSink;
use crate::fabric::{ScopedTempDir, WorkloadKind};
use crate::hardware::current_timestamp_ms;
use crate::hub::security::SecurityGate;
use crate::rag::engine_installer::ensure_rag_engine_installed;
use crate::rag::onnx_models::{
    embed_texts_cpu_pcore, encode_f16_le_bytes, warm_rag_engine_cpu_pcore,
};
use crate::rag::parsers::parse_enterprise_document;
use crate::rag::service::RagService;
use crate::store::rag::{PersistedRagChildInput, PersistedRagParentInput};
use crate::store::Store;

const EMBED_INDEX_BATCH_SIZE: usize = 16;

impl RagService {
    /// Ingests an uploaded browser/webview file from base64 bytes (for drag-and-drop fallback).
    pub async fn ingest_bytes(
        &self,
        store: &Store,
        project_id: &str,
        file_name: &str,
        bytes_base64: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<Vec<RagDocumentRecord>, AppError> {
        let safe_name = Path::new(file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| AppError::InvalidArgument("Invalid uploaded filename".to_string()))?;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(bytes_base64.trim())
            .map_err(|e| AppError::InvalidArgument(format!("Invalid base64 payload: {e}")))?;
        let tmp = ScopedTempDir::create(&std::env::temp_dir(), "rag_upload")?;
        let staged = tmp.path().join(safe_name);
        fs::write(&staged, raw)?;
        self.ingest_files_internal(store, project_id, vec![(staged, false)], sink)
            .await
    }

    /// Incrementally ingests files and/or folders into `project_id`, skipping unchanged files via
    /// `(file_size_bytes, mtime_ms, sha256)` fingerprinting.
    pub async fn ingest_paths(
        &self,
        store: &Store,
        project_id: &str,
        paths: Vec<PathBuf>,
        sink: Arc<dyn EventSink>,
    ) -> Result<Vec<RagDocumentRecord>, AppError> {
        let discovered: Vec<(PathBuf, bool)> = collect_supported_files(&paths)
            .into_iter()
            .map(|p| (p, true))
            .collect();
        self.ingest_files_internal(store, project_id, discovered, sink)
            .await
    }

    async fn ingest_files_internal(
        &self,
        store: &Store,
        project_id: &str,
        discovered: Vec<(PathBuf, bool)>,
        sink: Arc<dyn EventSink>,
    ) -> Result<Vec<RagDocumentRecord>, AppError> {
        let _ = store.get_project(project_id)?;
        if discovered.is_empty() {
            return Err(AppError::InvalidArgument(
                "No supported documents found in selected path(s)".to_string(),
            ));
        }
        let mirror = store.get_download_mirror();
        let hf_token = store.get_hf_token();
        ensure_rag_engine_installed(mirror, hf_token.as_deref(), &sink).await?;
        let _ = tokio::task::spawn_blocking(warm_rag_engine_cpu_pcore).await;

        let total_files = discovered.len();
        for (file_idx, (file_path, persist_source_path)) in discovered.into_iter().enumerate() {
            let file_name = file_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document")
                .to_string();
            let source_opt = persist_source_path.then(|| file_path.to_string_lossy().to_string());

            let Ok(meta) = fs::metadata(&file_path) else {
                continue;
            };
            let file_size_bytes = meta.len();
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);

            let existing = match source_opt.as_deref() {
                Some(src) => store.find_rag_doc_by_source_path(project_id, src)?,
                None => None,
            };
            if let Some(ref ex) = existing {
                if ex.status == RagDocumentStatus::Ready
                    && ex.file_size_bytes == file_size_bytes
                    && ex.mtime_ms == mtime_ms
                {
                    continue;
                }
            }

            let sha256 = SecurityGate::compute_file_sha256(&file_path)?;
            if let Some(ref ex) = existing {
                if ex.status == RagDocumentStatus::Ready && ex.sha256 == sha256 {
                    continue;
                }
            }

            let doc_id = existing
                .map(|e| e.id)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let now = current_timestamp_ms();
            sink.emit_json(
                "rag://index-progress",
                json!({
                    "projectId": project_id,
                    "fileName": file_name,
                    "current": file_idx + 1,
                    "total": total_files,
                    "phase": "parsing",
                    "percent": ((file_idx as f64) / (total_files as f64)) * 100.0,
                }),
            );

            let parsed =
                match parse_enterprise_document(&file_path, mirror, hf_token.as_deref(), &sink)
                    .await
                {
                    Ok(p) => p,
                    Err(err) => {
                        let ext = file_path
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or_default();
                        let failed_rec = RagDocumentRecord {
                            id: doc_id,
                            project_id: project_id.to_string(),
                            file_name,
                            source_path: source_opt,
                            doc_kind: RagDocumentKind::from_extension(ext)
                                .unwrap_or(RagDocumentKind::Text),
                            file_size_bytes,
                            mtime_ms,
                            sha256,
                            status: RagDocumentStatus::Failed,
                            error_message: Some(err.to_string()),
                            parent_count: 0,
                            child_count: 0,
                            estimated_tokens: 0,
                            ocr_pages: 0,
                            created_at: now,
                            updated_at: now,
                        };
                        store.upsert_rag_document_with_chunks(&failed_rec, &[])?;
                        continue;
                    }
                };

            let chunked_parents = chunk_document_sections(&file_name, &parsed.sections);
            let all_embed_inputs: Vec<String> = chunked_parents
                .iter()
                .flat_map(|p| p.children.iter().map(|c| c.contextual_embedding_text.clone()))
                .collect();

            let _lease = self
                .governor
                .acquire_aux_cpu_named(
                    WorkloadKind::OnnxAuxCpu,
                    "rag_ingest",
                    Some(Arc::clone(&sink)),
                )
                .await;
            let mut all_f16_blobs: Vec<Vec<u8>> = Vec::with_capacity(all_embed_inputs.len());
            for (b_idx, batch) in all_embed_inputs.chunks(EMBED_INDEX_BATCH_SIZE).enumerate() {
                let batch_owned = batch.to_vec();
                let vecs =
                    tokio::task::spawn_blocking(move || embed_texts_cpu_pcore(&batch_owned))
                        .await
                        .map_err(|e| AppError::Internal(format!("Embed task join error: {e}")))??;
                for v in &vecs {
                    all_f16_blobs.push(encode_f16_le_bytes(v));
                }
                let done = ((b_idx + 1) * EMBED_INDEX_BATCH_SIZE).min(all_embed_inputs.len());
                let sub = if all_embed_inputs.is_empty() {
                    1.0
                } else {
                    done as f64 / all_embed_inputs.len() as f64
                };
                sink.emit_json(
                    "rag://index-progress",
                    json!({
                        "projectId": project_id,
                        "fileName": file_name,
                        "current": file_idx + 1,
                        "total": total_files,
                        "phase": "embedding",
                        "percent": (((file_idx as f64) + sub) / (total_files as f64)) * 100.0,
                    }),
                );
            }

            let mut blob_iter = all_f16_blobs.into_iter();
            let mut persisted_parents = Vec::with_capacity(chunked_parents.len());
            let mut total_tokens = 0u32;
            let mut total_children = 0u32;

            for p in chunked_parents {
                total_tokens = total_tokens.saturating_add(p.estimated_tokens);
                let mut children = Vec::with_capacity(p.children.len());
                for c in p.children {
                    total_children += 1;
                    children.push(PersistedRagChildInput {
                        id: Uuid::new_v4().to_string(),
                        child_index: c.child_index,
                        display_excerpt: c.display_excerpt,
                        fts_tokens: c.fts_tokens,
                        embedding_f16: blob_iter.next().unwrap_or_default(),
                        estimated_tokens: c.estimated_tokens,
                    });
                }
                persisted_parents.push(PersistedRagParentInput {
                    id: Uuid::new_v4().to_string(),
                    block_index: p.block_index,
                    section_path: p.section_path,
                    locator_label: p.locator_label,
                    is_table: p.is_table,
                    content: p.content,
                    estimated_tokens: p.estimated_tokens,
                    page_number: p.page_number,
                    sheet_name: p.sheet_name,
                    line_start: p.line_start,
                    line_end: p.line_end,
                    children,
                });
            }

            let ready_rec = RagDocumentRecord {
                id: doc_id,
                project_id: project_id.to_string(),
                file_name,
                source_path: source_opt,
                doc_kind: parsed.doc_kind,
                file_size_bytes,
                mtime_ms,
                sha256,
                status: RagDocumentStatus::Ready,
                error_message: None,
                parent_count: persisted_parents.len() as u32,
                child_count: total_children,
                estimated_tokens: total_tokens,
                ocr_pages: parsed.ocr_pages,
                created_at: now,
                updated_at: current_timestamp_ms(),
            };
            store.upsert_rag_document_with_chunks(&ready_rec, &persisted_parents)?;
        }

        sink.emit_json(
            "rag://index-progress",
            json!({
                "projectId": project_id,
                "fileName": "",
                "current": total_files,
                "total": total_files,
                "phase": "done",
                "percent": 100.0,
            }),
        );
        store.list_rag_documents(project_id)
    }
}

fn collect_supported_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let skip_dirs = [
        ".git",
        "node_modules",
        "target",
        "dist",
        "build",
        ".next",
        ".venv",
        "venv",
        "__pycache__",
    ];

    for root in paths {
        if root.is_file() {
            if is_supported_path(root) {
                out.push(root.clone());
            }
            continue;
        }
        if !root.is_dir() {
            continue;
        }
        let walker = WalkDir::new(root).into_iter().filter_entry(|e| {
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                if e.depth() > 0 && (name.starts_with('.') || skip_dirs.contains(&name.as_ref())) {
                    return false;
                }
            }
            true
        });
        for entry in walker.flatten() {
            if entry.file_type().is_file() && is_supported_path(entry.path()) {
                out.push(entry.path().to_path_buf());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn is_supported_path(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .and_then(RagDocumentKind::from_extension)
        .is_some()
}
