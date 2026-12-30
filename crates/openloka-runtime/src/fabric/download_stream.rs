use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloka_core::AppError;
use serde_json::json;
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::events::EventSink;

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

#[derive(serde::Serialize, serde::Deserialize)]
struct PartSidecar {
    total_bytes: u64,
    chunk_size: u64,
    etag: Option<String>,
    completed_chunks: Vec<u32>,
}

pub async fn download_stream_to_file(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    download_stream_to_file_tracked(
        url,
        dest,
        bearer_token,
        job_id,
        phase,
        None,
        sink,
        |_, _, _| {},
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_tracked<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    download_stream_to_file_accelerated(
        url,
        dest,
        bearer_token,
        job_id,
        phase,
        cancel,
        crate::hub::chunked::DEFAULT_DOWNLOAD_CONCURRENCY,
        sink,
        on_progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_accelerated<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    download_stream_to_file_controllable(
        url,
        dest,
        bearer_token,
        job_id,
        phase,
        cancel,
        None,
        concurrency,
        sink,
        on_progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_controllable<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    use crate::hub::chunked::{
        build_accelerated_client, download_chunked_to_part, probe_remote_file, ChunkedConfig,
        ChunkedControl, ChunkedOutcome, DEFAULT_CHUNK_SIZE, MULTI_CONN_MIN_BYTES,
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    let sidecar_path = PathBuf::from(format!("{}.meta.json", part.display()));
    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model")
        .to_string();
    crate::extensions::ensure_outbound_network_allowed(&file_name)?;

    let client = build_accelerated_client()?;
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));

    if concurrency > 1 {
        if let Ok(probe) = probe_remote_file(&client, url, bearer_token).await {
            if probe.supports_range && probe.total_bytes >= MULTI_CONN_MIN_BYTES {
                let existing_sidecar: Option<PartSidecar> = fs::read_to_string(&sidecar_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok());
                let initial_completed = existing_sidecar
                    .filter(|sc| {
                        sc.total_bytes == probe.total_bytes
                            && sc.chunk_size == DEFAULT_CHUNK_SIZE
                            && match (&sc.etag, &probe.etag) {
                                (Some(a), Some(b)) => a == b,
                                _ => true,
                            }
                    })
                    .map(|sc| sc.completed_chunks)
                    .unwrap_or_default();

                let cancel_poll = cancel.cloned();
                let pause_poll = pause.cloned();
                let on_prog_cb = Arc::clone(&on_progress_shared);
                let sink_cb = Arc::clone(sink);
                let jid_cb = job_id.to_string();
                let phase_cb = phase.to_string();
                let fname_cb = file_name.clone();
                let sc_path_cb = sidecar_path.clone();
                let probe_total = probe.total_bytes;

                let outcome = download_chunked_to_part(
                    &client,
                    url,
                    &probe,
                    bearer_token,
                    &part,
                    ChunkedConfig {
                        concurrency: concurrency.clamp(1, 12),
                        chunk_size: DEFAULT_CHUNK_SIZE,
                        min_size_for_parallel: MULTI_CONN_MIN_BYTES,
                    },
                    &initial_completed,
                    move || {
                        if cancel_poll
                            .as_ref()
                            .is_some_and(|c| c.load(Ordering::SeqCst))
                        {
                            ChunkedControl::Cancel
                        } else if pause_poll
                            .as_ref()
                            .is_some_and(|p| p.load(Ordering::SeqCst))
                        {
                            ChunkedControl::Pause
                        } else {
                            ChunkedControl::Continue
                        }
                    },
                    move |dl, tot, speed| {
                        if let Ok(mut cb) = on_prog_cb.lock() {
                            cb(dl, tot, speed);
                        }
                        let pct = if tot > 0 {
                            (dl as f64 / tot as f64 * 100.0).min(99.0)
                        } else {
                            0.0
                        };
                        sink_cb.emit_json(
                            "studio://job-progress",
                            json!({
                                "jobId": jid_cb,
                                "phase": phase_cb,
                                "fileName": fname_cb,
                                "downloadedBytes": dl,
                                "totalBytes": tot,
                                "speedBps": speed,
                                "currentStep": dl,
                                "totalSteps": tot,
                                "percent": pct,
                            }),
                        );
                    },
                    move |_done, completed_chunks, etag| {
                        let sc = PartSidecar {
                            total_bytes: probe_total,
                            chunk_size: DEFAULT_CHUNK_SIZE,
                            etag,
                            completed_chunks,
                        };
                        if let Ok(raw) = serde_json::to_string(&sc) {
                            let _ = fs::write(&sc_path_cb, raw);
                        }
                    },
                )
                .await;

                match outcome {
                    Ok(ChunkedOutcome::Completed { .. }) => {
                        if dest.exists() {
                            let _ = fs::remove_file(dest);
                        }
                        fs::rename(&part, dest)?;
                        let _ = fs::remove_file(&sidecar_path);
                        return Ok(());
                    }
                    Ok(ChunkedOutcome::Cancelled) => {
                        let _ = fs::remove_file(&part);
                        let _ = fs::remove_file(&sidecar_path);
                        return Err(AppError::Internal("Download cancelled".to_string()));
                    }
                    Ok(ChunkedOutcome::Paused { .. }) => {
                        return Err(AppError::Internal("Download paused".to_string()));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }

    let mut req = client.get(url);
    if let Some(tok) = bearer_token.filter(|s| !s.trim().is_empty()) {
        req = req.bearer_auth(tok.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Download failed for {url}: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "HTTP {} downloading {url}",
            resp.status()
        )));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut downloaded = 0u64;
    let file = tokio::fs::File::create(&part).await?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);
    let mut stream = resp.bytes_stream();
    let started = Instant::now();
    let mut last_emit = started - PROGRESS_THROTTLE;

    while let Some(chunk_res) = stream.next().await {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            drop(writer);
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&sidecar_path);
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(Ordering::SeqCst)) {
            drop(writer);
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let chunk = chunk_res.map_err(|e| AppError::Network(e.to_string()))?;
        writer.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= PROGRESS_THROTTLE {
            last_emit = Instant::now();
            let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
            let speed_bps = (downloaded as f64 / elapsed_secs) as u64;
            let pct = if total > 0 {
                (downloaded as f64 / total as f64 * 100.0).min(99.0)
            } else {
                0.0
            };
            if let Ok(mut cb) = on_progress_shared.lock() {
                cb(downloaded, total, speed_bps);
            }
            sink.emit_json(
                "studio://job-progress",
                json!({
                    "jobId": job_id,
                    "phase": phase,
                    "fileName": file_name,
                    "downloadedBytes": downloaded,
                    "totalBytes": total,
                    "speedBps": speed_bps,
                    "currentStep": downloaded,
                    "totalSteps": total,
                    "percent": pct,
                }),
            );
        }
    }
    writer.flush().await?;
    drop(writer);

    let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
    let speed_bps = (downloaded as f64 / elapsed_secs) as u64;
    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(downloaded, total.max(downloaded), speed_bps);
    }

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part, dest)?;
    Ok(())
}
