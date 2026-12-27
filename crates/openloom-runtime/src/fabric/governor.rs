use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::events::EventSink;

/// Execution lane classifying whether a workload contends for exclusive GPU VRAM
/// or can stay resident concurrently on CPU/NPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeLane {
    GpuExclusive,
    CpuLight,
    NpuLight,
}

/// Logical runtime subsystem managed by `ResourceGovernor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkloadKind {
    Llm,
    StudioDiffusion,
    OnnxTools,
}

impl WorkloadKind {
    pub fn lane(self) -> ComputeLane {
        match self {
            WorkloadKind::Llm | WorkloadKind::StudioDiffusion => ComputeLane::GpuExclusive,
            WorkloadKind::OnnxTools => ComputeLane::CpuLight,
        }
    }
}

/// Async callback used to gracefully evict (hibernate/unload) a subsystem's resident state.
pub type EvictCallback =
    Arc<dyn Fn(Arc<dyn EventSink>) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Async callback run by the unified idle reaper; returns `true` if resources were released.
pub type IdleCheckCallback =
    Arc<dyn Fn(Arc<dyn EventSink>) -> Pin<Box<dyn Future<Output = bool> + Send>> + Send + Sync>;

/// RAII lease granting exclusive access to the primary heavy GPU lane.
pub struct GpuLeaseGuard {
    _guard: OwnedMutexGuard<()>,
}

/// Lean unified coordinator for heavy GPU mutual exclusion, graceful eviction,
/// and a single shared idle reaper across LLM, Studio Diffusion, and ONNX pools.
#[derive(Clone, Default)]
pub struct ResourceGovernor {
    gpu_lock: Arc<Mutex<()>>,
    evictors: Arc<Mutex<HashMap<WorkloadKind, EvictCallback>>>,
    idle_checks: Arc<Mutex<Vec<(WorkloadKind, IdleCheckCallback)>>>,
    active_gpu_holder: Arc<Mutex<Option<WorkloadKind>>>,
    reaper_started: Arc<AtomicBool>,
}

impl ResourceGovernor {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register_evictor(&self, kind: WorkloadKind, cb: EvictCallback) {
        self.evictors.lock().await.insert(kind, cb);
    }

    pub async fn register_idle_check(&self, kind: WorkloadKind, cb: IdleCheckCallback) {
        self.idle_checks.lock().await.push((kind, cb));
    }

    pub async fn mark_gpu_holder(&self, kind: Option<WorkloadKind>) {
        *self.active_gpu_holder.lock().await = kind;
    }

    pub async fn active_gpu_holder(&self) -> Option<WorkloadKind> {
        *self.active_gpu_holder.lock().await
    }

    /// Evicts other heavy GPU holders (`Llm` <-> `StudioDiffusion`) without disturbing
    /// lightweight CPU/NPU tool sessions (`OnnxTools`).
    pub async fn evict_other_gpu_holders(
        &self,
        requester: WorkloadKind,
        sink: Arc<dyn EventSink>,
    ) {
        let callbacks: Vec<EvictCallback> = {
            let guard = self.evictors.lock().await;
            guard
                .iter()
                .filter(|(kind, _)| **kind != requester && kind.lane() == ComputeLane::GpuExclusive)
                .map(|(_, cb)| Arc::clone(cb))
                .collect()
        };
        for cb in callbacks {
            cb(Arc::clone(&sink)).await;
        }
        let mut holder = self.active_gpu_holder.lock().await;
        if holder.is_some_and(|h| h != requester) {
            *holder = None;
        }
    }

    /// Acquires exclusive ownership of the heavy GPU lane, optionally evicting competing holders.
    pub async fn acquire_gpu_exclusive(
        &self,
        requester: WorkloadKind,
        evict_others: bool,
        sink: Arc<dyn EventSink>,
    ) -> GpuLeaseGuard {
        let guard = Arc::clone(&self.gpu_lock).lock_owned().await;
        if evict_others {
            self.evict_other_gpu_holders(requester, sink).await;
        }
        *self.active_gpu_holder.lock().await = Some(requester);
        GpuLeaseGuard { _guard: guard }
    }

