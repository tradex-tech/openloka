use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::{DownloadTask, MirrorId};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::events::EventSink;
use crate::hub::parse_shard_info;
use crate::store::Store;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct PartSidecar {
    pub(super) offset: u64,
    pub(super) etag: Option<String>,
    pub(super) total_bytes: u64,
    pub(super) url: String,
    #[serde(default)]
    pub(super) repo_id: Option<String>,
    #[serde(default)]
    pub(super) filename: Option<String>,
    #[serde(default)]
    pub(super) mirror: Option<MirrorId>,
    #[serde(default)]
    pub(super) chunk_size: Option<u64>,
    #[serde(default)]
    pub(super) completed_chunks: Option<Vec<u32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlSignal {
    Run,
    Pause,
    Cancel,
}

pub(super) struct TaskEntry {
    pub(super) task: DownloadTask,
    pub(super) control: watch::Sender<ControlSignal>,
    pub(super) shards: Vec<(String, String)>, // (filename, url)
    pub(super) hf_token: Option<String>,
    pub(super) on_complete_store: Option<Store>,
    pub(super) concurrency: usize,
    pub(super) expected_sha256: Option<String>,
    pub(super) include_accelerator: bool,
    pub(super) run_generation: u64,
    pub(super) last_sink: Option<Arc<dyn EventSink>>,
}

/// Expands a sharded GGUF filename (`*-00001-of-00003.gguf`) into all shard filenames in order.
/// For non-sharded filenames returns a single-element vector.
pub fn expand_shard_filenames(filename: &str) -> Vec<String> {
    let Some((prefix, _idx, total)) = parse_shard_info(filename) else {
        return vec![filename.to_string()];
    };
    if total <= 1 {
        return vec![filename.to_string()];
    }
    let lower = filename.to_ascii_lowercase();
    let suffix_pos = lower.rfind("-of-").unwrap_or(filename.len());
    let digits_total = lower[suffix_pos + 4..]
        .strip_suffix(".gguf")
        .map(|s| s.len())
        .unwrap_or(5);
    let width = digits_total.max(5);
    (1..=total)
        .map(|i| format!("{prefix}-{i:0width$}-of-{total:0width$}.gguf"))
        .collect()
}

pub(super) fn are_all_shards_finalized(dest_path: &Path, shards: &[(String, String)]) -> bool {
    let Some(parent) = dest_path.parent() else {
        return dest_path.exists() && !part_path_for(dest_path).exists();
    };
    if shards.is_empty() {
        return dest_path.exists() && !part_path_for(dest_path).exists();
    }
    shards.iter().all(|(shard_name, _)| {
        let safe_shard = Path::new(shard_name)
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
        let shard_dest = parent.join(safe_shard);
        shard_dest.exists() && !part_path_for(&shard_dest).exists()
    })
}

pub(super) fn cleanup_incomplete_shards(dest_path: &Path, shards: &[(String, String)]) {
    let _ = fs::remove_file(part_path_for(dest_path));
    let _ = fs::remove_file(sidecar_path_for(dest_path));
    if let Some(parent) = dest_path.parent() {
        let remove_completed_shards = shards.len() > 1;
        for (shard_name, _) in shards {
            let safe_shard = Path::new(shard_name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
            let shard_dest = parent.join(safe_shard);
            let _ = fs::remove_file(part_path_for(&shard_dest));
            let _ = fs::remove_file(sidecar_path_for(&shard_dest));
            if remove_completed_shards {
                let _ = fs::remove_file(&shard_dest);
            }
        }
    }
}

pub(super) fn part_path_for(dest: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", dest.display()))
}

pub(super) fn sidecar_path_for(dest: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part.meta.json", dest.display()))
}

pub(super) fn read_sidecar(path: &Path) -> Option<PartSidecar> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(super) fn write_sidecar(path: &Path, sidecar: &PartSidecar) {
    if let Ok(json) = serde_json::to_string(sidecar) {
        let _ = fs::write(path, json);
    }
}

