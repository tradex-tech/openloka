use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use image::imageops::{self, FilterType};
use image::RgbaImage;
use openloka_core::{
    ctc_greedy_decode, extract_text_boxes, AppError, MirrorId, OcrResult, OcrTextBlock,
};
use ort::value::Tensor;
use serde_json::json;

use crate::events::EventSink;
use crate::studio::onnx_runtime::{
    acquire_cached_session, ensure_direct_file, ensure_onnx_dylib, ensure_onnx_initialized,
    ensure_onnx_model, evict_onnx_session,
};

pub const OCR_REPO_ID: &str = "SWHL/RapidOCR";
pub const OCR_DET_REMOTE_PATH: &str = "PP-OCRv4/ch_PP-OCRv4_det_infer.onnx";
pub const OCR_DET_LOCAL_FILENAME: &str = "ch_PP-OCRv4_det_infer.onnx";
pub const OCR_REC_REMOTE_PATH: &str = "PP-OCRv4/ch_PP-OCRv4_rec_infer.onnx";
pub const OCR_REC_LOCAL_FILENAME: &str = "ch_PP-OCRv4_rec_infer.onnx";
pub const OCR_DICT_LOCAL_FILENAME: &str = "ppocr_keys_v1.txt";
pub const OCR_DICT_URL: &str =
    "https://raw.githubusercontent.com/PaddlePaddle/PaddleOCR/main/ppocr/utils/ppocr_keys_v1.txt";

const OCR_DET_MAX_SIDE: u32 = 960;
const OCR_REC_HEIGHT: u32 = 48;
const OCR_REC_MIN_WIDTH: u32 = 48;
const OCR_REC_MAX_WIDTH: u32 = 1024;
const OCR_MIN_CONFIDENCE: f32 = 0.35;

/// Resolves the directory containing OCR ONNX weights and dictionary.
pub fn resolve_ocr_dir(onnx_dir: &Path) -> std::path::PathBuf {
    if onnx_dir == crate::fabric::resolve_onnx_dir() {
        return crate::paths::AppPaths::global().resolve_overlay_subdir("engines/onnx/ocr");
    }
    onnx_dir.join("ocr")
}

/// Checks whether both OCR detection/recognition ONNX files are installed locally.
pub fn is_ocr_installed(onnx_dir: &Path) -> bool {
    let dir = resolve_ocr_dir(onnx_dir);
    dir.join(OCR_DET_LOCAL_FILENAME).exists() && dir.join(OCR_REC_LOCAL_FILENAME).exists()
}

/// Rounds `v` to the nearest multiple of 32 (minimum 32).
fn round_to_32(v: u32) -> u32 {
    let r = ((v as f32 / 32.0).round() as u32) * 32;
    r.max(32)
}

/// Preprocesses an image for PP-OCRv4 DBNet detection (`[1, 3, H, W]`, BGR, ImageNet normalized).
fn preprocess_det(img: &RgbaImage) -> (Vec<f32>, u32, u32) {
    let max_dim = img.width().max(img.height()).max(1);
    let scale = if max_dim > OCR_DET_MAX_SIDE {
        OCR_DET_MAX_SIDE as f32 / max_dim as f32
    } else {
        1.0
    };
    let target_w = round_to_32((img.width() as f32 * scale).round() as u32);
    let target_h = round_to_32((img.height() as f32 * scale).round() as u32);

    let resized = if img.width() != target_w || img.height() != target_h {
        imageops::resize(img, target_w, target_h, FilterType::Triangle)
    } else {
        img.clone()
    };

    let hw = (target_w * target_h) as usize;
    let mut tensor = vec![0.0f32; 3 * hw];
    let (b_plane, rest) = tensor.split_at_mut(hw);
    let (g_plane, r_plane) = rest.split_at_mut(hw);
    // PaddleOCR DBNet standard normalization (RGB mean/std applied to BGR channel order as expected by RapidOCR)
    const INV_255: f32 = 1.0 / 255.0;
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    for (idx, px) in resized.as_raw().as_chunks::<4>().0.iter().enumerate() {
        b_plane[idx] = (px[2] as f32 * INV_255 - MEAN[0]) / STD[0];
        g_plane[idx] = (px[1] as f32 * INV_255 - MEAN[1]) / STD[1];
        r_plane[idx] = (px[0] as f32 * INV_255 - MEAN[2]) / STD[2];
    }
    (tensor, target_w, target_h)
}

