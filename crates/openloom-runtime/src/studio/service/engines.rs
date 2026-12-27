use std::path::Path;
use std::sync::Arc;

use openloom_core::{
    AppError, BackendKind, HardwareSnapshot, StudioCatalogItem, StudioEngineStatus,
    StudioModelRecord, StudioModelRole,
};

use crate::events::EventSink;
use crate::store::Store;
use crate::studio::catalog::{build_studio_catalog, scan_local_studio_models};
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
        store.delete_studio_model(model_id)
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

        vec![sdcpp, onnx, realesrgan]
    }
}
