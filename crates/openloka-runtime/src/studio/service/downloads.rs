use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

static SDCPP_BOOTSTRAP_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

use openloka_core::{
    AppError, DownloadStatus, HardwareSnapshot, MirrorId, StudioDownloadTask,
    StudioRemoteModelResult,
};
use serde_json::json;
use uuid::Uuid;

use crate::events::EventSink;
use crate::store::{resolve_managed_models_dir, Store};
use crate::studio::catalog::{
    catalog_companion_filenames, catalog_display_name, cleanup_incomplete_catalog_download,
    cleanup_incomplete_remote_download, discover_resumable_studio_downloads,
    download_catalog_model, download_remote_studio_model, remote_companion_filenames,
    search_remote_studio_models, StudioFileProgress,
};

use super::StudioService;

#[derive(Debug, Clone)]
pub(super) enum StudioDownloadSpec {
    Catalog {
        catalog_id: String,
        mirror: MirrorId,
    },
    Remote {
        repo_id: String,
        filename: String,
        mirror: MirrorId,
    },
}

impl StudioService {
    pub fn list_download_tasks(&self) -> Vec<StudioDownloadTask> {
        self.download_tasks
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Scans managed Studio directories for unfinished `.part` downloads and restores them
    /// into the Download Queue as `Paused` tasks so users can resume or remove them after restart.
    pub fn discover_resumable_downloads(&self, managed_dir: &Path, store: &Store) {
        let installed = store.list_studio_models(None).unwrap_or_default();
        let default_mirror = self.default_mirror(store);
        let resumable = discover_resumable_studio_downloads(managed_dir, &installed, default_mirror);
        for item in resumable {
            let spec = if let Some(catalog_id) = item.catalog_id {
                StudioDownloadSpec::Catalog {
                    catalog_id,
                    mirror: item.mirror,
                }
            } else if let Some(filename) = item.filename {
                StudioDownloadSpec::Remote {
                    repo_id: item.repo_id.clone(),
                    filename,
                    mirror: item.mirror,
                }
            } else {
                continue;
            };
            if self.find_existing_download_job(&spec).is_some() {
                continue;
            }
            let job_id = Uuid::new_v4().to_string();
            let task = StudioDownloadTask {
                job_id: job_id.clone(),
                display_name: item.display_name,
                repo_id: item.repo_id,
                status: DownloadStatus::Paused,
                phase: "paused".to_string(),
                current_file: item.current_file,
                completed_files: item.completed_files,
                total_files: item.total_files,
                downloaded_bytes: item.downloaded_bytes,
                total_bytes: item.total_bytes,
                speed_bps: 0,
                error: None,
            };
            if let Ok(mut specs) = self.download_specs.lock() {
                specs.insert(job_id.clone(), spec);
            }
            if let Ok(mut tasks) = self.download_tasks.lock() {
                tasks.insert(job_id, task);
            }
        }
    }

    fn update_download_task(&self, task: StudioDownloadTask, sink: &Arc<dyn EventSink>) {
        if let Ok(mut map) = self.download_tasks.lock() {
            map.insert(task.job_id.clone(), task.clone());
        }
        sink.emit_json(
            "studio://download-progress",
            serde_json::to_value(&task).unwrap_or_else(|_| json!({})),
        );
    }

    fn transition_download_state(
        &self,
        job_id: &str,
        status: DownloadStatus,
        phase: &str,
        error: Option<String>,
        sink: &Arc<dyn EventSink>,
    ) {
        let updated = self.download_tasks.lock().ok().and_then(|mut map| {
            let entry = map.get_mut(job_id)?;
            entry.status = status;
            entry.phase = phase.to_string();
            entry.speed_bps = 0;
            entry.error = error;
            Some(entry.clone())
        });
        if let Some(task) = updated {
            sink.emit_json(
                "studio://download-progress",
                serde_json::to_value(&task).unwrap_or_else(|_| json!({})),
            );
        }
    }


    pub async fn pause_download(&self, job_id: &str, sink: &Arc<dyn EventSink>) -> bool {
        let paused = if let Some(flag) = self.active_pauses.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        };
        if paused {
            self.transition_download_state(job_id, DownloadStatus::Paused, "paused", None, sink);
        }
        paused
    }

