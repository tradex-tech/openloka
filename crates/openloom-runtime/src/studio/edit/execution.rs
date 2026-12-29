use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use image::imageops;
use image::{ImageFormat, ImageReader, RgbaImage};
use openloom_core::{
    AppError, HardwareSnapshot, OutpaintSpec, StudioEditRequest, StudioEditStrategy,
    StudioModelRecord, StudioOperation,
};
use serde_json::json;

use crate::events::EventSink;
use crate::studio::edit::planner::{
    align_dim, apply_studio_acceleration, build_edit_invocation, AUTO_OUTPAINT_INSTRUCTION_PROMPT,
    AUTO_OUTPAINT_PROMPT,
};
use crate::studio::image_ops::{
    composite_roi_feathered, compute_mask_roi, decode_mask_base64, prepare_outpaint_canvas,
    restore_outpaint_center, RoiRect,
};
use crate::studio::sdcpp::{run_sdcpp_cli, SdCppInvocation};
use crate::studio::StudioService;

pub(crate) struct EditExecContext<'a> {
    pub studio: &'a StudioService,
    pub model: &'a StudioModelRecord,
    pub strategy: StudioEditStrategy,
    pub hw_snap: Option<&'a HardwareSnapshot>,
    pub server_bin: Option<&'a Path>,
    pub cli_bin: &'a Path,
    pub idle_ttl_secs: Option<u64>,
    pub threads: Option<usize>,
    pub tmp_dir: &'a Path,
    pub tmp_out: &'a Path,
    pub tmp_preview: &'a Path,
    pub second_ref: Option<PathBuf>,
    pub prompt: &'a str,
    pub steps: u32,
    pub cfg_scale: f32,
    pub denoise: f32,
    pub feather_px: u32,
    pub seed: i64,
    pub cancel: &'a Arc<AtomicBool>,
    pub job_id: &'a str,
    pub sink: &'a Arc<dyn EventSink>,
}

