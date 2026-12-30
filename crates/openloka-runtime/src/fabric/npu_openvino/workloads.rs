use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, OnceLock};

use openloka_core::{select_static_seq_bucket, AppError};
use tokenizers::Tokenizer;

use crate::paths::AppPaths;

use super::ffi::{OvShape, OvTensorOpaque, OV_ELEM_I64};
use super::installer::{
    is_npu_fp16_models_installed, is_openvino_npu_runtime_installed, resolve_npu_fp16_models_dir,
    GRANITE_FP16_LOCAL_FILENAME,
};
use super::{
    get_or_init_npu_runtime, is_npu_accelerator_enabled, record_fallback, CompiledBucketSession,
    NpuEngineRuntime, EMBED_STATIC_BUCKETS, OCR_REC_WIDTH_BUCKETS,
};

static NPU_TOKENIZER: OnceLock<Arc<Tokenizer>> = OnceLock::new();

fn load_npu_embed_tokenizer() -> Result<Arc<Tokenizer>, AppError> {
    if let Some(tok) = NPU_TOKENIZER.get() {
        return Ok(Arc::clone(tok));
    }
    let npu_tok = resolve_npu_fp16_models_dir().join("tokenizer.json");
    let cpu_tok = AppPaths::global()
        .resolve_overlay_subdir("models/rag")
        .join("embed")
        .join("tokenizer.json");
    let path: PathBuf = if npu_tok.exists() { npu_tok } else { cpu_tok };
    let tok = Tokenizer::from_file(&path).map_err(|e| {
        AppError::EngineStartFailed(format!("Failed loading Granite NPU tokenizer: {e}"))
    })?;
    let arc = Arc::new(tok);
    let _ = NPU_TOKENIZER.set(Arc::clone(&arc));
    Ok(arc)
}

/// Attempts zero-VRAM-contention `Intel(R) AI Boost NPU` clean FP16 static-bucket embedding
/// (`99.5%` CPU power offloaded). Returns `None` in `< 1 ms` when disabled or unavailable so
/// `embed_texts_active_lane` seamlessly runs `CpuPcore` INT8.
pub fn try_embed_texts_npu_fp16(texts: &[String]) -> Option<Vec<Vec<f32>>> {
    if texts.is_empty()
        || !is_npu_accelerator_enabled()
        || !is_openvino_npu_runtime_installed()
        || !is_npu_fp16_models_installed()
    {
        return None;
    }
    match embed_texts_npu_fp16_inner(texts) {
        Ok(vecs) => Some(vecs),
        Err(err) => {
            tracing::warn!("NPU FP16 embedding fell back to CpuPcore: {err}");
            record_fallback(err.to_string());
            None
        }
    }
}

fn embed_texts_npu_fp16_inner(texts: &[String]) -> Result<Vec<Vec<f32>>, AppError> {
    let rt = get_or_init_npu_runtime()?;
    let tokenizer = load_npu_embed_tokenizer()?;
    let fp16_path = resolve_npu_fp16_models_dir().join(GRANITE_FP16_LOCAL_FILENAME);

    let mut encs = Vec::with_capacity(texts.len());
    for t in texts {
        let enc = tokenizer
            .encode(t.as_str(), true)
            .map_err(|e| AppError::Internal(format!("NPU tokenize error: {e}")))?;
        encs.push(enc);
    }

    let mut out_vecs: Vec<Vec<f32>> = Vec::with_capacity(texts.len());
    let mut idx = 0usize;

    while idx < encs.len() {
        let rem = encs.len() - idx;
        let (batch_n, seq_bucket, tp_hint) = if rem >= 4 {
            (4usize, 256usize, true)
        } else {
            let single_len = encs[idx].get_ids().len().min(256);
            (
                1usize,
                select_static_seq_bucket(single_len, EMBED_STATIC_BUCKETS),
                false,
            )
        };

        let dims = [batch_n as i64, seq_bucket as i64];
        let sess_arc = rt.get_or_compile_bucket(&fp16_path, &dims, tp_hint)?;
        let mut ids = vec![0i64; batch_n * seq_bucket];
        let mut mask = vec![0i64; batch_n * seq_bucket];
        let types = vec![0i64; batch_n * seq_bucket];

        for b in 0..batch_n {
            let raw = encs[idx + b].get_ids();
            let take = raw.len().min(seq_bucket);
            for ti in 0..take {
                ids[b * seq_bucket + ti] = raw[ti] as i64;
                mask[b * seq_bucket + ti] = 1;
            }
        }

        let raw_out = run_token_inputs_npu(&rt, &sess_arc, &dims, &ids, &mask, &types)?;
        let dim = 384usize;
        let per_item = raw_out.len() / batch_n;
        for b in 0..batch_n {
            let start = b * per_item;
            let mut v = raw_out[start..start + dim].to_vec();
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if norm > 1e-12 {
                for x in v.iter_mut() {
                    *x /= norm;
                }
            }
            out_vecs.push(v);
        }
        idx += batch_n;
    }

    Ok(out_vecs)
}