    pub async fn resume_download(
        &self,
        store: Store,
        job_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let spec = self
            .download_specs
            .lock()
            .ok()
            .and_then(|m| m.get(&job_id).cloned())
            .ok_or_else(|| AppError::DownloadNotFound(job_id.clone()))?;

        if self.active_jobs.lock().await.contains_key(&job_id) {
            return Ok(());
        }

        let (display_name, repo_id) = match &spec {
            StudioDownloadSpec::Catalog { catalog_id, .. } => {
                (catalog_display_name(catalog_id), catalog_id.clone())
            }
            StudioDownloadSpec::Remote {
                repo_id, filename, ..
            } => (
                filename
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(filename)
                    .to_string(),
                repo_id.clone(),
            ),
        };

        let existing = self
            .download_tasks
            .lock()
            .ok()
            .and_then(|m| m.get(&job_id).cloned());
        let resumed_task = StudioDownloadTask {
            job_id: job_id.clone(),
            display_name,
            repo_id,
            status: DownloadStatus::Downloading,
            phase: "downloading_model".to_string(),
            current_file: existing
                .as_ref()
                .map(|t| t.current_file.clone())
                .unwrap_or_default(),
            completed_files: existing.as_ref().map(|t| t.completed_files).unwrap_or(0),
            total_files: existing.as_ref().map(|t| t.total_files).unwrap_or(1),
            downloaded_bytes: existing.as_ref().map(|t| t.downloaded_bytes).unwrap_or(0),
            total_bytes: existing.as_ref().map(|t| t.total_bytes).unwrap_or(0),
            speed_bps: 0,
            error: None,
        };
        self.update_download_task(resumed_task, &sink);
        self.spawn_studio_download_job(job_id, store, spec, sink)
            .await;
        Ok(())
    }

