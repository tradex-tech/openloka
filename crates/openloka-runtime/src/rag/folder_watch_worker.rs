use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::{
    is_ignored_watched_dirname, AppError, RagWatchedFolderRecord, RagWatchedFolderStatus,
};
use serde_json::json;
use tokio::sync::mpsc;

use crate::events::EventSink;
use crate::rag::folder_watch::FolderWatchService;
use crate::rag::ingest_scan::{collect_supported_files, is_eligible_watched_file};
use crate::store::rag_folders::normalize_local_source_path;

const LOCK_RETRY_DELAYS_MS: &[u64] = &[500, 1_500, 4_000];

impl FolderWatchService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn run_debounce_loop(
        &self,
        folder_id: String,
        project_id: String,
        root_path: PathBuf,
        recursive: bool,
        cancelled: Arc<AtomicBool>,
        mut rx: mpsc::UnboundedReceiver<PathBuf>,
        debounce: Duration,
        sink: Arc<dyn EventSink>,
    ) {
        let mut pending: HashSet<PathBuf> = HashSet::new();
        loop {
            if pending.is_empty() {
                let Some(first) = rx.recv().await else {
                    break;
                };
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                pending.insert(first);
            }

            // Quiet-window debounce: keep coalescing while events continue arriving within `debounce`.
            loop {
                match tokio::time::timeout(debounce, rx.recv()).await {
                    Ok(Some(next_path)) => {
                        if cancelled.load(Ordering::Acquire) {
                            return;
                        }
                        pending.insert(next_path);
                    }
                    Ok(None) => return,
                    Err(_) => break,
                }
            }

            if cancelled.load(Ordering::Acquire) {
                break;
            }
            let batch: Vec<PathBuf> = pending.drain().collect();
            self.process_debounced_paths(
                &folder_id,
                &project_id,
                &root_path,
                recursive,
                &cancelled,
                batch,
                &sink,
            )
            .await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn process_debounced_paths(
        &self,
        folder_id: &str,
        project_id: &str,
        root_path: &Path,
        recursive: bool,
        cancelled: &Arc<AtomicBool>,
        paths: Vec<PathBuf>,
        sink: &Arc<dyn EventSink>,
    ) {
        let Ok(Some(folder)) = self.store.get_rag_watched_folder(folder_id) else {
            return;
        };
        if !folder.enabled || cancelled.load(Ordering::Acquire) {
            return;
        }

        let mut to_ingest: Vec<PathBuf> = Vec::new();
        let mut any_deleted = false;

        for p in paths {
            if p.exists() {
                if p.is_dir() {
                    let sub = collect_supported_files(&[p], recursive);
                    to_ingest.extend(sub);
                } else if is_eligible_watched_file(&p) && !contains_ignored_ancestor(root_path, &p)
                {
                    to_ingest.push(p);
                }
            } else {
                let norm = normalize_local_source_path(&p);
                if self
                    .store
                    .delete_rag_doc_by_source_path(project_id, &norm)
                    .unwrap_or(false)
                {
                    any_deleted = true;
                }
            }
        }

        if let Ok(managed_docs) = self.store.list_folder_managed_source_docs(folder_id) {
            for (doc_id, src_path) in managed_docs {
                if !Path::new(&src_path).exists() {
                    let _ = self.store.delete_rag_document(&doc_id);
                    any_deleted = true;
                }
            }
        }

        to_ingest.sort();
        to_ingest.dedup();

        if to_ingest.is_empty() && !any_deleted {
            return;
        }
        if any_deleted {
            let _ = self.store.update_rag_watched_folder_state(
                folder_id,
                RagWatchedFolderStatus::Idle,
                None,
                true,
                None,
            );
            self.emit_folders_updated(project_id, sink);
            self.emit_docs_updated(project_id, sink);
            if to_ingest.is_empty() {
                return;
            }
        }

        let _ = self.store.update_rag_watched_folder_state(
            folder_id,
            RagWatchedFolderStatus::Syncing,
            None,
            false,
            None,
        );
        self.emit_folders_updated(project_id, sink);

        let mut last_err: Option<String> = None;
        if !to_ingest.is_empty() {
            let mut attempt = 0usize;
            loop {
                if cancelled.load(Ordering::Acquire) {
                    return;
                }
                match self
                    .rag
                    .ingest_watched_files(
                        &self.store,
                        project_id,
                        folder_id,
                        to_ingest.clone(),
                        Arc::clone(sink),
                    )
                    .await
                {
                    Ok(_) => {
                        last_err = None;
                        break;
                    }
                    Err(err) => {
                        if attempt < LOCK_RETRY_DELAYS_MS.len() {
                            let wait_ms = LOCK_RETRY_DELAYS_MS[attempt];
                            attempt += 1;
                            tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                        } else {
                            last_err = Some(err.to_string());
                            break;
                        }
                    }
                }
            }
        }

        if cancelled.load(Ordering::Acquire) {
            return;
        }
        let status = if last_err.is_some() {
            RagWatchedFolderStatus::Error
        } else {
            RagWatchedFolderStatus::Idle
        };
        let _ = self.store.update_rag_watched_folder_state(
            folder_id,
            status,
            None,
            last_err.is_none(),
            last_err.as_deref(),
        );
        self.emit_folders_updated(project_id, sink);
        self.emit_docs_updated(project_id, sink);
    }

    /// Reconciles disk truth against SQLite (pruning deleted files and incrementally syncing new/edited ones).
    pub async fn reconcile_folder_once(
        &self,
        folder: &RagWatchedFolderRecord,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let root = PathBuf::from(&folder.folder_path);
        if !root.is_dir() {
            self.store.update_rag_watched_folder_state(
                &folder.id,
                RagWatchedFolderStatus::Error,
                Some(0),
                false,
                Some("Watched directory does not exist"),
            )?;
            self.emit_folders_updated(&folder.project_id, &sink);
            return Ok(());
        }

        self.store.update_rag_watched_folder_state(
            &folder.id,
            RagWatchedFolderStatus::Syncing,
            None,
            false,
            None,
        )?;
        self.emit_folders_updated(&folder.project_id, &sink);

        let disk_files = collect_supported_files(&[root], folder.recursive);
        let disk_norm_set: HashSet<String> = disk_files
            .iter()
            .map(|p| normalize_local_source_path(p))
            .collect();

        let managed_docs = self.store.list_folder_managed_source_docs(&folder.id)?;
        let mut pruned = false;
        for (doc_id, src_path) in managed_docs {
            if !disk_norm_set.contains(&src_path) {
                let _ = self.store.delete_rag_document(&doc_id);
                pruned = true;
            }
        }

        let res = if !disk_files.is_empty() {
            self.rag
                .ingest_watched_files(
                    &self.store,
                    &folder.project_id,
                    &folder.id,
                    disk_files,
                    Arc::clone(&sink),
                )
                .await
                .map(|_| ())
        } else {
            Ok(())
        };

        match res {
            Ok(()) => {
                self.store.update_rag_watched_folder_state(
                    &folder.id,
                    RagWatchedFolderStatus::Idle,
                    None,
                    true,
                    None,
                )?;
            }
            Err(ref err) => {
                self.store.update_rag_watched_folder_state(
                    &folder.id,
                    RagWatchedFolderStatus::Error,
                    None,
                    false,
                    Some(&err.to_string()),
                )?;
            }
        }

        self.emit_folders_updated(&folder.project_id, &sink);
        if pruned || res.is_ok() {
            self.emit_docs_updated(&folder.project_id, &sink);
        }
        Ok(())
    }

    pub(super) fn emit_folders_updated(&self, project_id: &str, sink: &Arc<dyn EventSink>) {
        if let Ok(folders) = self.store.list_rag_watched_folders(project_id) {
            sink.emit_json(
                "rag://watched-folders-updated",
                json!({
                    "projectId": project_id,
                    "folders": folders,
                }),
            );
        }
    }

    pub(super) fn emit_docs_updated(&self, project_id: &str, sink: &Arc<dyn EventSink>) {
        sink.emit_json(
            "rag://documents-updated",
            json!({ "projectId": project_id }),
        );
    }
}

pub(super) fn contains_ignored_ancestor(root: &Path, candidate: &Path) -> bool {
    let Ok(rel) = candidate.strip_prefix(root) else {
        return false;
    };
    for comp in rel.components() {
        let name = comp.as_os_str().to_string_lossy();
        if is_ignored_watched_dirname(&name) {
            return true;
        }
    }
    false
}
