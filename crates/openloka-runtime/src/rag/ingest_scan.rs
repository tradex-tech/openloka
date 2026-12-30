use std::path::{Path, PathBuf};

use openloka_core::{
    is_ignored_watched_dirname, is_ignored_watched_filename, AppError, RagDocumentKind,
    LOCKED_EMBEDDING_MODEL_ID,
};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestChunkStats {
    pub embedded_chunks: usize,
    pub reused_chunks: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct IngestJobOptions {
    pub watched_folder_id: Option<String>,
    pub is_background_sync: bool,
}

/// Computes a deterministic chunk fingerprint bound to the active embedding model ID
/// and contextualized breadcrumb text (`[Doc | Section | Locator] ...`).
pub fn compute_chunk_sha256(contextual_embedding_text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(LOCKED_EMBEDDING_MODEL_ID.as_bytes());
    hasher.update(b":");
    hasher.update(contextual_embedding_text.as_bytes());
    hex::encode(hasher.finalize())
}

pub(crate) fn is_transient_file_lock_error(err: &AppError) -> bool {
    let msg = err.to_string().to_ascii_lowercase();
    msg.contains("os error 32")
        || msg.contains("os error 33")
        || msg.contains("being used by another process")
        || msg.contains("sharing violation")
}

pub(crate) fn collect_supported_files(paths: &[PathBuf], recursive: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in paths {
        if root.is_file() {
            if is_eligible_watched_file(root) {
                out.push(root.clone());
            }
            continue;
        }
        if !root.is_dir() {
            continue;
        }
        if root
            .file_name()
            .is_some_and(|n| is_ignored_watched_dirname(&n.to_string_lossy()))
        {
            continue;
        }
        let max_depth = if recursive { usize::MAX } else { 1 };
        let walker = WalkDir::new(root)
            .max_depth(max_depth)
            .into_iter()
            .filter_entry(|e| {
                if e.file_type().is_dir() && e.depth() > 0 {
                    let name = e.file_name().to_string_lossy();
                    return !is_ignored_watched_dirname(&name);
                }
                true
            });
        for entry in walker.flatten() {
            if entry.file_type().is_file() && is_eligible_watched_file(entry.path()) {
                out.push(entry.path().to_path_buf());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub(crate) fn is_eligible_watched_file(path: &Path) -> bool {
    let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if is_ignored_watched_filename(fname) {
        return false;
    }
    path.extension()
        .and_then(|s| s.to_str())
        .and_then(RagDocumentKind::from_extension)
        .is_some()
}
