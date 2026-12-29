use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

const DEFAULT_MAX_ENTRIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    source_key: String,
    op_key: String,
}

#[derive(Debug, Clone)]
enum CachedEntry {
    File(PathBuf),
    Json(String),
}

struct CacheInner {
    entries: HashMap<CacheKey, CachedEntry>,
    order: VecDeque<CacheKey>,
    max_entries: usize,
}

/// Computes a lightweight `(path, file_size, mtime_nanos)` fingerprint for cache keying.
pub fn source_fingerprint(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(format!("{}|{}|{mtime}", path.to_string_lossy(), meta.len()))
}

/// Thread-safe bounded LRU cache for derived media artifacts and deterministic tool outputs
/// (e.g. OCR text, segmentation masks) keyed by `(source_fingerprint, op_key)`.
pub struct DerivedArtifactCache {
    inner: Mutex<CacheInner>,
}

impl Default for DerivedArtifactCache {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ENTRIES)
    }
}

impl DerivedArtifactCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            inner: Mutex::new(CacheInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                max_entries: max_entries.max(1),
            }),
        }
    }

    pub fn get_file(&self, source_key: &str, op_key: &str) -> Option<PathBuf> {
        let key = CacheKey {
            source_key: source_key.to_string(),
            op_key: op_key.to_string(),
        };
        let mut inner = self.inner.lock().ok()?;
        let path = match inner.entries.get(&key) {
            Some(CachedEntry::File(p)) => p.clone(),
            _ => return None,
        };
        if !path.exists() {
            inner.entries.remove(&key);
            inner.order.retain(|k| k != &key);
            return None;
        }
        touch_lru(&mut inner.order, &key);
        Some(path)
    }

    pub fn put_file(&self, source_key: impl Into<String>, op_key: impl Into<String>, path: PathBuf) {
        self.insert(
            CacheKey {
                source_key: source_key.into(),
                op_key: op_key.into(),
            },
            CachedEntry::File(path),
        );
    }

    pub fn get_json(&self, source_key: &str, op_key: &str) -> Option<String> {
        let key = CacheKey {
            source_key: source_key.to_string(),
            op_key: op_key.to_string(),
        };
        let mut inner = self.inner.lock().ok()?;
        let json = match inner.entries.get(&key) {
            Some(CachedEntry::Json(s)) => s.clone(),
            _ => return None,
        };
        touch_lru(&mut inner.order, &key);
        Some(json)
    }

    pub fn put_json(
        &self,
        source_key: impl Into<String>,
        op_key: impl Into<String>,
        json: String,
    ) {
        self.insert(
            CacheKey {
                source_key: source_key.into(),
                op_key: op_key.into(),
            },
            CachedEntry::Json(json),
        );
    }

    pub fn invalidate_source(&self, source_key: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.entries.retain(|k, _| k.source_key != source_key);
            inner.order.retain(|k| k.source_key != source_key);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.entries.clear();
            inner.order.clear();
        }
    }

    pub fn len(&self) -> usize {
        self.inner.lock().map(|i| i.entries.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn insert(&self, key: CacheKey, value: CachedEntry) {
        if let Ok(mut inner) = self.inner.lock() {
            if inner.entries.contains_key(&key) {
                inner.entries.insert(key.clone(), value);
                touch_lru(&mut inner.order, &key);
                return;
            }
            while inner.entries.len() >= inner.max_entries {
                if let Some(oldest) = inner.order.pop_front() {
                    inner.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            inner.order.push_back(key.clone());
            inner.entries.insert(key, value);
        }
    }
}

fn touch_lru(order: &mut VecDeque<CacheKey>, key: &CacheKey) {
    order.retain(|k| k != key);
    order.push_back(key.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_json_evicts_lru_and_invalidates() {
        let cache = DerivedArtifactCache::new(2);
        cache.put_json("src-a", "ocr", "{\"text\":\"hi\"}".to_string());
        cache.put_json("src-b", "ocr", "{\"text\":\"yo\"}".to_string());
        assert_eq!(cache.len(), 2);

        // Touch src-a so src-b becomes least recently used.
        assert_eq!(
            cache.get_json("src-a", "ocr").as_deref(),
            Some("{\"text\":\"hi\"}")
        );
        cache.put_json("src-c", "ocr", "{\"text\":\"new\"}".to_string());
        assert!(cache.get_json("src-b", "ocr").is_none());
        assert!(cache.get_json("src-a", "ocr").is_some());
        assert!(cache.get_json("src-c", "ocr").is_some());

        cache.invalidate_source("src-a");
        assert!(cache.get_json("src-a", "ocr").is_none());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn evicts_missing_cached_file() {
        let cache = DerivedArtifactCache::new(4);
        let temp_file = std::env::temp_dir().join(format!(
            "openloka_artifact_cache_{}.tmp",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&temp_file, b"mask").unwrap();
        cache.put_file("src-1", "rmbg", temp_file.clone());
        assert_eq!(cache.get_file("src-1", "rmbg"), Some(temp_file.clone()));

        let _ = std::fs::remove_file(&temp_file);
        assert!(cache.get_file("src-1", "rmbg").is_none());
        assert!(cache.is_empty());
    }
}
