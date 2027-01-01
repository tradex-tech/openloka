mod sidecar;
mod worker;
#[cfg(test)]
mod tests;

pub use sidecar::expand_shard_filenames;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::{AppError, DownloadStatus, DownloadTask, MirrorId};
use serde_json::json;
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::events::EventSink;
use crate::hub::chunked::DEFAULT_DOWNLOAD_CONCURRENCY;
use crate::hub::build_remote_file_url;
use crate::store::Store;

use sidecar::{
    are_all_shards_finalized, cleanup_incomplete_shards, part_path_for, read_sidecar,
    sidecar_path_for, ControlSignal, TaskEntry,
};

pub(super) const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);
pub(super) const FILE_BUF_CAPACITY: usize = 256 * 1024;

#[derive(Clone, Default)]
pub struct DownloadManager {
    tasks: Arc<Mutex<HashMap<String, TaskEntry>>>,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn list_tasks(&self) -> Vec<DownloadTask> {
        self.tasks
            .lock()
            .await
            .values()
            .map(|e| e.task.clone())
            .collect()
    }

    pub async fn get_task(&self, task_id: &str) -> Result<DownloadTask, AppError> {
        self.tasks
            .lock()
            .await
            .get(task_id)
            .map(|e| e.task.clone())
            .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))
    }

    /// Scans `managed_dir` for leftover `.part` + `.part.meta.json` files from prior sessions
    /// and surfaces them as paused resumable tasks.
    pub async fn discover_resumable_tasks(&self, managed_dir: &Path) {
        let Ok(entries) = fs::read_dir(managed_dir) else {
            return;
        };
        let mut guard = self.tasks.lock().await;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".part.meta.json") {
                continue;
            }
            let Some(sidecar) = read_sidecar(&path) else {
                continue;
            };
            let dest_name = name.trim_end_matches(".part.meta.json");
            let dest_path = managed_dir.join(dest_name);
            let part_path = part_path_for(&dest_path);
            let existing_offset = if sidecar.chunk_size.is_some() {
                sidecar.offset
            } else {
                part_path.metadata().map(|m| m.len()).unwrap_or(sidecar.offset)
            };
            let dest_str = dest_path.to_string_lossy().into_owned();
            if guard.values().any(|e| e.task.dest_path == dest_str) {
                continue;
            }
            let (ctrl_tx, _ctrl_rx) = watch::channel(ControlSignal::Pause);
            let task_id = Uuid::new_v4().to_string();
            let filename = sidecar.filename.unwrap_or_else(|| dest_name.to_string());
            let mirror = sidecar.mirror.unwrap_or(MirrorId::HuggingFace);
            let repo_id = sidecar.repo_id.unwrap_or_default();
            let shards = if !repo_id.is_empty() {
                expand_shard_filenames(&filename)
                    .into_iter()
                    .map(|f| {
                        let u = build_remote_file_url(mirror, &repo_id, &f);
                        (f, u)
                    })
                    .collect()
            } else {
                vec![(filename.clone(), sidecar.url.clone())]
            };

            let task = DownloadTask {
                task_id: task_id.clone(),
                repo_id,
                filename,
                mirror,
                url: sidecar.url,
                dest_path: dest_str,
                downloaded_bytes: existing_offset,
                total_bytes: sidecar.total_bytes,
                speed_bps: 0,
                status: DownloadStatus::Paused,
                error: None,
            };
            guard.insert(
                task_id,
                TaskEntry {
                    task,
                    control: ctrl_tx,
                    shards,
                    hf_token: None,
                    on_complete_store: None,
                    concurrency: DEFAULT_DOWNLOAD_CONCURRENCY,
                    expected_sha256: None,
                    include_accelerator: false,
                    run_generation: 0,
                    last_sink: None,
                },
            );
        }
    }

    pub async fn start_download(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        self.start_download_with_options(
            repo_id,
            filename,
            mirror,
            dest_dir,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_download_with_options(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        self.start_download_with_security(
            repo_id,
            filename,
            mirror,
            dest_dir,
            hf_token,
            on_complete_store,
            concurrency,
            None,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_download_with_security(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        expected_sha256: Option<String>,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        self.start_download_with_security_and_accelerator(
            repo_id,
            filename,
            mirror,
            dest_dir,
            hf_token,
            on_complete_store,
            concurrency,
            expected_sha256,
            true,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_download_with_security_and_accelerator(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        expected_sha256: Option<String>,
        include_accelerator: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        crate::hub::security::SecurityGate::enforce_download_allowed(
            on_complete_store.as_ref(),
            &repo_id,
            &filename,
            openloka_core::security::ModelArtifactKind::Llm,
            openloka_core::security::RepoFileRisk::Clean,
        )?;
        let shard_names = expand_shard_filenames(&filename);
        let shards: Vec<(String, String)> = shard_names
            .into_iter()
            .map(|f| {
                let u = build_remote_file_url(mirror, &repo_id, &f);
                (f, u)
            })
            .collect();
        let primary_url = shards
            .first()
            .map(|(_, u)| u.clone())
            .unwrap_or_else(|| build_remote_file_url(mirror, &repo_id, &filename));
        self.start_download_internal(
            repo_id,
            filename,
            mirror,
            primary_url,
            shards,
            dest_dir,
            hf_token,
            on_complete_store,
            concurrency,
            expected_sha256,
            include_accelerator,
            sink,
        )
        .await
    }

    pub async fn start_download_url(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        url: String,
        dest_dir: PathBuf,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        let shards = vec![(filename.clone(), url.clone())];
        self.start_download_internal(
            repo_id,
            filename,
            mirror,
            url,
            shards,
            dest_dir,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            None,
            false,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_download_internal(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        url: String,
        shards: Vec<(String, String)>,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        expected_sha256: Option<String>,
        include_accelerator: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        fs::create_dir_all(&dest_dir)?;
        let safe_name = Path::new(&filename)
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
        let dest_path = dest_dir.join(safe_name);
        let dest_str = dest_path.to_string_lossy().into_owned();

        // Duplicate-download guard: return existing active/paused task for the same target file.
        if let Some(existing) = self.tasks.lock().await.values().find(|e| {
            e.task.dest_path == dest_str
                && matches!(
                    e.task.status,
                    DownloadStatus::Downloading | DownloadStatus::Paused
                )
        }) {
            return Ok(existing.task.clone());
        }

        let task_id = Uuid::new_v4().to_string();

        let (ctrl_tx, ctrl_rx) = watch::channel(ControlSignal::Run);
        let existing_offset = if let Some(sc) = read_sidecar(&sidecar_path_for(&dest_path)) {
            if sc.chunk_size.is_some() {
                sc.offset
            } else {
                part_path_for(&dest_path)
                    .metadata()
                    .map(|m| m.len())
                    .unwrap_or(sc.offset)
            }
        } else {
            part_path_for(&dest_path)
                .metadata()
                .map(|m| m.len())
                .unwrap_or(0)
        };

        let token_filtered = hf_token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

        let task = DownloadTask {
            task_id: task_id.clone(),
            repo_id,
            filename,
            mirror,
            url,
            dest_path: dest_path.to_string_lossy().into_owned(),
            downloaded_bytes: existing_offset,
            total_bytes: 0,
            speed_bps: 0,
            status: DownloadStatus::Downloading,
            error: None,
        };

        self.tasks.lock().await.insert(
            task_id.clone(),
            TaskEntry {
                task: task.clone(),
                control: ctrl_tx,
                shards,
                hf_token: token_filtered,
                on_complete_store,
                concurrency: concurrency.clamp(1, 12),
                expected_sha256,
                include_accelerator,
                run_generation: 1,
                last_sink: Some(Arc::clone(&sink)),
            },
        );

        let manager = self.clone();
        let tid = task_id.clone();
        tokio::spawn(async move {
            manager.run_download_loop(tid, 1, ctrl_rx, sink).await;
        });

        Ok(task)
    }

    pub async fn pause_download(&self, task_id: &str) -> Result<(), AppError> {
        let reconciled = {
            let mut guard = self.tasks.lock().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
            if entry.control.send(ControlSignal::Pause).is_err() {
                let primary = PathBuf::from(&entry.task.dest_path);
                if are_all_shards_finalized(&primary, &entry.shards) {
                    let final_bytes = entry.task.total_bytes.max(entry.task.downloaded_bytes);
                    entry.task.downloaded_bytes = final_bytes;
                    entry.task.total_bytes = final_bytes;
                    entry.task.speed_bps = 0;
                    entry.task.status = DownloadStatus::Completed;
                    entry.task.error = None;
                } else {
                    entry.task.speed_bps = 0;
                    entry.task.status = DownloadStatus::Paused;
                }
                entry.run_generation = entry.run_generation.wrapping_add(1);
                Some((
                    entry.task.downloaded_bytes,
                    entry.task.total_bytes,
                    entry.task.status,
                    entry.last_sink.clone(),
                ))
            } else {
                None
            }
        };
        if let Some((dl, tot, status, Some(sink))) = reconciled {
            sink.emit_json(
                "hub://download-progress",
                json!({
                    "taskId": task_id,
                    "downloadedBytes": dl,
                    "totalBytes": tot,
                    "speedBps": 0,
                    "status": status,
                }),
            );
        }
        Ok(())
    }

    pub async fn cancel_download(&self, task_id: &str) -> Result<(), AppError> {
        let reconciled = {
            let mut guard = self.tasks.lock().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
            if entry.control.send(ControlSignal::Cancel).is_err() {
                let primary = PathBuf::from(&entry.task.dest_path);
                if are_all_shards_finalized(&primary, &entry.shards) {
                    let final_bytes = entry.task.total_bytes.max(entry.task.downloaded_bytes);
                    entry.task.downloaded_bytes = final_bytes;
                    entry.task.total_bytes = final_bytes;
                    entry.task.speed_bps = 0;
                    entry.task.status = DownloadStatus::Completed;
                    entry.task.error = None;
                } else {
                    cleanup_incomplete_shards(&primary, &entry.shards);
                    entry.task.speed_bps = 0;
                    entry.task.status = DownloadStatus::Cancelled;
                }
                entry.run_generation = entry.run_generation.wrapping_add(1);
                Some((
                    entry.task.downloaded_bytes,
                    entry.task.total_bytes,
                    entry.task.status,
                    entry.last_sink.clone(),
                ))
            } else {
                None
            }
        };
        if let Some((dl, tot, status, Some(sink))) = reconciled {
            sink.emit_json(
                "hub://download-progress",
                json!({
                    "taskId": task_id,
                    "downloadedBytes": dl,
                    "totalBytes": tot,
                    "speedBps": 0,
                    "status": status,
                }),
            );
        }
        Ok(())
    }

    /// Removes a download task from the queue, cancelling it if active and cleaning up
    /// leftover `.part` / `.part.meta.json` files for incomplete downloads.
    pub async fn remove_download(&self, task_id: &str) -> Result<(), AppError> {
        let removed = self.tasks.lock().await.remove(task_id);
        let Some(entry) = removed else {
            return Ok(());
        };
        if entry.task.status == DownloadStatus::Downloading {
            let _ = entry.control.send(ControlSignal::Cancel);
        }
        let primary = PathBuf::from(&entry.task.dest_path);
        if entry.task.status != DownloadStatus::Completed
            && !are_all_shards_finalized(&primary, &entry.shards)
        {
            cleanup_incomplete_shards(&primary, &entry.shards);
        }
        Ok(())
    }

    pub async fn resume_download(
        &self,
        task_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        self.resume_download_with_options(
            task_id,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            sink,
        )
        .await
    }

    pub async fn resume_download_with_options(
        &self,
        task_id: &str,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let (ctrl_tx, ctrl_rx) = watch::channel(ControlSignal::Run);
        let run_gen = {
            let mut guard = self.tasks.lock().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
            entry.control = ctrl_tx;
            entry.run_generation = entry.run_generation.wrapping_add(1);
            entry.last_sink = Some(Arc::clone(&sink));
            entry.task.status = DownloadStatus::Downloading;
            entry.task.error = None;
            entry.concurrency = concurrency.clamp(1, 12);
            if let Some(tok) = hf_token {
                let trimmed = tok.trim().to_string();
                if !trimmed.is_empty()
                    && matches!(entry.task.mirror, MirrorId::HuggingFace | MirrorId::HfMirror)
                {
                    entry.hf_token = Some(trimmed);
                }
            }
            if on_complete_store.is_some() {
                entry.on_complete_store = on_complete_store;
            }
            entry.run_generation
        };
        let manager = self.clone();
        let tid = task_id.to_string();
        tokio::spawn(async move {
            manager.run_download_loop(tid, run_gen, ctrl_rx, sink).await;
        });
        Ok(())
    }


    pub(super) async fn finish_error(&self, task_id: &str, err: String, sink: &Arc<dyn EventSink>) {
        let (dl, tot) = {
            let guard = self.tasks.lock().await;
            guard
                .get(task_id)
                .map(|e| (e.task.downloaded_bytes, e.task.total_bytes))
                .unwrap_or((0, 0))
        };
        self.update_status(task_id, dl, tot, 0, DownloadStatus::Error, Some(err), sink)
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn update_progress_if_active(
        &self,
        task_id: &str,
        expected_gen: u64,
        downloaded_bytes: u64,
        total_bytes: u64,
        speed_bps: u64,
        sink: &Arc<dyn EventSink>,
    ) {
        let next_dl = {
            let mut guard = self.tasks.lock().await;
            let Some(entry) = guard.get_mut(task_id) else {
                return;
            };
            if entry.run_generation != expected_gen
                || entry.task.status != DownloadStatus::Downloading
            {
                return;
            }
            let dl = if total_bytes > 0 && entry.task.total_bytes == total_bytes {
                entry
                    .task
                    .downloaded_bytes
                    .max(downloaded_bytes)
                    .min(total_bytes)
            } else {
                downloaded_bytes
            };
            entry.task.downloaded_bytes = dl;
            entry.task.total_bytes = total_bytes;
            entry.task.speed_bps = speed_bps;
            dl
        };
        sink.emit_json(
            "hub://download-progress",
            json!({
                "taskId": task_id,
                "downloadedBytes": next_dl,
                "totalBytes": total_bytes,
                "speedBps": speed_bps,
                "status": DownloadStatus::Downloading,
            }),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn update_status(
        &self,
        task_id: &str,
        downloaded_bytes: u64,
        total_bytes: u64,
        speed_bps: u64,
        status: DownloadStatus,
        error: Option<String>,
        sink: &Arc<dyn EventSink>,
    ) {
        {
            let mut guard = self.tasks.lock().await;
            if let Some(entry) = guard.get_mut(task_id) {
                if status != DownloadStatus::Downloading {
                    entry.run_generation = entry.run_generation.wrapping_add(1);
                }
                entry.task.downloaded_bytes = downloaded_bytes;
                entry.task.total_bytes = total_bytes;
                entry.task.speed_bps = speed_bps;
                entry.task.status = status;
                entry.task.error = error;
            }
        }
        sink.emit_json(
            "hub://download-progress",
            json!({
                "taskId": task_id,
                "downloadedBytes": downloaded_bytes,
                "totalBytes": total_bytes,
                "speedBps": speed_bps,
                "status": status,
            }),
        );
    }
}

