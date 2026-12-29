use std::fs;
use std::path::{Path, PathBuf};

use image::ImageReader;
use openloka_core::{AppError, StudioAsset, StudioCollection, StudioMediaType, StudioOperation};
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::studio::StudioAssetFilter;
use crate::store::Store;
use crate::studio::image_ops::encode_image_bytes;
use crate::studio::storage::StudioStorage;

use super::StudioService;

impl StudioService {
    // ── Collections & Physical Folders ───────────────────────────────────────

    pub fn list_collections(&self, store: &Store) -> Result<Vec<StudioCollection>, AppError> {
        store.list_studio_collections()
    }

    pub fn create_collection(&self, store: &Store, name: &str) -> Result<StudioCollection, AppError> {
        let root = self.studio_root(store);
        StudioStorage::ensure_layout(&root)?;
        let folder = StudioStorage::sanitize_folder_name(name);
        fs::create_dir_all(root.join(&folder))?;
        store.create_studio_collection(name, &folder)
    }

    pub fn rename_collection(
        &self,
        store: &Store,
        collection_id: &str,
        new_name: &str,
    ) -> Result<StudioCollection, AppError> {
        let root = self.studio_root(store);
        let existing = store.get_studio_collection(collection_id)?;
        let new_folder = StudioStorage::sanitize_folder_name(new_name);
        if existing.folder_name != new_folder {
            StudioStorage::rename_collection_dir(&root, &existing.folder_name, &new_folder)?;
        }
        match store.rename_studio_collection(collection_id, new_name, &new_folder) {
            Ok(updated) => {
                // Keep stored file paths consistent with renamed physical folder.
                if existing.folder_name != new_folder {
                    let old_prefix = root.join(&existing.folder_name);
                    let new_prefix = root.join(&new_folder);
                    if let Ok(assets) = store.list_studio_assets(&StudioAssetFilter {
                        collection_id: Some(collection_id.to_string()),
                        ..Default::default()
                    }) {
                        for asset in assets {
                            let cur = PathBuf::from(&asset.file_path);
                            if let Ok(rel) = cur.strip_prefix(&old_prefix) {
                                let updated_path = new_prefix.join(rel);
                                let _ = store.move_studio_asset(
                                    &asset.id,
                                    Some(collection_id),
                                    &updated_path.to_string_lossy(),
                                );
                            }
                        }
                    }
                }
                Ok(updated)
            }
            Err(e) => {
                if existing.folder_name != new_folder {
                    let _ = StudioStorage::rename_collection_dir(&root, &new_folder, &existing.folder_name);
                }
                Err(e)
            }
        }
    }

    pub fn delete_collection(
        &self,
        store: &Store,
        collection_id: &str,
        move_to_inbox: bool,
    ) -> Result<(), AppError> {
        let root = self.studio_root(store);
        let col = store.get_studio_collection(collection_id)?;
        if move_to_inbox {
            let assets = store.list_studio_assets(&StudioAssetFilter {
                collection_id: Some(collection_id.to_string()),
                ..Default::default()
            })?;
            for asset in assets {
                let cur = PathBuf::from(&asset.file_path);
                if cur.exists() {
                    if let Ok(dest) = StudioStorage::move_asset_file(&cur, &root, None) {
                        let _ = store.move_studio_asset(&asset.id, None, &dest.to_string_lossy());
                    }
                }
            }
            let dir = root.join(&col.folder_name);
            let _ = fs::remove_dir(&dir); // only removes if empty
        }
        store.delete_studio_collection(collection_id)
    }

    // ── Assets ───────────────────────────────────────────────────────────────

    pub fn list_assets(
        &self,
        store: &Store,
        filter: &StudioAssetFilter,
    ) -> Result<Vec<StudioAsset>, AppError> {
        store.list_studio_assets(filter)
    }

    pub fn get_lineage(&self, store: &Store, root_asset_id: &str) -> Result<Vec<StudioAsset>, AppError> {
        store.get_studio_lineage(root_asset_id)
    }

    pub fn move_asset(
        &self,
        store: &Store,
        asset_id: &str,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let asset = store.get_studio_asset(asset_id)?;
        let target_folder = match collection_id {
            Some(cid) => Some(store.get_studio_collection(cid)?.folder_name),
            None => None,
        };
        let old_path = PathBuf::from(&asset.file_path);
        let new_path = StudioStorage::move_asset_file(&old_path, &root, target_folder.as_deref())?;
        match store.move_studio_asset(asset_id, collection_id, &new_path.to_string_lossy()) {
            Ok(updated) => Ok(updated),
            Err(e) => {
                // Roll back physical move if DB update fails.
                let old_folder = asset
                    .collection_id
                    .as_deref()
                    .and_then(|cid| store.get_studio_collection(cid).ok())
                    .map(|c| c.folder_name);
                let _ = StudioStorage::move_asset_file(&new_path, &root, old_folder.as_deref());
                Err(e)
            }
        }
    }

    pub fn import_image_path(
        &self,
        store: &Store,
        source_path: &Path,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let bytes = fs::read(source_path)?;
        let ext = source_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png");
        let title = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Imported Image");
        let sess_id = store.create_studio_session(title).ok().map(|s| s.id);
        self.save_new_asset_in_session(
            store,
            collection_id,
            sess_id.as_deref(),
            None,
            StudioOperation::Import,
            &bytes,
            ext,
            None,
            None,
            None,
            None,
            "{}",
            None,
        )
    }

