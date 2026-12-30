use std::collections::HashMap;
use std::fs;
use std::path::Path;

use openloka_core::{
    AppError, RagDocumentRecord, RagWatchedFolderRecord, RagWatchedFolderStatus,
};
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

/// Normalizes a local filesystem path into a canonical, `\\?\`-free string so
/// `find_rag_doc_by_source_path` and OS `ReadDirectoryChangesW` watcher events match 100% deterministically.
pub fn normalize_local_source_path(path: &Path) -> String {
    let resolved = match fs::canonicalize(path) {
        Ok(p) => p,
        Err(_) => {
            let mut cur = path;
            let mut tail = Vec::new();
            let canon = loop {
                if let (Some(parent), Some(name)) = (cur.parent(), cur.file_name()) {
                    tail.push(name.to_os_string());
                    if let Ok(cp) = fs::canonicalize(parent) {
                        break Some(cp);
                    }
                    cur = parent;
                } else {
                    break None;
                }
            };
            match canon {
                Some(mut base) => {
                    for seg in tail.into_iter().rev() {
                        base.push(seg);
                    }
                    base
                }
                None => path.to_path_buf(),
            }
        }
    };
    let mut s = resolved.to_string_lossy().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{rest}");
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    if cfg!(windows) {
        s = s.replace('/', r"\");
        while s.len() > 3 && s.ends_with('\\') {
            s.pop();
        }
        let mut chars: Vec<char> = s.chars().collect();
        if chars.len() >= 2 && chars[1] == ':' && chars[0].is_ascii_alphabetic() {
            chars[0] = chars[0].to_ascii_uppercase();
            s = chars.into_iter().collect();
        }
    } else {
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
    }
    s
}

fn paths_overlap(a_norm: &str, b_norm: &str) -> bool {
    let a = if cfg!(windows) {
        a_norm.to_ascii_lowercase()
    } else {
        a_norm.to_string()
    };
    let b = if cfg!(windows) {
        b_norm.to_ascii_lowercase()
    } else {
        b_norm.to_string()
    };
    if a == b {
        return true;
    }
    let sep = if cfg!(windows) { '\\' } else { '/' };
    let a_prefix = format!("{a}{sep}");
    let b_prefix = format!("{b}{sep}");
    b.starts_with(&a_prefix) || a.starts_with(&b_prefix)
}

impl Store {
    /// Loads existing `(chunk_sha256 -> embedding_f16)` vectors for `document_id` so unchanged
    /// chunks are reused in `0 ms` without re-invoking ONNX embedding during incremental saves.
    pub fn load_existing_chunk_embeddings(
        &self,
        document_id: &str,
    ) -> Result<HashMap<String, Vec<u8>>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT chunk_sha256, embedding_f16
                     FROM rag_child_chunks
                     WHERE document_id = ?1 AND chunk_sha256 IS NOT NULL",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([document_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
                })
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut map = HashMap::new();
            for row in rows {
                let (sha, emb) = row.map_err(|e| AppError::Database(e.to_string()))?;
                if !sha.is_empty() && !emb.is_empty() {
                    map.insert(sha, emb);
                }
            }
            Ok(map)
        })
    }

    pub fn list_rag_watched_folders(
        &self,
        project_id: &str,
    ) -> Result<Vec<RagWatchedFolderRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, project_id, folder_path, enabled, recursive, status,
                            tracked_files, last_sync_at, last_error, created_at, updated_at
                     FROM rag_watched_folders
                     WHERE project_id = ?1
                     ORDER BY created_at ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([project_id], map_watched_folder_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn list_all_enabled_watched_folders(&self) -> Result<Vec<RagWatchedFolderRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, project_id, folder_path, enabled, recursive, status,
                            tracked_files, last_sync_at, last_error, created_at, updated_at
                     FROM rag_watched_folders
                     WHERE enabled = 1
                     ORDER BY created_at ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_watched_folder_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn get_rag_watched_folder(
        &self,
        folder_id: &str,
    ) -> Result<Option<RagWatchedFolderRecord>, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, project_id, folder_path, enabled, recursive, status,
                        tracked_files, last_sync_at, last_error, created_at, updated_at
                 FROM rag_watched_folders
                 WHERE id = ?1",
                [folder_id],
                map_watched_folder_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn add_rag_watched_folder(
        &self,
        project_id: &str,
        folder_path: &Path,
        recursive: bool,
    ) -> Result<RagWatchedFolderRecord, AppError> {
        let _ = self.get_project(project_id)?;
        if !folder_path.exists() || !folder_path.is_dir() {
            return Err(AppError::InvalidArgument(format!(
                "Watched folder does not exist or is not a directory: {}",
                folder_path.display()
            )));
        }
        let norm_path = normalize_local_source_path(folder_path);
        let existing = self.list_rag_watched_folders(project_id)?;
        for ex in &existing {
            if paths_overlap(&ex.folder_path, &norm_path) {
                return Err(AppError::InvalidArgument(format!(
                    "Folder overlaps with an already watched directory in this project: {}",
                    ex.folder_path
                )));
            }
        }

        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO rag_watched_folders (
                    id, project_id, folder_path, enabled, recursive, status,
                    tracked_files, last_sync_at, last_error, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, 1, ?4, 'syncing', 0, NULL, NULL, ?5, ?5)",
                params![id, project_id, norm_path, i64::from(recursive), now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_rag_watched_folder(&id)?
            .ok_or_else(|| AppError::Internal("Watched folder missing after insert".to_string()))
    }

    pub fn set_rag_watched_folder_enabled(
        &self,
        folder_id: &str,
        enabled: bool,
    ) -> Result<RagWatchedFolderRecord, AppError> {
        let now = current_timestamp_ms();
        let status = if enabled { "idle" } else { "paused" };
        self.with_conn(|conn| {
            let changed = conn
                .execute(
                    "UPDATE rag_watched_folders
                     SET enabled = ?1, status = ?2, updated_at = ?3
                     WHERE id = ?4",
                    params![i64::from(enabled), status, now, folder_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!(
                    "Watched folder not found: {folder_id}"
                )));
            }
            Ok(())
        })?;
        self.get_rag_watched_folder(folder_id)?
            .ok_or_else(|| AppError::NotFound(format!("Watched folder not found: {folder_id}")))
    }

    pub fn update_rag_watched_folder_state(
        &self,
        folder_id: &str,
        status: RagWatchedFolderStatus,
        tracked_files: Option<u32>,
        mark_synced: bool,
        last_error: Option<&str>,
    ) -> Result<(), AppError> {
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            let folder_files: u32 = match tracked_files {
                Some(n) => n,
                None => {
                    let c: i64 = conn
                        .query_row(
                            "SELECT COUNT(1) FROM rag_documents WHERE watched_folder_id = ?1",
                            [folder_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    c.max(0) as u32
                }
            };
            if mark_synced {
                conn.execute(
                    "UPDATE rag_watched_folders
                     SET status = ?1, tracked_files = ?2, last_sync_at = ?3,
                         last_error = ?4, updated_at = ?3
                     WHERE id = ?5",
                    params![status.as_str(), folder_files as i64, now, last_error, folder_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            } else {
                conn.execute(
                    "UPDATE rag_watched_folders
                     SET status = ?1, tracked_files = ?2, last_error = ?3, updated_at = ?4
                     WHERE id = ?5",
                    params![status.as_str(), folder_files as i64, last_error, now, folder_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn remove_rag_watched_folder(
        &self,
        folder_id: &str,
        remove_indexed_docs: bool,
    ) -> Result<Option<String>, AppError> {
        let Some(rec) = self.get_rag_watched_folder(folder_id)? else {
            return Ok(None);
        };
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if remove_indexed_docs {
                tx.execute(
                    "DELETE FROM rag_child_chunks_fts
                     WHERE child_id IN (
                         SELECT c.id FROM rag_child_chunks c
                         JOIN rag_documents d ON d.id = c.document_id
                         WHERE d.watched_folder_id = ?1
                     )",
                    [folder_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
                tx.execute(
                    "DELETE FROM rag_documents WHERE watched_folder_id = ?1",
                    [folder_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            }
            tx.execute("DELETE FROM rag_watched_folders WHERE id = ?1", [folder_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(Some(rec.project_id))
        })
    }

    /// Removes watched document(s) (and their FTS5 entries) by normalized `source_path`
    /// (including nested documents if an entire sub-directory was deleted on disk).
    pub fn delete_rag_doc_by_source_path(
        &self,
        project_id: &str,
        normalized_source_path: &str,
    ) -> Result<bool, AppError> {
        let sep = if cfg!(windows) { '\\' } else { '/' };
        let sub_prefix = format!("{normalized_source_path}{sep}%");
        let ids: Vec<String> = self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id FROM rag_documents
                     WHERE project_id = ?1
                       AND (source_path = ?2 COLLATE NOCASE OR source_path LIKE ?3 COLLATE NOCASE)",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![project_id, normalized_source_path, sub_prefix], |r| {
                    r.get::<_, String>(0)
                })
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })?;
        if ids.is_empty() {
            return Ok(false);
        }
        for id in ids {
            self.delete_rag_document(&id)?;
        }
        Ok(true)
    }

    pub fn list_folder_managed_source_docs(
        &self,
        folder_id: &str,
    ) -> Result<Vec<(String, String)>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, source_path
                     FROM rag_documents
                     WHERE watched_folder_id = ?1 AND source_path IS NOT NULL",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([folder_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    #[allow(dead_code)]
    pub fn count_folder_managed_docs(&self, folder_id: &str) -> Result<u32, AppError> {
        self.with_conn(|conn| {
            let c: i64 = conn
                .query_row(
                    "SELECT COUNT(1) FROM rag_documents WHERE watched_folder_id = ?1",
                    [folder_id],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(c.max(0) as u32)
        })
    }
}

fn map_watched_folder_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RagWatchedFolderRecord> {
    let status_str: String = row.get(5)?;
    Ok(RagWatchedFolderRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        folder_path: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        recursive: row.get::<_, i64>(4)? != 0,
        status: RagWatchedFolderStatus::from_str_lossy(&status_str),
        tracked_files: row.get::<_, i64>(6)?.max(0) as u32,
        last_sync_at: row.get(7)?,
        last_error: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

#[allow(dead_code)]
fn _assert_send_sync(_r: RagDocumentRecord) {}
