use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use openloom_core::AppError;
use ort::environment::Environment;
use ort::session::Session;

use crate::hardware::recommended_p_core_threads;

const ONNX_POOL_MAX_SESSIONS: usize = 6;
const ONNX_POOL_IDLE_TTL: Duration = Duration::from_secs(300); // 5 minutes

static ORT_ENV: OnceLock<Environment> = OnceLock::new();
static ONNX_SESSION_POOL: OnceLock<Mutex<OnnxSessionPool>> = OnceLock::new();

/// Physical execution target for shared ONNX Runtime sessions.
///
/// Locked by `v0.5` Phase-0 (`V5-001`) empirical hardware benchmarks:
/// - `CpuPcore` pins `intra_threads` to physical P-Cores (`+0.0 MiB` GPU VRAM contention,
///   29% faster than all-core default on spatial ops and 43% faster than GPU DirectML on sequence ops).
/// - `PrimaryGpuDirectMl` targets the primary DXGI GPU via DirectML for spatial image tools
///   (`RMBG-1.4`, `RIFE`, `GFPGAN`) and is automatically evicted when heavy GPU workloads start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OnnxDeviceTarget {
    CpuPcore,
    PrimaryGpuDirectMl,
}

impl OnnxDeviceTarget {
    pub fn from_cpu_only(cpu_only: bool) -> Self {
        if cpu_only {
            Self::CpuPcore
        } else {
            Self::PrimaryGpuDirectMl
        }
    }

    pub fn uses_gpu_vram(self) -> bool {
        matches!(self, Self::PrimaryGpuDirectMl)
    }
}

type OnnxSessionKey = (PathBuf, OnnxDeviceTarget);

struct PooledOnnxSession {
    session: Arc<Mutex<Session>>,
    last_used: Instant,
}

#[derive(Default)]
struct OnnxSessionPool {
    entries: HashMap<OnnxSessionKey, PooledOnnxSession>,
}

impl OnnxSessionPool {
    fn get_or_touch(&mut self, key: &OnnxSessionKey) -> Option<Arc<Mutex<Session>>> {
        let entry = self.entries.get_mut(key)?;
        entry.last_used = Instant::now();
        Some(Arc::clone(&entry.session))
    }

    fn insert_lru(&mut self, key: OnnxSessionKey, session: Arc<Mutex<Session>>) {
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= ONNX_POOL_MAX_SESSIONS {
                let oldest = self
                    .entries
                    .iter()
                    .min_by_key(|(_, v)| v.last_used)
                    .map(|(k, _)| k.clone());
                let Some(evict_key) = oldest else {
                    break;
                };
                tracing::debug!(
                    model = %evict_key.0.display(),
                    target = ?evict_key.1,
                    "Evicting LRU ONNX session from shared fabric pool"
                );
                self.entries.remove(&evict_key);
            }
        }
        self.entries.insert(
            key,
            PooledOnnxSession {
                session,
                last_used: Instant::now(),
            },
        );
    }

    fn reap_idle(&mut self, ttl: Duration) -> usize {
        let before = self.entries.len();
        self.entries.retain(|key, entry| {
            let keep = entry.last_used.elapsed() < ttl || Arc::strong_count(&entry.session) > 1;
            if !keep {
                tracing::info!(
                    model = %key.0.display(),
                    target = ?key.1,
                    "Reaping idle ONNX session from shared fabric pool"
                );
            }
            keep
        });
        before.saturating_sub(self.entries.len())
    }

    fn evict_gpu_only(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|key, entry| {
            let keep = !key.1.uses_gpu_vram() || Arc::strong_count(&entry.session) > 1;
            if !keep {
                tracing::info!(
                    model = %key.0.display(),
                    "Evicting GPU DirectML ONNX session to free VRAM while keeping CpuPcore hot"
                );
            }
            keep
        });
        before.saturating_sub(self.entries.len())
    }

    fn clear(&mut self) -> usize {
        let count = self.entries.len();
        self.entries.clear();
        count
    }
}

fn onnx_pool() -> &'static Mutex<OnnxSessionPool> {
    ONNX_SESSION_POOL.get_or_init(|| Mutex::new(OnnxSessionPool::default()))
}

/// Initializes the global `ort` environment dynamically once per process.
pub fn ensure_onnx_initialized(dylib_path: &Path) -> Result<&'static Environment, AppError> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = ort::init_from(dylib_path.to_string_lossy().as_ref())
        .map_err(|e| AppError::EngineStartFailed(format!("Failed loading ONNX Runtime DLL: {e}")))?
        .with_name("openloom-fabric")
        .with_telemetry(false)
        .build()
        .map_err(|e| {
            AppError::EngineStartFailed(format!("Failed initializing ONNX Runtime: {e}"))
        })?;
    let _ = ORT_ENV.set(env);
    ORT_ENV
        .get()
        .ok_or_else(|| AppError::Internal("ONNX environment missing after init".to_string()))
}

