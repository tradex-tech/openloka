use std::collections::HashMap;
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

use crate::events::EventSink;
use crate::fabric::{ScopedTempDir, WorkloadKind};
use crate::hardware::current_timestamp_ms;
use crate::hub::security::SecurityGate;
use crate::rag::engine_installer::ensure_rag_engine_installed;
use crate::rag::ingest_scan::{
    collect_supported_files, compute_chunk_sha256, is_transient_file_lock_error, IngestChunkStats,
    IngestJobOptions,
};
use crate::rag::onnx_models::{
    embed_texts_active_lane, encode_f16_le_bytes, warm_rag_engine_cpu_pcore,
};
use crate::rag::parsers::parse_enterprise_document;
use crate::rag::service::RagService;
use crate::store::rag::{PersistedRagChildInput, PersistedRagParentInput};
use crate::store::rag_folders::normalize_local_source_path;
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
        let (docs, _) = self
            .ingest_files_internal(
                store,
                project_id,
                vec![(staged, false)],
                IngestJobOptions {
                    watched_folder_id: None,
                    is_background_sync: false,
                },
                sink,
            )
            .await?;
        Ok(docs)
    }

    /// Incrementally ingests files and/or folders into `project_id`, skipping unchanged files via
    /// `(file_size_bytes, mtime_ms, sha256)` fingerprinting and reusing unchanged chunk vectors.
    pub async fn ingest_paths(
        &self,
        store: &Store,
        project_id: &str,
        paths: Vec<PathBuf>,
        sink: Arc<dyn EventSink>,
    ) -> Result<Vec<RagDocumentRecord>, AppError> {
        let discovered: Vec<(PathBuf, bool)> = collect_supported_files(&paths, true)
            .into_iter()
            .map(|p| (p, true))
            .collect();
        let (docs, _) = self
            .ingest_files_internal(
                store,
                project_id,
                discovered,
                IngestJobOptions {
                    watched_folder_id: None,
                    is_background_sync: false,
                },
                sink,
            )
            .await?;
        Ok(docs)
    }

    /// Background folder-watch entrypoint returning chunk reuse telemetry and preserving
    /// existing `Ready` indexes if a file is transiently locked by Word/Excel (`OS Error 32`).
    pub(crate) async fn ingest_watched_files(
        &self,
        store: &Store,
        project_id: &str,
        watched_folder_id: &str,
        files: Vec<PathBuf>,
        sink: Arc<dyn EventSink>,
    ) -> Result<(Vec<RagDocumentRecord>, IngestChunkStats), AppError> {
        if files.is_empty() {
            return Ok((
                store.list_rag_documents(project_id)?,
                IngestChunkStats::default(),
            ));
        }
        let discovered: Vec<(PathBuf, bool)> = files.into_iter().map(|p| (p, true)).collect();
        self.ingest_files_internal(
            store,
            project_id,
            discovered,
            IngestJobOptions {
                watched_folder_id: Some(watched_folder_id.to_string()),
                is_background_sync: true,
            },
            sink,
        )
        .await
    }

    async fn ingest_files_internal(
        &self,
        store: &Store,
        project_id: &str,
        discovered: Vec<(PathBuf, bool)>,
        opts: IngestJobOptions,
        sink: Arc<dyn EventSink>,
    ) -> Result<(Vec<RagDocumentRecord>, IngestChunkStats), AppError> {
        let _ = store.get_project(project_id)?;
        if discovered.is_empty() {
            return Err(AppError::InvalidArgument(
                "No supported documents found in selected path(s)".to_string(),
            ));
        }
        let mirror = store.get_download_mirror();
        let hf_token = store.get_hf_token();
        if self.custom_embedder.is_none() {
            ensure_rag_engine_installed(mirror, hf_token.as_deref(), &sink).await?;
            let _ = tokio::task::spawn_blocking(warm_rag_engine_cpu_pcore).await;
        }

        let mut stats = IngestChunkStats::default();
        let total_files = discovered.len();

        for (file_idx, (file_path, persist_source_path)) in discovered.into_iter().enumerate() {
            if let Some(ref fid) = opts.watched_folder_id {
                let still_active = store
                    .get_rag_watched_folder(fid)?
                    .is_some_and(|f| f.enabled);
                if !still_active {
                    break;
                }
            }

            let file_name = file_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("document")
                .to_string();
            let source_opt = persist_source_path.then(|| normalize_local_source_path(&file_path));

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

            let sha256 = match SecurityGate::compute_file_sha256(&file_path) {
                Ok(h) => h,
                Err(err) if opts.is_background_sync && is_transient_file_lock_error(&err) => {
                    return Err(err);
                }
                Err(err) => return Err(err),
            };
            if let Some(ref ex) = existing {
                if ex.status == RagDocumentStatus::Ready && ex.sha256 == sha256 {
                    continue;
                }
            }

            let existing_was_ready = existing
                .as_ref()
                .is_some_and(|e| e.status == RagDocumentStatus::Ready);
            let doc_id = existing
                .as_ref()
                .map(|e| e.id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let existing_chunk_map: HashMap<String, Vec<u8>> = if existing.is_some() {
                store.load_existing_chunk_embeddings(&doc_id)?
            } else {
                HashMap::new()
            };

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
                        if opts.is_background_sync
                            && (existing_was_ready || is_transient_file_lock_error(&err))
                        {
                            return Err(err);
                        }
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
                        store.upsert_rag_document_with_chunks_for_folder(
                            &failed_rec,
                            &[],
                            opts.watched_folder_id.as_deref(),
                        )?;
                        continue;
                    }
                };

            let chunked_parents = chunk_document_sections(&file_name, &parsed.sections);
            let flat_children: Vec<(String, String)> = chunked_parents
                .iter()
                .flat_map(|p| {
                    p.children.iter().map(|c| {
                        let c_sha = compute_chunk_sha256(&c.contextual_embedding_text);
                        (c_sha, c.contextual_embedding_text.clone())
                    })
                })
                .collect();

            let mut resolved_blobs: Vec<Option<Vec<u8>>> = vec![None; flat_children.len()];
            let mut missing_positions: Vec<usize> = Vec::new();
            let mut missing_texts: Vec<String> = Vec::new();

            for (idx, (c_sha, text)) in flat_children.iter().enumerate() {
                if let Some(cached_blob) = existing_chunk_map.get(c_sha) {
                    resolved_blobs[idx] = Some(cached_blob.clone());
                    stats.reused_chunks += 1;
                } else {
                    missing_positions.push(idx);
                    missing_texts.push(text.clone());
                }
            }

            for (b_idx, batch) in missing_texts.chunks(EMBED_INDEX_BATCH_SIZE).enumerate() {
                let _lease = if opts.is_background_sync {
                    self.governor
                        .acquire_aux_cpu_background_batch("rag_watch_sync", Some(Arc::clone(&sink)))
                        .await
                } else {
                    self.governor
                        .acquire_aux_cpu_named(
                            WorkloadKind::OnnxAuxCpu,
                            "rag_ingest",
                            Some(Arc::clone(&sink)),
                        )
                        .await
                };

                let batch_owned = batch.to_vec();
                let vecs = if let Some(ref custom) = self.custom_embedder {
                    custom(&batch_owned)?
                } else {
                    tokio::task::spawn_blocking(move || embed_texts_active_lane(&batch_owned))
                        .await
                        .map_err(|e| AppError::Internal(format!("Embed task join error: {e}")))??
                };

                let base_offset = b_idx * EMBED_INDEX_BATCH_SIZE;
                for (local_i, v) in vecs.iter().enumerate() {
                    let target_pos = missing_positions[base_offset + local_i];
                    resolved_blobs[target_pos] = Some(encode_f16_le_bytes(v));
                    stats.embedded_chunks += 1;
                }

                let done = ((b_idx + 1) * EMBED_INDEX_BATCH_SIZE).min(missing_texts.len());
                let sub = if missing_texts.is_empty() {
                    1.0
                } else {
                    done as f64 / missing_texts.len() as f64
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

            let mut sha_iter = flat_children.into_iter().map(|(sha, _)| sha);
            let mut blob_iter = resolved_blobs.into_iter().map(Option::unwrap_or_default);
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
                        chunk_sha256: sha_iter.next(),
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

            if let Some(ref fid) = opts.watched_folder_id {
                let still_active = store
                    .get_rag_watched_folder(fid)?
                    .is_some_and(|f| f.enabled);
                if !still_active {
                    break;
                }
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
                created_at: existing.map(|e| e.created_at).unwrap_or(now),
                updated_at: current_timestamp_ms(),
            };
            store.upsert_rag_document_with_chunks_for_folder(
                &ready_rec,
                &persisted_parents,
                opts.watched_folder_id.as_deref(),
            )?;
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
        Ok((store.list_rag_documents(project_id)?, stats))
    }
}
