use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use image::{Rgb, RgbImage};
use openloka_core::{AppError, MirrorId};
use ort::session::Session;
use ort::value::Tensor;
use serde_json::json;

use crate::events::EventSink;
use crate::studio::onnx_runtime::{
    acquire_cached_session, ensure_onnx_dylib, ensure_onnx_initialized, ensure_onnx_model,
    evict_onnx_session, resolve_onnx_dir,
};

pub const RIFE_HF_REPO: &str = "square-zero-labs/rife-onnx";
pub const RIFE_MODEL_FILENAME: &str = "rife422lite_fp32.onnx";

/// Resolves `engines/onnx/rife` (checking writable user dir then preloaded seed).
pub fn resolve_rife_dir() -> PathBuf {
    crate::paths::AppPaths::global()
        .resolve_overlay_dir_for_file("engines/onnx/rife", RIFE_MODEL_FILENAME)
}

/// Ensures the 18.65 MB zero-Python RIFE ONNX model is present locally.
pub async fn ensure_rife_model(
    mirror: MirrorId,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    let dir = resolve_rife_dir();
    fs::create_dir_all(&dir)?;
    ensure_onnx_model(
        &dir,
        RIFE_MODEL_FILENAME,
        RIFE_HF_REPO,
        RIFE_MODEL_FILENAME,
        mirror,
        None,
        job_id,
        sink,
    )
    .await
}

/// Pads dimensions up to the nearest multiple (32 px for RIFE pyramid alignment).
pub fn pad_dims_to_multiple(w: u32, h: u32, multiple: u32) -> (u32, u32) {
    let m = multiple.max(1);
    let pw = w.div_ceil(m) * m;
    let ph = h.div_ceil(m) * m;
    (pw.max(m), ph.max(m))
}

/// Converts an `RgbImage` into normalized `[0.0, 1.0]` NCHW `f32` data with edge replication padding.
pub fn rgb_to_nchw_f32(img: &RgbImage, pad_w: u32, pad_h: u32) -> Vec<f32> {
    let orig_w = img.width().max(1);
    let orig_h = img.height().max(1);
    let plane = (pad_w as usize) * (pad_h as usize);
    let mut out = vec![0.0f32; 3 * plane];
    for y in 0..pad_h {
        let sy = y.min(orig_h - 1);
        for x in 0..pad_w {
            let sx = x.min(orig_w - 1);
            let p = img.get_pixel(sx, sy);
            let idx = (y as usize) * (pad_w as usize) + (x as usize);
            out[idx] = p[0] as f32 / 255.0;
            out[plane + idx] = p[1] as f32 / 255.0;
            out[2 * plane + idx] = p[2] as f32 / 255.0;
        }
    }
    out
}

