pub mod ffi;
pub mod installer;
mod workloads;

use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::fs;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use openloka_core::{AppError, AuxAcceleratorKind, MirrorId, NpuAcceleratorStatus};
use serde_json::json;

use crate::events::EventSink;
use crate::paths::AppPaths;

use self::ffi::{
    OpenVinoCApi, OvCompiledModelOpaque, OvCoreOpaque, OvInferRequestOpaque, OvPartialShape,
    OvProperty, OvShape, OvTensorOpaque, OV_ELEM_F32,
};
use self::installer::{
    detect_host_npu_hardware, install_npu_accelerator_assets, is_npu_fp16_models_installed,
    is_openvino_npu_runtime_installed, resolve_npu_blob_cache_dir, resolve_npu_fp16_models_dir,
    resolve_openvino_npu_runtime_dir, total_npu_bundle_bytes, GRANITE_FP16_LOCAL_FILENAME,
};

pub use self::workloads::{
    try_embed_texts_npu_fp16, try_run_ocr_det_npu, try_run_ocr_rec_npu,
};

pub(super) const EMBED_STATIC_BUCKETS: &[usize] = &[128, 256];
pub(super) const OCR_REC_WIDTH_BUCKETS: &[usize] = &[320, 640];

static NPU_ENABLED: AtomicBool = AtomicBool::new(false);
static NPU_BLOBS_READY: AtomicBool = AtomicBool::new(false);
static LAST_NPU_FALLBACK: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static NPU_ENGINE: OnceLock<Mutex<Option<Arc<NpuEngineRuntime>>>> = OnceLock::new();

pub(super) struct CompiledBucketSession {
    #[allow(dead_code)]
    pub(super) compiled: *mut OvCompiledModelOpaque,
    pub(super) infer_req: *mut OvInferRequestOpaque,
    pub(super) input_count: usize,
}

unsafe impl Send for CompiledBucketSession {}

pub(super) struct NpuEngineRuntime {
    pub(super) api: OpenVinoCApi,
    pub(super) core: *mut OvCoreOpaque,
    sessions: Mutex<HashMap<String, Arc<Mutex<CompiledBucketSession>>>>,
}

unsafe impl Send for NpuEngineRuntime {}
unsafe impl Sync for NpuEngineRuntime {}

impl Drop for NpuEngineRuntime {
    fn drop(&mut self) {
        if let Ok(mut map) = self.sessions.lock() {
            for (_, sess_arc) in map.drain() {
                if let Ok(sess) = sess_arc.lock() {
                    unsafe {
                        if !sess.infer_req.is_null() {
                            (self.api.infer_request_free)(sess.infer_req);
                        }
                        if !sess.compiled.is_null() {
                            (self.api.compiled_model_free)(sess.compiled);
                        }
                    }
                }
            }
        }
        unsafe {
            if !self.core.is_null() {
                (self.api.core_free)(self.core);
            }
        }
    }
}

pub(super) fn record_fallback(reason: impl Into<String>) {
    let lock = LAST_NPU_FALLBACK.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(reason.into());
    }
}

pub fn set_npu_accelerator_enabled(enabled: bool) {
    NPU_ENABLED.store(enabled, Ordering::Release);
}

pub fn is_npu_accelerator_enabled() -> bool {
    NPU_ENABLED.load(Ordering::Acquire)
}