/// Preprocesses a cropped text line for PP-OCRv4 recognition (`[1, 3, 48, W]`, BGR in `[-1, 1]`).
fn preprocess_rec(crop: &RgbaImage) -> (Vec<f32>, u32) {
    let ch = crop.height().max(1);
    let cw = crop.width().max(1);
    let raw_w = ((cw as f32 * OCR_REC_HEIGHT as f32) / ch as f32).ceil() as u32;
    let target_w = raw_w.clamp(OCR_REC_MIN_WIDTH, OCR_REC_MAX_WIDTH);
    let resized = imageops::resize(crop, target_w, OCR_REC_HEIGHT, FilterType::Triangle);

    let hw = (target_w * OCR_REC_HEIGHT) as usize;
    let mut tensor = vec![0.0f32; 3 * hw];
    let (b_plane, rest) = tensor.split_at_mut(hw);
    let (g_plane, r_plane) = rest.split_at_mut(hw);
    const INV_127_5: f32 = 1.0 / 127.5;
    for (idx, px) in resized.as_raw().as_chunks::<4>().0.iter().enumerate() {
        b_plane[idx] = px[2] as f32 * INV_127_5 - 1.0;
        g_plane[idx] = px[1] as f32 * INV_127_5 - 1.0;
        r_plane[idx] = px[0] as f32 * INV_127_5 - 1.0;
    }
    (tensor, target_w)
}

fn load_dict(dict_path: &Path) -> Result<Vec<String>, AppError> {
    let content = fs::read_to_string(dict_path)
        .map_err(|e| AppError::Io(format!("Failed reading OCR dict {}: {e}", dict_path.display())))?;
    let mut chars: Vec<String> = Vec::with_capacity(7000);
    for line in content.lines() {
        let trimmed = line.trim_end_matches('\r');
        if !trimmed.is_empty() {
            chars.push(trimmed.to_string());
        }
    }
    Ok(chars)
}

fn run_det_once(
    det_path: &Path,
    det_data: &[f32],
    det_w: u32,
    det_h: u32,
    cpu_only: bool,
) -> Result<(Vec<f32>, u32, u32), AppError> {
    let (session_arc, _) = acquire_cached_session(det_path, cpu_only)?;
    let tensor = Tensor::from_array((
        [1usize, 3, det_h as usize, det_w as usize],
        det_data.to_vec(),
    ))
    .map_err(|e| AppError::Internal(format!("OCR det tensor error: {e}")))?;
    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("ONNX session mutex poisoned".to_string()))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| AppError::EngineStartFailed(format!("OCR det inference failed: {e}")))?;
    let (shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("OCR det output error: {e}")))?;
    let (mh, mw) = if shape.len() >= 4 {
        (shape[2].max(1) as u32, shape[3].max(1) as u32)
    } else if shape.len() == 3 {
        (shape[1].max(1) as u32, shape[2].max(1) as u32)
    } else {
        (det_h, det_w)
    };
    Ok((data.to_vec(), mw, mh))
}

fn run_rec_once(
    rec_path: &Path,
    rec_data: &[f32],
    rec_w: u32,
    cpu_only: bool,
) -> Result<(Vec<f32>, usize, usize), AppError> {
    let (session_arc, _) = acquire_cached_session(rec_path, cpu_only)?;
    let tensor = Tensor::from_array((
        [1usize, 3, OCR_REC_HEIGHT as usize, rec_w as usize],
        rec_data.to_vec(),
    ))
    .map_err(|e| AppError::Internal(format!("OCR rec tensor error: {e}")))?;
    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("ONNX session mutex poisoned".to_string()))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| AppError::EngineStartFailed(format!("OCR rec inference failed: {e}")))?;
    let (shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("OCR rec output error: {e}")))?;
    let (seq_len, num_classes) = if shape.len() >= 3 {
        (shape[1].max(0) as usize, shape[2].max(0) as usize)
    } else {
        return Err(AppError::Internal(format!(
            "Unexpected OCR rec output shape: {shape:?}"
        )));
    };
    Ok((data.to_vec(), seq_len, num_classes))
}

