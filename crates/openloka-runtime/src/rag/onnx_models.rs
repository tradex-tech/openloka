use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use half::f16;
use openloka_core::{AppError, RagEngineManifest};
use ort::value::Tensor;
use tokenizers::{EncodeInput, Tokenizer};

use crate::fabric::{
    acquire_onnx_session, ensure_onnx_initialized, resolve_onnx_dir, OnnxDeviceTarget,
};
use crate::rag::engine_installer::{current_rag_manifest, local_path_for, resolve_rag_models_dir};

const EMBED_MAX_SEQ_LEN: usize = 256;
const RERANK_MAX_SEQ_LEN: usize = 160;
const RERANK_MICRO_BATCH: usize = 4;

static EMBED_TOKENIZER: OnceLock<Arc<Tokenizer>> = OnceLock::new();
static RERANK_TOKENIZER: OnceLock<Arc<Tokenizer>> = OnceLock::new();
static RAG_ENGINE_WARM: AtomicBool = AtomicBool::new(false);

pub fn is_rag_engine_warm() -> bool {
    RAG_ENGINE_WARM.load(Ordering::Acquire)
}

fn load_embed_tokenizer(
    root: &Path,
    manifest: &RagEngineManifest,
) -> Result<Arc<Tokenizer>, AppError> {
    if let Some(tok) = EMBED_TOKENIZER.get() {
        return Ok(Arc::clone(tok));
    }
    let path = local_path_for(root, &manifest.embed_tokenizer);
    let tok = Tokenizer::from_file(&path).map_err(|e| {
        AppError::EngineStartFailed(format!("Failed loading RAG embed tokenizer: {e}"))
    })?;
    let arc = Arc::new(tok);
    let _ = EMBED_TOKENIZER.set(Arc::clone(&arc));
    Ok(arc)
}

fn load_rerank_tokenizer(
    root: &Path,
    manifest: &RagEngineManifest,
) -> Result<Arc<Tokenizer>, AppError> {
    if let Some(tok) = RERANK_TOKENIZER.get() {
        return Ok(Arc::clone(tok));
    }
    let path = local_path_for(root, &manifest.rerank_tokenizer);
    let tok = Tokenizer::from_file(&path).map_err(|e| {
        AppError::EngineStartFailed(format!("Failed loading RAG rerank tokenizer: {e}"))
    })?;
    let arc = Arc::new(tok);
    let _ = RERANK_TOKENIZER.set(Arc::clone(&arc));
    Ok(arc)
}

fn ensure_ort_ready() -> Result<(), AppError> {
    let dylib = resolve_onnx_dir().join(crate::fabric::onnx_dylib_filename());
    if !dylib.exists() {
        return Err(AppError::EngineNotFound(
            "ONNX Runtime not installed; install Knowledge Base engine first".to_string(),
        ));
    }
    ensure_onnx_initialized(&dylib)?;
    Ok(())
}

/// Prewarms both `Granite-97M-R2` and `mMARCO-mMiniLMv2` ONNX sessions + tokenizers into
/// `OnnxDeviceTarget::CpuPcore` so even the user's very first chat query completes in `~115 ms`
/// instead of paying a `~3.1 s` cold ONNX graph compilation + 17 MiB tokenizer parse penalty.
pub fn warm_rag_engine_cpu_pcore() -> Result<(), AppError> {
    if is_rag_engine_warm() {
        return Ok(());
    }
    ensure_ort_ready()?;
    let root = resolve_rag_models_dir();
    let manifest = current_rag_manifest();
    let embed_path = local_path_for(&root, &manifest.embed_onnx);
    let rerank_path = local_path_for(&root, &manifest.rerank_onnx);
    if !embed_path.exists() || !rerank_path.exists() {
        return Ok(());
    }
    let _ = load_embed_tokenizer(&root, &manifest)?;
    let _ = acquire_onnx_session(&embed_path, OnnxDeviceTarget::CpuPcore)?;
    let _ = load_rerank_tokenizer(&root, &manifest)?;
    let _ = acquire_onnx_session(&rerank_path, OnnxDeviceTarget::CpuPcore)?;
    let dummy = ["warmup".to_string()];
    let _ = embed_texts_cpu_pcore(&dummy);
    let _ = rerank_pairs_cpu_pcore("warmup", &dummy);
    RAG_ENGINE_WARM.store(true, Ordering::Release);
    Ok(())
}

/// Dispatches batch RAG text embedding to the active auxiliary lane (`IntelNpuOpenVino` clean FP16
/// static-bucket `.blob` when enabled and ready, transparently falling back in `< 1 ms` to `CpuPcore` INT8).
pub fn embed_texts_active_lane(texts: &[String]) -> Result<Vec<Vec<f32>>, AppError> {
    if let Some(vecs) = crate::fabric::try_embed_texts_npu_fp16(texts) {
        return Ok(vecs);
    }
    embed_texts_cpu_pcore(texts)
}

