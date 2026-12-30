use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use image::imageops::{self, FilterType};
use image::RgbaImage;
use openloka_core::{
    composite_restored_face, decode_yunet_stride, estimate_similarity_transform,
    invert_similarity_transform, nms_faces, warp_rgba_affine, AppError, DetectedFace, MirrorId,
    GFPGAN_FFHQ_TEMPLATE_512, GFPGAN_INPUT_SIZE,
};
use ort::value::Tensor;
use serde_json::json;

use crate::events::EventSink;
use crate::studio::onnx_runtime::{
    acquire_cached_session, ensure_onnx_dylib, ensure_onnx_initialized, ensure_onnx_model,
    evict_onnx_session,
};

pub const YUNET_REPO_ID: &str = "opencv/face_detection_yunet";
pub const YUNET_REMOTE_PATH: &str = "face_detection_yunet_2023mar.onnx";
pub const YUNET_LOCAL_FILENAME: &str = "face_detection_yunet_2023mar.onnx";

pub const GFPGAN_REPO_ID: &str = "facefusion/models-3.0.0";
pub const GFPGAN_REMOTE_PATH: &str = "gfpgan_1.4.onnx";
pub const GFPGAN_LOCAL_FILENAME: &str = "gfpgan_1.4.onnx";

const YUNET_MAX_SIDE: u32 = 640;
const YUNET_SCORE_THRESH: f32 = 0.60;
const YUNET_NMS_IOU: f32 = 0.30;
const MAX_FACES_PER_IMAGE: usize = 12;

/// Resolves the directory containing YuNet and GFPGAN v1.4 ONNX models.
pub fn resolve_face_restore_dir(onnx_dir: &Path) -> PathBuf {
    if onnx_dir == crate::fabric::resolve_onnx_dir() {
        return crate::paths::AppPaths::global()
            .resolve_overlay_subdir("engines/onnx/face_restore");
    }
    onnx_dir.join("face_restore")
}

/// Checks whether both YuNet detector and GFPGAN v1.4 restoration models exist locally.
pub fn is_face_restore_installed(onnx_dir: &Path) -> bool {
    let dir = resolve_face_restore_dir(onnx_dir);
    dir.join(YUNET_LOCAL_FILENAME).exists() && dir.join(GFPGAN_LOCAL_FILENAME).exists()
}

