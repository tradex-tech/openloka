use std::fs;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::hardware::current_timestamp_ms;
use crate::store::{resolve_slot_cache_dir, Store};

/// Default disk budget for persisted KV cache slot snapshots (8 GiB).
pub const DEFAULT_KV_POOL_MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const RESTORE_TIMEOUT: Duration = Duration::from_millis(1500);
const SAVE_TIMEOUT: Duration = Duration::from_millis(2000);

/// Computes a short deterministic SHA-256 hex digest of the static prompt prefix
/// (system prompt + canonically sorted MCP tool schemas).
pub fn compute_prefix_hash(system_prompt: Option<&str>, tools_json: Option<&str>) -> String {
    let mut hasher = Sha256::new();
    if let Some(sys) = system_prompt {
        hasher.update(sys.as_bytes());
    }
    hasher.update(b"\0TOOLS\0");
    if let Some(tools) = tools_json {
        hasher.update(tools.as_bytes());
    }
    let full = hex::encode(hasher.finalize());
    full[..16].to_string()
}

/// Returns a deterministic safe filename for a `(conversation_id, model_id)` KV snapshot.
pub fn slot_filename_for(conversation_id: &str, model_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(conversation_id.as_bytes());
    hasher.update(b"|");
    hasher.update(model_id.as_bytes());
    let full = hex::encode(hasher.finalize());
    format!("kv_{}.bin", &full[..20])
}

/// Thin SQLite LRU index wrapping `llama-server`'s native `/slots/0?action=save|restore`
/// endpoints so switching back to earlier conversations skips full prompt prefill.
pub struct KvCachePool;

