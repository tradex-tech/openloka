use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use openloka_core::gguf::parse_gguf_file;
use openloka_core::{DownloadStatus, ModelSourceType, ScannedModel};
use reqwest::header::{ETAG, IF_RANGE, RANGE};
use reqwest::StatusCode;
use serde_json::json;
use uuid::Uuid;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::watch;

use crate::events::EventSink;
use crate::hub::chunked::{
    build_accelerated_client, download_chunked_to_part, probe_remote_file, ChunkedConfig,
    ChunkedControl, ChunkedOutcome, DEFAULT_CHUNK_SIZE, MULTI_CONN_MIN_BYTES,
};

use super::sidecar::{cleanup_incomplete_shards, part_path_for, read_sidecar, sidecar_path_for, write_sidecar, ControlSignal, PartSidecar};
use super::{DownloadManager, FILE_BUF_CAPACITY, PROGRESS_THROTTLE};

impl DownloadManager {
    pub(super) async fn run_download_loop(
        &self,
        task_id: String,
        run_gen: u64,
        mut ctrl_rx: watch::Receiver<ControlSignal>,
        sink: Arc<dyn EventSink>,
    ) {
        let (
            repo_id,
            primary_filename,
            mirror,
            dest_path,
            shards,
            hf_token,
            on_complete_store,
            concurrency,
            expected_sha256,
            include_accelerator,
        ) = {
            let guard = self.tasks.lock().await;
            let Some(entry) = guard.get(&task_id) else {
                return;
            };
            (
                entry.task.repo_id.clone(),
                entry.task.filename.clone(),
                entry.task.mirror,
                PathBuf::from(&entry.task.dest_path),
                entry.shards.clone(),
                entry.hf_token.clone(),
                entry.on_complete_store.clone(),
                entry.concurrency,
                entry.expected_sha256.clone(),
                entry.include_accelerator,
            )
        };

        let dest_dir = dest_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let client = match build_accelerated_client() {
            Ok(c) => c,
            Err(e) => {
                self.finish_error(&task_id, e.to_string(), &sink).await;
                return;
            }
        };

        let overall_started = Instant::now();
        let mut completed_prefix_bytes: u64 = 0;
        let mut estimated_total_bytes: u64 = 0;
        let mut downloaded_this_run: u64 = 0;

        for (shard_name, shard_url) in &shards {
            let safe_shard = Path::new(shard_name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
            let shard_dest = dest_dir.join(safe_shard);
            if shard_dest.exists() && shards.len() > 1 {
                if let Ok(m) = shard_dest.metadata() {
                    completed_prefix_bytes = completed_prefix_bytes.saturating_add(m.len());
                    estimated_total_bytes = estimated_total_bytes.saturating_add(m.len());
                    continue;
                }
            }

            let part_path = part_path_for(&shard_dest);
            let sidecar_path = sidecar_path_for(&shard_dest);
            let sidecar = read_sidecar(&sidecar_path);
            let sidecar_is_legacy_small = sidecar
                .as_ref()
                .is_some_and(|s| {
                    s.chunk_size.is_none()
                        && s.total_bytes > 0
                        && s.total_bytes < MULTI_CONN_MIN_BYTES
                });

            if concurrency > 1 && !sidecar_is_legacy_small {
                let probe_res = tokio::select! {
                    biased;
                    _ = ctrl_rx.changed() => {
                        let sig = *ctrl_rx.borrow();
                        if sig == ControlSignal::Pause {
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes,
                                estimated_total_bytes,
                                0,
                                DownloadStatus::Paused,
                                None,
                                &sink,
                            )
                            .await;
                            return;
                        } else if sig == ControlSignal::Cancel {
                            cleanup_incomplete_shards(&dest_path, &shards);
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes,
                                estimated_total_bytes,
                                0,
                                DownloadStatus::Cancelled,
                                None,
                                &sink,
                            )
                            .await;
                            return;
                        }
                        Err(openloka_core::AppError::Network("Control signal received during probe".to_string()))
                    }
                    res = probe_remote_file(&client, shard_url, hf_token.as_deref()) => res,
                };
                if let Ok(probe) = probe_res {
                    if probe.supports_range && probe.total_bytes >= MULTI_CONN_MIN_BYTES {
                        let display_total = if shards.len() == 1 {
                            probe.total_bytes
                        } else {
                            completed_prefix_bytes
                                .saturating_add(probe.total_bytes)
                                .max(estimated_total_bytes)
                        };
                        estimated_total_bytes = display_total;

                        let initial_completed = sidecar
                            .as_ref()
                            .filter(|sc| {
                                sc.total_bytes == probe.total_bytes
                                    && sc.chunk_size == Some(DEFAULT_CHUNK_SIZE)
                                    && match (&sc.etag, &probe.etag) {
                                        (Some(a), Some(b)) => a == b,
                                        _ => true,
                                    }
                            })
                            .and_then(|sc| sc.completed_chunks.clone())
                            .unwrap_or_default();

                        let ctrl_rx_poll = ctrl_rx.clone();
                        let mgr_prog = self.clone();
                        let tid_prog = task_id.clone();
                        let sink_prog = Arc::clone(&sink);
                        let sc_path_persist = sidecar_path.clone();
                        let shard_url_persist = shard_url.clone();
                        let repo_id_persist = repo_id.clone();
                        let primary_name_persist = primary_filename.clone();
                        let probe_total = probe.total_bytes;
                        let chunked_active = Arc::new(AtomicBool::new(true));
                        let chunked_active_cb = Arc::clone(&chunked_active);

                        let rt_handle = tokio::runtime::Handle::current();
                        let outcome = download_chunked_to_part(
                            &client,
                            shard_url,
                            &probe,
                            hf_token.as_deref(),
                            &part_path,
                            ChunkedConfig {
                                concurrency,
                                chunk_size: DEFAULT_CHUNK_SIZE,
                                min_size_for_parallel: MULTI_CONN_MIN_BYTES,
                            },
                            &initial_completed,
                            move || match *ctrl_rx_poll.borrow() {
                                ControlSignal::Run => ChunkedControl::Continue,
                                ControlSignal::Pause => ChunkedControl::Pause,
                                ControlSignal::Cancel => ChunkedControl::Cancel,
                            },
                            move |done, _tot, speed| {
                                if !chunked_active_cb.load(Ordering::Acquire) {
                                    return;
                                }
                                let mgr = mgr_prog.clone();
                                let tid = tid_prog.clone();
                                let sink = Arc::clone(&sink_prog);
                                let active = Arc::clone(&chunked_active_cb);
                                let abs_done = completed_prefix_bytes.saturating_add(done);
                                rt_handle.spawn(async move {
                                    if !active.load(Ordering::Acquire) {
                                        return;
                                    }
                                    mgr.update_progress_if_active(
                                        &tid,
                                        run_gen,
                                        abs_done,
                                        display_total,
                                        speed,
                                        &sink,
                                    )
                                    .await;
                                });
                            },
                            move |done, completed_chunks, etag| {
                                write_sidecar(
                                    &sc_path_persist,
                                    &PartSidecar {
                                        offset: done,
                                        etag,
                                        total_bytes: probe_total,
                                        url: shard_url_persist.clone(),
                                        repo_id: Some(repo_id_persist.clone()),
                                        filename: Some(primary_name_persist.clone()),
                                        mirror: Some(mirror),
                                        chunk_size: Some(DEFAULT_CHUNK_SIZE),
                                        completed_chunks: Some(completed_chunks),
                                    },
                                );
                            },
                        )
                        .await;
                        chunked_active.store(false, Ordering::Release);

                        match outcome {
                            Ok(ChunkedOutcome::Completed { total_bytes }) => {
                                if shard_dest.exists() {
                                    let _ = fs::remove_file(&shard_dest);
                                }
                                if let Err(e) = fs::rename(&part_path, &shard_dest) {
                                    self.finish_error(
                                        &task_id,
                                        format!("Failed finalizing download: {e}"),
                                        &sink,
                                    )
                                    .await;
                                    return;
                                }
                                let _ = fs::remove_file(&sidecar_path);
                                completed_prefix_bytes =
                                    completed_prefix_bytes.saturating_add(total_bytes);
                                continue;
                            }
                            Ok(ChunkedOutcome::Paused {
                                downloaded_bytes, ..
                            }) => {
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes.saturating_add(downloaded_bytes),
                                    display_total,
                                    0,
                                    DownloadStatus::Paused,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            }
                            Ok(ChunkedOutcome::Cancelled) => {
                                cleanup_incomplete_shards(&dest_path, &shards);
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes,
                                    display_total,
                                    0,
                                    DownloadStatus::Cancelled,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            }
                            Err(err) => {
                                self.finish_error(&task_id, err.to_string(), &sink).await;
                                return;
                            }
                        }
                    }
                }
            }

            let mut offset = part_path.metadata().map(|m| m.len()).unwrap_or(0);
            let mut etag = sidecar.and_then(|s| s.etag);

            let mut req = client.get(shard_url);
            if let Some(ref tok) = hf_token {
                req = req.bearer_auth(tok);
            }
            if offset > 0 {
                req = req.header(RANGE, format!("bytes={offset}-"));
                if let Some(ref tag) = etag {
                    req = req.header(IF_RANGE, tag);
                }
            }

            let resp = {
                let send_fut = req.send();
                tokio::pin!(send_fut);
                loop {
                    tokio::select! {
                        biased;
                        changed = ctrl_rx.changed() => {
                            if changed.is_err() {
                                match send_fut.await {
                                    Ok(r) => break r,
                                    Err(e) => {
                                        self.finish_error(&task_id, format!("Download request failed: {e}"), &sink)
                                            .await;
                                        return;
                                    }
                                }
                            }
                            let sig = *ctrl_rx.borrow();
                            if sig == ControlSignal::Pause {
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes.saturating_add(offset),
                                    estimated_total_bytes,
                                    0,
                                    DownloadStatus::Paused,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            } else if sig == ControlSignal::Cancel {
                                cleanup_incomplete_shards(&dest_path, &shards);
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes.saturating_add(offset),
                                    estimated_total_bytes,
                                    0,
                                    DownloadStatus::Cancelled,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            }
                        }
                        res = &mut send_fut => match res {
                            Ok(r) => break r,
                            Err(e) => {
                                self.finish_error(&task_id, format!("Download request failed: {e}"), &sink)
                                    .await;
                                return;
                            }
                        }
                    }
                }
            };

            let status = resp.status();
            let append = match status {
                StatusCode::PARTIAL_CONTENT => true,
                StatusCode::OK => {
                    offset = 0;
                    false
                }
                _ => {
                    self.finish_error(&task_id, format!("Unexpected HTTP status {status}"), &sink)
                        .await;
                    return;
                }
            };

            if let Some(tag) = resp.headers().get(ETAG).and_then(|v| v.to_str().ok()) {
                etag = Some(tag.to_string());
            }
            let content_len = resp.content_length().unwrap_or(0);
            let shard_total = if append && content_len > 0 {
                offset.saturating_add(content_len)
            } else {
                content_len
            };
            let display_total = if shards.len() == 1 {
                shard_total
            } else {
                completed_prefix_bytes
                    .saturating_add(shard_total)
                    .max(estimated_total_bytes)
            };
            estimated_total_bytes = display_total;

            let file_res = if append {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&part_path)
                    .await
            } else {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&part_path)
                    .await
            };
            let raw_file = match file_res {
                Ok(f) => f,
                Err(e) => {
                    self.finish_error(&task_id, e.to_string(), &sink).await;
                    return;
                }
            };
            let mut writer = BufWriter::with_capacity(FILE_BUF_CAPACITY, raw_file);

            write_sidecar(
                &sidecar_path,
                &PartSidecar {
                    offset,
                    etag: etag.clone(),
                    total_bytes: shard_total,
                    url: shard_url.clone(),
                    repo_id: Some(repo_id.clone()),
                    filename: Some(primary_filename.clone()),
                    mirror: Some(mirror),
                    chunk_size: None,
                    completed_chunks: None,
                },
            );
            self.update_status(
                &task_id,
                completed_prefix_bytes.saturating_add(offset),
                display_total,
                0,
                DownloadStatus::Downloading,
                None,
                &sink,
            )
            .await;

            let mut stream = resp.bytes_stream();
            let mut last_emit = Instant::now() - PROGRESS_THROTTLE;

            loop {
                tokio::select! {
                    _ = ctrl_rx.changed() => {
                        let sig = *ctrl_rx.borrow();
                        if sig == ControlSignal::Pause {
                            let _ = writer.flush().await;
                            drop(writer);
                            write_sidecar(&sidecar_path, &PartSidecar {
                                offset,
                                etag: etag.clone(),
                                total_bytes: shard_total,
                                url: shard_url.clone(),
                                repo_id: Some(repo_id.clone()),
                                filename: Some(primary_filename.clone()),
                                mirror: Some(mirror),
                                chunk_size: None,
                                completed_chunks: None,
                            });
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes.saturating_add(offset),
                                display_total,
                                0,
                                DownloadStatus::Paused,
                                None,
                                &sink,
                            ).await;
                            return;
                        } else if sig == ControlSignal::Cancel {
                            drop(writer);
                            cleanup_incomplete_shards(&dest_path, &shards);
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes.saturating_add(offset),
                                display_total,
                                0,
                                DownloadStatus::Cancelled,
                                None,
                                &sink,
                            ).await;
                            return;
                        }
                    }
                    maybe_chunk = stream.next() => {
                        match maybe_chunk {
                            Some(Ok(chunk)) => {
                                if let Err(e) = writer.write_all(&chunk).await {
                                    self.finish_error(&task_id, e.to_string(), &sink).await;
                                    return;
                                }
                                let n = chunk.len() as u64;
                                offset = offset.saturating_add(n);
                                downloaded_this_run = downloaded_this_run.saturating_add(n);
                                let elapsed = overall_started.elapsed().as_secs_f64().max(0.001);
                                let speed_bps = (downloaded_this_run as f64 / elapsed) as u64;
                                if last_emit.elapsed() >= PROGRESS_THROTTLE {
                                    last_emit = Instant::now();
                                    let _ = writer.flush().await;
                                    write_sidecar(&sidecar_path, &PartSidecar {
                                        offset,
                                        etag: etag.clone(),
                                        total_bytes: shard_total,
                                        url: shard_url.clone(),
                                        repo_id: Some(repo_id.clone()),
                                        filename: Some(primary_filename.clone()),
                                        mirror: Some(mirror),
                                        chunk_size: None,
                                        completed_chunks: None,
                                    });
                                    self.update_status(
                                        &task_id,
                                        completed_prefix_bytes.saturating_add(offset),
                                        display_total,
                                        speed_bps,
                                        DownloadStatus::Downloading,
                                        None,
                                        &sink,
                                    ).await;
                                }
                            }
                            Some(Err(e)) => {
                                let _ = writer.flush().await;
                                write_sidecar(&sidecar_path, &PartSidecar {
                                    offset,
                                    etag: etag.clone(),
                                    total_bytes: shard_total,
                                    url: shard_url.clone(),
                                    repo_id: Some(repo_id.clone()),
                                    filename: Some(primary_filename.clone()),
                                    mirror: Some(mirror),
                                    chunk_size: None,
                                    completed_chunks: None,
                                });
                                self.finish_error(&task_id, format!("Stream interrupted: {e}"), &sink).await;
                                return;
                            }
                            None => break,
                        }
                    }
                }
            }

            if let Err(e) = writer.flush().await {
                self.finish_error(&task_id, format!("Flush failed: {e}"), &sink)
                    .await;
                return;
            }
            drop(writer);

            if let Err(e) = fs::rename(&part_path, &shard_dest) {
                self.finish_error(&task_id, format!("Failed finalizing download: {e}"), &sink)
                    .await;
                return;
            }
            let _ = fs::remove_file(&sidecar_path);
            completed_prefix_bytes = completed_prefix_bytes.saturating_add(offset);
        }

        // Verify SHA-256 integrity (when official LFS oid provided) & static chat_template audit
        // BEFORE indexing into SQLite. Tampered files are quarantined/deleted immediately.
        let mut verified_report = None;
        if shards.len() <= 1 || expected_sha256.is_some() {
            let verify_path = dest_path.clone();
            let verify_sha = expected_sha256.clone();
            let verify_join = tokio::task::spawn_blocking(move || {
                crate::hub::security::SecurityGate::verify_finalized_artifact(
                    &verify_path,
                    verify_sha.as_deref(),
                    openloka_core::security::ModelArtifactKind::Llm,
                    "",
                )
            })
            .await;
            match verify_join {
                Ok(Ok(rep)) => verified_report = Some(rep),
                Ok(Err(sec_err)) => {
                    self.finish_error(&task_id, sec_err.to_string(), &sink).await;
                    return;
                }
                Err(join_err) => {
                    self.finish_error(
                        &task_id,
                        format!("Artifact verification task failed: {join_err}"),
                        &sink,
                    )
                    .await;
                    return;
                }
            }
        }

        // Auto-index the downloaded model into SQLite when a store handle was provided.
        if let Some(store) = on_complete_store {
            if let Ok(meta) = parse_gguf_file(&dest_path) {
                let path_str = dest_path.to_string_lossy().into_owned();
                let display_name = meta
                    .general_name
                    .clone()
                    .unwrap_or_else(|| primary_filename.trim_end_matches(".gguf").to_string());
                let rec = ScannedModel {
                    id: Uuid::new_v4().to_string(),
                    display_name,
                    path: path_str.clone(),
                    source_type: ModelSourceType::Downloaded,
                    directory_id: None,
                    metadata: meta.clone(),
                };
                if store.upsert_scanned_models(&[rec]).is_ok() {
                    let repo_sec = crate::hub::security::SecurityGate::evaluate_remote(
                        Some(&store),
                        &repo_id,
                        0,
                        openloka_core::security::RepoFileRisk::Clean,
                        expected_sha256,
                    );
                    if let Some(rep) = verified_report {
                        let flagged = rep.template_audit_status == "flagged";
                        let findings_json =
                            serde_json::to_string(&rep.findings).unwrap_or_else(|_| "[]".to_string());
                        let _ = store.update_model_security_by_path(
                            &path_str,
                            repo_sec.trust_tier,
                            &rep.sha256_hex,
                            rep.sha256_verified,
                            &rep.template_audit_status,
                            flagged,
                            &findings_json,
                        );
                    }
                    sink.emit_json("hub://models-updated", json!({ "taskId": task_id }));
                }
                if include_accelerator {
                    if let Some(pack) = openloka_core::find_recommended_llm_accelerator(&meta) {
                        let drafters_dir =
                            crate::engine::llm_accelerators::resolve_llm_drafters_dir();
                        if !crate::engine::llm_accelerators::is_llm_accelerator_installed(
                            &drafters_dir,
                            &pack,
                        ) {
                            let cancel = Arc::new(AtomicBool::new(false));
                            let cancel_watch = Arc::clone(&cancel);
                            let mut rx_watch = ctrl_rx.clone();
                            let watcher = tokio::spawn(async move {
                                while rx_watch.changed().await.is_ok() {
                                    if *rx_watch.borrow() == ControlSignal::Cancel {
                                        cancel_watch.store(true, Ordering::SeqCst);
                                        break;
                                    }
                                }
                            });
                            let res =
                                crate::engine::llm_accelerators::install_llm_accelerator_pack(
                                    &drafters_dir,
                                    &pack.id,
                                    mirror,
                                    hf_token.as_deref(),
                                    concurrency,
                                    &cancel,
                                    &sink,
                                )
                                .await;
                            watcher.abort();
                            match res {
                                Ok(_) => {
                                    sink.emit_json(
                                        "hub://models-updated",
                                        json!({ "taskId": task_id, "acceleratorPackId": pack.id }),
                                    );
                                }
                                Err(err) => {
                                    tracing::warn!(
                                        pack = %pack.id,
                                        error = %err,
                                        "Best-effort LLM accelerator companion download failed"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        self.update_status(
            &task_id,
            completed_prefix_bytes,
            estimated_total_bytes.max(completed_prefix_bytes),
            0,
            DownloadStatus::Completed,
            None,
            &sink,
        )
        .await;
    }

}
