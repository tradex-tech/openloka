use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use openloka_core::{AppError, RagWatchedFolderRecord, RagWatchedFolderStatus};
use tokio::sync::mpsc;

use crate::events::EventSink;
use crate::rag::folder_watch_worker::contains_ignored_ancestor;
use crate::rag::service::RagService;
use crate::store::Store;

const DEFAULT_QUIET_DEBOUNCE_MS: u64 = 1_500;

struct ActiveFolderWatch {
    project_id: String,
    cancelled: Arc<AtomicBool>,
    _watcher: RecommendedWatcher,
}

/// Live OS-event (`ReadDirectoryChangesW` / `FSEvents` / `inotify`) incremental folder synchronizer
/// for Project Knowledge Bases.
#[derive(Clone)]
pub struct FolderWatchService {
    pub(super) store: Store,
    pub(super) rag: RagService,
    debounce_ms: u64,
    active: Arc<Mutex<HashMap<String, ActiveFolderWatch>>>,
}

impl FolderWatchService {
    pub fn new(store: Store, rag: RagService) -> Self {
        Self {
            store,
            rag,
            debounce_ms: DEFAULT_QUIET_DEBOUNCE_MS,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_debounce_ms(mut self, debounce_ms: u64) -> Self {
        self.debounce_ms = debounce_ms.max(40);
        self
    }

    /// Reconciles and starts watching all enabled folders across all projects after a short boot delay.
    /// Uses `Handle::try_current()` so calling from a non-Tokio UI thread can never panic.
    pub fn spawn_startup_reconciliation(&self, delay: Duration, sink: Arc<dyn EventSink>) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let svc = self.clone();
        handle.spawn(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let Ok(folders) = svc.store.list_all_enabled_watched_folders() else {
                return;
            };
            for folder in folders {
                let _ = svc.start_or_restart_watch(&folder, Arc::clone(&sink)).await;
            }
        });
    }

    pub async fn bind_and_start_folder(
        &self,
        project_id: &str,
        folder_path: &Path,
        recursive: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<RagWatchedFolderRecord, AppError> {
        let folder = self
            .store
            .add_rag_watched_folder(project_id, folder_path, recursive)?;
        self.emit_folders_updated(project_id, &sink);
        self.start_or_restart_watch(&folder, sink).await?;
        self.store
            .get_rag_watched_folder(&folder.id)?
            .ok_or_else(|| AppError::NotFound(format!("Watched folder missing: {}", folder.id)))
    }

    pub async fn set_folder_enabled(
        &self,
        folder_id: &str,
        enabled: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<RagWatchedFolderRecord, AppError> {
        if !enabled {
            self.stop_folder(folder_id);
        }
        let updated = self
            .store
            .set_rag_watched_folder_enabled(folder_id, enabled)?;
        self.emit_folders_updated(&updated.project_id, &sink);
        if enabled {
            self.start_or_restart_watch(&updated, sink).await?;
        }
        self.store
            .get_rag_watched_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Watched folder missing: {folder_id}")))
    }

    pub async fn rescan_folder(
        &self,
        folder_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<RagWatchedFolderRecord, AppError> {
        let folder = self
            .store
            .get_rag_watched_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Watched folder not found: {folder_id}")))?;
        self.reconcile_folder_once(&folder, Arc::clone(&sink))
            .await?;
        if folder.enabled && !self.is_watching(folder_id) {
            self.install_os_watcher(&folder, sink)?;
        }
        self.store
            .get_rag_watched_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Watched folder missing: {folder_id}")))
    }

    pub fn remove_folder(
        &self,
        folder_id: &str,
        remove_indexed_docs: bool,
        sink: &Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        self.stop_folder(folder_id);
        if let Some(project_id) = self
            .store
            .remove_rag_watched_folder(folder_id, remove_indexed_docs)?
        {
            self.emit_folders_updated(&project_id, sink);
            if remove_indexed_docs {
                self.emit_docs_updated(&project_id, sink);
            }
        }
        Ok(())
    }

    pub fn stop_folder(&self, folder_id: &str) {
        if let Ok(mut guard) = self.active.lock() {
            if let Some(handle) = guard.remove(folder_id) {
                handle.cancelled.store(true, Ordering::Release);
            }
        }
    }

    pub fn stop_project_folders(&self, project_id: &str) {
        if let Ok(mut guard) = self.active.lock() {
            let ids: Vec<String> = guard
                .iter()
                .filter(|(_, h)| h.project_id == project_id)
                .map(|(k, _)| k.clone())
                .collect();
            for id in ids {
                if let Some(handle) = guard.remove(&id) {
                    handle.cancelled.store(true, Ordering::Release);
                }
            }
        }
    }

    pub fn is_watching(&self, folder_id: &str) -> bool {
        self.active
            .lock()
            .map(|g| g.contains_key(folder_id))
            .unwrap_or(false)
    }

    async fn start_or_restart_watch(
        &self,
        folder: &RagWatchedFolderRecord,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        self.stop_folder(&folder.id);
        if !folder.enabled {
            return Ok(());
        }
        self.install_os_watcher(folder, Arc::clone(&sink))?;
        let svc = self.clone();
        let folder_clone = folder.clone();
        tokio::spawn(async move {
            let _ = svc.reconcile_folder_once(&folder_clone, sink).await;
        });
        Ok(())
    }

    fn install_os_watcher(
        &self,
        folder: &RagWatchedFolderRecord,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let root_path = PathBuf::from(&folder.folder_path);
        if !root_path.is_dir() {
            let _ = self.store.update_rag_watched_folder_state(
                &folder.id,
                RagWatchedFolderStatus::Error,
                Some(0),
                false,
                Some("Watched directory is missing or inaccessible"),
            );
            self.emit_folders_updated(&folder.project_id, &sink);
            return Ok(());
        }

        let (tx, rx) = mpsc::unbounded_channel::<PathBuf>();
        let root_for_cb = root_path.clone();
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                for p in event.paths {
                    if !contains_ignored_ancestor(&root_for_cb, &p) {
                        let _ = tx.send(p);
                    }
                }
            }
        })
        .map_err(|e| AppError::Io(format!("Failed starting folder watcher: {e}")))?;

        let mode = if folder.recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        watcher
            .watch(&root_path, mode)
            .map_err(|e| AppError::Io(format!("Failed watching {}: {e}", root_path.display())))?;

        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active.lock() {
            guard.insert(
                folder.id.clone(),
                ActiveFolderWatch {
                    project_id: folder.project_id.clone(),
                    cancelled: Arc::clone(&cancelled),
                    _watcher: watcher,
                },
            );
        }

        let svc = self.clone();
        let folder_id = folder.id.clone();
        let project_id = folder.project_id.clone();
        let recursive = folder.recursive;
        let debounce = Duration::from_millis(self.debounce_ms);

        tokio::spawn(async move {
            svc.run_debounce_loop(
                folder_id,
                project_id,
                root_path,
                recursive,
                cancelled,
                rx,
                debounce,
                sink,
            )
            .await;
        });

        Ok(())
    }
}