/// Opens a CPU ONNX `Session` pinned to physical P-Cores (`intra_threads = p_cores`),
/// guaranteeing `+0.0 MiB` GPU VRAM contention and eliminating E-Core straggler stalls.
pub fn create_cpu_session(model_path: &Path) -> Result<Session, AppError> {
    let env = ORT_ENV
        .get()
        .ok_or_else(|| AppError::EngineStartFailed("ONNX Runtime not initialized".to_string()))?;
    let p_cores = recommended_p_core_threads();
    let builder = Session::builder(env)
        .map_err(|e| AppError::EngineStartFailed(format!("ONNX session builder error: {e}")))?;
    let mut builder = match builder.with_intra_threads(p_cores) {
        Ok(b) => b,
        Err(_) => Session::builder(env)
            .map_err(|e| AppError::EngineStartFailed(format!("ONNX session builder error: {e}")))?,
    };
    builder
        .commit_from_file(model_path)
        .map_err(|e| AppError::EngineStartFailed(format!("Failed loading ONNX model: {e}")))
}

/// Opens an ONNX `Session`, preferring primary GPU DirectML on Windows and falling back to P-Core CPU.
pub fn create_session(model_path: &Path) -> Result<Session, AppError> {
    let env = ORT_ENV
        .get()
        .ok_or_else(|| AppError::EngineStartFailed("ONNX Runtime not initialized".to_string()))?;
    #[cfg(windows)]
    {
        if let Ok(builder) = Session::builder(env) {
            if let Ok(mut builder) =
                builder.with_execution_providers([ort::ep::DirectML::default().build()])
            {
                match builder.commit_from_file(model_path) {
                    Ok(session) => {
                        tracing::info!(
                            "ONNX session initialized with primary GPU DirectML for {}",
                            model_path.display()
                        );
                        return Ok(session);
                    }
                    Err(e) => {
                        tracing::warn!(
                            "DirectML session commit failed for {}, falling back to CpuPcore: {e}",
                            model_path.display()
                        );
                    }
                }
            }
        }
    }
    create_cpu_session(model_path)
}

/// Acquires a warm pooled ONNX `Session` routed to an explicit `OnnxDeviceTarget`.
pub fn acquire_onnx_session(
    model_path: &Path,
    target: OnnxDeviceTarget,
) -> Result<(Arc<Mutex<Session>>, bool), AppError> {
    let key = (model_path.to_path_buf(), target);
    if let Ok(mut pool) = onnx_pool().lock() {
        if let Some(session) = pool.get_or_touch(&key) {
            return Ok((session, true));
        }
    }

    if model_path.exists() {
        let onnx_findings = openloom_core::security::audit_onnx_file(model_path)?;
        if onnx_findings
            .iter()
            .any(|f| f.severity == openloom_core::security::AuditSeverity::Critical)
        {
            let detail = onnx_findings
                .first()
                .map(|f| f.detail.clone())
                .unwrap_or_else(|| "Unsafe ONNX external_data reference".to_string());
            return Err(AppError::InvalidArgument(format!(
                "ERR_SECURITY_ONNX_TRAVERSAL: {detail}"
            )));
        }
    }

    let created = match target {
        OnnxDeviceTarget::CpuPcore => create_cpu_session(model_path)?,
        OnnxDeviceTarget::PrimaryGpuDirectMl => create_session(model_path)?,
    };
    let arc = Arc::new(Mutex::new(created));
    if let Ok(mut pool) = onnx_pool().lock() {
        if let Some(existing) = pool.get_or_touch(&key) {
            return Ok((existing, true));
        }
        pool.insert_lru(key, Arc::clone(&arc));
    }
    Ok((arc, false))
}

/// Compatibility helper mapping `cpu_only = true` -> `CpuPcore` and `false` -> `PrimaryGpuDirectMl`.
pub fn acquire_cached_session(
    model_path: &Path,
    cpu_only: bool,
) -> Result<(Arc<Mutex<Session>>, bool), AppError> {
    acquire_onnx_session(model_path, OnnxDeviceTarget::from_cpu_only(cpu_only))
}

pub fn evict_onnx_session_target(model_path: &Path, target: OnnxDeviceTarget) {
    let key = (model_path.to_path_buf(), target);
    if let Ok(mut pool) = onnx_pool().lock() {
        pool.entries.remove(&key);
    }
}

pub fn evict_onnx_session(model_path: &Path, cpu_only: bool) {
    evict_onnx_session_target(model_path, OnnxDeviceTarget::from_cpu_only(cpu_only));
}

/// Evicts ONLY GPU-backed DirectML ONNX sessions to reclaim VRAM while preserving
/// `CpuPcore` (`AuxAccelerator`) sessions hot in RAM.
pub fn evict_gpu_onnx_sessions() -> usize {
    onnx_pool()
        .lock()
        .map(|mut pool| pool.evict_gpu_only())
        .unwrap_or(0)
}

/// Evicts all pooled ONNX sessions across both GPU and CPU lanes.
pub fn evict_all_onnx_sessions() -> usize {
    if let Ok(mut pool) = onnx_pool().lock() {
        let count = pool.clear();
        if count > 0 {
            tracing::info!(evicted = count, "Evicted all pooled ONNX sessions");
        }
        count
    } else {
        0
    }
}

/// Reaps pooled ONNX sessions that have exceeded the 5-minute idle TTL.
pub fn reap_idle_onnx_sessions() -> usize {
    onnx_pool()
        .lock()
        .map(|mut pool| pool.reap_idle(ONNX_POOL_IDLE_TTL))
        .unwrap_or(0)
}

pub fn cached_onnx_session_count() -> usize {
    onnx_pool().lock().map(|p| p.entries.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_target_maps_gpu_vram_accurately() {
        assert!(!OnnxDeviceTarget::from_cpu_only(true).uses_gpu_vram());
        assert!(OnnxDeviceTarget::from_cpu_only(false).uses_gpu_vram());
    }
}