/// Runs 100% offline PP-OCRv4 text detection + recognition (Traditional/Simplified Chinese + English).
/// Lightweight ONNX (`~15.6 MB`): never unloads resident LLM or `sd-server`.
pub async fn run_ocr(
    onnx_dir: &Path,
    source: &RgbaImage,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<OcrResult, AppError> {
    let start = Instant::now();
    let dylib_path = ensure_onnx_dylib(onnx_dir, job_id, sink).await?;
    let ocr_dir = resolve_ocr_dir(onnx_dir);

    let det_path = ensure_onnx_model(
        &ocr_dir,
        OCR_DET_LOCAL_FILENAME,
        OCR_REPO_ID,
        OCR_DET_REMOTE_PATH,
        mirror,
        hf_token,
        job_id,
        sink,
    )
    .await?;
    let rec_path = ensure_onnx_model(
        &ocr_dir,
        OCR_REC_LOCAL_FILENAME,
        OCR_REPO_ID,
        OCR_REC_REMOTE_PATH,
        mirror,
        hf_token,
        job_id,
        sink,
    )
    .await?;
    let dict_path = ensure_direct_file(
        &ocr_dir.join(OCR_DICT_LOCAL_FILENAME),
        OCR_DICT_URL,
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
            "percent": 40.0,
        }),
    );

    let src = source.clone();
    let (blocks, img_w, img_h) = tokio::task::spawn_blocking(move || -> Result<_, AppError> {
        ensure_onnx_initialized(&dylib_path)?;
        let dict = load_dict(&dict_path)?;
        let (det_input, det_w, det_h) = preprocess_det(&src);

        // Prefer zero-VRAM Intel NPU static bucket when active; otherwise DirectML -> CpuPcore fallback.
        let (prob_map, map_w, map_h) = if let Some(npu_det) =
            crate::fabric::try_run_ocr_det_npu(&det_path, &det_input, det_w, det_h)
        {
            npu_det
        } else {
            match run_det_once(&det_path, &det_input, det_w, det_h, false) {
                Ok(out) => out,
                Err(err) => {
                    tracing::warn!("OCR det DirectML failed ({err}), falling back to CPU");
                    evict_onnx_session(&det_path, false);
                    run_det_once(&det_path, &det_input, det_w, det_h, true)?
                }
            }
        };

        let boxes = extract_text_boxes(
            &prob_map,
            map_w,
            map_h,
            src.width(),
            src.height(),
            0.3,
            0.5,
            1.6,
        );

        // Run recognition on CPU by default: dynamic text-line widths trigger DirectML
        // shader recompilation per unique width, making CPU dramatically faster for 40+ lines.
        let mut rec_cpu_only = true;
        let mut blocks = Vec::with_capacity(boxes.len());
        for [bx, by, bw, bh] in boxes {
            if bw < 4 || bh < 4 {
                continue;
            }
            let crop = imageops::crop_imm(&src, bx, by, bw, bh).to_image();
            let (rec_input, rec_w) = preprocess_rec(&crop);

            let (probs, seq_len, num_classes) = if let Some(npu_rec) =
                crate::fabric::try_run_ocr_rec_npu(&rec_path, &rec_input, rec_w)
            {
                npu_rec
            } else {
                match run_rec_once(&rec_path, &rec_input, rec_w, rec_cpu_only) {
                    Ok(out) => out,
                    Err(err) if !rec_cpu_only => {
                        tracing::warn!("OCR rec DirectML failed ({err}), falling back to CPU");
                        evict_onnx_session(&rec_path, false);
                        rec_cpu_only = true;
                        run_rec_once(&rec_path, &rec_input, rec_w, true)?
                    }
                    Err(err) => return Err(err),
                }
            };

            let (text, conf) = ctc_greedy_decode(&probs, seq_len, num_classes, &dict);
            if !text.is_empty() && conf >= OCR_MIN_CONFIDENCE {
                blocks.push(OcrTextBlock {
                    text,
                    confidence: conf,
                    bbox: [bx as f32, by as f32, bw as f32, bh as f32],
                });
            }
        }

        Ok((blocks, src.width(), src.height()))
    })
    .await
    .map_err(|e| AppError::Internal(format!("OCR task panicked: {e}")))??;

    let full_text = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let elapsed_ms = start.elapsed().as_millis() as u64;
    tracing::info!(
        blocks = blocks.len(),
        elapsed_ms,
        image_width = img_w,
        image_height = img_h,
        "Offline PP-OCRv4 completed"
    );

    Ok(OcrResult {
        blocks,
        full_text,
        elapsed_ms,
        image_width: img_w,
        image_height: img_h,
    })
}