    pub fn import_image_bytes(
        &self,
        store: &Store,
        bytes_base64: &str,
        mime_type: Option<&str>,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let folder = collection_id
            .and_then(|cid| store.get_studio_collection(cid).ok())
            .map(|c| c.folder_name);
        let id = Uuid::new_v4().to_string();
        let saved = StudioStorage::import_image_from_base64(
            &root,
            folder.as_deref(),
            &id,
            bytes_base64,
            mime_type,
        )?;
        let sess_id = store
            .create_studio_session("Imported Image")
            .ok()
            .map(|s| s.id);
        let asset = StudioAsset {
            id: id.clone(),
            collection_id: collection_id.map(str::to_string),
            session_id: sess_id.clone(),
            media_type: StudioMediaType::Image,
            root_asset_id: id,
            parent_asset_id: None,
            version_index: 1,
            operation: StudioOperation::Import,
            file_path: saved.file_path.to_string_lossy().into_owned(),
            thumb_path: Some(saved.thumb_path.to_string_lossy().into_owned()),
            mime_type: saved.mime_type,
            width: saved.width,
            height: saved.height,
            duration_ms: None,
            file_size_bytes: saved.file_size_bytes,
            model_id: None,
            prompt: None,
            enhanced_prompt: None,
            negative_prompt: None,
            params_json: "{}".to_string(),
            elapsed_ms: None,
            is_favorite: false,
            tags: vec![],
            created_at_ms: current_timestamp_ms(),
        };
        store.insert_studio_asset(&asset)?;
        if let Some(sid) = sess_id.as_deref() {
            let _ = store.touch_studio_session(sid, None);
        }
        Ok(asset)
    }

    pub fn export_asset(
        &self,
        store: &Store,
        asset_id: &str,
        target_path: &Path,
        format: Option<&str>,
        quality: Option<u8>,
    ) -> Result<(), AppError> {
        let asset = store.get_studio_asset(asset_id)?;
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if asset.media_type == openloka_core::StudioMediaType::Video {
            fs::copy(&asset.file_path, target_path)?;
            return Ok(());
        }
        let fmt = format
            .or_else(|| target_path.extension().and_then(|s| s.to_str()))
            .unwrap_or("png")
            .to_ascii_lowercase();
        let img = ImageReader::open(&asset.file_path)
            .map_err(|e| AppError::Io(e.to_string()))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .decode()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .to_rgba8();
        let (bytes, _) = encode_image_bytes(&img, &fmt, quality.unwrap_or(92).clamp(1, 100))?;
        fs::write(target_path, bytes)?;
        Ok(())
    }

    pub fn delete_asset(
        &self,
        store: &Store,
        asset_id: &str,
        delete_file: bool,
    ) -> Result<(), AppError> {
        let asset = store.get_studio_asset(asset_id)?;
        store.delete_studio_asset(asset_id)?;
        if delete_file {
            let _ = fs::remove_file(&asset.file_path);
            if let Some(tp) = asset.thumb_path {
                let _ = fs::remove_file(tp);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_new_asset(
        &self,
        store: &Store,
        collection_id: Option<&str>,
        parent: Option<&StudioAsset>,
        operation: StudioOperation,
        bytes: &[u8],
        ext: &str,
        model_id: Option<String>,
        prompt: Option<String>,
        enhanced_prompt: Option<String>,
        negative_prompt: Option<String>,
        params_json: &str,
        elapsed_ms: Option<i64>,
    ) -> Result<StudioAsset, AppError> {
        self.save_new_asset_in_session(
            store,
            collection_id,
            parent.and_then(|p| p.session_id.as_deref()),
            parent,
            operation,
            bytes,
            ext,
            model_id,
            prompt,
            enhanced_prompt,
            negative_prompt,
            params_json,
            elapsed_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_new_asset_in_session(
        &self,
        store: &Store,
        collection_id: Option<&str>,
        session_id: Option<&str>,
        parent: Option<&StudioAsset>,
        operation: StudioOperation,
        bytes: &[u8],
        ext: &str,
        model_id: Option<String>,
        prompt: Option<String>,
        enhanced_prompt: Option<String>,
        negative_prompt: Option<String>,
        params_json: &str,
        elapsed_ms: Option<i64>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let folder = collection_id
            .and_then(|cid| store.get_studio_collection(cid).ok())
            .map(|c| c.folder_name);
        let id = Uuid::new_v4().to_string();
        let saved =
            StudioStorage::save_image_bytes(&root, folder.as_deref(), &id, operation, bytes, ext)?;

        let (root_asset_id, parent_asset_id, version_index) = match parent {
            Some(p) => (
                p.root_asset_id.clone(),
                Some(p.id.clone()),
                store.next_studio_version_index(&p.root_asset_id)?,
            ),
            None => (id.clone(), None, 1),
        };

        let asset = StudioAsset {
            id,
            collection_id: collection_id.map(str::to_string),
            session_id: session_id.map(str::to_string),
            media_type: StudioMediaType::Image,
            root_asset_id,
            parent_asset_id,
            version_index,
            operation,
            file_path: saved.file_path.to_string_lossy().into_owned(),
            thumb_path: Some(saved.thumb_path.to_string_lossy().into_owned()),
            mime_type: saved.mime_type,
            width: saved.width,
            height: saved.height,
            duration_ms: None,
            file_size_bytes: saved.file_size_bytes,
            model_id,
            prompt,
            enhanced_prompt,
            negative_prompt,
            params_json: params_json.to_string(),
            elapsed_ms,
            is_favorite: false,
            tags: vec![],
            created_at_ms: current_timestamp_ms(),
        };
        store.insert_studio_asset(&asset)?;
        if let Some(sid) = session_id {
            let _ = store.touch_studio_session(sid, asset.prompt.as_deref());
        }
        Ok(asset)
    }

}
