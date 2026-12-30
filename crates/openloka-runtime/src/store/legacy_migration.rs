use std::fs;
use std::path::{Path, PathBuf};

use openloka_core::AppError;
use rusqlite::Connection;

use crate::store::Store;

fn resolve_legacy_and_current_dirs() -> Option<(PathBuf, PathBuf)> {
    #[cfg(windows)]
    {
        let base = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?);
        Some((base.join("OpenLoom"), base.join("OpenLoka")))
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            let base = PathBuf::from(xdg);
            return Some((base.join("openloom"), base.join("openloka")));
        }
        if let Ok(home) = std::env::var("HOME") {
            let base = PathBuf::from(home).join(".local").join("share");
            return Some((base.join("openloom"), base.join("openloka")));
        }
        None
    }
}

/// Invoked once at desktop startup (`src-tauri` `run()`, strictly before `init_logging()`)
/// to migrate an existing `%LOCALAPPDATA%\OpenLoom` installation into `%LOCALAPPDATA%\OpenLoka`
/// in `O(1)` time without re-downloading models, engines, or losing chat/studio history.
///
/// Automatically skipped whenever `BrandManifest.enable_legacy_openloom_migration == false`
/// (all OEM / white-label builds), preventing OEM installers from touching personal OpenLoom data.
pub fn migrate_legacy_openloom_data_on_startup() {
    if !crate::paths::AppPaths::global()
        .brand()
        .enable_legacy_openloom_migration
    {
        return;
    }
    let Some((legacy_dir, new_dir)) = resolve_legacy_and_current_dirs() else {
        return;
    };
    if let Err(err) = migrate_app_dir_paths(&legacy_dir, &new_dir) {
        eprintln!(
            "Warning: legacy OpenLoom -> OpenLoka directory migration skipped: {err}"
        );
    }
}

/// Migrates `legacy_dir` into `new_dir`, renames `openloom.db*` -> `openloka.db*`,
/// and idempotently rewrites legacy `OpenLoom` path prefixes in on-disk JSON manifests
/// (such as `engines/engines.json`).
pub fn migrate_app_dir_paths(legacy_dir: &Path, new_dir: &Path) -> Result<bool, AppError> {
    if !legacy_dir.exists() {
        if new_dir.exists() {
            rename_legacy_db_files(new_dir);
            rewrite_legacy_disk_manifests(legacy_dir, new_dir);
        }
        return Ok(false);
    }

    if !new_dir.exists() {
        if let Some(parent) = new_dir.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(legacy_dir, new_dir)?;
        rename_legacy_db_files(new_dir);
        rewrite_legacy_disk_manifests(legacy_dir, new_dir);
        return Ok(true);
    }

    // Merge path if `new_dir` was partially created while `openloka.db` has not been initialized yet.
    if !new_dir.join("openloka.db").exists() {
        move_dir_contents_non_destructive(legacy_dir, new_dir)?;
        rename_legacy_db_files(new_dir);
        rewrite_legacy_disk_manifests(legacy_dir, new_dir);
        let _ = fs::remove_dir(legacy_dir);
        return Ok(true);
    }

    rewrite_legacy_disk_manifests(legacy_dir, new_dir);
    Ok(false)
}

fn rewrite_legacy_disk_manifests(legacy_dir: &Path, new_dir: &Path) {
    let old_native = legacy_dir.to_string_lossy().to_string();
    let new_native = new_dir.to_string_lossy().to_string();
    if old_native == new_native || old_native.is_empty() {
        return;
    }
    let old_slash = old_native.replace('\\', "/");
    let new_slash = new_native.replace('\\', "/");
    let old_json = old_native.replace('\\', "\\\\");
    let new_json = new_native.replace('\\', "\\\\");

    let engines_manifest = new_dir.join("engines").join("engines.json");
    if let Ok(raw) = fs::read_to_string(&engines_manifest) {
        let rewritten = raw
            .replace(&old_json, &new_json)
            .replace(&old_slash, &new_slash)
            .replace(&old_native, &new_native);
        if rewritten != raw {
            let tmp = new_dir.join("engines").join("engines.json.mig.tmp");
            if fs::write(&tmp, rewritten.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &engines_manifest);
            }
        }
    }

    let rankings_cache = new_dir.join("rankings_cache.json");
    if let Ok(raw) = fs::read_to_string(&rankings_cache) {
        if raw.contains("OpenLoom") {
            let _ = fs::remove_file(&rankings_cache);
        }
    }
}

fn rename_legacy_db_files(app_dir: &Path) {
    let target_db = app_dir.join("openloka.db");
    if target_db.exists() {
        return;
    }
    for suffix in ["", "-wal", "-shm"] {
        let old_f = app_dir.join(format!("openloom.db{suffix}"));
        let new_f = app_dir.join(format!("openloka.db{suffix}"));
        if old_f.exists() && !new_f.exists() {
            let _ = fs::rename(&old_f, &new_f);
        }
    }
}

fn move_dir_contents_non_destructive(src: &Path, dst: &Path) -> Result<(), AppError> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if !dst_path.exists() {
            fs::rename(&src_path, &dst_path)?;
        } else if src_path.is_dir() && dst_path.is_dir() {
            move_dir_contents_non_destructive(&src_path, &dst_path)?;
            let _ = fs::remove_dir(&src_path);
        }
    }
    Ok(())
}