pub fn get_npu_accelerator_status() -> NpuAcceleratorStatus {
    let hw = detect_host_npu_hardware();
    let hardware_detected = hw.is_some();
    let device_name = hw.as_ref().map(|(n, _)| n.clone());
    let runtime_installed = is_openvino_npu_runtime_installed();
    let fp16_models_installed = is_npu_fp16_models_installed();
    let enabled = is_npu_accelerator_enabled();
    let compiled_blobs_ready = NPU_BLOBS_READY.load(Ordering::Acquire);
    let active_lane = if hardware_detected && runtime_installed && fp16_models_installed && enabled
    {
        AuxAcceleratorKind::IntelNpuOpenVino
    } else {
        AuxAcceleratorKind::CpuPcore
    };
    let fallback_reason = LAST_NPU_FALLBACK
        .get()
        .and_then(|m| m.lock().ok().and_then(|g| g.clone()));

    NpuAcceleratorStatus {
        hardware_detected,
        device_name,
        runtime_installed,
        fp16_models_installed,
        enabled,
        compiled_blobs_ready,
        active_lane,
        bundle_size_bytes: total_npu_bundle_bytes(),
        fallback_reason,
    }
}

/// Installs the OpenVINO C/NPU runtime + clean FP16 Granite Embedding ONNX and pre-compiles
/// static-bucket `.blob` caches onto disk so subsequent boots load in `< 100 ms`.
pub async fn install_and_precompile_npu_accelerator(
    mirror: MirrorId,
    hf_token: Option<&str>,
    sink: Arc<dyn EventSink>,
) -> Result<NpuAcceleratorStatus, AppError> {
    install_npu_accelerator_assets(mirror, hf_token, &sink).await?;
    sink.emit_json(
        "npu://install-progress",
        json!({ "phase": "compiling_blobs", "percent": 90.0 }),
    );
    tokio::task::spawn_blocking(precompile_default_npu_blobs)
        .await
        .map_err(|e| AppError::Internal(format!("NPU compile worker join error: {e}")))??;
    set_npu_accelerator_enabled(true);
    sink.emit_json(
        "npu://install-progress",
        json!({ "phase": "ready", "percent": 100.0 }),
    );
    Ok(get_npu_accelerator_status())
}

pub fn precompile_default_npu_blobs() -> Result<(), AppError> {
    let rt = get_or_init_npu_runtime()?;
    let fp16_path = resolve_npu_fp16_models_dir().join(GRANITE_FP16_LOCAL_FILENAME);
    if fp16_path.exists() {
        for &seq in EMBED_STATIC_BUCKETS {
            let _ = rt.get_or_compile_bucket(&fp16_path, &[1, seq as i64], false)?;
        }
        let _ = rt.get_or_compile_bucket(&fp16_path, &[4, 256], true)?;
    }
    let ocr_dir = AppPaths::global().resolve_overlay_subdir("engines/onnx/ocr");
    let det_path = ocr_dir.join("ch_PP-OCRv4_det_infer.onnx");
    let rec_path = ocr_dir.join("ch_PP-OCRv4_rec_infer.onnx");
    if det_path.exists() {
        let _ = rt.get_or_compile_bucket(&det_path, &[1, 3, 640, 640], false)?;
    }
    if rec_path.exists() {
        for &w in OCR_REC_WIDTH_BUCKETS {
            let _ = rt.get_or_compile_bucket(&rec_path, &[1, 3, 48, w as i64], false)?;
        }
    }
    NPU_BLOBS_READY.store(true, Ordering::Release);
    Ok(())
}

pub(super) fn get_or_init_npu_runtime() -> Result<Arc<NpuEngineRuntime>, AppError> {
    let slot = NPU_ENGINE.get_or_init(|| Mutex::new(None));
    let mut guard = slot
        .lock()
        .map_err(|_| AppError::Internal("NPU runtime mutex poisoned".to_string()))?;
    if let Some(ref existing) = *guard {
        return Ok(Arc::clone(existing));
    }

    let hw = detect_host_npu_hardware();
    let driver_ver = hw.as_ref().and_then(|(_, v)| v.as_deref());
    let runtime_dir = resolve_openvino_npu_runtime_dir();
    let api = OpenVinoCApi::load_from_dir(&runtime_dir)?;

    let mut core: *mut OvCoreOpaque = null_mut();
    let st = unsafe { (api.core_create)(&mut core) };
    api.check(st, "ov_core_create")?;

    let devs = api.list_devices(core);
    if !devs.iter().any(|d| d == "NPU") {
        unsafe { (api.core_free)(core) };
        return Err(AppError::EngineNotFound(format!(
            "OpenVINO loaded, but 'NPU' device not exposed by driver (available: {devs:?})"
        )));
    }

    let cache_dir = resolve_npu_blob_cache_dir(driver_ver);
    fs::create_dir_all(&cache_dir)?;
    api.set_cache_dir(core, &cache_dir)?;

    let rt = Arc::new(NpuEngineRuntime {
        api,
        core,
        sessions: Mutex::new(HashMap::new()),
    });
    *guard = Some(Arc::clone(&rt));
    Ok(rt)
}

