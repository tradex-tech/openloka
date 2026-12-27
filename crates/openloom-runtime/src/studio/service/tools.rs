use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use image::ImageReader;
use openloom_core::{
    AppError, QuickEditOps, StudioAsset, StudioEditRequest, StudioGenerateRequest, StudioOperation,
    StudioPromptMode,
};
use serde_json::json;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::store::Store;
use crate::studio::edit::run_edit_image;
use crate::studio::generate::run_generate_image;
use crate::studio::image_ops::{apply_quick_edit, decode_mask_base64, encode_image_bytes};
use crate::studio::onnx_bg::run_remove_background;
use crate::studio::onnx_erase::run_erase_object;
use crate::studio::onnx_runtime::resolve_onnx_dir;
use crate::studio::prompt_enhance::enhance_studio_prompt;
use crate::studio::upscale::{resolve_realesrgan_dir, run_upscale_image, UpscalePreset};

use super::{StudioService, PROGRESS_THROTTLE};

impl StudioService {
    // ── Instant Edit Tools ───────────────────────────────────────────────────

    pub fn run_quick_edit(
        &self,
        store: &Store,
        asset_id: &str,
        ops: &QuickEditOps,
        sink: &Arc<dyn EventSink>,
    ) -> Result<StudioAsset, AppError> {
        let start = Instant::now();
        let parent = store.get_studio_asset(asset_id)?;
        let img = ImageReader::open(&parent.file_path)
            .map_err(|e| AppError::Io(e.to_string()))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .decode()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .to_rgba8();

        let (bytes, ext, _w, _h) = apply_quick_edit(&img, ops)?;
        let params_json = serde_json::to_string(ops).unwrap_or_else(|_| "{}".to_string());
        let asset = self.save_new_asset(
            store,
            parent.collection_id.as_deref(),
            Some(&parent),
            StudioOperation::QuickEdit,
            &bytes,
            &ext,
            None,
            None,
            None,
            None,
            &params_json,
            Some(start.elapsed().as_millis() as i64),
        )?;
        sink.emit_json(
            "studio://assets-updated",
            json!({ "collectionId": asset.collection_id, "rootAssetId": asset.root_asset_id }),
        );
        Ok(asset)
    }