/// Converts normalized NCHW `f32` output back to a cropped `orig_w x orig_h` `RgbImage`.
pub fn nchw_f32_to_rgb(
    data: &[f32],
    pad_w: u32,
    pad_h: u32,
    orig_w: u32,
    orig_h: u32,
) -> RgbImage {
    let plane = (pad_w as usize) * (pad_h as usize);
    let mut img = RgbImage::new(orig_w, orig_h);
    for y in 0..orig_h {
        for x in 0..orig_w {
            let idx = (y as usize) * (pad_w as usize) + (x as usize);
            let r = (data.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = (data
                .get(plane + idx)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
                * 255.0)
                .round() as u8;
            let b = (data
                .get(2 * plane + idx)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
                * 255.0)
                .round() as u8;
            img.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    img
}

/// Plans reduced `(key_frames, key_fps)` aligned to `4k+1` so diffusion renders fewer
/// keyframes before RIFE expands them back up to `target_fps`.
pub fn plan_keyframe_schedule(target_frames: u32, target_fps: u32, factor: u8) -> (u32, u32) {
    let f = factor.clamp(1, 3) as u32;
    if f == 1 {
        return (target_frames.max(5), target_fps.max(1));
    }
    let key_fps = (target_fps / f).max(4);
    let raw_keys = target_frames.div_ceil(f).max(5);
    let aligned = ((raw_keys - 1 + 2) / 4) * 4 + 1;
    (aligned.max(5), key_fps)
}

/// Builds RIFE's normalized `[-1, 1]` base sampling grid (`[1, 2, H, W]`) and flow divisor (`[2]`)
/// matching PyTorch `RIFE_HDv3` `backwarp()` exported in `square-zero-labs/rife-onnx`.
pub fn build_rife_backwarp_grid(pad_w: u32, pad_h: u32) -> (Vec<f32>, Vec<f32>) {
    let w = pad_w.max(2) as usize;
    let h = pad_h.max(2) as usize;
    let plane = w * h;
    let mut grid = vec![0.0f32; 2 * plane];
    let w_denom = (w - 1) as f32;
    let h_denom = (h - 1) as f32;
    for y in 0..h {
        let ny = -1.0 + 2.0 * (y as f32) / h_denom;
        let row_off = y * w;
        for x in 0..w {
            let nx = -1.0 + 2.0 * (x as f32) / w_denom;
            grid[row_off + x] = nx;
            grid[plane + row_off + x] = ny;
        }
    }
    let flow_div = vec![w_denom / 2.0, h_denom / 2.0];
    (flow_div, grid)
}

/// Interpolates one frame between `f0` and `f1` at `timestep` in `(0.0, 1.0)`.
/// Automatically adapts to:
/// - `square-zero-labs/rife-onnx` 5-input graph (`img0`, `img1`, `timestep [1,1,1,1]`, `tenFlow_div [2]`, `backwarp_tenGrid [1,2,H,W]`)
/// - 6-channel concat models (`[1, 6, H, W]`, optional `timestep`)
/// - Dual 3-channel models (`img0`, `img1`, optional `timestep`)
pub fn interpolate_pair_with_session(
    session: &mut Session,
    f0: &RgbImage,
    f1: &RgbImage,
    timestep: f32,
) -> Result<RgbImage, AppError> {
    let orig_w = f0.width();
    let orig_h = f0.height();
    let (pad_w, pad_h) = pad_dims_to_multiple(orig_w, orig_h, 32);
    let n0 = rgb_to_nchw_f32(f0, pad_w, pad_h);
    let n1 = rgb_to_nchw_f32(f1, pad_w, pad_h);

    let input_count = session.inputs().len();
    let input_names: Vec<String> = session.inputs().iter().map(|i| i.name().to_string()).collect();
    let first_is_6ch = session
        .inputs()
        .first()
        .and_then(|i| i.dtype().tensor_shape())
        .is_some_and(|shape| shape.get(1).copied() == Some(6));
    let has_backwarp_grid = input_names.iter().any(|n| n.contains("backwarp"));
    let ts_rank = session
        .inputs()
        .iter()
        .find(|i| i.name().to_ascii_lowercase().contains("timestep"))
        .and_then(|i| i.dtype().tensor_shape())
        .map(|s| s.len())
        .unwrap_or(1);

    let build_ts_tensor = |ts: f32| -> Result<ort::value::DynValue, AppError> {
        let dyn_val = if ts_rank == 4 {
            Tensor::from_array(([1usize, 1, 1, 1], vec![ts]))
                .map_err(|e| AppError::Internal(format!("RIFE timestep error: {e}")))?
                .into_dyn()
        } else {
            Tensor::from_array(([1usize], vec![ts]))
                .map_err(|e| AppError::Internal(format!("RIFE timestep error: {e}")))?
                .into_dyn()
        };
        Ok(dyn_val)
    };

    let outputs = if has_backwarp_grid && input_count >= 5 {
        let t0 = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], n0))
            .map_err(|e| AppError::Internal(format!("RIFE img0 tensor error: {e}")))?;
        let t1 = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], n1))
            .map_err(|e| AppError::Internal(format!("RIFE img1 tensor error: {e}")))?;
        let ts_t = build_ts_tensor(timestep)?;
        let (flow_div, grid) = build_rife_backwarp_grid(pad_w, pad_h);
        let div_t = Tensor::from_array(([2usize], flow_div))
            .map_err(|e| AppError::Internal(format!("RIFE tenFlow_div error: {e}")))?;
        let grid_t = Tensor::from_array(([1usize, 2, pad_h as usize, pad_w as usize], grid))
            .map_err(|e| AppError::Internal(format!("RIFE backwarp_tenGrid error: {e}")))?;
        session.run(ort::inputs![
            input_names[0].as_str() => t0,
            input_names[1].as_str() => t1,
            input_names[2].as_str() => ts_t,
            input_names[3].as_str() => div_t,
            input_names[4].as_str() => grid_t,
        ])
    } else if first_is_6ch || input_count == 1 {
        let mut concat = Vec::with_capacity(n0.len() + n1.len());
        concat.extend_from_slice(&n0);
        concat.extend_from_slice(&n1);
        let img_t = Tensor::from_array(([1usize, 6, pad_h as usize, pad_w as usize], concat))
            .map_err(|e| AppError::Internal(format!("RIFE tensor error: {e}")))?;
        if input_count >= 2 {
            let ts_t = build_ts_tensor(timestep)?;
            session.run(ort::inputs![
                input_names[0].as_str() => img_t,
                input_names[1].as_str() => ts_t,
            ])
        } else {
            session.run(ort::inputs![input_names[0].as_str() => img_t])
        }
    } else {
        let t0 = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], n0))
            .map_err(|e| AppError::Internal(format!("RIFE img0 tensor error: {e}")))?;
        let t1 = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], n1))
            .map_err(|e| AppError::Internal(format!("RIFE img1 tensor error: {e}")))?;
        if input_count >= 3 {
            let ts_t = build_ts_tensor(timestep)?;
            session.run(ort::inputs![
                input_names[0].as_str() => t0,
                input_names[1].as_str() => t1,
                input_names[2].as_str() => ts_t,
            ])
        } else {
            session.run(ort::inputs![
                input_names[0].as_str() => t0,
                input_names[1].as_str() => t1,
            ])
        }
    }
    .map_err(|e| AppError::EngineStartFailed(format!("RIFE inference failed: {e}")))?;

    let (shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("Failed reading RIFE output tensor: {e}")))?;
    let (out_h, out_w) = if shape.len() >= 4 {
        (shape[2].max(1) as u32, shape[3].max(1) as u32)
    } else {
        (pad_h, pad_w)
    };
    Ok(nchw_f32_to_rgb(data, out_w, out_h, orig_w, orig_h))
}