impl NpuEngineRuntime {
    pub(super) fn get_or_compile_bucket(
        &self,
        model_path: &Path,
        static_dims: &[i64],
        throughput_hint: bool,
    ) -> Result<Arc<Mutex<CompiledBucketSession>>, AppError> {
        let key = format!(
            "{}::{:?}::tp={throughput_hint}",
            model_path.display(),
            static_dims
        );
        if let Ok(map) = self.sessions.lock() {
            if let Some(found) = map.get(&key) {
                return Ok(Arc::clone(found));
            }
        }

        let model = self.api.read_model_file(self.core, model_path)?;
        let mut input_count: usize = 0;
        let st_in = unsafe { (self.api.model_inputs_size)(model, &mut input_count) };
        if let Err(e) = self.api.check(st_in, "ov_model_inputs_size") {
            unsafe { (self.api.model_free)(model) };
            return Err(e);
        }

        let mut port_indexes: Vec<usize> = Vec::with_capacity(input_count);
        let mut pshapes: Vec<OvPartialShape> = Vec::with_capacity(input_count);
        for idx in 0..input_count {
            let mut ps = OvPartialShape::default();
            let st_ps = unsafe {
                (self.api.partial_shape_create_static)(
                    static_dims.len() as i64,
                    static_dims.as_ptr(),
                    &mut ps,
                )
            };
            if let Err(e) = self.api.check(st_ps, "ov_partial_shape_create_static") {
                for mut created in pshapes {
                    unsafe { (self.api.partial_shape_free)(&mut created) };
                }
                unsafe { (self.api.model_free)(model) };
                return Err(e);
            }
            port_indexes.push(idx);
            pshapes.push(ps);
        }

        let st_rs = unsafe {
            (self.api.model_reshape_by_port_indexes)(
                model,
                port_indexes.as_ptr(),
                pshapes.as_ptr(),
                input_count,
            )
        };
        for mut ps in pshapes {
            unsafe { (self.api.partial_shape_free)(&mut ps) };
        }
        if let Err(e) = self.api.check(st_rs, "ov_model_reshape_by_port_indexes") {
            unsafe { (self.api.model_free)(model) };
            return Err(e);
        }

        let dev_npu = CString::new("NPU").unwrap();
        let prop_key = CString::new("PERFORMANCE_HINT").unwrap();
        let prop_val = CString::new(if throughput_hint {
            "THROUGHPUT"
        } else {
            "LATENCY"
        })
        .unwrap();
        let prop = OvProperty {
            key: prop_key.as_ptr(),
            value: prop_val.as_ptr() as *const c_void,
        };

        let mut compiled: *mut OvCompiledModelOpaque = null_mut();
        let st_cmp = unsafe {
            (self.api.core_compile_model_props)(
                self.core,
                model,
                dev_npu.as_ptr(),
                1,
                &prop,
                &mut compiled,
            )
        };
        unsafe { (self.api.model_free)(model) };
        self.api.check(st_cmp, "ov_core_compile_model_props(NPU)")?;

        let mut infer_req: *mut OvInferRequestOpaque = null_mut();
        let st_req =
            unsafe { (self.api.compiled_model_create_infer_request)(compiled, &mut infer_req) };
        if let Err(e) = self.api.check(st_req, "create_infer_request") {
            unsafe { (self.api.compiled_model_free)(compiled) };
            return Err(e);
        }

        let sess = Arc::new(Mutex::new(CompiledBucketSession {
            compiled,
            infer_req,
            input_count,
        }));
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(key, Arc::clone(&sess));
        }
        NPU_BLOBS_READY.store(true, Ordering::Release);
        Ok(sess)
    }

    pub(super) fn run_f32_single_input_with_shape(
        &self,
        sess_arc: &Arc<Mutex<CompiledBucketSession>>,
        dims: &[i64],
        input: &[f32],
    ) -> Result<(Vec<f32>, Vec<usize>), AppError> {
        let sess = sess_arc
            .lock()
            .map_err(|_| AppError::Internal("NPU session mutex poisoned".to_string()))?;
        let mut shape = OvShape::default();
        let st_s =
            unsafe { (self.api.shape_create)(dims.len() as i64, dims.as_ptr(), &mut shape) };
        self.api.check(st_s, "ov_shape_create")?;

        let mut in_tensor: *mut OvTensorOpaque = null_mut();
        let st_t = unsafe {
            (self.api.tensor_create_from_host_ptr)(
                OV_ELEM_F32,
                shape,
                input.as_ptr() as *mut c_void,
                &mut in_tensor,
            )
        };
        unsafe {
            let _ = (self.api.shape_free)(&mut shape);
        }
        self.api.check(st_t, "tensor_create_from_host_ptr(F32)")?;

        let res = (|| -> Result<(Vec<f32>, Vec<usize>), AppError> {
            let st_set = unsafe {
                (self.api.infer_request_set_input_tensor_by_index)(sess.infer_req, 0, in_tensor)
            };
            self.api.check(st_set, "set_input_tensor_by_index")?;
            let st_inf = unsafe { (self.api.infer_request_infer)(sess.infer_req) };
            self.api.check(st_inf, "ov_infer_request_infer")?;

            let mut out_tensor: *mut OvTensorOpaque = null_mut();
            let st_out = unsafe {
                (self.api.infer_request_get_output_tensor_by_index)(sess.infer_req, 0, &mut out_tensor)
            };
            self.api.check(st_out, "get_output_tensor_by_index")?;

            let mut out_shape = OvShape::default();
            let mut out_dims = Vec::new();
            if unsafe { (self.api.tensor_get_shape)(out_tensor, &mut out_shape) } == 0 {
                if !out_shape.dims.is_null() && out_shape.rank > 0 {
                    let ds = unsafe {
                        std::slice::from_raw_parts(out_shape.dims, out_shape.rank as usize)
                    };
                    out_dims = ds.iter().map(|&d| d.max(0) as usize).collect();
                }
                unsafe {
                    let _ = (self.api.shape_free)(&mut out_shape);
                }
            }

            let mut elem_count: usize = 0;
            let mut raw_ptr: *mut c_void = null_mut();
            let st_sz = unsafe { (self.api.tensor_get_size)(out_tensor, &mut elem_count) };
            let st_dt = unsafe { (self.api.tensor_data)(out_tensor, &mut raw_ptr) };
            if st_sz != 0 || st_dt != 0 || raw_ptr.is_null() {
                unsafe { (self.api.tensor_free)(out_tensor) };
                return Err(AppError::EngineStartFailed(
                    "Failed extracting NPU output tensor data".to_string(),
                ));
            }
            let slice = unsafe { std::slice::from_raw_parts(raw_ptr as *const f32, elem_count) };
            let copied = slice.to_vec();
            unsafe { (self.api.tensor_free)(out_tensor) };
            Ok((copied, out_dims))
        })();

        unsafe { (self.api.tensor_free)(in_tensor) };
        res
    }
}
