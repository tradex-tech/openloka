pub mod edit_tools;
pub mod face_restore;
pub mod id_photo;
pub mod ocr;

use std::future::Future;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use image::{ImageReader, RgbaImage};
use openloom_core::{
    AppError, StudioAsset, StudioEditRequest, StudioGenerateRequest, StudioGenerateVideoRequest,
    StudioPromptMode,
};
use serde_json::json;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::store::Store;
use crate::studio::edit::run_edit_image;
use crate::studio::generate::run_generate_image;
use crate::studio::prompt_enhance::enhance_studio_prompt;
use crate::studio::video::{extract_video_frame_asset, run_generate_video};

use super::StudioService;

/// Loads an image file from disk and decodes it to RGBA8.
pub(super) fn load_asset_rgba(path: &Path) -> Result<RgbaImage, AppError> {
    ImageReader::open(path)
        .map_err(|e| AppError::Io(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))
        .map(|img| img.to_rgba8())
}

/// Shared async job runner for single-asset Studio tools (handles registration,
/// cancellation flag, spawn, cleanup, and `studio://assets-updated` / `studio://job-done` / `job-error`).
pub(super) async fn spawn_single_asset_job<F, Fut>(
    svc: &StudioService,
    sink: Arc<dyn EventSink>,
    task: F,
) -> String
where
    F: FnOnce(StudioService, String, Arc<AtomicBool>, Arc<dyn EventSink>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<StudioAsset, AppError>> + Send + 'static,
{
    let (job_id, cancel) = svc.register_job().await;
    let svc_clone = svc.clone();
    let jid = job_id.clone();

    tokio::spawn(async move {
        let result = task(svc_clone.clone(), jid.clone(), cancel, Arc::clone(&sink)).await;
        svc_clone.finish_job(&jid).await;
        emit_job_outcome(&sink, &jid, result);
    });

    job_id
}

pub(super) fn emit_job_outcome(
    sink: &Arc<dyn EventSink>,
    job_id: &str,
    result: Result<StudioAsset, AppError>,
) {
    match result {
        Ok(asset) => {
            sink.emit_json(
                "studio://assets-updated",
                json!({
                    "collectionId": asset.collection_id,
                    "rootAssetId": asset.root_asset_id,
                }),
            );
            sink.emit_json(
                "studio://job-done",
                json!({ "jobId": job_id, "assets": [asset] }),
            );
        }
        Err(err) => {
            sink.emit_json(
                "studio://job-error",
                json!({ "jobId": job_id, "error": err.to_payload() }),
            );
        }
    }
}

impl StudioService {
    pub async fn enhance_prompt(
        &self,
        store: &Store,
        runtime: &RuntimeController,
        raw_prompt: &str,
        mode: StudioPromptMode,
        target_family: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        enhance_studio_prompt(store, runtime, raw_prompt, mode, target_family, sink).await
    }

    pub async fn start_generate_image(
        &self,
        store: Store,
        runtime: RuntimeController,
        req: StudioGenerateRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let res = run_generate_image(&svc, &store, &runtime, &req, &cancel, &jid, &sink).await;
            svc.finish_job(&jid).await;
            match res {
                Ok(assets) => {
                    if let Some(first) = assets.first() {
                        sink.emit_json(
                            "studio://assets-updated",
                            json!({
                                "collectionId": first.collection_id,
                                "rootAssetId": first.root_asset_id,
                            }),
                        );
                    }
                    sink.emit_json("studio://job-done", json!({ "jobId": jid, "assets": assets }));
                }
                Err(err) => {
                    sink.emit_json(
                        "studio://job-error",
                        json!({ "jobId": jid, "error": err.to_payload() }),
                    );
                }
            }
        });

        job_id
    }

    pub async fn start_edit_image(
        &self,
        store: Store,
        runtime: RuntimeController,
        req: StudioEditRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        spawn_single_asset_job(self, sink, move |svc, jid, cancel, s| async move {
            run_edit_image(&svc, &store, &runtime, &req, &cancel, &jid, &s).await
        })
        .await
    }

    pub async fn start_generate_video(
        &self,
        store: Store,
        runtime: RuntimeController,
        req: StudioGenerateVideoRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        spawn_single_asset_job(self, sink, move |svc, jid, cancel, s| async move {
            run_generate_video(&svc, &store, &runtime, &req, &cancel, &jid, &s).await
        })
        .await
    }

    pub fn extract_video_frame(
        &self,
        store: &Store,
        video_asset_id: &str,
        png_base64: &str,
        timestamp_ms: i64,
        sink: &Arc<dyn EventSink>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let asset = extract_video_frame_asset(store, &root, video_asset_id, png_base64, timestamp_ms)?;
        sink.emit_json(
            "studio://assets-updated",
            json!({
                "collectionId": asset.collection_id,
                "rootAssetId": asset.root_asset_id,
            }),
        );
        Ok(asset)
    }
}