/// Idempotently rewrites stored `...\OpenLoom\...` path prefixes inside `openloka.db` to `new_dir`.
pub(super) fn rewrite_legacy_paths_for_opened_db(
    store: &Store,
    db_path: &Path,
) -> Result<(), AppError> {
    if db_path.file_name().and_then(|s| s.to_str()) != Some("openloka.db") {
        return Ok(());
    }
    let Some(new_dir) = db_path.parent() else {
        return Ok(());
    };
    let Some(base_parent) = new_dir.parent() else {
        return Ok(());
    };
    let legacy_dir_cap = base_parent.join("OpenLoom");
    store.with_conn(|conn| rewrite_legacy_db_paths(conn, &legacy_dir_cap, new_dir))?;
    let legacy_dir_low = base_parent.join("openloom");
    if legacy_dir_low != legacy_dir_cap {
        store.with_conn(|conn| rewrite_legacy_db_paths(conn, &legacy_dir_low, new_dir))?;
    }
    Ok(())
}

pub fn rewrite_legacy_db_paths(
    conn: &Connection,
    legacy_dir: &Path,
    new_dir: &Path,
) -> Result<usize, AppError> {
    let old_native = legacy_dir.to_string_lossy().to_string();
    let new_native = new_dir.to_string_lossy().to_string();
    if old_native == new_native || old_native.is_empty() {
        return Ok(0);
    }

    let old_slash = old_native.replace('\\', "/");
    let new_slash = new_native.replace('\\', "/");
    let old_json = old_native.replace('\\', "\\\\");
    let new_json = new_native.replace('\\', "\\\\");

    let table_cols: &[(&str, &str, bool)] = &[
        ("engines", "binary_path", false),
        ("models", "path", false),
        ("models", "metadata_json", true),
        ("model_directories", "path", false),
        ("studio_models", "primary_path", false),
        ("studio_models", "components_json", true),
        ("studio_assets", "file_path", false),
        ("studio_assets", "thumb_path", false),
        ("rag_documents", "source_path", false),
        ("settings", "value_json", true),
    ];

    let mut updated = 0usize;
    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|e| AppError::Database(e.to_string()))?;

    let res = (|| -> Result<(), rusqlite::Error> {
        for &(table, col, is_json) in table_cols {
            if is_json {
                let sql = format!(
                    "UPDATE {table} SET {col} = REPLACE(REPLACE({col}, ?1, ?2), ?3, ?4)
                     WHERE {col} IS NOT NULL AND (INSTR({col}, ?1) > 0 OR INSTR({col}, ?3) > 0)"
                );
                updated += conn.execute(&sql, rusqlite::params![old_json, new_json, old_slash, new_slash])?;
            } else {
                let sql = format!(
                    "UPDATE {table} SET {col} = REPLACE(REPLACE({col}, ?1, ?2), ?3, ?4)
                     WHERE {col} IS NOT NULL AND (INSTR({col}, ?1) > 0 OR INSTR({col}, ?3) > 0)"
                );
                updated += conn.execute(
                    &sql,
                    rusqlite::params![old_native, new_native, old_slash, new_slash],
                )?;
            }
        }
        Ok(())
    })();

    match res {
        Ok(()) => {
            conn.execute_batch("COMMIT;")
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(updated)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK;");
            Err(AppError::Database(e.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric::ScopedTempDir;
    use openloka_core::{BackendKind, EngineKind, EngineRecord};

    #[test]
    fn migrates_legacy_openloom_directory_and_rewrites_all_sqlite_paths() {
        let tmp = ScopedTempDir::create(&std::env::temp_dir(), "openloka_mig_test").unwrap();
        let legacy_dir = tmp.path().join("OpenLoom");
        let new_dir = tmp.path().join("OpenLoka");
        fs::create_dir_all(legacy_dir.join("engines")).unwrap();

        let old_db = legacy_dir.join("openloom.db");
        let s_old = Store::open(&old_db).unwrap();
        let old_bin = legacy_dir.join("engines").join("llama-server.exe");
        fs::write(&old_bin, b"stub").unwrap();
        let rec = EngineRecord {
            id: "eng-1".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b13733".to_string(),
            backend: BackendKind::Vulkan,
            binary_path: old_bin.to_string_lossy().to_string(),
            installed_at_ms: 1,
            is_active: true,
            sha256: None,
        };
        s_old.upsert_engine(&rec).unwrap();
        fs::write(
            legacy_dir.join("engines").join("engines.json"),
            serde_json::to_string_pretty(&vec![&rec]).unwrap(),
        )
        .unwrap();
        s_old
            .set_setting(
                "managed_models_dir",
                &serde_json::json!(legacy_dir.join("models").to_string_lossy().to_string()),
            )
            .unwrap();
        drop(s_old);

        let migrated = migrate_app_dir_paths(&legacy_dir, &new_dir).unwrap();
        assert!(migrated);
        assert!(!legacy_dir.exists());
        assert!(new_dir.join("openloka.db").exists());
        assert!(new_dir.join("engines").join("llama-server.exe").exists());

        let expected_bin = new_dir
            .join("engines")
            .join("llama-server.exe")
            .to_string_lossy()
            .to_string();
        let disk_engines = crate::engine::manager::EngineManager::with_root(new_dir.join("engines"))
            .list_engines()
            .unwrap();
        assert_eq!(disk_engines[0].binary_path, expected_bin);

        let s_new = Store::open(&new_dir.join("openloka.db")).unwrap();
        for d in &disk_engines {
            s_new.upsert_engine(d).unwrap();
        }
        let engines = s_new.list_engines().unwrap();
        assert_eq!(engines[0].binary_path, expected_bin);
        assert_eq!(
            s_new.get_managed_models_dir().unwrap(),
            new_dir.join("models")
        );
    }
}