/// Detects up to `MAX_FACES_PER_IMAGE` faces using YuNet on CPU (tiny 232 KB model, static `640×640`).
fn detect_faces_yunet(yunet_path: &Path, src: &RgbaImage) -> Result<Vec<DetectedFace>, AppError> {
    let orig_w = src.width().max(1);
    let orig_h = src.height().max(1);
    let max_dim = orig_w.max(orig_h);
    let scale = YUNET_MAX_SIDE as f32 / max_dim as f32;
    let resize_w = ((orig_w as f32 * scale).round() as u32).clamp(1, YUNET_MAX_SIDE);
    let resize_h = ((orig_h as f32 * scale).round() as u32).clamp(1, YUNET_MAX_SIDE);
    let pad_w = YUNET_MAX_SIDE;
    let pad_h = YUNET_MAX_SIDE;

    let resized = if orig_w != resize_w || orig_h != resize_h {
        imageops::resize(src, resize_w, resize_h, FilterType::Triangle)
    } else {
        src.clone()
    };

    // YuNet expects BGR float32 in [0, 255] with shape [1, 3, pad_h, pad_w].
    let hw = (pad_w * pad_h) as usize;
    let mut input = vec![0.0f32; 3 * hw];
    let (b_plane, rest) = input.split_at_mut(hw);
    let (g_plane, r_plane) = rest.split_at_mut(hw);
    let raw = resized.as_raw();
    for y in 0..resize_h {
        for x in 0..resize_w {
            let src_off = ((y * resize_w + x) * 4) as usize;
            let dst_idx = (y * pad_w + x) as usize;
            b_plane[dst_idx] = raw[src_off + 2] as f32;
            g_plane[dst_idx] = raw[src_off + 1] as f32;
            r_plane[dst_idx] = raw[src_off] as f32;
        }
    }

    let (session_arc, _) = acquire_cached_session(yunet_path, true)?;
    let tensor = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], input))
        .map_err(|e| AppError::Internal(format!("YuNet input tensor error: {e}")))?;

    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("ONNX session mutex poisoned".to_string()))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| AppError::EngineStartFailed(format!("YuNet inference failed: {e}")))?;

    let mut by_name: std::collections::HashMap<String, Vec<f32>> = std::collections::HashMap::new();
    for (name, val) in outputs.iter() {
        if let Ok((_, slice)) = val.try_extract_tensor::<f32>() {
            by_name.insert(name.to_string(), slice.to_vec());
        }
    }

    let scale_x = orig_w as f32 / resize_w as f32;
    let scale_y = orig_h as f32 / resize_h as f32;
    let mut candidates = Vec::new();
    for stride in [8u32, 16, 32] {
        let gw = pad_w / stride;
        let gh = pad_h / stride;
        let (Some(cls), Some(obj), Some(bbox), Some(kps)) = (
            by_name.get(&format!("cls_{stride}")),
            by_name.get(&format!("obj_{stride}")),
            by_name.get(&format!("bbox_{stride}")),
            by_name.get(&format!("kps_{stride}")),
        ) else {
            continue;
        };
        candidates.extend(decode_yunet_stride(
            cls,
            obj,
            bbox,
            kps,
            gw,
            gh,
            stride as f32,
            scale_x,
            scale_y,
            YUNET_SCORE_THRESH,
        ));
    }

    Ok(nms_faces(candidates, YUNET_NMS_IOU, MAX_FACES_PER_IMAGE))
}

fn run_gfpgan_crop(
    gfpgan_path: &Path,
    crop_rgba: &[u8],
    cpu_only: bool,
) -> Result<Vec<u8>, AppError> {
    let size = GFPGAN_INPUT_SIZE as usize;
    let hw = size * size;
    let mut input = vec![0.0f32; 3 * hw];
    let (r_plane, rest) = input.split_at_mut(hw);
    let (g_plane, b_plane) = rest.split_at_mut(hw);
    const INV_127_5: f32 = 1.0 / 127.5;
    for (idx, px) in crop_rgba.as_chunks::<4>().0.iter().enumerate() {
        r_plane[idx] = px[0] as f32 * INV_127_5 - 1.0;
        g_plane[idx] = px[1] as f32 * INV_127_5 - 1.0;
        b_plane[idx] = px[2] as f32 * INV_127_5 - 1.0;
    }

    let (session_arc, _) = acquire_cached_session(gfpgan_path, cpu_only)?;
    let tensor = Tensor::from_array(([1usize, 3, size, size], input))
        .map_err(|e| AppError::Internal(format!("GFPGAN input tensor error: {e}")))?;

    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("ONNX session mutex poisoned".to_string()))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| AppError::EngineStartFailed(format!("GFPGAN inference failed: {e}")))?;
    let (_shape, out) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("GFPGAN output tensor error: {e}")))?;

    if out.len() < 3 * hw {
        return Err(AppError::Internal(format!(
            "Unexpected GFPGAN output len: {}",
            out.len()
        )));
    }

    let mut restored_rgba = vec![255u8; hw * 4];
    for i in 0..hw {
        let off = i * 4;
        restored_rgba[off] = ((out[i].clamp(-1.0, 1.0) + 1.0) * 127.5)
            .round()
            .clamp(0.0, 255.0) as u8;
        restored_rgba[off + 1] = ((out[hw + i].clamp(-1.0, 1.0) + 1.0) * 127.5)
            .round()
            .clamp(0.0, 255.0) as u8;
        restored_rgba[off + 2] = ((out[2 * hw + i].clamp(-1.0, 1.0) + 1.0) * 127.5)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    Ok(restored_rgba)
}

