mod reader;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use openloka_core::{
    AppError, KbManifest, CURRENT_KB_SCHEMA_VERSION, LOCKED_EMBEDDING_MODEL_ID, RAG_EMBEDDING_DIM,
};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store::Store;

pub use reader::ReadOnlyLokaKbSource;

#[derive(Debug, Serialize, Deserialize)]
struct StagedKbSidecar {
    origin_path: String,
    origin_size: u64,
    origin_mtime_ms: i64,
}

const LOKA_KB_SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS kb_manifest (
    singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
    manifest_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rag_documents (
    id               TEXT PRIMARY KEY,
    file_name        TEXT NOT NULL,
    doc_kind         TEXT NOT NULL,
    file_size_bytes  INTEGER NOT NULL,
    sha256           TEXT NOT NULL,
    parent_count     INTEGER NOT NULL,
    child_count      INTEGER NOT NULL,
    estimated_tokens INTEGER NOT NULL,
    created_at       INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS rag_parent_blocks (
    id               TEXT PRIMARY KEY,
    document_id      TEXT NOT NULL,
    block_index      INTEGER NOT NULL,
    section_path     TEXT NOT NULL,
    locator_label    TEXT NOT NULL,
    is_table         INTEGER NOT NULL DEFAULT 0,
    content          TEXT NOT NULL,
    estimated_tokens INTEGER NOT NULL,
    sheet_name       TEXT
);
CREATE TABLE IF NOT EXISTS rag_child_chunks (
    id               TEXT PRIMARY KEY,
    parent_block_id  TEXT NOT NULL,
    document_id      TEXT NOT NULL,
    child_index      INTEGER NOT NULL,
    display_excerpt  TEXT NOT NULL,
    fts_tokens       TEXT NOT NULL,
    embedding_f16    BLOB NOT NULL,
    estimated_tokens INTEGER NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS rag_child_chunks_fts USING fts5(
    child_id UNINDEXED,
    fts_tokens
);
";

/// Exports all `Ready` RAG documents, parent blocks, `f16` child vectors, and `FTS5` index of
/// `project_id` into a single-file, WAL-free (`journal_mode = DELETE; VACUUM;`) `.loka-kb` package
/// safe for Windows SMB/NAS file shares and OEM preloaded read-only directories.
pub fn export_project_to_loka_kb(
    store: &Store,
    project_id: &str,
    kb_id: &str,
    title: &str,
    version: &str,
    dest_path: &Path,
) -> Result<KbManifest, AppError> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = dest_path.with_extension("loka-kb.tmp");
    let _ = fs::remove_file(&tmp_path);

    let mut out_conn = Connection::open(&tmp_path)
        .map_err(|e| AppError::Database(format!("Failed creating .loka-kb package: {e}")))?;
    out_conn
        .execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")
        .map_err(|e| AppError::Database(e.to_string()))?;
    out_conn
        .execute_batch(LOKA_KB_SCHEMA_SQL)
        .map_err(|e| AppError::Database(e.to_string()))?;

    let mut hasher = Sha256::new();
    let mut doc_count: u32 = 0;
    let mut total_tokens: u32 = 0;

    store.with_conn(|src_conn| {
        let tx = out_conn
            .transaction()
            .map_err(|e| AppError::Database(e.to_string()))?;

        let mut doc_stmt = src_conn
            .prepare(
                "SELECT id, file_name, doc_kind, file_size_bytes, sha256, parent_count,
                        child_count, estimated_tokens, created_at
                 FROM rag_documents
                 WHERE project_id = ?1 AND status = 'ready'
                 ORDER BY file_name ASC, id ASC",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let docs = doc_stmt
            .query_map([project_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            })
            .map_err(|e| AppError::Database(e.to_string()))?;

        for d in docs {
            let (id, fname, kind, fsize, sha, pcnt, ccnt, est_tok, created) =
                d.map_err(|e| AppError::Database(e.to_string()))?;
            doc_count = doc_count.saturating_add(1);
            total_tokens = total_tokens.saturating_add(est_tok.max(0) as u32);
            hasher.update(id.as_bytes());
            hasher.update(sha.as_bytes());
            tx.execute(
                "INSERT INTO rag_documents
                 (id, file_name, doc_kind, file_size_bytes, sha256, parent_count, child_count, estimated_tokens, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![id, fname, kind, fsize, sha, pcnt, ccnt, est_tok, created],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        }

        let mut par_stmt = src_conn
            .prepare(
                "SELECT p.id, p.document_id, p.block_index, p.section_path, p.locator_label,
                        p.is_table, p.content, p.estimated_tokens, p.sheet_name
                 FROM rag_parent_blocks p
                 JOIN rag_documents d ON d.id = p.document_id
                 WHERE p.project_id = ?1 AND d.status = 'ready'
                 ORDER BY p.document_id ASC, p.block_index ASC",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let parents = par_stmt
            .query_map([project_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, Option<String>>(8)?,
                ))
            })
            .map_err(|e| AppError::Database(e.to_string()))?;

        for p in parents {
            let (id, did, bidx, sec, loc, is_tbl, content, tok, sheet) =
                p.map_err(|e| AppError::Database(e.to_string()))?;
            hasher.update(id.as_bytes());
            hasher.update(content.as_bytes());
            tx.execute(
                "INSERT INTO rag_parent_blocks
                 (id, document_id, block_index, section_path, locator_label, is_table, content, estimated_tokens, sheet_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![id, did, bidx, sec, loc, is_tbl, content, tok, sheet],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        }

        let mut ch_stmt = src_conn
            .prepare(
                "SELECT c.id, c.parent_block_id, c.document_id, c.child_index, c.display_excerpt,
                        c.fts_tokens, c.embedding_f16, c.estimated_tokens
                 FROM rag_child_chunks c
                 JOIN rag_documents d ON d.id = c.document_id
                 WHERE c.project_id = ?1 AND d.status = 'ready'
                 ORDER BY c.document_id ASC, c.child_index ASC",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let children = ch_stmt
            .query_map([project_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Vec<u8>>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            })
            .map_err(|e| AppError::Database(e.to_string()))?;

        for ch in children {
            let (cid, pid, did, cidx, excerpt, fts_tok, emb, tok) =
                ch.map_err(|e| AppError::Database(e.to_string()))?;
            hasher.update(cid.as_bytes());
            hasher.update(&emb);
            tx.execute(
                "INSERT INTO rag_child_chunks
                 (id, parent_block_id, document_id, child_index, display_excerpt, fts_tokens, embedding_f16, estimated_tokens)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![cid, pid, did, cidx, excerpt, fts_tok, emb, tok],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "INSERT INTO rag_child_chunks_fts (child_id, fts_tokens) VALUES (?1, ?2)",
                params![cid, fts_tok],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        }

        tx.commit().map_err(|e| AppError::Database(e.to_string()))?;
        Ok(())
    })?;

    let manifest = KbManifest {
        schema_version: CURRENT_KB_SCHEMA_VERSION,
        kb_id: kb_id.trim().to_string(),
        title: title.trim().to_string(),
        version: version.trim().to_string(),
        embedding_model_id: LOCKED_EMBEDDING_MODEL_ID.to_string(),
        embedding_dim: RAG_EMBEDDING_DIM as u32,
        chunker_version: 1,
        doc_count,
        total_estimated_tokens: total_tokens,
        content_sha256: hex::encode(hasher.finalize()),
        ed25519_signature: None,
    };
    let manifest_json =
        serde_json::to_string(&manifest).map_err(|e| AppError::Internal(e.to_string()))?;
    out_conn
        .execute(
            "INSERT OR REPLACE INTO kb_manifest (singleton_id, manifest_json) VALUES (1, ?1)",
            [manifest_json],
        )
        .map_err(|e| AppError::Database(e.to_string()))?;
    out_conn
        .execute_batch("VACUUM;")
        .map_err(|e| AppError::Database(e.to_string()))?;
    drop(out_conn);

    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&tmp_path, dest_path)?;
    Ok(manifest)
}

/// Reads `KbManifest` from a `.loka-kb` file opened strictly read-only.
pub fn read_loka_kb_manifest(path: &Path) -> Result<KbManifest, AppError> {
    let conn = open_readonly_sqlite(path)?;
    let raw: String = conn
        .query_row(
            "SELECT manifest_json FROM kb_manifest WHERE singleton_id = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| AppError::Database(format!("Invalid .loka-kb manifest: {e}")))?;
    serde_json::from_str(&raw)
        .map_err(|e| AppError::Database(format!("Malformed .loka-kb manifest JSON: {e}")))
}

pub fn is_network_or_unc_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with(r"\\") || s.starts_with("//")
}

/// Stages a `.loka-kb` file onto local SSD cache (`cache_dir`) when `force_stage` is true or when
/// `origin_path` resides on a UNC / SMB share (`\\nas\...`). If the remote share is temporarily
/// offline while a cached copy exists on local SSD, seamlessly serves the cached SSD copy.
pub fn stage_loka_kb_to_local_ssd(
    origin_path: &Path,
    cache_dir: &Path,
    force_stage: bool,
) -> Result<(PathBuf, KbManifest), AppError> {
    let should_stage = force_stage || is_network_or_unc_path(origin_path);
    if !should_stage {
        let manifest = read_loka_kb_manifest(origin_path)?;
        return Ok((origin_path.to_path_buf(), manifest));
    }

    fs::create_dir_all(cache_dir)?;
    let stem = origin_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("shared_kb");
    let path_hash = &hex::encode(Sha256::digest(origin_path.to_string_lossy().as_bytes()))[..12];
    let cached_kb = cache_dir.join(format!("{stem}_{path_hash}.loka-kb"));
    let sidecar_path = cache_dir.join(format!("{stem}_{path_hash}.meta.json"));

    match fs::metadata(origin_path) {
        Ok(meta) => {
            let size = meta.len();
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let up_to_date = cached_kb.exists()
                && fs::read_to_string(&sidecar_path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<StagedKbSidecar>(&s).ok())
                    .is_some_and(|sc| sc.origin_size == size && sc.origin_mtime_ms == mtime_ms);

            if !up_to_date {
                let tmp_copy = cache_dir.join(format!("{stem}_{path_hash}.loka-kb.sync.tmp"));
                fs::copy(origin_path, &tmp_copy)?;
                if cached_kb.exists() {
                    let _ = fs::remove_file(&cached_kb);
                }
                fs::rename(&tmp_copy, &cached_kb)?;
                let sc = StagedKbSidecar {
                    origin_path: origin_path.to_string_lossy().into_owned(),
                    origin_size: size,
                    origin_mtime_ms: mtime_ms,
                };
                let _ = fs::write(
                    &sidecar_path,
                    serde_json::to_string(&sc).unwrap_or_default(),
                );
            }
        }
        Err(err) => {
            if !cached_kb.exists() {
                return Err(AppError::Io(format!(
                    "Shared .loka-kb unreachable and no local SSD cache exists ({}): {err}",
                    origin_path.display()
                )));
            }
            tracing::warn!(
                origin = %origin_path.display(),
                cached = %cached_kb.display(),
                "Remote .loka-kb share offline; serving cached local SSD replica"
            );
        }
    }

    let manifest = read_loka_kb_manifest(&cached_kb)?;
    Ok((cached_kb, manifest))
}

pub(super) fn open_readonly_sqlite(path: &Path) -> Result<Connection, AppError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)
        .map_err(|e| AppError::Database(format!("Failed opening read-only .loka-kb: {e}")))?;
    let _ = conn.execute_batch("PRAGMA query_only = ON;");
    Ok(conn)
}
