use std::path::Path;
use std::sync::Arc;

use openloka_core::{
    AppError, BackendKind, HardwareSnapshot, StudioCatalogItem, StudioEngineStatus,
    StudioModelRecord, StudioModelRole,
};

use crate::events::EventSink;
use crate::store::Store;
use crate::studio::catalog::{build_studio_catalog, scan_local_studio_models};
use crate::studio::face_restore::{is_face_restore_installed, resolve_face_restore_dir};
use crate::studio::ocr::{is_ocr_installed, resolve_ocr_dir};
use crate::studio::onnx_runtime::{ensure_onnx_dylib, onnx_dylib_filename, resolve_onnx_dir};
use crate::studio::sdcpp::{
    get_sdcpp_status, import_sdcpp_zip as import_sdcpp_zip_impl, install_sdcpp_release,
    resolve_sdcpp_dir,
};
use crate::studio::upscale::{
    ensure_realesrgan_installed, realesrgan_binary_name, resolve_realesrgan_dir,
};

use super::StudioService;

impl StudioService {
    pub async fn install_tool_runtime(
        &self,
        engine_kind: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        let (job_id, _) = self.register_job().await;
        let res = match engine_kind {
            "realesrgan" => {
                let p = ensure_realesrgan_installed(&resolve_realesrgan_dir(), &job_id, &sink).await?;
                Ok(p.to_string_lossy().into_owned())
            }
            "onnx" => {
                let p = ensure_onnx_dylib(&resolve_onnx_dir(), &job_id, &sink).await?;
                Ok(p.to_string_lossy().into_owned())
            }
            other => Err(AppError::EngineUnsupported(format!(
                "Tool runtime not yet available in Sprint D1: {other}"
            ))),
        };
        self.finish_job(&job_id).await;
        res
    }

    // ── Models, Catalog, sd.cpp Engine & Generation (Sprint D3) ──────────────

    pub fn list_models(
        &self,
        store: &Store,
        role: Option<StudioModelRole>,
    ) -> Result<Vec<StudioModelRecord>, AppError> {
        store.list_studio_models(role)
    }

    pub fn get_catalog(
        &self,
        store: &Store,
        hw: &HardwareSnapshot,
    ) -> Result<Vec<StudioCatalogItem>, AppError> {
        let installed = store.list_studio_models(None)?;
        Ok(build_studio_catalog(hw, &installed))
    }

    pub fn scan_local_models(
        &self,
        store: &Store,
        directory_path: &Path,
    ) -> Result<Vec<StudioModelRecord>, AppError> {
        let found = scan_local_studio_models(directory_path)?;
        for rec in &found {
            store.upsert_studio_model(rec)?;
        }
        Ok(found)
    }

    pub fn delete_model(&self, store: &Store, model_id: &str) -> Result<(), AppError> {
        let deleted_family = store
            .list_studio_models(None)
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .find(|m| m.id == model_id)
                    .map(|m| m.family)
            });
        store.delete_studio_model(model_id)?;
        if let Some(pack) = deleted_family
            .as_deref()
            .and_then(openloka_core::find_recommended_studio_accelerator)
        {
            let remaining = store.list_studio_models(None).unwrap_or_default();
            let still_used = remaining.iter().any(|m| {
                openloka_core::accelerator_pack_matches_family(&pack.target_family, &m.family)
            });
            if !still_used {
                let _ = crate::studio::accelerators::remove_accelerator_pack(
                    &crate::studio::lora::resolve_studio_loras_dir(),
                    &pack.id,
                );
            }
        }
        Ok(())
    }

    pub fn get_sdcpp_engine_status(&self) -> StudioEngineStatus {
        get_sdcpp_status(&resolve_sdcpp_dir())
    }

    pub async fn install_sdcpp_engine(
        &self,
        backend: BackendKind,
        sink: Arc<dyn EventSink>,
    ) -> Result<StudioEngineStatus, AppError> {
        let (job_id, _) = self.register_job().await;
        let res = install_sdcpp_release(&resolve_sdcpp_dir(), backend, &job_id, &sink).await;
        self.finish_job(&job_id).await;
        res
    }

    pub fn import_sdcpp_zip(
        &self,
        zip_path: &Path,
        backend: BackendKind,
    ) -> Result<StudioEngineStatus, AppError> {
        import_sdcpp_zip_impl(&resolve_sdcpp_dir(), zip_path, backend, "offline-import")
    }


    /// Unified status report for all local Studio runtimes (`sd.cpp`, `onnx`, `realesrgan`).
    pub fn list_all_studio_engine_statuses(&self) -> Vec<StudioEngineStatus> {
        let sdcpp = self.get_sdcpp_engine_status();

        let onnx_path = resolve_onnx_dir().join(onnx_dylib_filename());
        let onnx_installed = onnx_path.exists();
        let onnx = StudioEngineStatus {
            kind: "onnx".to_string(),
            installed: onnx_installed,
            version: onnx_installed.then(|| "DirectML".to_string()),
            backend: onnx_installed.then_some(if cfg!(windows) {
                BackendKind::Vulkan
            } else {
                BackendKind::Cpu
            }),
            binary_path: onnx_installed.then(|| onnx_path.to_string_lossy().into_owned()),
        };

        let esr_path = resolve_realesrgan_dir().join(realesrgan_binary_name());
        let esr_installed = esr_path.exists();
        let realesrgan = StudioEngineStatus {
            kind: "realesrgan".to_string(),
            installed: esr_installed,
            version: esr_installed.then(|| "ncnn-vulkan".to_string()),
            backend: esr_installed.then_some(BackendKind::Vulkan),
            binary_path: esr_installed.then(|| esr_path.to_string_lossy().into_owned()),
        };

        let onnx_dir = resolve_onnx_dir();
        let ocr_installed = onnx_installed && is_ocr_installed(&onnx_dir);
        let ocr = StudioEngineStatus {
            kind: "ocr".to_string(),
            installed: ocr_installed,
            version: ocr_installed.then(|| "PP-OCRv4".to_string()),
            backend: ocr_installed.then_some(if cfg!(windows) {
                BackendKind::Vulkan
            } else {
                BackendKind::Cpu
            }),
            binary_path: ocr_installed
                .then(|| resolve_ocr_dir(&onnx_dir).to_string_lossy().into_owned()),
        };

        let face_installed = onnx_installed && is_face_restore_installed(&onnx_dir);
        let face_restore = StudioEngineStatus {
            kind: "face_restore".to_string(),
            installed: face_installed,
            version: face_installed.then(|| "GFPGAN v1.4".to_string()),
            backend: face_installed.then_some(if cfg!(windows) {
                BackendKind::Vulkan
            } else {
                BackendKind::Cpu
            }),
            binary_path: face_installed
                .then(|| resolve_face_restore_dir(&onnx_dir).to_string_lossy().into_owned()),
        };

        vec![sdcpp, onnx, realesrgan, ocr, face_restore]
    }
}
