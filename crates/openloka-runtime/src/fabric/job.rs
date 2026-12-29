use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openloka_core::AppError;
use serde_json::Value;
use uuid::Uuid;

use crate::events::EventSink;

const DEFAULT_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// RAII temporary directory that cleans itself up on drop.
pub struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    pub fn create(parent: &Path, prefix: &str) -> Result<Self, AppError> {
        std::fs::create_dir_all(parent).map_err(|e| AppError::Io(e.to_string()))?;
        let dir = parent.join(format!("{prefix}_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).map_err(|e| AppError::Io(e.to_string()))?;
        Ok(Self { path: dir })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Lightweight unified job context for cancellation, throttled progress emission,
/// and scoped temporary directory cleanup across runtime subsystems.
#[derive(Clone)]
pub struct JobContext {
    job_id: String,
    cancel: Arc<AtomicBool>,
    sink: Arc<dyn EventSink>,
    last_progress: Arc<Mutex<Option<Instant>>>,
    min_progress_interval: Duration,
}

impl JobContext {
    pub fn new(job_id: impl Into<String>, sink: Arc<dyn EventSink>) -> Self {
        Self {
            job_id: job_id.into(),
            cancel: Arc::new(AtomicBool::new(false)),
            sink,
            last_progress: Arc::new(Mutex::new(None)),
            min_progress_interval: DEFAULT_PROGRESS_INTERVAL,
        }
    }

    pub fn with_progress_interval(mut self, interval: Duration) -> Self {
        self.min_progress_interval = interval;
        self
    }

    pub fn job_id(&self) -> &str {
        &self.job_id
    }

    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn sink(&self) -> &Arc<dyn EventSink> {
        &self.sink
    }

    /// Emits a progress event, throttling calls closer than `min_progress_interval` unless `force` is true.
    pub fn emit_progress(&self, event: &str, payload: Value, force: bool) -> bool {
        if !force {
            if let Ok(mut last) = self.last_progress.lock() {
                let now = Instant::now();
                if let Some(prev) = *last {
                    if now.duration_since(prev) < self.min_progress_interval {
                        return false;
                    }
                }
                *last = Some(now);
            }
        } else if let Ok(mut last) = self.last_progress.lock() {
            *last = Some(Instant::now());
        }
        self.sink.emit_json(event, payload);
        true
    }

    /// Creates a scoped temporary directory under `parent` that is automatically removed on drop.
    pub fn scoped_temp_dir(&self, parent: &Path) -> Result<ScopedTempDir, AppError> {
        ScopedTempDir::create(parent, &self.job_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use serde_json::json;

    #[test]
    fn cancellation_and_throttled_progress() {
        let sink = Arc::new(RecordingEventSink::new());
        let ctx = JobContext::new("job-1", sink.clone())
            .with_progress_interval(Duration::from_millis(200));

        assert!(!ctx.is_cancelled());
        ctx.cancel();
        assert!(ctx.is_cancelled());

        assert!(ctx.emit_progress("job://progress", json!({ "p": 10 }), false));
        assert!(!ctx.emit_progress("job://progress", json!({ "p": 20 }), false));
        assert!(ctx.emit_progress("job://progress", json!({ "p": 100 }), true));
        assert_eq!(sink.events_named("job://progress").len(), 2);
    }

    #[test]
    fn scoped_temp_dir_cleans_up_on_drop() {
        let sink = Arc::new(RecordingEventSink::new());
        let ctx = JobContext::new("cleanup-test", sink);
        let base = std::env::temp_dir().join("openloka_job_ctx_unit");
        let created_path = {
            let tmp = ctx.scoped_temp_dir(&base).unwrap();
            let p = tmp.path().to_path_buf();
            std::fs::write(p.join("artifact.tmp"), b"hello").unwrap();
            assert!(p.exists());
            p
        };
        assert!(!created_path.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
