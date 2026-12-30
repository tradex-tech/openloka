use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::{DirectorySourceType, KnowledgeSourceKind, ModelSourceType};
use tracing::{info, warn};

use crate::extensions::{KnowledgeSource, KnowledgeSourceRegistry};
use crate::hub::scanner::scan_custom_directory;
use crate::paths::AppPaths;
use crate::rag::ReadOnlyLokaKbSource;
use crate::store::Store;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedProvisionSummary {
    pub indexed_models: usize,
    pub mounted_knowledge_packs: usize,
}

/// Zero-copy first-launch provisioner for OEM & Enterprise `preloaded_seed_dir` deployments
/// (e.g. `C:\ProgramData\<Brand>\preloaded`).
///
/// Any Windows user account launching the application for the first time gets instant access to:
/// 1. `<seed>/engines/*` (resolved zero-copy via `AppPaths` 2-layer overlay),
/// 2. `<seed>/models/**/*.gguf` (registered as a read-only custom directory and indexed in SQLite),
/// 3. `<seed>/kb/*.loka-kb` (mounted zero-copy as `KnowledgeSourceKind::OemPreloaded`).
pub fn provision_preloaded_seed_assets(
    store: &Store,
    kb_registry: &KnowledgeSourceRegistry,
) -> SeedProvisionSummary {
    let paths = AppPaths::global();
    provision_preloaded_seed_assets_at(
        paths.preloaded_seed_dir(),
        &paths.shared_kb_cache_dir(),
        store,
        kb_registry,
    )
}

pub fn provision_preloaded_seed_assets_at(
    seed_dir: Option<&Path>,
    shared_kb_cache_dir: &Path,
    store: &Store,
    kb_registry: &KnowledgeSourceRegistry,
) -> SeedProvisionSummary {
    let Some(seed) = seed_dir.filter(|p| p.is_dir()) else {
        return SeedProvisionSummary::default();
    };

    let mut summary = SeedProvisionSummary::default();

    // 1. Auto-register and index `<seed>/models` zero-copy without copying multi-GB GGUFs.
    let seed_models_dir = seed.join("models");
    if seed_models_dir.is_dir() {
        let dir_str = seed_models_dir.to_string_lossy().into_owned();
        let norm_target = normalize_dir_key(&dir_str);
        let existing_dir = store
            .list_model_directories()
            .unwrap_or_default()
            .into_iter()
            .find(|d| normalize_dir_key(&d.path) == norm_target);

        let dir_record = existing_dir.or_else(|| {
            store
                .add_model_directory(&dir_str, DirectorySourceType::Custom, true)
                .ok()
        });

        if let Some(dir_rec) = dir_record {
            let already_indexed = store
                .list_models()
                .unwrap_or_default()
                .iter()
                .any(|m| m.directory_id.as_deref() == Some(dir_rec.id.as_str()));
            if !already_indexed {
                let (scanned, _skipped, _errs) = scan_custom_directory(
                    &seed_models_dir,
                    Some(&dir_rec.id),
                    ModelSourceType::Custom,
                );
                if !scanned.is_empty() && store.upsert_scanned_models(&scanned).is_ok() {
                    summary.indexed_models = scanned.len();
                    info!(
                        count = summary.indexed_models,
                        dir = %seed_models_dir.display(),
                        "Zero-copy preloaded seed GGUF models indexed"
                    );
                }
            }
        }
    }

    // 2. Auto-mount `<seed>/kb/*.loka-kb` read-only knowledge bases zero-copy.
    let seed_kb_dir = seed.join("kb");
    if seed_kb_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&seed_kb_dir) {
            let mut kb_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("loka-kb"))
                })
                .collect();
            kb_files.sort();
            for kb_path in kb_files {
                match ReadOnlyLokaKbSource::open_mounted(
                    &kb_path,
                    shared_kb_cache_dir,
                    KnowledgeSourceKind::OemPreloaded,
                    false,
                ) {
                    Ok(source) => {
                        info!(
                            source_id = %source.source_id(),
                            path = %kb_path.display(),
                            "Zero-copy preloaded .loka-kb mounted"
                        );
                        kb_registry.register_shared_source(Arc::new(source));
                        summary.mounted_knowledge_packs += 1;
                    }
                    Err(err) => {
                        warn!(
                            path = %kb_path.display(),
                            error = %err,
                            "Skipping invalid preloaded .loka-kb file"
                        );
                    }
                }
            }
        }
    }

    summary
}

fn normalize_dir_key(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::LocalStoreKnowledgeSource;
    use crate::rag::export_project_to_loka_kb;
    use uuid::Uuid;

    #[test]
    fn provisions_preloaded_seed_models_dir_and_loka_kb_zero_copy() {
        let root = std::env::temp_dir().join(format!("openloka_seed_prov_{}", Uuid::new_v4()));
        let seed_dir = root.join("preloaded");
        let seed_models = seed_dir.join("models");
        let seed_kb = seed_dir.join("kb");
        let cache_dir = root.join("cache");
        fs::create_dir_all(&seed_models).expect("mkdir models");
        fs::create_dir_all(&seed_kb).expect("mkdir kb");

        let db_path = root.join("user").join("openloka.db");
        let store = Store::open(&db_path).expect("open store");
        export_project_to_loka_kb(
            &store,
            "proj_empty",
            "oem-handbook",
            "Apex Preloaded Handbook",
            "2026.12",
            &seed_kb.join("apex-handbook.loka-kb"),
        )
        .expect("export empty seed loka-kb");

        let registry = KnowledgeSourceRegistry::new(
            Arc::new(LocalStoreKnowledgeSource::new(store.clone())),
            Vec::new(),
        );
        let summary =
            provision_preloaded_seed_assets_at(Some(&seed_dir), &cache_dir, &store, &registry);
        assert_eq!(summary.mounted_knowledge_packs, 1);

        let dirs = store.list_model_directories().expect("list model dirs");
        assert_eq!(dirs.len(), 1);
        let descs = registry.descriptors(None, true);
        assert!(descs.iter().any(|d| d.source_id == "oem:oem-handbook"));

        drop(registry);
        drop(store);
        let _ = fs::remove_dir_all(&root);
    }
}