pub(crate) async fn execute_outpaint_branch(
    ctx: &EditExecContext<'_>,
    orig_rgba: &RgbaImage,
    req: &StudioEditRequest,
    spec: OutpaintSpec,
) -> Result<(RgbaImage, StudioOperation, serde_json::Value), AppError> {
    let max_overlap = (orig_rgba.width() / 6).min(orig_rgba.height() / 6);
    let safe_overlap = if spec.overlap_px == 0 {
        0
    } else {
        spec.overlap_px.max(48).min(max_overlap)
    };
    let aligned_spec = OutpaintSpec {
        target_width: align_dim(spec.target_width, 16),
        target_height: align_dim(spec.target_height, 16),
        offset_x: spec.offset_x,
        offset_y: spec.offset_y,
        overlap_px: safe_overlap,
    };
    let (canvas, mask) = prepare_outpaint_canvas(orig_rgba, &aligned_spec)?;
    let canvas_path = ctx.tmp_dir.join("outpaint_canvas.png");
    canvas
        .save_with_format(&canvas_path, ImageFormat::Png)
        .map_err(|e| AppError::Io(e.to_string()))?;

    let (opt_mask_path, outpaint_prompt) = match ctx.strategy {
        StudioEditStrategy::InstructionRefFullCanvas => {
            let p = if ctx.prompt == AUTO_OUTPAINT_PROMPT {
                AUTO_OUTPAINT_INSTRUCTION_PROMPT.to_string()
            } else {
                format!(
                    "{}. Seamlessly extend the photo outward across the softly blurred outer border regions while keeping the central subject unchanged.",
                    ctx.prompt
                )
            };
            (None, p)
        }
        StudioEditStrategy::DiffusionMaskRoi => {
            let mp = ctx.tmp_dir.join("outpaint_mask.png");
            mask.save_with_format(&mp, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;
            (Some(mp), ctx.prompt.to_string())
        }
    };

    let outpaint_strength = req.denoise_strength.unwrap_or(0.85).clamp(0.5, 0.90);
    let mut inv = build_edit_invocation(
        ctx.model,
        &outpaint_prompt,
        req.negative_prompt.clone(),
        canvas_path,
        opt_mask_path,
        ctx.second_ref.clone(),
        ctx.tmp_out.to_path_buf(),
        aligned_spec.target_width,
        aligned_spec.target_height,
        ctx.steps,
        ctx.cfg_scale,
        outpaint_strength,
        ctx.seed,
    );
    apply_studio_acceleration(
        &mut inv,
        ctx.hw_snap,
        ctx.model,
        aligned_spec.target_width,
        aligned_spec.target_height,
        ctx.steps,
        ctx.threads,
        Some(ctx.tmp_preview.to_path_buf()),
    );
    ctx.studio.sd_server().unload(Some(ctx.sink)).await;
    run_sdcpp_cli(ctx.cli_bin, &inv, ctx.cancel, ctx.job_id, 1, 1, ctx.sink).await?;

    let gen_rgba = ImageReader::open(ctx.tmp_out)
        .map_err(|e| AppError::Io(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .to_rgba8();
    let final_img = restore_outpaint_center(orig_rgba, &gen_rgba, &aligned_spec);
    let params = json!({
        "modelId": ctx.model.id,
        "family": ctx.model.family,
        "strategy": ctx.strategy,
        "seed": ctx.seed,
        "steps": ctx.steps,
        "cfg": ctx.cfg_scale,
        "outpaint": aligned_spec,
    });
    Ok((final_img, StudioOperation::Outpaint, params))
}

pub(crate) async fn execute_masked_branch(
    ctx: &EditExecContext<'_>,
    orig_rgba: &RgbaImage,
    parent_file_path: &str,
    req: &StudioEditRequest,
) -> Result<(RgbaImage, StudioOperation, serde_json::Value), AppError> {
    let mask_b64 = req.mask_base64.as_deref().unwrap_or("");
    let full_mask = decode_mask_base64(mask_b64, orig_rgba.width(), orig_rgba.height())?;
    let Some(roi) = compute_mask_roi(&full_mask, 0.35, 64) else {
        return Err(AppError::InvalidArgument(
            "Selection mask is empty; brush over an area to edit.".to_string(),
        ));
    };

    let (composite_roi, edited_img) = match ctx.strategy {
        StudioEditStrategy::InstructionRefFullCanvas => {
            let mut inv = build_edit_invocation(
                ctx.model,
                ctx.prompt,
                req.negative_prompt.clone(),
                PathBuf::from(parent_file_path),
                None,
                ctx.second_ref.clone(),
                ctx.tmp_out.to_path_buf(),
                orig_rgba.width(),
                orig_rgba.height(),
                ctx.steps,
                ctx.cfg_scale,
                ctx.denoise,
                ctx.seed,
            );
            apply_studio_acceleration(
                &mut inv,
                ctx.hw_snap,
                ctx.model,
                orig_rgba.width(),
                orig_rgba.height(),
                ctx.steps,
                ctx.threads,
                Some(ctx.tmp_preview.to_path_buf()),
            );
            let edited_full = run_edit_with_server_or_cli(
                ctx.studio,
                ctx.server_bin,
                ctx.cli_bin,
                ctx.model,
                &inv,
                ctx.idle_ttl_secs,
                ctx.cancel,
                ctx.job_id,
                ctx.sink,
            )
            .await?;
            let full_roi = RoiRect {
                x: 0,
                y: 0,
                width: orig_rgba.width(),
                height: orig_rgba.height(),
            };
            (full_roi, edited_full)
        }
        StudioEditStrategy::DiffusionMaskRoi => {
            let raw_roi_img =
                imageops::crop_imm(orig_rgba, roi.x, roi.y, roi.width, roi.height).to_image();
            let raw_roi_mask =
                imageops::crop_imm(&full_mask, roi.x, roi.y, roi.width, roi.height).to_image();

            let max_side = roi.width.max(roi.height);
            let (infer_w, infer_h, roi_img, roi_mask) = if max_side < 512 {
                let scale = 512.0 / max_side.max(1) as f32;
                let iw = align_dim((roi.width as f32 * scale).round() as u32, 16).min(1024);
                let ih = align_dim((roi.height as f32 * scale).round() as u32, 16).min(1024);
                (
                    iw,
                    ih,
                    imageops::resize(&raw_roi_img, iw, ih, imageops::FilterType::Lanczos3),
                    imageops::resize(&raw_roi_mask, iw, ih, imageops::FilterType::Nearest),
                )
            } else {
                (roi.width, roi.height, raw_roi_img, raw_roi_mask)
            };

            let roi_img_path = ctx.tmp_dir.join("roi_in.png");
            let roi_mask_path = ctx.tmp_dir.join("roi_mask.png");
            roi_img
                .save_with_format(&roi_img_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;
            roi_mask
                .save_with_format(&roi_mask_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;

            let mut inv = build_edit_invocation(
                ctx.model,
                ctx.prompt,
                req.negative_prompt.clone(),
                roi_img_path,
                Some(roi_mask_path),
                ctx.second_ref.clone(),
                ctx.tmp_out.to_path_buf(),
                infer_w,
                infer_h,
                ctx.steps,
                ctx.cfg_scale,
                ctx.denoise,
                ctx.seed,
            );
            apply_studio_acceleration(
                &mut inv,
                ctx.hw_snap,
                ctx.model,
                infer_w,
                infer_h,
                ctx.steps,
                ctx.threads,
                Some(ctx.tmp_preview.to_path_buf()),
            );
            ctx.studio.sd_server().unload(Some(ctx.sink)).await;
            run_sdcpp_cli(ctx.cli_bin, &inv, ctx.cancel, ctx.job_id, 1, 1, ctx.sink).await?;

            let edited_roi = ImageReader::open(ctx.tmp_out)
                .map_err(|e| AppError::Io(e.to_string()))?
                .with_guessed_format()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .decode()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .to_rgba8();
            (roi, edited_roi)
        }
    };

    let composited = composite_roi_feathered(
        orig_rgba,
        &edited_img,
        &full_mask,
        composite_roi,
        ctx.feather_px,
    );
    let params = json!({
        "modelId": ctx.model.id,
        "family": ctx.model.family,
        "strategy": ctx.strategy,
        "seed": ctx.seed,
        "steps": ctx.steps,
        "cfg": ctx.cfg_scale,
        "denoiseStrength": ctx.denoise,
        "featherPx": ctx.feather_px,
    });
    Ok((composited, StudioOperation::Inpaint, params))
}

pub(crate) async fn execute_full_edit_branch(
    ctx: &EditExecContext<'_>,
    orig_rgba: &RgbaImage,
    parent_file_path: &str,
    req: &StudioEditRequest,
) -> Result<(RgbaImage, StudioOperation, serde_json::Value), AppError> {
    let mut inv = build_edit_invocation(
        ctx.model,
        ctx.prompt,
        req.negative_prompt.clone(),
        PathBuf::from(parent_file_path),
        None,
        ctx.second_ref.clone(),
        ctx.tmp_out.to_path_buf(),
        orig_rgba.width(),
        orig_rgba.height(),
        ctx.steps,
        ctx.cfg_scale,
        ctx.denoise,
        ctx.seed,
    );
    apply_studio_acceleration(
        &mut inv,
        ctx.hw_snap,
        ctx.model,
        orig_rgba.width(),
        orig_rgba.height(),
        ctx.steps,
        ctx.threads,
        Some(ctx.tmp_preview.to_path_buf()),
    );
    let out_rgba = run_edit_with_server_or_cli(
        ctx.studio,
        ctx.server_bin,
        ctx.cli_bin,
        ctx.model,
        &inv,
        ctx.idle_ttl_secs,
        ctx.cancel,
        ctx.job_id,
        ctx.sink,
    )
    .await?;
    let params = json!({
        "modelId": ctx.model.id,
        "family": ctx.model.family,
        "seed": ctx.seed,
        "steps": ctx.steps,
        "cfg": ctx.cfg_scale,
        "denoiseStrength": ctx.denoise,
    });
    Ok((out_rgba, StudioOperation::Edit, params))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_edit_with_server_or_cli(
    studio: &StudioService,
    server_bin: Option<&Path>,
    cli_bin: &Path,
    model: &StudioModelRecord,
    inv: &SdCppInvocation,
    idle_ttl_secs: Option<u64>,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<RgbaImage, AppError> {
    if let Some(srv_bin) = server_bin {
        match studio
            .sd_server()
            .edit_image(
                srv_bin,
                &model.id,
                &model.display_name,
                inv,
                idle_ttl_secs,
                cancel,
                job_id,
                sink,
            )
            .await
        {
            Ok(bytes) => {
                let img = image::load_from_memory(&bytes)
                    .map_err(|e| {
                        AppError::InvalidArgument(format!("Invalid PNG from sd-server: {e}"))
                    })?
                    .to_rgba8();
                return Ok(img);
            }
            Err(err) if cancel.load(Ordering::SeqCst) => return Err(err),
            Err(err) => {
                tracing::warn!(error = %err, "sd-server edit_image failed, falling back to sd-cli");
                studio.sd_server().unload(Some(sink)).await;
            }
        }
    } else {
        studio.sd_server().unload(Some(sink)).await;
    }

    run_sdcpp_cli(cli_bin, inv, cancel, job_id, 1, 1, sink).await?;
    Ok(ImageReader::open(&inv.output_path)
        .map_err(|e| AppError::Io(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .to_rgba8())
}
