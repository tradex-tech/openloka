pub mod artifact_cache;
pub mod governor;
pub mod job;
pub mod kv_pool;
pub mod perf;

pub use artifact_cache::{source_fingerprint, DerivedArtifactCache};
pub use governor::{ComputeLane, GpuLeaseGuard, ResourceGovernor, WorkloadKind};
pub use job::{JobContext, ScopedTempDir};
pub use kv_pool::{compute_prefix_hash, slot_filename_for, KvCachePool, DEFAULT_KV_POOL_MAX_BYTES};
pub use perf::{
    compute_hardware_fingerprint, evaluate_swap_guard, get_perf_profile, list_perf_profiles,
    make_profile_key, record_perf_sample, sample_process_page_faults, PerfProfileRecord,
    PerfRunSample, SwapGuardVerdict, ADVICE_LOWER_CTX_OR_KV_QUANT,
};
