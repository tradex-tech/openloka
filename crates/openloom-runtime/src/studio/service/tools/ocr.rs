use std::path::Path;
use std::sync::Arc;

use openloom_core::{AppError, OcrResult};

use crate::events::EventSink;
use crate::store::Store;
use crate::studio::ocr::run_ocr as run_ocr_impl;
use crate::studio::onnx_runtime::resolve_onnx_dir;

use super::super::StudioService;
use super::load_asset_rgba;

impl StudioService {
    /// Runs 100% offline PP-OCRv4 text extraction on `asset_id`.
    /// Lightweight ONNX (~15.6 MB): never unloads resident LLM or `sd-server`.
    pub async fn run_ocr(
        &self,
        store: &Store,
        asset_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<OcrResult, AppError> {
        let (job_id, _) = self.register_job().await;
        let mirror = self.default_mirror(store);
        let token = self.hf_token(store);
        let asset = store.get_studio_asset(asset_id)?;
        let src = load_asset_rgba(Path::new(&asset.file_path))?;
        let onnx_dir = resolve_onnx_dir();
        let res = run_ocr_impl(&onnx_dir, &src, mirror, token.as_deref(), &job_id, &sink).await;
        self.finish_job(&job_id).await;
        res
    }
}