    fn other_active_companion_filenames(&self, exclude_job_id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let active_ids: HashSet<String> = self
            .download_tasks
            .lock()
            .ok()
            .map(|m| {
                m.iter()
                    .filter(|(id, t)| {
                        id.as_str() != exclude_job_id
                            && matches!(
                                t.status,
                                DownloadStatus::Downloading | DownloadStatus::Paused
                            )
                    })
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(specs) = self.download_specs.lock() {
            for id in active_ids {
                let Some(spec) = specs.get(&id) else {
                    continue;
                };
                let names = match spec {
                    StudioDownloadSpec::Catalog { catalog_id, .. } => {
                        catalog_companion_filenames(catalog_id)
                    }
                    StudioDownloadSpec::Remote {
                        repo_id, filename, ..
                    } => remote_companion_filenames(repo_id, filename),
                };
                for n in names {
                    out.insert(n.to_ascii_lowercase());
                }
            }
        }
        out
    }

    fn cleanup_spec_files(&self, store: &Store, job_id: &str, spec: &StudioDownloadSpec) {
        let managed = store
            .get_managed_models_dir()
            .unwrap_or_else(|_| resolve_managed_models_dir());
        let installed = store.list_studio_models(None).unwrap_or_default();
        let other_active = self.other_active_companion_filenames(job_id);
        match spec {
            StudioDownloadSpec::Catalog { catalog_id, .. } => {
                cleanup_incomplete_catalog_download(&managed, catalog_id, &installed, &other_active);
            }
            StudioDownloadSpec::Remote {
                repo_id, filename, ..
            } => {
                cleanup_incomplete_remote_download(
                    &managed,
                    repo_id,
                    filename,
                    &installed,
                    &other_active,
                );
            }
        }
    }

    pub async fn remove_download(&self, store: &Store, job_id: &str) -> Result<(), AppError> {
        let was_active = if let Some(flag) = self.active_jobs.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        };
        self.active_pauses.lock().await.remove(job_id);
        let prev_status = self
            .download_tasks
            .lock()
            .ok()
            .and_then(|mut map| map.remove(job_id))
            .map(|t| t.status);
        let spec = self
            .download_specs
            .lock()
            .ok()
            .and_then(|mut map| map.remove(job_id));
        if !was_active && prev_status != Some(DownloadStatus::Completed) {
            if let Some(sp) = spec {
                self.cleanup_spec_files(store, job_id, &sp);
            }
        }
        Ok(())
    }

    async fn spawn_studio_download_job(
        &self,
        job_id: String,
        store: Store,
        spec: StudioDownloadSpec,
        sink: Arc<dyn EventSink>,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        self.active_jobs
            .lock()
            .await
            .insert(job_id.clone(), Arc::clone(&cancel));
        self.active_pauses
            .lock()
            .await
            .insert(job_id.clone(), Arc::clone(&pause));

        let svc = self.clone();
        let jid = job_id.clone();

        // Pre-warm sd.cpp in the background on first Studio model download when missing.
        if !crate::studio::sdcpp::get_sdcpp_status(&crate::studio::sdcpp::resolve_sdcpp_dir()).installed {
            let sink_bg = Arc::clone(&sink);
            let jid_bg = format!("{job_id}-sdcpp-boot");
            tokio::spawn(async move {
                let lock = SDCPP_BOOTSTRAP_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
                let _guard = lock.lock().await;
                let dir = crate::studio::sdcpp::resolve_sdcpp_dir();
                if crate::studio::sdcpp::get_sdcpp_status(&dir).installed {
                    return;
                }
                if let Ok(hw) = crate::hardware::create_hardware_probe().snapshot().await {
                    if let Err(err) = crate::studio::sdcpp::install_sdcpp_release(
                        &dir,
                        hw.recommended_backend,
                        &jid_bg,
                        &sink_bg,
                    )
                    .await
                    {
                        tracing::warn!(error = %err, "Background sd.cpp auto-bootstrap skipped");
                    } else {
                        sink_bg.emit_json(
                            "studio://engine-updated",
                            json!({ "kind": "sd.cpp" }),
                        );
                    }
                }
            });
        }

        tokio::spawn(async move {
            let managed = store
                .get_managed_models_dir()
                .unwrap_or_else(|_| resolve_managed_models_dir());
            let token = svc.hf_token(&store);
            let (display_name, repo_id) = match &spec {
                StudioDownloadSpec::Catalog { catalog_id, .. } => {
                    (catalog_display_name(catalog_id), catalog_id.clone())
                }
                StudioDownloadSpec::Remote {
                    repo_id, filename, ..
                } => (
                    filename
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(filename)
                        .to_string(),
                    repo_id.clone(),
                ),
            };

            let svc_p = svc.clone();
            let jid_p = jid.clone();
            let name_p = display_name.clone();
            let repo_p = repo_id.clone();
            let sink_p = sink.clone();
            let on_progress = move |fp: StudioFileProgress| {
                svc_p.update_download_task(
                    StudioDownloadTask {
                        job_id: jid_p.clone(),
                        display_name: name_p.clone(),
                        repo_id: repo_p.clone(),
                        status: DownloadStatus::Downloading,
                        phase: if fp.completed_files > 0 {
                            "downloading_companion".to_string()
                        } else {
                            "downloading_model".to_string()
                        },
                        current_file: fp.current_file,
                        completed_files: fp.completed_files,
                        total_files: fp.total_files,
                        downloaded_bytes: fp.downloaded_bytes,
                        total_bytes: fp.total_bytes,
                        speed_bps: fp.speed_bps,
                        error: None,
                    },
                    &sink_p,
                );
            };

            let res = match &spec {
                StudioDownloadSpec::Catalog { catalog_id, mirror } => {
                    download_catalog_model(
                        &managed,
                        catalog_id,
                        *mirror,
                        token.as_deref(),
                        &jid,
                        &cancel,
                        Some(&pause),
                        store.get_download_concurrency(),
                        &sink,
                        on_progress,
                    )
                    .await
                }
                StudioDownloadSpec::Remote {
                    repo_id: r_id,
                    filename,
                    mirror,
                } => {
                    download_remote_studio_model(
                        &managed,
                        r_id,
                        filename,
                        *mirror,
                        token.as_deref(),
                        &jid,
                        &cancel,
                        Some(&pause),
                        store.get_download_concurrency(),
                        &sink,
                        on_progress,
                    )
                    .await
                }
            };

            match res {
                Ok(record) => {
                    let _ = store.upsert_studio_model(&record);
                    svc.update_download_task(
                        StudioDownloadTask {
                            job_id: jid.clone(),
                            display_name,
                            repo_id,
                            status: DownloadStatus::Completed,
                            phase: "done".to_string(),
                            current_file: record.display_name.clone(),
                            completed_files: 1,
                            total_files: 1,
                            downloaded_bytes: record.total_size_bytes,
                            total_bytes: record.total_size_bytes,
                            speed_bps: 0,
                            error: None,
                        },
                        &sink,
                    );
                    sink.emit_json("studio://assets-updated", json!({ "modelId": record.id }));
                    sink.emit_json("studio://job-done", json!({ "jobId": jid, "assets": [] }));
                }
                Err(err) => {
                    let is_cancelled = cancel.load(Ordering::SeqCst);
                    let is_paused = pause.load(Ordering::SeqCst);
                    if is_cancelled {
                        svc.cleanup_spec_files(&store, &jid, &spec);
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Cancelled,
                            "cancelled",
                            None,
                            &sink,
                        );
                    } else if is_paused {
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Paused,
                            "paused",
                            None,
                            &sink,
                        );
                    } else {
                        let msg = err.to_payload().message;
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Error,
                            "error",
                            Some(msg),
                            &sink,
                        );
                        sink.emit_json(
                            "studio://job-error",
                            json!({ "jobId": jid, "error": err.to_payload() }),
                        );
                    }
                }
            }
            svc.finish_job(&jid).await;
        });
    }


    fn find_existing_download_job(&self, match_spec: &StudioDownloadSpec) -> Option<String> {
        let tasks = self.download_tasks.lock().ok()?;
        let specs = self.download_specs.lock().ok()?;
        for (id, spec) in specs.iter() {
            let Some(task) = tasks.get(id) else {
                continue;
            };
            if !matches!(
                task.status,
                DownloadStatus::Downloading | DownloadStatus::Paused
            ) {
                continue;
            }
            let same = match (spec, match_spec) {
                (
                    StudioDownloadSpec::Catalog { catalog_id: a, .. },
                    StudioDownloadSpec::Catalog { catalog_id: b, .. },
                ) => a == b,
                (
                    StudioDownloadSpec::Remote {
                        repo_id: ra,
                        filename: fa,
                        ..
                    },
                    StudioDownloadSpec::Remote {
                        repo_id: rb,
                        filename: fb,
                        ..
                    },
                ) => ra == rb && fa == fb,
                _ => false,
            };
            if same {
                return Some(id.clone());
            }
        }
        None
    }

    pub async fn start_download_catalog_model(
        &self,
        store: Store,
        catalog_id: String,
        mirror: MirrorId,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let spec = StudioDownloadSpec::Catalog {
            catalog_id: catalog_id.clone(),
            mirror,
        };
        if let Some(existing_id) = self.find_existing_download_job(&spec) {
            return existing_id;
        }
        let jid = Uuid::new_v4().to_string();
        let display_name = catalog_display_name(&catalog_id);
        if let Ok(mut map) = self.download_specs.lock() {
            map.insert(jid.clone(), spec.clone());
        }
        let initial = StudioDownloadTask {
            job_id: jid.clone(),
            display_name: display_name.clone(),
            repo_id: catalog_id,
            status: DownloadStatus::Downloading,
            phase: "downloading_model".to_string(),
            current_file: display_name,
            completed_files: 0,
            total_files: 1,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            error: None,
        };
        self.update_download_task(initial, &sink);
        self.spawn_studio_download_job(jid.clone(), store, spec, sink)
            .await;
        jid
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_remote_models(
        &self,
        store: &Store,
        hw: &HardwareSnapshot,
        query: &str,
        mirror: MirrorId,
        limit: usize,
        fit_filter: openloka_core::RemoteFitFilter,
        sort_by: openloka_core::RemoteSortBy,
    ) -> Result<Vec<StudioRemoteModelResult>, AppError> {
        let managed = store
            .get_managed_models_dir()
            .unwrap_or_else(|_| resolve_managed_models_dir());
        let token = self.hf_token(store);
        search_remote_studio_models(
            hw,
            &managed,
            query,
            mirror,
            limit,
            fit_filter,
            sort_by,
            token.as_deref(),
        )
        .await
    }

    pub async fn start_download_remote_model(
        &self,
        store: Store,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let spec = StudioDownloadSpec::Remote {
            repo_id: repo_id.clone(),
            filename: filename.clone(),
            mirror,
        };
        if let Some(existing_id) = self.find_existing_download_job(&spec) {
            return existing_id;
        }
        let jid = Uuid::new_v4().to_string();
        let display_name = filename
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&filename)
            .to_string();
        if let Ok(mut map) = self.download_specs.lock() {
            map.insert(jid.clone(), spec.clone());
        }
        self.update_download_task(
            StudioDownloadTask {
                job_id: jid.clone(),
                display_name: display_name.clone(),
                repo_id,
                status: DownloadStatus::Downloading,
                phase: "downloading_model".to_string(),
                current_file: display_name,
                completed_files: 0,
                total_files: 1,
                downloaded_bytes: 0,
                total_bytes: 0,
                speed_bps: 0,
                error: None,
            },
            &sink,
        );
        self.spawn_studio_download_job(jid.clone(), store, spec, sink)
            .await;
        jid
    }

}