impl KvCachePool {
    /// Returns `(entry_count, total_size_bytes)` across persisted KV prefix snapshots.
    pub fn stats(store: &Store) -> (u32, u64) {
        store
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM kv_slot_entries",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?.max(0) as u32,
                            row.get::<_, i64>(1)?.max(0) as u64,
                        ))
                    },
                )
                .map_err(|e| openloka_core::AppError::Database(e.to_string()))
            })
            .unwrap_or((0, 0))
    }

    /// Attempts to restore slot 0 KV state if `prefix_hash` matches and the file exists.
    pub async fn try_restore(
        store: &Store,
        client: &reqwest::Client,
        base_url: &str,
        conversation_id: &str,
        model_id: &str,
        prefix_hash: &str,
    ) -> bool {
        let entry: Option<(String, String)> = store
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT slot_filename, prefix_hash FROM kv_slot_entries
                     WHERE conversation_id = ?1 AND model_id = ?2",
                    params![conversation_id, model_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|e| openloka_core::AppError::Database(e.to_string()))
            })
            .ok()
            .flatten();

        let Some((filename, saved_hash)) = entry else {
            return false;
        };
        if saved_hash != prefix_hash {
            return false;
        }
        let slot_path = resolve_slot_cache_dir().join(&filename);
        if !slot_path.exists() {
            return false;
        }

        let url = format!("{base_url}/slots/0?action=restore");
        let resp = client
            .post(&url)
            .timeout(RESTORE_TIMEOUT)
            .json(&json!({ "filename": filename }))
            .send()
            .await;
        if matches!(resp, Ok(ref r) if r.status().is_success()) {
            let now = current_timestamp_ms();
            let _ = store.with_conn(|conn| {
                conn.execute(
                    "UPDATE kv_slot_entries SET last_used_at = ?3
                     WHERE conversation_id = ?1 AND model_id = ?2",
                    params![conversation_id, model_id, now],
                )
                .map_err(|e| openloka_core::AppError::Database(e.to_string()))
            });
            tracing::debug!(conversation_id, model_id, "Restored KV slot snapshot");
            return true;
        }
        false
    }

    /// Saves slot 0 KV state to disk, updates the LRU index, and prunes oldest snapshots
    /// whenever total disk usage exceeds `max_bytes`.
    pub async fn try_save(
        store: &Store,
        client: &reqwest::Client,
        base_url: &str,
        conversation_id: &str,
        model_id: &str,
        prefix_hash: &str,
        max_bytes: u64,
    ) -> bool {
        let slot_dir = resolve_slot_cache_dir();
        if fs::create_dir_all(&slot_dir).is_err() {
            return false;
        }
        let filename = slot_filename_for(conversation_id, model_id);
        let url = format!("{base_url}/slots/0?action=save");
        let resp = client
            .post(&url)
            .timeout(SAVE_TIMEOUT)
            .json(&json!({ "filename": filename }))
            .send()
            .await;
        if !matches!(resp, Ok(ref r) if r.status().is_success()) {
            return false;
        }

        let size_bytes = fs::metadata(slot_dir.join(&filename))
            .map(|m| m.len())
            .unwrap_or(0);
        let now = current_timestamp_ms();
        let _ = store.with_conn(|conn| {
            conn.execute(
                "INSERT INTO kv_slot_entries
                 (conversation_id, model_id, slot_filename, prefix_hash, size_bytes, last_used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(conversation_id, model_id) DO UPDATE SET
                   slot_filename = excluded.slot_filename,
                   prefix_hash   = excluded.prefix_hash,
                   size_bytes    = excluded.size_bytes,
                   last_used_at  = excluded.last_used_at",
                params![
                    conversation_id,
                    model_id,
                    filename,
                    prefix_hash,
                    size_bytes as i64,
                    now
                ],
            )
            .map_err(|e| openloka_core::AppError::Database(e.to_string()))
        });
        let _ = Self::enforce_lru_budget(store, &slot_dir, max_bytes);
        true
    }

    /// Removes oldest LRU slot files and DB rows until total size fits within `max_bytes`.
    pub fn enforce_lru_budget(store: &Store, slot_dir: &Path, max_bytes: u64) -> usize {
        let rows: Vec<(String, String, String, u64)> = store
            .with_conn(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT conversation_id, model_id, slot_filename, size_bytes
                         FROM kv_slot_entries ORDER BY last_used_at ASC",
                    )
                    .map_err(|e| openloka_core::AppError::Database(e.to_string()))?;
                let iter = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get::<_, i64>(3)?.max(0) as u64,
                        ))
                    })
                    .map_err(|e| openloka_core::AppError::Database(e.to_string()))?;
                Ok(iter.filter_map(|r| r.ok()).collect())
            })
            .unwrap_or_default();

        let mut total: u64 = rows.iter().map(|r| r.3).sum();
        let mut evicted = 0usize;
        for (conv_id, model_id, filename, size) in rows {
            if total <= max_bytes {
                break;
            }
            let _ = fs::remove_file(slot_dir.join(&filename));
            let _ = store.with_conn(|conn| {
                conn.execute(
                    "DELETE FROM kv_slot_entries WHERE conversation_id = ?1 AND model_id = ?2",
                    params![conv_id, model_id],
                )
                .map_err(|e| openloka_core::AppError::Database(e.to_string()))
            });
            total = total.saturating_sub(size);
            evicted += 1;
        }
        evicted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn hashes_prefix_and_slot_filename_deterministically() {
        let h1 = compute_prefix_hash(Some("sys"), Some("[a,b]"));
        let h2 = compute_prefix_hash(Some("sys"), Some("[a,b]"));
        let h3 = compute_prefix_hash(Some("sys2"), Some("[a,b]"));
        assert_eq!(h1.len(), 16);
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);

        let fn1 = slot_filename_for("c1", "m1");
        assert!(fn1.starts_with("kv_") && fn1.ends_with(".bin"));
        assert_eq!(fn1, slot_filename_for("c1", "m1"));
        assert_ne!(fn1, slot_filename_for("c2", "m1"));
    }

    #[test]
    fn enforce_lru_budget_prunes_oldest_files_and_rows() {
        let store = Store::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("openloka_kv_pool_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();

        for (i, conv) in ["old", "mid", "new"].iter().enumerate() {
            let fname = format!("kv_{conv}.bin");
            fs::write(dir.join(&fname), vec![0u8; 100]).unwrap();
            store
                .with_conn(|conn| {
                    conn.execute(
                        "INSERT INTO kv_slot_entries
                         (conversation_id, model_id, slot_filename, prefix_hash, size_bytes, last_used_at)
                         VALUES (?1, 'm1', ?2, 'abc', 100, ?3)",
                        params![conv, fname, (i as i64) + 1],
                    )
                    .map_err(|e| openloka_core::AppError::Database(e.to_string()))
                })
                .unwrap();
        }

        let evicted = KvCachePool::enforce_lru_budget(&store, &dir, 200);
        assert_eq!(evicted, 1);
        assert!(!dir.join("kv_old.bin").exists());
        assert!(dir.join("kv_mid.bin").exists());
        assert!(dir.join("kv_new.bin").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
