use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use openloka_core::BrandManifest;

static GLOBAL_APP_PATHS: OnceLock<AppPaths> = OnceLock::new();

/// Single process-wide authority for all filesystem directories and brand-isolated paths.
///
/// Supports a **two-layer overlay** for OEM & Enterprise deployments:
/// - **Writable layer (`user_data_dir`)**: `%LOCALAPPDATA%\<brand.data_dir_name>` on Windows.
///   All SQLite DBs, logs, KV/shader caches, Studio outputs, and user-initiated downloads live here.
/// - **Read-only preloaded seed layer (`preloaded_seed_dir`)**: optional system-wide directory
///   (e.g. `C:\ProgramData\<PartnerAI>\preloaded`) shared zero-copy across all Windows user accounts.
#[derive(Debug, Clone)]
pub struct AppPaths {
    brand: BrandManifest,
    user_data_dir: PathBuf,
    preloaded_seed_dir: Option<PathBuf>,
}

impl AppPaths {
    /// Initializes the global `AppPaths` from a `BrandManifest`.
    /// Must be called once at process startup BEFORE `init_logging()` and `Store::open()`.
    pub fn init_from_brand(brand: &BrandManifest) -> &'static Self {
        let normalized = brand.clone().normalized();
        let paths = Self::from_normalized_brand(normalized);
        let _ = GLOBAL_APP_PATHS.set(paths);
        Self::global()
    }

    /// Returns the active `AppPaths`, lazily defaulting to `BrandManifest::openloka_default()`
    /// when accessed from unit/integration tests that do not invoke `src-tauri` startup.
    pub fn global() -> &'static Self {
        GLOBAL_APP_PATHS.get_or_init(|| Self::from_normalized_brand(BrandManifest::openloka_default()))
    }

    /// Builds an isolated `AppPaths` instance (used directly in unit tests and `init_from_brand`).
    pub fn from_brand_for_dirs(
        brand: BrandManifest,
        user_data_dir: PathBuf,
        preloaded_seed_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            brand: brand.normalized(),
            user_data_dir,
            preloaded_seed_dir,
        }
    }

    fn from_normalized_brand(brand: BrandManifest) -> Self {
        let user_data_dir = resolve_os_user_data_dir(&brand.data_dir_name);
        let preloaded_seed_dir = brand
            .preloaded_seed_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Self {
            brand,
            user_data_dir,
            preloaded_seed_dir,
        }
    }

    pub fn brand(&self) -> &BrandManifest {
        &self.brand
    }

    pub fn user_data_dir(&self) -> &Path {
        &self.user_data_dir
    }

    pub fn preloaded_seed_dir(&self) -> Option<&Path> {
        self.preloaded_seed_dir.as_deref()
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.user_data_dir.join("logs")
    }

    pub fn log_filename(&self) -> String {
        format!("{}.log", self.brand.brand_id)
    }

    pub fn db_path(&self) -> PathBuf {
        // Keep filename `openloka.db` inside `<user_data_dir>` for zero-migration schema consistency;
        // directory isolation (`%LOCALAPPDATA%\<data_dir_name>\openloka.db`) guarantees zero collision.
        self.user_data_dir.join("openloka.db")
    }

    pub fn writable_engines_dir(&self) -> PathBuf {
        self.user_data_dir.join("engines")
    }

    pub fn writable_managed_models_dir(&self) -> PathBuf {
        self.user_data_dir.join("models")
    }

    pub fn studio_root_dir(&self) -> PathBuf {
        self.user_data_dir.join("studio")
    }

    pub fn slot_cache_dir(&self) -> PathBuf {
        self.user_data_dir.join("cache").join("slots")
    }

    pub fn compiled_cache_dir(&self) -> PathBuf {
        self.user_data_dir.join("cache").join("compiled")
    }

    pub fn rankings_cache_path(&self) -> PathBuf {
        self.user_data_dir.join("rankings_cache.json")
    }

    pub fn shared_kb_cache_dir(&self) -> PathBuf {
        self.user_data_dir.join("cache").join("shared_kb")
    }

    /// Resolves a component subdirectory (`rel`, e.g. `"engines/sd.cpp"` or `"models/rag"`):
    /// 1. If the user's writable directory exists and is non-empty, returns it.
    /// 2. Else if `preloaded_seed_dir/<rel>` exists and is non-empty, returns the read-only seed path (`O(1)` zero-copy).
    /// 3. Else returns the user's writable directory (so online downloads write to `%LOCALAPPDATA%`, never read-only `ProgramData`).
    pub fn resolve_overlay_subdir(&self, rel: impl AsRef<Path>) -> PathBuf {
        let rel = rel.as_ref();
        let user_target = self.user_data_dir.join(rel);
        if dir_has_entries(&user_target) {
            return user_target;
        }
        if let Some(seed_root) = &self.preloaded_seed_dir {
            let seed_target = seed_root.join(rel);
            if dir_has_entries(&seed_target) {
                return seed_target;
            }
        }
        user_target
    }

    /// Resolves a component subdirectory by checking for a specific marker file (e.g. `"onnxruntime.dll"`).
    pub fn resolve_overlay_dir_for_file(&self, rel: impl AsRef<Path>, marker_file: &str) -> PathBuf {
        let rel = rel.as_ref();
        let user_target = self.user_data_dir.join(rel);
        if user_target.join(marker_file).exists() {
            return user_target;
        }
        if let Some(seed_root) = &self.preloaded_seed_dir {
            let seed_target = seed_root.join(rel);
            if seed_target.join(marker_file).exists() {
                return seed_target;
            }
        }
        user_target
    }

    /// If `target` points inside the read-only `preloaded_seed_dir`, maps it onto the corresponding
    /// writable `user_data_dir` path so non-admin user downloads never hit `PermissionDenied`.
    pub fn redirect_to_writable_if_seed(&self, target: &Path) -> PathBuf {
        if let Some(seed_root) = &self.preloaded_seed_dir {
            if let Ok(rel) = target.strip_prefix(seed_root) {
                return self.user_data_dir.join(rel);
            }
        }
        target.to_path_buf()
    }
}

