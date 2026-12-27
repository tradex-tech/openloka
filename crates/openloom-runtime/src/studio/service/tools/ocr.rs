use std::path::Path;
use std::sync::Arc;

use openloom_core::{AppError, OcrResult};

use crate::events::EventSink;
use crate::fabric::source_fingerprint;
use crate::store::Store;
use crate::studio::ocr::run_ocr as run_ocr_impl;
use crate::studio::onnx_runtime::resolve_onnx_dir;

use super::super::StudioService;
use super::load_asset_rgba;

const OCR_CACHE_OP: &str = "ppocr_v4";

impl StudioService {
    /// Runs 100% offline PP-OCRv4 text extraction on `asset_id`.
    /// Reuses cached results for unchanged source images via `DerivedArtifactCache`.
    /// Lightweight ONNX (~15.6 MB): never unloads resident LLM or `sd-server`.
    pub async fn run_ocr(
        &self,
        store: &Store,
        asset_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<OcrResult, AppError> {
        let asset = store.get_studio_asset(asset_id)?;
        let asset_path = Path::new(&asset.file_path);
        let fingerprint = source_fingerprint(asset_path);
        if let Some(ref fp) = fingerprint {
            if let Some(cached_json) = self.artifact_cache.get_json(fp, OCR_CACHE_OP) {
                if let Ok(parsed) = serde_json::from_str::<OcrResult>(&cached_json) {
                    return Ok(parsed);
                }
            }
        }

        let (job_id, _) = self.register_job().await;
        let mirror = self.default_mirror(store);
        let token = self.hf_token(store);
        let src = load_asset_rgba(asset_path)?;
        let onnx_dir = resolve_onnx_dir();
        let res = run_ocr_impl(&onnx_dir, &src, mirror, token.as_deref(), &job_id, &sink).await;
        if let (Ok(ref ocr_res), Some(ref fp)) = (&res, &fingerprint) {
            if let Ok(json) = serde_json::to_string(ocr_res) {
                self.artifact_cache.put_json(fp.clone(), OCR_CACHE_OP, json);
            }
        }
        self.finish_job(&job_id).await;
        res
    }
}