fn session_supports_timestep(session: &Session) -> bool {
    let inputs = session.inputs();
    let first_is_6ch = inputs
        .first()
        .and_then(|i| i.dtype().tensor_shape())
        .is_some_and(|shape| shape.get(1).copied() == Some(6));
    if first_is_6ch {
        inputs.len() >= 2
    } else {
        inputs.len() >= 3
    }
}

/// Runs 2x or 3x frame interpolation across a keyframe sequence using pooled DirectML
/// (with automatic CPU fallback on failure).
pub fn interpolate_frame_sequence(
    dylib_path: &Path,
    model_path: &Path,
    frames: &[RgbImage],
    factor: u8,
    cancel: &AtomicBool,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<Vec<RgbImage>, AppError> {
    if frames.len() < 2 || factor <= 1 {
        return Ok(frames.to_vec());
    }
    ensure_onnx_initialized(dylib_path)?;

    let run_with = |cpu_only: bool| -> Result<Vec<RgbImage>, AppError> {
        let (session_arc, _hit) = acquire_cached_session(model_path, cpu_only)?;
        let mut session = session_arc
            .lock()
            .map_err(|_| AppError::Internal("RIFE session mutex poisoned".to_string()))?;
        let eff_factor = if factor >= 3 && session_supports_timestep(&session) {
            3u8
        } else {
            2u8
        };
        let total_pairs = frames.len() - 1;
        let mut out = Vec::with_capacity(total_pairs * eff_factor as usize + 1);
        out.push(frames[0].clone());
        for i in 0..total_pairs {
            if cancel.load(Ordering::SeqCst) {
                return Err(AppError::Internal("RIFE interpolation cancelled".to_string()));
            }
            if eff_factor == 3 {
                let m1 = interpolate_pair_with_session(&mut session, &frames[i], &frames[i + 1], 1.0 / 3.0)?;
                let m2 = interpolate_pair_with_session(&mut session, &frames[i], &frames[i + 1], 2.0 / 3.0)?;
                out.push(m1);
                out.push(m2);
            } else {
                let mid = interpolate_pair_with_session(&mut session, &frames[i], &frames[i + 1], 0.5)?;
                out.push(mid);
            }
            out.push(frames[i + 1].clone());
            let pct = ((i + 1) as f64 / total_pairs as f64) * 100.0;
            sink.emit_json(
                "studio://job-progress",
                json!({
                    "jobId": job_id,
                    "phase": "interpolating",
                    "currentStep": i + 1,
                    "totalSteps": total_pairs,
                    "percent": pct,
                }),
            );
        }
        Ok(out)
    };

    match run_with(false) {
        Ok(res) => Ok(res),
        Err(err) if cancel.load(Ordering::SeqCst) => Err(err),
        Err(err) => {
            tracing::warn!(error = %err, "RIFE DirectML failed, retrying on CPU");
            evict_onnx_session(model_path, false);
            run_with(true)
        }
    }
}

/// Convenience async wrapper ensuring ONNX Runtime + RIFE model weights exist before running.
pub async fn run_rife_interpolation(
    frames: Vec<RgbImage>,
    factor: u8,
    mirror: MirrorId,
    cancel: Arc<AtomicBool>,
    job_id: String,
    sink: Arc<dyn EventSink>,
) -> Result<Vec<RgbImage>, AppError> {
    let onnx_dir = resolve_onnx_dir();
    let dylib_path = ensure_onnx_dylib(&onnx_dir, &job_id, &sink).await?;
    let model_path = ensure_rife_model(mirror, &job_id, &sink).await?;
    tokio::task::spawn_blocking(move || {
        interpolate_frame_sequence(
            &dylib_path,
            &model_path,
            &frames,
            factor,
            &cancel,
            &job_id,
            &sink,
        )
    })
    .await
    .map_err(|e| AppError::Internal(format!("RIFE task panicked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_dims_and_roundtrips_nchw_rgb() {
        assert_eq!(pad_dims_to_multiple(832, 480, 32), (832, 480));
        assert_eq!(pad_dims_to_multiple(500, 300, 32), (512, 320));

        let img = RgbImage::from_fn(10, 6, |x, y| Rgb([(x * 20) as u8, (y * 35) as u8, 128]));
        let (pw, ph) = pad_dims_to_multiple(10, 6, 32);
        let nchw = rgb_to_nchw_f32(&img, pw, ph);
        assert_eq!(nchw.len(), 3 * (pw as usize) * (ph as usize));
        let restored = nchw_f32_to_rgb(&nchw, pw, ph, 10, 6);
        assert_eq!(restored.get_pixel(5, 3), img.get_pixel(5, 3));
        assert_eq!(restored.get_pixel(9, 5), img.get_pixel(9, 5));
    }

    #[test]
    fn plans_4k_plus_1_keyframe_schedules() {
        assert_eq!(plan_keyframe_schedule(33, 16, 1), (33, 16));
        assert_eq!(plan_keyframe_schedule(33, 16, 2), (17, 8));
        assert_eq!(plan_keyframe_schedule(49, 24, 3), (17, 8));
        let (k, fps) = plan_keyframe_schedule(17, 16, 3);
        assert_eq!((k - 1) % 4, 0);
        assert!(fps >= 4);
    }

    #[test]
    fn builds_rife_backwarp_grid_normalized_coords() {
        let (flow_div, grid) = build_rife_backwarp_grid(32, 16);
        assert!((flow_div[0] - 15.5).abs() < 1e-5);
        assert!((flow_div[1] - 7.5).abs() < 1e-5);
        assert_eq!(grid.len(), 2 * 32 * 16);
        assert!((grid[0] - (-1.0)).abs() < 1e-5);
        assert!((grid[31] - 1.0).abs() < 1e-5);
        assert!((grid[32 * 16] - (-1.0)).abs() < 1e-5);
        assert!((grid[2 * 32 * 16 - 1] - 1.0).abs() < 1e-5);
    }
}