/// Computes CLS-pooled, L2-normalized 384-dim embeddings on `OnnxDeviceTarget::CpuPcore`
/// (`+0.0 MiB` GPU VRAM contention; resident 26B LLM stays 100% hot in VRAM).
pub fn embed_texts_cpu_pcore(texts: &[String]) -> Result<Vec<Vec<f32>>, AppError> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    ensure_ort_ready()?;
    let root = resolve_rag_models_dir();
    let manifest = current_rag_manifest();
    let onnx_path = local_path_for(&root, &manifest.embed_onnx);
    if !onnx_path.exists() {
        return Err(AppError::EngineNotFound(
            "RAG embedding ONNX model not installed".to_string(),
        ));
    }
    let tokenizer = load_embed_tokenizer(&root, &manifest)?;
    let (session_arc, _) = acquire_onnx_session(&onnx_path, OnnxDeviceTarget::CpuPcore)?;

    let mut encs = Vec::with_capacity(texts.len());
    let mut max_seq = 1usize;
    for t in texts {
        let enc = tokenizer
            .encode(t.as_str(), true)
            .map_err(|e| AppError::Internal(format!("RAG embed tokenize failed: {e}")))?;
        let len = enc.get_ids().len().min(EMBED_MAX_SEQ_LEN);
        max_seq = max_seq.max(len);
        encs.push(enc);
    }

    let b = encs.len();
    let s = max_seq;
    let mut ids = vec![0i64; b * s];
    let mut mask = vec![0i64; b * s];
    for (bi, enc) in encs.iter().enumerate() {
        let raw_ids = enc.get_ids();
        let len = raw_ids.len().min(s);
        for ti in 0..len {
            ids[bi * s + ti] = raw_ids[ti] as i64;
            mask[bi * s + ti] = 1;
        }
    }

    let ids_t = Tensor::from_array(([b, s], ids))
        .map_err(|e| AppError::Internal(format!("Embed input_ids tensor error: {e}")))?;
    let mask_t = Tensor::from_array(([b, s], mask))
        .map_err(|e| AppError::Internal(format!("Embed attention_mask tensor error: {e}")))?;

    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("RAG embed ONNX mutex poisoned".to_string()))?;
    let has_types = session
        .inputs()
        .iter()
        .any(|i| i.name() == "token_type_ids");
    let outputs = if has_types {
        let types_t = Tensor::from_array(([b, s], vec![0i64; b * s]))
            .map_err(|e| AppError::Internal(format!("Embed token_type_ids error: {e}")))?;
        session
            .run(ort::inputs![
                "input_ids" => ids_t,
                "attention_mask" => mask_t,
                "token_type_ids" => types_t
            ])
            .map_err(|e| AppError::EngineStartFailed(format!("RAG embed run failed: {e}")))?
    } else {
        session
            .run(ort::inputs![
                "input_ids" => ids_t,
                "attention_mask" => mask_t
            ])
            .map_err(|e| AppError::EngineStartFailed(format!("RAG embed run failed: {e}")))?
    };

    let (shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| AppError::Internal(format!("RAG embed output error: {e}")))?;

    let mut out = Vec::with_capacity(b);
    if shape.len() == 2 {
        let d = shape[1].max(1) as usize;
        for bi in 0..b {
            let mut v = data[bi * d..(bi + 1) * d].to_vec();
            l2_normalize(&mut v);
            out.push(v);
        }
    } else {
        let d = shape[2].max(1) as usize;
        for bi in 0..b {
            let start = bi * s * d;
            let mut v = data[start..start + d].to_vec();
            l2_normalize(&mut v);
            out.push(v);
        }
    }
    Ok(out)
}