/// Runs local YuNet face detection + GFPGAN v1.4 restoration and composites restored faces back
/// seamlessly with feathered blending (`strength` in `0.1..=1.0`).
/// Returns `(restored_image, detected_face_count)`.
pub async fn run_face_restore(
    onnx_dir: &Path,
    source: &RgbaImage,
    strength: f32,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<(RgbaImage, usize), AppError> {
    let start = Instant::now();
    let dylib_path = ensure_onnx_dylib(onnx_dir, job_id, sink).await?;
    let fr_dir = resolve_face_restore_dir(onnx_dir);

    let yunet_path = ensure_onnx_model(
        &fr_dir,
        YUNET_LOCAL_FILENAME,
        YUNET_REPO_ID,
        YUNET_REMOTE_PATH,
        mirror,
        hf_token,
        job_id,
        sink,
    )
    .await?;
    let gfpgan_path = ensure_onnx_model(
        &fr_dir,
        GFPGAN_LOCAL_FILENAME,
        GFPGAN_REPO_ID,
        GFPGAN_REMOTE_PATH,
        mirror,
        hf_token,
        job_id,
        sink,
    )
    .await?;

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "running",
            "currentStep": 1,
            "totalSteps": 2,
            "percent": 35.0,
        }),
    );

    let src = source.clone();
    let blend = strength.clamp(0.1, 1.0);
    let (out_img, face_count) =
        tokio::task::spawn_blocking(move || -> Result<(RgbaImage, usize), AppError> {
            ensure_onnx_initialized(&dylib_path)?;
            let faces = detect_faces_yunet(&yunet_path, &src)?;
            if faces.is_empty() {
                return Err(AppError::NoFaceDetected(
                    "No faces detected by YuNet".to_string(),
                ));
            }

            let src_w = src.width();
            let src_h = src.height();
            let src_raw = src.as_raw();
            let mut canvas = src_raw.clone();
            let mut use_cpu_only = false;

            for face in &faces {
                let canvas_to_face =
                    estimate_similarity_transform(&face.landmarks, &GFPGAN_FFHQ_TEMPLATE_512);
                let face_to_canvas = invert_similarity_transform(&canvas_to_face);
                let aligned_crop = warp_rgba_affine(
                    src_raw,
                    src_w,
                    src_h,
                    GFPGAN_INPUT_SIZE,
                    GFPGAN_INPUT_SIZE,
                    &face_to_canvas,
                );

                let restored = match run_gfpgan_crop(&gfpgan_path, &aligned_crop, use_cpu_only) {
                    Ok(buf) => buf,
                    Err(err) if !use_cpu_only => {
                        tracing::warn!("GFPGAN DirectML failed ({err}), falling back to CPU");
                        evict_onnx_session(&gfpgan_path, false);
                        use_cpu_only = true;
                        run_gfpgan_crop(&gfpgan_path, &aligned_crop, true)?
                    }
                    Err(err) => return Err(err),
                };

                composite_restored_face(
                    &mut canvas,
                    src_w,
                    src_h,
                    &restored,
                    GFPGAN_INPUT_SIZE,
                    &canvas_to_face,
                    blend,
                );
            }

            let result = RgbaImage::from_raw(src_w, src_h, canvas)
                .ok_or_else(|| AppError::Internal("Failed reconstructing restored image".into()))?;
            Ok((result, faces.len()))
        })
        .await
        .map_err(|e| AppError::Internal(format!("Face restore task panicked: {e}")))??;

    tracing::info!(
        faces = face_count,
        strength = blend,
        elapsed_ms = start.elapsed().as_millis() as u64,
        "GFPGAN v1.4 face restoration completed"
    );
    Ok((out_img, face_count))
}