    pub async fn start_remove_background(
        &self,
        store: Store,
        asset_id: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let src = ImageReader::open(&parent.file_path)
                    .map_err(|e| AppError::Io(e.to_string()))?
                    .with_guessed_format()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .decode()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .to_rgba8();
                let mirror = svc.default_mirror(&store);
                let token = svc.hf_token(&store);
                let onnx_dir = resolve_onnx_dir();
                let out_img =
                    run_remove_background(&onnx_dir, &src, mirror, token.as_deref(), &jid, &sink)
                        .await?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Internal("Cancelled".to_string()));
                }
                let (bytes, _) = encode_image_bytes(&out_img, "png", 100)?;
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::BgRemove,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    r#"{"model":"rmbg-1.4"}"#,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    pub async fn start_erase_object(
        &self,
        store: Store,
        asset_id: String,
        mask_base64: String,
        feather_px: Option<u32>,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let src = ImageReader::open(&parent.file_path)
                    .map_err(|e| AppError::Io(e.to_string()))?
                    .with_guessed_format()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .decode()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .to_rgba8();
                let mask = decode_mask_base64(&mask_base64, src.width(), src.height())?;
                let feather = feather_px.unwrap_or_else(|| svc.default_feather_px(&store));
                let mirror = svc.default_mirror(&store);
                let token = svc.hf_token(&store);
                let onnx_dir = resolve_onnx_dir();
                let out_img = run_erase_object(
                    &onnx_dir,
                    &src,
                    &mask,
                    feather,
                    mirror,
                    token.as_deref(),
                    &jid,
                    &sink,
                )
                .await?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Internal("Cancelled".to_string()));
                }
                let (bytes, _) = encode_image_bytes(&out_img, "png", 100)?;
                let params_json = json!({ "model": "lama", "featherPx": feather }).to_string();
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::Erase,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    &params_json,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    pub async fn start_upscale_image(
        &self,
        store: Store,
        asset_id: String,
        scale: u8,
        preset_str: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let preset = UpscalePreset::from_str_lossy(&preset_str);
                let tmp_out = std::env::temp_dir()
                    .join(format!("openloom_upscale_{}.png", Uuid::new_v4().simple()));
                let install_dir = resolve_realesrgan_dir();
                let res = run_upscale_image(
                    &install_dir,
                    Path::new(&parent.file_path),
                    &tmp_out,
                    scale,
                    preset,
                    &cancel,
                    &jid,
                    &sink,
                )
                .await;
                if let Err(e) = res {
                    let _ = fs::remove_file(&tmp_out);
                    return Err(e);
                }
                let bytes = fs::read(&tmp_out)?;
                let _ = fs::remove_file(&tmp_out);
                let params_json =
                    json!({ "scale": scale, "preset": preset.model_name() }).to_string();
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::Upscale,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    &params_json,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    /// Runs a sequential batch job (`bg_remove` or `upscale`) across multiple image files.
    /// Individual file errors are skipped cleanly without aborting remaining items.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_batch(
        &self,
        store: Store,
        paths: Vec<String>,
        tool: String,
        output_dir: String,
        scale: u8,
        preset_str: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (batch_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let bid = batch_id.clone();

        tokio::spawn(async move {
            let out_root = PathBuf::from(&output_dir);
            let _ = fs::create_dir_all(&out_root);
            let total = paths.len();
            let mirror = svc.default_mirror(&store);
            let token = svc.hf_token(&store);
            let preset = UpscalePreset::from_str_lossy(&preset_str);
            let mut last_emit = Instant::now() - PROGRESS_THROTTLE;
            let mut succeeded = 0usize;

            for (idx, p_str) in paths.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    sink.emit_json(
                        "studio://job-error",
                        json!({
                            "jobId": bid,
                            "error": AppError::Internal("Cancelled".to_string()).to_payload(),
                        }),
                    );
                    svc.finish_job(&bid).await;
                    return;
                }

                if last_emit.elapsed() >= PROGRESS_THROTTLE || idx == 0 {
                    last_emit = Instant::now();
                    let pct = if total > 0 {
                        idx as f64 / total as f64 * 100.0
                    } else {
                        100.0
                    };
                    sink.emit_json(
                        "studio://job-progress",
                        json!({
                            "jobId": bid,
                            "batchId": bid,
                            "phase": "batch_processing",
                            "itemIndex": idx + 1,
                            "itemTotal": total,
                            "currentStep": idx + 1,
                            "totalSteps": total,
                            "percent": pct,
                        }),
                    );
                }

                let src_path = PathBuf::from(p_str);
                let stem = src_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image");
                let target_path = out_root.join(format!("{stem}_{tool}.png"));

                let item_ok = if tool == "upscale" {
                    run_upscale_image(
                        &resolve_realesrgan_dir(),
                        &src_path,
                        &target_path,
                        scale,
                        preset,
                        &cancel,
                        &bid,
                        &sink,
                    )
                    .await
                    .is_ok()
                } else {
                    match ImageReader::open(&src_path)
                        .ok()
                        .and_then(|r| r.with_guessed_format().ok())
                        .and_then(|r| r.decode().ok())
                    {
                        Some(dyn_img) => {
                            let rgba = dyn_img.to_rgba8();
                            match run_remove_background(
                                &resolve_onnx_dir(),
                                &rgba,
                                mirror,
                                token.as_deref(),
                                &bid,
                                &sink,
                            )
                            .await
                            {
                                Ok(out_img) => {
                                    if let Ok((bytes, _)) = encode_image_bytes(&out_img, "png", 100)
                                    {
                                        fs::write(&target_path, bytes).is_ok()
                                    } else {
                                        false
                                    }
                                }
                                Err(_) => false,
                            }
                        }
                        None => false,
                    }
                };

                if item_ok {
                    succeeded += 1;
                }
            }

            svc.finish_job(&bid).await;
            sink.emit_json(
                "studio://job-progress",
                json!({
                    "jobId": bid,
                    "batchId": bid,
                    "phase": "done",
                    "itemIndex": total,
                    "itemTotal": total,
                    "currentStep": succeeded,
                    "totalSteps": total,
                    "percent": 100.0,
                }),
            );
            sink.emit_json("studio://job-done", json!({ "jobId": bid, "assets": [] }));
        });

        batch_id
    }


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
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let res = run_edit_image(&svc, &store, &runtime, &req, &cancel, &jid, &sink).await;
            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, res);
        });

        job_id
    }
}

fn emit_job_outcome(sink: &Arc<dyn EventSink>, job_id: &str, result: Result<StudioAsset, AppError>) {
    match result {
        Ok(asset) => {
            sink.emit_json(
                "studio://assets-updated",
                json!({
                    "collectionId": asset.collection_id,
                    "rootAssetId": asset.root_asset_id,
                }),
            );
            sink.emit_json("studio://job-done", json!({ "jobId": job_id, "assets": [asset] }));
        }
        Err(err) => {
            sink.emit_json(
                "studio://job-error",
                json!({ "jobId": job_id, "error": err.to_payload() }),
            );
        }
    }
}