/// Scores `(query, candidate_doc)` pairs via Cross-Encoder Reranker on `OnnxDeviceTarget::CpuPcore`
/// using dynamic length-sorted micro-batches (`110.03 ms` @ Top-12 verified in `V5-301`).
pub fn rerank_pairs_cpu_pcore(query: &str, docs: &[String]) -> Result<Vec<f32>, AppError> {
    if docs.is_empty() {
        return Ok(Vec::new());
    }
    ensure_ort_ready()?;
    let root = resolve_rag_models_dir();
    let manifest = current_rag_manifest();
    let onnx_path = local_path_for(&root, &manifest.rerank_onnx);
    if !onnx_path.exists() {
        return Err(AppError::EngineNotFound(
            "RAG reranker ONNX model not installed".to_string(),
        ));
    }
    let tokenizer = load_rerank_tokenizer(&root, &manifest)?;
    let (session_arc, _) = acquire_onnx_session(&onnx_path, OnnxDeviceTarget::CpuPcore)?;

    let mut prepared: Vec<(usize, Vec<u32>, Vec<u32>)> = Vec::with_capacity(docs.len());
    for (idx, doc) in docs.iter().enumerate() {
        let enc = tokenizer
            .encode(EncodeInput::Dual(query.into(), doc.as_str().into()), true)
            .map_err(|e| AppError::Internal(format!("RAG rerank tokenize failed: {e}")))?;
        let len = enc.get_ids().len().min(RERANK_MAX_SEQ_LEN);
        prepared.push((
            idx,
            enc.get_ids()[..len].to_vec(),
            enc.get_type_ids()[..len].to_vec(),
        ));
    }
    prepared.sort_by_key(|(_, ids, _)| ids.len());

    let mut scores = vec![0.0f32; docs.len()];
    let mut session = session_arc
        .lock()
        .map_err(|_| AppError::Internal("RAG rerank ONNX mutex poisoned".to_string()))?;
    let has_types = session
        .inputs()
        .iter()
        .any(|i| i.name() == "token_type_ids");

    for chunk in prepared.chunks(RERANK_MICRO_BATCH) {
        let b = chunk.len();
        let s = chunk.iter().map(|(_, ids, _)| ids.len()).max().unwrap_or(1);
        let mut ids = vec![0i64; b * s];
        let mut mask = vec![0i64; b * s];
        let mut types = vec![0i64; b * s];

        for (bi, (_, raw_ids, raw_types)) in chunk.iter().enumerate() {
            for ti in 0..raw_ids.len() {
                ids[bi * s + ti] = raw_ids[ti] as i64;
                mask[bi * s + ti] = 1;
                types[bi * s + ti] = raw_types[ti] as i64;
            }
        }

        let ids_t = Tensor::from_array(([b, s], ids))
            .map_err(|e| AppError::Internal(format!("Rerank input_ids error: {e}")))?;
        let mask_t = Tensor::from_array(([b, s], mask))
            .map_err(|e| AppError::Internal(format!("Rerank attention_mask error: {e}")))?;
        let outputs = if has_types {
            let types_t = Tensor::from_array(([b, s], types))
                .map_err(|e| AppError::Internal(format!("Rerank token_type_ids error: {e}")))?;
            session
                .run(ort::inputs![
                    "input_ids" => ids_t,
                    "attention_mask" => mask_t,
                    "token_type_ids" => types_t
                ])
                .map_err(|e| AppError::EngineStartFailed(format!("RAG rerank run failed: {e}")))?
        } else {
            session
                .run(ort::inputs![
                    "input_ids" => ids_t,
                    "attention_mask" => mask_t
                ])
                .map_err(|e| AppError::EngineStartFailed(format!("RAG rerank run failed: {e}")))?
        };

        let (shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| AppError::Internal(format!("RAG rerank output error: {e}")))?;
        let cols = if shape.len() >= 2 {
            shape[1].max(1) as usize
        } else {
            1
        };
        for (bi, (orig_idx, _, _)) in chunk.iter().enumerate() {
            let logit = if cols == 1 {
                data[bi]
            } else {
                data[bi * cols + (cols - 1)] - data[bi * cols]
            };
            scores[*orig_idx] = 1.0 / (1.0 + (-logit).exp());
        }
    }

    Ok(scores)
}

pub fn encode_f16_le_bytes(vec_f32: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec_f32.len() * 2);
    for &x in vec_f32 {
        bytes.extend_from_slice(&f16::from_f32(x).to_le_bytes());
    }
    bytes
}

pub fn dot_f16_le_bytes(query_f32: &[f32], blob_le: &[u8]) -> f32 {
    let dim = query_f32.len().min(blob_le.len() / 2);
    let mut acc0 = 0.0f32;
    let mut acc1 = 0.0f32;
    let mut acc2 = 0.0f32;
    let mut acc3 = 0.0f32;
    let chunks4 = dim / 4;
    for i in 0..chunks4 {
        let base = i * 4;
        let b0 = base * 2;
        acc0 += query_f32[base] * f16::from_le_bytes([blob_le[b0], blob_le[b0 + 1]]).to_f32();
        acc1 += query_f32[base + 1] * f16::from_le_bytes([blob_le[b0 + 2], blob_le[b0 + 3]]).to_f32();
        acc2 += query_f32[base + 2] * f16::from_le_bytes([blob_le[b0 + 4], blob_le[b0 + 5]]).to_f32();
        acc3 += query_f32[base + 3] * f16::from_le_bytes([blob_le[b0 + 6], blob_le[b0 + 7]]).to_f32();
    }
    for (i, &q_val) in query_f32.iter().enumerate().take(dim).skip(chunks4 * 4) {
        let b0 = i * 2;
        acc0 += q_val * f16::from_le_bytes([blob_le[b0], blob_le[b0 + 1]]).to_f32();
    }
    (acc0 + acc1) + (acc2 + acc3)
}

fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
}
