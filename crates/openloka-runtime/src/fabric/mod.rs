pub mod artifact_cache;
pub mod download_stream;
pub mod governor;
pub mod job;
pub mod kv_pool;
pub mod net;
pub mod npu_openvino;
pub mod onnx_installer;
pub mod onnx_pool;
pub mod perf;

pub use artifact_cache::{source_fingerprint, DerivedArtifactCache};
pub use governor::{ComputeLane, GpuLeaseGuard, ResourceGovernor, WorkloadKind};
pub use job::{JobContext, ScopedTempDir};
pub use kv_pool::{compute_prefix_hash, slot_filename_for, KvCachePool, DEFAULT_KV_POOL_MAX_BYTES};
pub use net::resolve_available_loopback_port;
pub use npu_openvino::{
    get_npu_accelerator_status, install_and_precompile_npu_accelerator, is_npu_accelerator_enabled,
    precompile_default_npu_blobs, set_npu_accelerator_enabled, try_embed_texts_npu_fp16,
    try_run_ocr_det_npu, try_run_ocr_rec_npu,
};
pub use onnx_installer::{ensure_onnx_dylib, onnx_dylib_filename, resolve_onnx_dir};
pub use onnx_pool::{
    acquire_cached_session, acquire_onnx_session, cached_onnx_session_count, create_cpu_session,
    create_session, ensure_onnx_initialized, evict_all_onnx_sessions, evict_gpu_onnx_sessions,
    evict_onnx_session, evict_onnx_session_target, reap_idle_onnx_sessions, OnnxDeviceTarget,
};
pub use perf::{
    compute_hardware_fingerprint, evaluate_swap_guard, get_perf_profile, list_perf_profiles,
    make_profile_key, record_perf_sample, sample_process_page_faults, PerfProfileRecord,
    PerfRunSample, SwapGuardVerdict, ADVICE_LOWER_CTX_OR_KV_QUANT,
};
