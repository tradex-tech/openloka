pub mod execution;
pub mod planner;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use image::ImageReader;
use openloom_core::{
    match_studio_model_profile, resolve_studio_edit_strategy, AppError, StudioAsset,
    StudioEditRequest,
};
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::create_hardware_probe;
use crate::store::Store;
use crate::studio::image_ops::encode_image_bytes;
use crate::studio::sdcpp::{
    find_sd_server_binary, find_sdcpp_binary, install_sdcpp_release, resolve_sdcpp_dir,
};
use crate::studio::StudioService;

pub use planner::{
    align_dim, build_edit_invocation, is_instruction_edit_model, AUTO_OUTPAINT_INSTRUCTION_PROMPT,
    AUTO_OUTPAINT_PROMPT,
};

use execution::{
    execute_full_edit_branch, execute_masked_branch, execute_outpaint_branch, EditExecContext,
};
use planner::select_edit_model;

/// Runs unified Studio AI editing:
/// - Branch A (`req.outpaint = Some`): AI Outpainting with center original subject protection
/// - Branch B (`req.mask_base64 = Some`): ROI-cropped masked local editing + Gaussian feathering
/// - Branch C (neither): Full-image instruction edit (`Qwen-Image-Edit`) or Img2Img
pub async fn run_edit_image(
    studio: &StudioService,
    store: &Store,
    runtime: &RuntimeController,
    req: &StudioEditRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioAsset, AppError> {
    let start = Instant::now();
    let parent = store.get_studio_asset(&req.asset_id)?;
    let orig_rgba = ImageReader::open(&parent.file_path)
        .map_err(|e| AppError::Io(format!("Failed opening source image: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .to_rgba8();

    let is_outpaint = req.outpaint.is_some();
    let is_masked = req
        .mask_base64
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    let prompt = if is_outpaint && req.prompt.trim().is_empty() {
        AUTO_OUTPAINT_PROMPT.to_string()
    } else if req.prompt.trim().is_empty() {
        return Err(AppError::InvalidArgument(
            "Enter an edit instruction or use one-click Erase with an empty prompt.".to_string(),
        ));
    } else {
        req.prompt.trim().to_string()
    };

    let models = store.list_studio_models(None)?;
    let model = select_edit_model(&models, &req.model_id, true, is_outpaint)?;
    let profile = match_studio_model_profile(&model.family);

    let auto_unload = store
        .get_setting("studio_auto_unload_llm")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let _heavy_slot = runtime
        .acquire_heavy_studio_slot(auto_unload, Arc::clone(sink))
        .await?;

    let hw_snap = create_hardware_probe().snapshot().await.ok();
    let threads = hw_snap.as_ref().map(|h| h.p_core_count.max(1));
    let idle_mins = studio.studio_idle_unload_minutes(store);
    let idle_ttl_secs = if idle_mins > 0 {
        Some((idle_mins as u64).saturating_mul(60))
    } else {
        None
    };
    let sdcpp_dir = resolve_sdcpp_dir();
    let server_bin = if idle_mins != 0 {
        find_sd_server_binary(&sdcpp_dir)
    } else {
        None
    };
    let binary = match find_sdcpp_binary(&sdcpp_dir) {
        Some(b) => b,
        None => {
            let hw = match &hw_snap {
                Some(h) => h.clone(),
                None => create_hardware_probe().snapshot().await?,
            };
            let status =
                install_sdcpp_release(&sdcpp_dir, hw.recommended_backend, job_id, sink).await?;
            PathBuf::from(status.binary_path.ok_or_else(|| {
                AppError::EngineNotFound("sd-cli binary missing after install".to_string())
            })?)
        }
    };

    let loras_dir = crate::studio::lora::resolve_studio_loras_dir();
    let allow_turbo = req.use_accelerator_lora == Some(true)
        || (req.use_accelerator_lora.is_none() && req.steps.is_none());
    let lightning_lora = if allow_turbo {
        crate::studio::lora::detect_matching_lightning_lora(&loras_dir, &model.family)
    } else {
        None
    };
    let prompt = match &lightning_lora {
        Some(l) => format!("{prompt} <lora:{}:{:.2}>", l.name, l.weight),
        None => prompt,
    };
    let steps = lightning_lora
        .as_ref()
        .map(|l| l.recommended_steps)
        .unwrap_or_else(|| req.steps.unwrap_or(profile.default_steps).max(1));
    let cfg_scale = lightning_lora
        .as_ref()
        .map(|l| l.recommended_cfg)
        .unwrap_or_else(|| req.cfg_scale.unwrap_or(profile.default_cfg));
    let denoise = req
        .denoise_strength
        .unwrap_or(if is_masked { 0.90 } else { 0.85 });
    let feather_px = req
        .feather_px
        .unwrap_or_else(|| studio.default_feather_px(store));
    let seed = req
        .seed
        .unwrap_or_else(|| (Uuid::new_v4().as_u128() % 2_147_483_647) as i64);

    let second_ref = req
        .reference_asset_id
        .as_deref()
        .and_then(|id| store.get_studio_asset(id).ok())
        .map(|a| PathBuf::from(a.file_path));

    let tmp_dir = std::env::temp_dir().join(format!("openloom_edit_{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&tmp_dir)?;
    let tmp_out = tmp_dir.join("out.png");
    let tmp_preview = tmp_dir.join("preview.png");
    let strategy = resolve_studio_edit_strategy(&model.family, model.role);

    let ctx = EditExecContext {
        studio,
        model: &model,
        strategy,
        hw_snap: hw_snap.as_ref(),
        server_bin: server_bin.as_deref(),
        cli_bin: &binary,
        idle_ttl_secs,
        threads,
        tmp_dir: &tmp_dir,
        tmp_out: &tmp_out,
        tmp_preview: &tmp_preview,
        second_ref,
        prompt: &prompt,
        steps,
        cfg_scale,
        denoise,
        feather_px,
        seed,
        cancel,
        job_id,
        sink,
    };

    let run_res = if let Some(spec) = req.outpaint {
        execute_outpaint_branch(&ctx, &orig_rgba, req, spec).await
    } else if is_masked {
        execute_masked_branch(&ctx, &orig_rgba, &parent.file_path, req).await
    } else {
        execute_full_edit_branch(&ctx, &orig_rgba, &parent.file_path, req).await
    };

    let _ = fs::remove_dir_all(&tmp_dir);
    let (final_rgba, operation, params_val) = run_res?;
    let (bytes, _) = encode_image_bytes(&final_rgba, "png", 100)?;
    tracing::info!(
        operation = ?operation,
        model = %model.family,
        steps,
        elapsed_ms = start.elapsed().as_millis() as u64,
        "Studio edit completed"
    );
    studio.save_new_asset(
        store,
        parent.collection_id.as_deref(),
        Some(&parent),
        operation,
        &bytes,
        "png",
        Some(model.id),
        Some(prompt),
        None,
        req.negative_prompt.clone(),
        &params_val.to_string(),
        Some(start.elapsed().as_millis() as i64),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use crate::studio::image_ops::{
        composite_roi_feathered, compute_mask_roi, prepare_outpaint_canvas, restore_outpaint_center,
    };
    use image::{GrayImage, Luma, Rgba, RgbaImage};
    use openloom_core::{OutpaintSpec, QuickEditOps, StudioOperation};
    use serde_json::json;

    #[test]
    fn non_destructive_branching_lineage_e2e_preserves_pixels_and_files() {
        let root = std::env::temp_dir().join(format!(
            "openloom_lineage_e2e_{}",
            Uuid::new_v4().simple()
        ));
        let store = Store::open_in_memory().unwrap();
        store
            .set_setting("studio_root", &json!(root.to_string_lossy()))
            .unwrap();
        let studio = StudioService::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        let col = studio.create_collection(&store, "活動海報").unwrap();

        let v1_img = RgbaImage::from_fn(200, 200, |x, y| Rgba([x as u8, y as u8, 80, 255]));
        let (v1_bytes, _) = encode_image_bytes(&v1_img, "png", 100).unwrap();
        let v1 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                None,
                StudioOperation::T2i,
                &v1_bytes,
                "png",
                None,
                Some("coffee poster".to_string()),
                None,
                None,
                "{}",
                Some(1500),
            )
            .unwrap();

        let mut mask = GrayImage::new(200, 200);
        for y in 80..120 {
            for x in 80..120 {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
        let roi = compute_mask_roi(&mask, 0.25, 16).unwrap();
        let edited_roi = RgbaImage::from_pixel(roi.width, roi.height, Rgba([240, 20, 20, 255]));
        let v2_img = composite_roi_feathered(&v1_img, &edited_roi, &mask, roi, 8);
        assert_eq!(v2_img.get_pixel(5, 5), v1_img.get_pixel(5, 5));
        let (v2_bytes, _) = encode_image_bytes(&v2_img, "png", 100).unwrap();
        let v2 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v1),
                StudioOperation::Inpaint,
                &v2_bytes,
                "png",
                None,
                Some("change cup".to_string()),
                None,
                None,
                "{}",
                Some(900),
            )
            .unwrap();

        let spec = OutpaintSpec {
            target_width: 352,
            target_height: 200,
            offset_x: 76,
            offset_y: 0,
            overlap_px: 16,
        };
        let (canvas, _m) = prepare_outpaint_canvas(&v2_img, &spec).unwrap();
        let v3_img = restore_outpaint_center(&v2_img, &canvas, &spec);
        assert_eq!(v3_img.dimensions(), (352, 200));
        assert_eq!(
            v3_img.get_pixel(spec.offset_x + 100, 100),
            v2_img.get_pixel(100, 100)
        );
        let (v3_bytes, _) = encode_image_bytes(&v3_img, "png", 100).unwrap();
        let v3 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v2),
                StudioOperation::Outpaint,
                &v3_bytes,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                Some(1800),
            )
            .unwrap();

        let v4 = studio
            .run_quick_edit(
                &store,
                &v3.id,
                &QuickEditOps {
                    crop_x: None,
                    crop_y: None,
                    crop_width: None,
                    crop_height: None,
                    resize_width: Some(176),
                    resize_height: Some(100),
                    bg_fill_hex: None,
                    output_format: Some("png".to_string()),
                    quality: Some(90),
                },
                &sink,
            )
            .unwrap();

        let v5 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v2),
                StudioOperation::BgRemove,
                &v2_bytes,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                Some(500),
            )
            .unwrap();

        let lineage = studio.get_lineage(&store, &v1.id).unwrap();
        assert_eq!(lineage.len(), 5);
        assert_eq!(lineage[0].version_index, 1);
        assert_eq!(lineage[3].id, v4.id);
        assert_eq!(lineage[4].id, v5.id);
        assert_eq!(lineage[4].parent_asset_id.as_deref(), Some(v2.id.as_str()));
        for item in &lineage {
            assert!(std::path::Path::new(&item.file_path).exists());
        }

        let _ = fs::remove_dir_all(&root);
    }
}