fn run_token_inputs_npu(
    rt: &NpuEngineRuntime,
    sess_arc: &Arc<Mutex<CompiledBucketSession>>,
    dims: &[i64; 2],
    ids: &[i64],
    mask: &[i64],
    types: &[i64],
) -> Result<Vec<f32>, AppError> {
    let sess = sess_arc
        .lock()
        .map_err(|_| AppError::Internal("NPU embed session mutex poisoned".to_string()))?;
    let mut shape = OvShape::default();
    let st_s = unsafe { (rt.api.shape_create)(2, dims.as_ptr(), &mut shape) };
    rt.api.check(st_s, "ov_shape_create(embed)")?;

    let mut tensors: Vec<*mut OvTensorOpaque> = Vec::with_capacity(3);
    let slices = [ids, mask, types];
    for s in slices.iter().take(sess.input_count.min(3)) {
        let mut t: *mut OvTensorOpaque = null_mut();
        let st = unsafe {
            (rt.api.tensor_create_from_host_ptr)(
                OV_ELEM_I64,
                shape,
                s.as_ptr() as *mut c_void,
                &mut t,
            )
        };
        if let Err(e) = rt.api.check(st, "tensor_create_from_host_ptr(I64)") {
            for created in tensors {
                unsafe { (rt.api.tensor_free)(created) };
            }
            unsafe {
                let _ = (rt.api.shape_free)(&mut shape);
            }
            return Err(e);
        }
        tensors.push(t);
    }
    unsafe {
        let _ = (rt.api.shape_free)(&mut shape);
    }

    let res = (|| -> Result<Vec<f32>, AppError> {
        for (i, &t) in tensors.iter().enumerate() {
            let st =
                unsafe { (rt.api.infer_request_set_input_tensor_by_index)(sess.infer_req, i, t) };
            rt.api.check(st, "set_input_tensor_by_index(embed)")?;
        }
        let st_inf = unsafe { (rt.api.infer_request_infer)(sess.infer_req) };
        rt.api.check(st_inf, "ov_infer_request_infer(embed)")?;

        let mut out_t: *mut OvTensorOpaque = null_mut();
        let st_out = unsafe {
            (rt.api.infer_request_get_output_tensor_by_index)(sess.infer_req, 0, &mut out_t)
        };
        rt.api.check(st_out, "get_output_tensor_by_index(embed)")?;

        let mut count: usize = 0;
        let mut ptr: *mut c_void = null_mut();
        let st1 = unsafe { (rt.api.tensor_get_size)(out_t, &mut count) };
        let st2 = unsafe { (rt.api.tensor_data)(out_t, &mut ptr) };
        if st1 != 0 || st2 != 0 || ptr.is_null() {
            unsafe { (rt.api.tensor_free)(out_t) };
            return Err(AppError::EngineStartFailed(
                "Failed reading NPU embed output tensor".to_string(),
            ));
        }
        let data = unsafe { std::slice::from_raw_parts(ptr as *const f32, count) }.to_vec();
        unsafe { (rt.api.tensor_free)(out_t) };
        Ok(data)
    })();

    for t in tensors {
        unsafe { (rt.api.tensor_free)(t) };
    }
    res
}