fn dir_has_entries(dir: &Path) -> bool {
    fs::read_dir(dir)
        .ok()
        .and_then(|mut it| it.next())
        .is_some()
}

pub fn resolve_os_user_data_dir(data_dir_name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data).join(data_dir_name);
        }
    }
    #[cfg(not(windows))]
    {
        let unix_dir = data_dir_name.to_ascii_lowercase();
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join(&unix_dir);
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(&unix_dir);
        }
    }
    std::env::temp_dir().join(data_dir_name.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_resolves_seed_for_reads_and_redirects_missing_downloads_to_user_dir() {
        let tmp = std::env::temp_dir().join(format!(
            "openloka_paths_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let user_root = tmp.join("user_appdata");
        let seed_root = tmp.join("programdata_preloaded");

        // Preload onnxruntime.dll and RAG models in read-only seed_root, but NOT OCR.
        fs::create_dir_all(seed_root.join("engines").join("onnx")).unwrap();
        fs::write(
            seed_root.join("engines").join("onnx").join("onnxruntime.dll"),
            b"stub",
        )
        .unwrap();
        fs::create_dir_all(seed_root.join("models").join("rag").join("embed")).unwrap();
        fs::write(
            seed_root
                .join("models")
                .join("rag")
                .join("embed")
                .join("model_int8.onnx"),
            b"stub",
        )
        .unwrap();

        let mut oem = BrandManifest::openloka_default();
        oem.brand_id = "partner-ai".to_string();
        oem.data_dir_name = "PartnerAI".to_string();
        let paths = AppPaths::from_brand_for_dirs(oem, user_root.clone(), Some(seed_root.clone()));

        // 1. Preloaded ONNX dylib & RAG models resolve zero-copy from seed_root!
        let onnx_dir = paths.resolve_overlay_dir_for_file("engines/onnx", "onnxruntime.dll");
        assert_eq!(onnx_dir, seed_root.join("engines").join("onnx"));
        let rag_dir = paths.resolve_overlay_subdir("models/rag");
        assert_eq!(rag_dir, seed_root.join("models").join("rag"));

        // 2. Non-preloaded OCR subdir resolves to writable user_root!
        let ocr_dir = paths.resolve_overlay_subdir("engines/onnx/ocr");
        assert_eq!(ocr_dir, user_root.join("engines").join("onnx").join("ocr"));

        // 3. Attempting to download a missing file into `onnx_dir` (e.g. rmbg-1.4.onnx)
        //    cleanly redirects onto writable `user_root` instead of read-only `seed_root`!
        let redirected = paths.redirect_to_writable_if_seed(&onnx_dir.join("rmbg-1.4.onnx"));
        assert_eq!(
            redirected,
            user_root
                .join("engines")
                .join("onnx")
                .join("rmbg-1.4.onnx")
        );

        // 4. Once user installs an updated component in user_root, user_root wins over seed_root.
        fs::create_dir_all(user_root.join("models").join("rag")).unwrap();
        fs::write(user_root.join("models").join("rag").join("override"), b"1").unwrap();
        assert_eq!(
            paths.resolve_overlay_subdir("models/rag"),
            user_root.join("models").join("rag")
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