    /// Evicts every registered subsystem (GPU and lightweight pools) and clears GPU ownership.
    pub async fn release_all(&self, sink: Arc<dyn EventSink>) {
        let callbacks: Vec<EvictCallback> = {
            let guard = self.evictors.lock().await;
            guard.values().cloned().collect()
        };
        for cb in callbacks {
            cb(Arc::clone(&sink)).await;
        }
        *self.active_gpu_holder.lock().await = None;
    }

    /// Executes one sweep across all registered idle checks and returns how many released memory.
    pub async fn run_idle_sweep(&self, sink: Arc<dyn EventSink>) -> usize {
        let checks: Vec<(WorkloadKind, IdleCheckCallback)> = {
            self.idle_checks.lock().await.clone()
        };
        let mut reaped = 0usize;
        for (kind, cb) in checks {
            if cb(Arc::clone(&sink)).await {
                reaped += 1;
                if kind.lane() == ComputeLane::GpuExclusive {
                    let mut holder = self.active_gpu_holder.lock().await;
                    if *holder == Some(kind) {
                        *holder = None;
                    }
                }
            }
        }
        reaped
    }

    /// Starts the single background idle reaper task idempotently.
    pub fn start_unified_reaper(&self, interval: Duration, sink: Arc<dyn EventSink>) {
        if interval.is_zero() {
            return;
        }
        if self
            .reaper_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let gov = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                let reaped = gov.run_idle_sweep(Arc::clone(&sink)).await;
                if reaped > 0 {
                    tracing::debug!(reaped, "ResourceGovernor idle sweep released resources");
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;

    #[tokio::test]
    async fn evict_other_gpu_holders_skips_light_onnx_tools() {
        let gov = ResourceGovernor::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        let llm_evicted = Arc::new(AtomicBool::new(false));
        let sd_evicted = Arc::new(AtomicBool::new(false));
        let onnx_evicted = Arc::new(AtomicBool::new(false));

        let l = Arc::clone(&llm_evicted);
        gov.register_evictor(
            WorkloadKind::Llm,
            Arc::new(move |_| {
                let flag = Arc::clone(&l);
                Box::pin(async move {
                    flag.store(true, Ordering::SeqCst);
                })
            }),
        )
        .await;
        let s = Arc::clone(&sd_evicted);
        gov.register_evictor(
            WorkloadKind::StudioDiffusion,
            Arc::new(move |_| {
                let flag = Arc::clone(&s);
                Box::pin(async move {
                    flag.store(true, Ordering::SeqCst);
                })
            }),
        )
        .await;
        let o = Arc::clone(&onnx_evicted);
        gov.register_evictor(
            WorkloadKind::OnnxTools,
            Arc::new(move |_| {
                let flag = Arc::clone(&o);
                Box::pin(async move {
                    flag.store(true, Ordering::SeqCst);
                })
            }),
        )
        .await;

        let _lease = gov
            .acquire_gpu_exclusive(WorkloadKind::Llm, true, Arc::clone(&sink))
            .await;
        assert!(!llm_evicted.load(Ordering::SeqCst));
        assert!(sd_evicted.load(Ordering::SeqCst));
        assert!(!onnx_evicted.load(Ordering::SeqCst));
        assert_eq!(gov.active_gpu_holder().await, Some(WorkloadKind::Llm));

        gov.release_all(sink).await;
        assert!(llm_evicted.load(Ordering::SeqCst));
        assert!(onnx_evicted.load(Ordering::SeqCst));
        assert_eq!(gov.active_gpu_holder().await, None);
    }

    #[tokio::test]
    async fn run_idle_sweep_counts_reaped_and_clears_gpu_holder() {
        let gov = ResourceGovernor::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        gov.mark_gpu_holder(Some(WorkloadKind::StudioDiffusion))
            .await;

        gov.register_idle_check(
            WorkloadKind::StudioDiffusion,
            Arc::new(|_| Box::pin(async { true })),
        )
        .await;
        gov.register_idle_check(
            WorkloadKind::OnnxTools,
            Arc::new(|_| Box::pin(async { true })),
        )
        .await;
        gov.register_idle_check(
            WorkloadKind::Llm,
            Arc::new(|_| Box::pin(async { false })),
        )
        .await;

        let reaped = gov.run_idle_sweep(sink).await;
        assert_eq!(reaped, 2);
        assert_eq!(gov.active_gpu_holder().await, None);
    }
}