/// Attempts zero-VRAM `PP-OCRv4-Det` inference on NPU using static `[1, 3, 640, 640]` zero-padded bucket.
pub fn try_run_ocr_det_npu(
    det_path: &Path,
    det_data: &[f32],
    det_w: u32,
    det_h: u32,
) -> Option<(Vec<f32>, u32, u32)> {
    if !is_npu_accelerator_enabled()
        || !is_openvino_npu_runtime_installed()
        || det_w > 640
        || det_h > 640
    {
        return None;
    }
    let rt = get_or_init_npu_runtime().ok()?;
    let bucket_side = 640usize;
    let dims = [1i64, 3, bucket_side as i64, bucket_side as i64];
    let sess = rt.get_or_compile_bucket(det_path, &dims, false).ok()?;

    let mut padded = vec![0.0f32; 3 * bucket_side * bucket_side];
    let src_hw = (det_w * det_h) as usize;
    let dst_hw = bucket_side * bucket_side;
    for c in 0..3usize {
        for y in 0..(det_h as usize) {
            let src_off = c * src_hw + y * (det_w as usize);
            let dst_off = c * dst_hw + y * bucket_side;
            padded[dst_off..dst_off + (det_w as usize)]
                .copy_from_slice(&det_data[src_off..src_off + (det_w as usize)]);
        }
    }

    let (out_full, _) = rt
        .run_f32_single_input_with_shape(&sess, &dims, &padded)
        .ok()?;
    if out_full.len() < dst_hw {
        return None;
    }
    let mut cropped = Vec::with_capacity(src_hw);
    for y in 0..(det_h as usize) {
        let off = y * bucket_side;
        cropped.extend_from_slice(&out_full[off..off + (det_w as usize)]);
    }
    Some((cropped, det_w, det_h))
}

/// Attempts zero-VRAM `PP-OCRv4-Rec` inference on NPU using static `[1, 3, 48, 320|640]` right-padded buckets.
pub fn try_run_ocr_rec_npu(
    rec_path: &Path,
    rec_data: &[f32],
    rec_w: u32,
) -> Option<(Vec<f32>, usize, usize)> {
    if !is_npu_accelerator_enabled() || !is_openvino_npu_runtime_installed() || rec_w > 640 {
        return None;
    }
    let rt = get_or_init_npu_runtime().ok()?;
    let bucket_w = select_static_seq_bucket(rec_w as usize, OCR_REC_WIDTH_BUCKETS);
    let h = 48usize;
    let dims = [1i64, 3, h as i64, bucket_w as i64];
    let sess = rt.get_or_compile_bucket(rec_path, &dims, false).ok()?;

    let mut padded = vec![-1.0f32; 3 * h * bucket_w];
    let src_hw = (rec_w as usize) * h;
    let dst_hw = bucket_w * h;
    for c in 0..3usize {
        for y in 0..h {
            let src_off = c * src_hw + y * (rec_w as usize);
            let dst_off = c * dst_hw + y * bucket_w;
            padded[dst_off..dst_off + (rec_w as usize)]
                .copy_from_slice(&rec_data[src_off..src_off + (rec_w as usize)]);
        }
    }

    let (out_full, out_dims) = rt
        .run_f32_single_input_with_shape(&sess, &dims, &padded)
        .ok()?;
    if out_dims.len() < 3 {
        return None;
    }
    let bucket_steps = out_dims[1].max(1);
    let num_classes = out_dims[2].max(1);
    if out_full.len() < bucket_steps * num_classes {
        return None;
    }
    let valid_steps =
        ((rec_w as usize) * bucket_steps).div_ceil(bucket_w).clamp(1, bucket_steps);
    let valid_probs = out_full[..valid_steps * num_classes].to_vec();
    Some((valid_probs, valid_steps, num_classes))
}
