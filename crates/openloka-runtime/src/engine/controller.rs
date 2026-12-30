use std::path::Path;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::planner::moe_tier::check_commit_preflight_block;
use openloka_core::planner::{compute_launch_plan, DEFAULT_INTERNAL_PORT, GIB};
use openloka_core::profiles::match_model_profile;
use openloka_core::{
    AppError, AuditEvent, AuditEventKind, EngineRecord, HardwareSnapshot, MemoryTierMode,
    ModelRecord, ModelSourceType, PlanOverrides, PolicyAction, RuntimeStateKind, RuntimeStatus,
};
use serde_json::json;
use tokio::sync::{Mutex, MutexGuard};

pub use crate::engine::lifecycle::{
    apply_saved_calibration, detect_non_standalone_model, resolve_auto_overrides,
    resolve_auto_overrides_for_hw, resolve_auto_overrides_with_hw_fp,
};
use crate::engine::lifecycle::{auto_pair_sibling_mmproj, save_hibernate_slot_http};
use crate::engine::llamacpp::start_with_oom_fallback;
use crate::engine::{ActiveProcessSlot, EngineRegistry};
use crate::events::EventSink;
use crate::extensions::PolicyEngine;
use crate::fabric::{GpuLeaseGuard, ResourceGovernor, WorkloadKind};
use crate::hardware::current_timestamp_ms;

/// Coordinates model lifecycle, active process state, activity tracking, auto-wake, and idle auto-unload.
/// Heavy GPU mutual exclusion is coordinated exclusively via `ResourceGovernor`.
#[derive(Clone)]
pub struct RuntimeController {
    registry: Arc<EngineRegistry>,
    process_slot: ActiveProcessSlot,
    status: Arc<Mutex<RuntimeStatus>>,
    preferred_internal_port: u16,
    internal_port: Arc<AtomicU16>,
    last_activity: Arc<Mutex<Instant>>,
    idle_threshold: Arc<Mutex<Duration>>,
    last_launched_model_id: Arc<Mutex<Option<String>>>,
    last_overrides: Arc<Mutex<Option<PlanOverrides>>>,
    start_mutex: Arc<Mutex<()>>,
    governor: ResourceGovernor,
    policy: PolicyEngine,
    in_flight: Arc<AtomicUsize>,
    upstream_override: Arc<Mutex<Option<String>>>,
}

impl RuntimeController {
    pub fn new(process_slot: ActiveProcessSlot) -> Self {
        Self {
            registry: Arc::new(EngineRegistry::with_defaults()),
            process_slot,
            status: Arc::new(Mutex::new(idle_status())),
            preferred_internal_port: DEFAULT_INTERNAL_PORT,
            internal_port: Arc::new(AtomicU16::new(DEFAULT_INTERNAL_PORT)),
            last_activity: Arc::new(Mutex::new(Instant::now())),
            idle_threshold: Arc::new(Mutex::new(Duration::from_secs(10 * 60))),
            last_launched_model_id: Arc::new(Mutex::new(None)),
            last_overrides: Arc::new(Mutex::new(None)),
            start_mutex: Arc::new(Mutex::new(())),
            governor: ResourceGovernor::new(),
            policy: PolicyEngine::community(),
            in_flight: Arc::new(AtomicUsize::new(0)),
            upstream_override: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_governor(mut self, governor: ResourceGovernor) -> Self {
        self.governor = governor;
        self
    }

    pub fn with_policy(mut self, policy: PolicyEngine) -> Self {
        self.policy = policy;
        self
    }

    pub fn governor(&self) -> &ResourceGovernor {
        &self.governor
    }

    pub fn internal_port(&self) -> u16 {
        self.internal_port.load(Ordering::SeqCst)
    }

    pub(crate) async fn lock_start_mutex(&self) -> MutexGuard<'_, ()> {
        self.start_mutex.lock().await
    }

    pub(crate) async fn last_launched_model_id(&self) -> Option<String> {
        self.last_launched_model_id.lock().await.clone()
    }

    pub(crate) async fn last_overrides(&self) -> Option<PlanOverrides> {
        self.last_overrides.lock().await.clone()
    }

    pub async fn set_idle_threshold(&self, threshold: Duration) {
        *self.idle_threshold.lock().await = threshold;
    }

    pub async fn get_status(&self) -> RuntimeStatus {
        let mut st = self.status.lock().await.clone();
        if st.state == RuntimeStateKind::Running {
            let threshold = *self.idle_threshold.lock().await;
            if threshold.is_zero() {
                st.idle_seconds_remaining = None;
            } else if self.in_flight_count() > 0 {
                st.idle_seconds_remaining = Some(threshold.as_secs());
            } else {
                let elapsed = self.idle_elapsed().await;
                st.idle_seconds_remaining = Some(threshold.saturating_sub(elapsed).as_secs());
            }
        } else {
            st.idle_seconds_remaining = None;
        }
        st
    }

    pub async fn idle_seconds_remaining(&self) -> Option<u64> {
        if !self.is_running().await {
            return None;
        }
        let threshold = *self.idle_threshold.lock().await;
        if threshold.is_zero() {
            return None;
        }
        if self.in_flight_count() > 0 {
            return Some(threshold.as_secs());
        }
        let elapsed = self.idle_elapsed().await;
        Some(threshold.saturating_sub(elapsed).as_secs())
    }

    pub async fn active_pid(&self) -> Option<u32> {
        self.process_slot.active_pid().await
    }

    pub async fn get_engine_logs(&self) -> Vec<String> {
        self.process_slot.get_logs().await
    }

    pub async fn is_running(&self) -> bool {
        self.status.lock().await.state == RuntimeStateKind::Running
    }

    pub async fn active_model_id(&self) -> Option<String> {
        self.status.lock().await.active_model_id.clone()
    }

    pub async fn active_model_name(&self) -> Option<String> {
        self.status.lock().await.active_model_name.clone()
    }

    pub async fn active_internal_base_url(&self) -> Option<String> {
        if let Some(ov) = self.upstream_override.lock().await.clone() {
            return Some(ov);
        }
        if self.is_running().await {
            Some(format!("http://127.0.0.1:{}", self.internal_port()))
        } else {
            None
        }
    }

    pub async fn set_mock_running(&self, model_name: &str, base_url: String) {
        *self.upstream_override.lock().await = Some(base_url);
        let mut st = self.status.lock().await;
        st.state = RuntimeStateKind::Running;
        st.active_model_id = Some("mock-model".to_string());
        st.active_model_name = Some(model_name.to_string());
        st.active_profile = Some(match_model_profile("qwen3", model_name));
        st.last_error = None;
        drop(st);
        self.touch_activity().await;
    }

    pub async fn touch_activity(&self) {
        *self.last_activity.lock().await = Instant::now();
    }

    pub async fn idle_elapsed(&self) -> Duration {
        self.last_activity.lock().await.elapsed()
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    pub async fn acquire_in_flight(&self) -> InFlightGuard {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        self.touch_activity().await;
        InFlightGuard {
            counter: Arc::clone(&self.in_flight),
            last_activity: Arc::clone(&self.last_activity),
        }
    }

    /// Best-effort KV slot persistence before yielding GPU VRAM to Studio.
    pub async fn try_hibernate_slot(&self) {
        if !self.is_running().await || self.in_flight_count() > 0 {
            return;
        }
        let has_slot_dir = self
            .status
            .lock()
            .await
            .plan
            .as_ref()
            .and_then(|p| p.slot_save_path.as_deref())
            .is_some_and(|s| !s.trim().is_empty());
        if !has_slot_dir {
            return;
        }
        if let Some(base_url) = self.active_internal_base_url().await {
            save_hibernate_slot_http(&base_url).await;
        }
    }

    /// Acquires exclusive VRAM access for heavy Studio jobs (`sd.cpp`).
    /// `AuxCpuPcore` ONNX tools (`PP-OCRv4`, future RAG) are physically isolated and unaffected.
    pub async fn acquire_heavy_studio_slot(
        &self,
        auto_unload_llm: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<StudioHeavySlotGuard, AppError> {
        if auto_unload_llm && self.is_running().await && self.in_flight_count() > 0 {
            return Err(AppError::RuntimeBusy(
                "An LLM generation is currently in progress; wait for it to finish before starting a heavy Studio job.".to_string(),
            ));
        }
        let lease = self
            .governor
            .acquire_gpu_exclusive(
                WorkloadKind::StudioDiffusion,
                auto_unload_llm,
                Arc::clone(&sink),
            )
            .await;
        if auto_unload_llm && self.is_running().await {
            if self.in_flight_count() > 0 {
                return Err(AppError::RuntimeBusy(
                    "An LLM generation is currently in progress; wait for it to finish before starting a heavy Studio job.".to_string(),
                ));
            }
            self.try_hibernate_slot().await;
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "info",
                    "line": "Unloading idle llama-server to free VRAM for Studio job."
                }),
            );
            let _ = self.stop_model(sink).await?;
        }
        Ok(StudioHeavySlotGuard { _guard: lease })
    }

    pub async fn start_model(
        &self,
        model: &ModelRecord,
        engine_rec: &EngineRecord,
        hw: &HardwareSnapshot,
        overrides: Option<&PlanOverrides>,
        sink: Arc<dyn EventSink>,
    ) -> Result<RuntimeStatus, AppError> {
        let is_trusted_dir = model.source_type == ModelSourceType::Downloaded
            || crate::paths::AppPaths::global()
                .preloaded_seed_dir()
                .is_some_and(|seed| Path::new(&model.path).starts_with(seed));
        self.policy.enforce(
            None,
            &PolicyAction::LoadLocalModel {
                is_trusted_dir,
                sha256_verified: model.sha256_verified,
            },
            "allowUnverifiedLocalModels",
        )?;

        let meta = match &model.metadata {
            Some(m) => m.clone(),
            None => openloka_core::gguf::parse_gguf_file(Path::new(&model.path))?,
        };
        if let Some(kind) = detect_non_standalone_model(&model.path, &meta.architecture) {
            let err = AppError::EngineStartFailed(format!(
                "This GGUF file is a non-standalone auxiliary {kind} module ({}) and cannot be launched by itself. Delete it from Local Library and download a complete base model (e.g. Qwen3-8B-Q4_K_M or granite-3.1-2b-instruct).",
                meta.architecture
            ));
            tracing::warn!(
                model = %model.display_name,
                path = %model.path,
                arch = %meta.architecture,
                kind,
                "Blocked launch of non-standalone auxiliary GGUF"
            );
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Error;
            st.last_error = Some(err.to_payload());
            let snapshot = st.clone();
            drop(st);
            emit_status(&sink, &snapshot);
            return Err(err);
        }
        let mut plan = compute_launch_plan(hw, &meta, overrides);
        auto_pair_sibling_mmproj(model, hw, &mut plan);

        let slot_dir = crate::store::resolve_slot_cache_dir();
        if std::fs::create_dir_all(&slot_dir).is_ok() {
            plan.slot_save_path = Some(slot_dir.to_string_lossy().to_string());
        }
        plan.cli_args = openloka_core::planner::build_llama_cli_args(
            &plan,
            &model.path,
            "127.0.0.1",
            self.internal_port(),
        );
        if plan.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE) {
            let warmed =
                crate::engine::moe_guard::prefetch_model_hot_prefix(Path::new(&model.path), None)
                    .await;
            tracing::info!(
                model = %model.display_name,
                warmed_bytes = warmed,
                "Sequential hot-prefix warmup completed for NvmeStretchMoE model"
            );
        }
        let profile = plan.profile.clone();

        // Unified single-track eviction of competing GPU holders (`StudioDiffusion`, `OnnxGpu`)
        // while preserving `AuxCpuPcore` sessions (`PP-OCRv4`, future RAG) hot in RAM.
        self.governor
            .evict_other_gpu_holders(WorkloadKind::Llm, Arc::clone(&sink))
            .await;

        // Release our own previous llama-server child first so normal single-instance model
        // switches reuse `11436`, while concurrent side-by-side instances dynamically fall back.
        self.process_slot.stop_if_running().await;
        let bind_port =
            crate::fabric::resolve_available_loopback_port(self.preferred_internal_port);
        self.internal_port.store(bind_port, Ordering::SeqCst);
        plan.cli_args = openloka_core::planner::build_llama_cli_args(
            &plan,
            &model.path,
            "127.0.0.1",
            bind_port,
        );

        let effective_hw = if hw.commit_available_bytes.is_some_and(|a| a < 8 * GIB) {
            crate::hardware::create_hardware_probe()
                .snapshot()
                .await
                .unwrap_or_else(|_| hw.clone())
        } else {
            hw.clone()
        };
        if let Some((avail, req)) = check_commit_preflight_block(&effective_hw, &plan) {
            let err = AppError::InsufficientCommit(format!(
                "Available virtual memory (Commit Limit): {:.2} GiB < minimum {:.2} GiB required. Close memory-heavy background apps and retry.",
                avail as f64 / GIB as f64,
                req as f64 / GIB as f64
            ));
            tracing::warn!(
                model = %model.display_name,
                avail_gib = avail as f64 / GIB as f64,
                req_gib = req as f64 / GIB as f64,
                "Blocked LLM startup due to critical Windows Commit Limit"
            );
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Error;
            st.last_error = Some(err.to_payload());
            let snapshot = st.clone();
            drop(st);
            emit_status(&sink, &snapshot);
            return Err(err);
        }
        if let Some(avail) = effective_hw.commit_available_bytes.filter(|&a| a < 8 * GIB) {
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "warn",
                    "line": format!(
                        "Low Windows Commit Limit ({:.2} GiB available); startup protection active.",
                        avail as f64 / GIB as f64
                    )
                }),
            );
        }

        {
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Starting;
            st.active_model_id = Some(model.id.clone());
            st.active_model_name = Some(model.display_name.clone());
            st.active_engine_id = Some(engine_rec.id.clone());
            st.active_profile = Some(profile);
            st.plan = Some(plan.clone());
            st.supports_vision = plan.mmproj_path.is_some();
            st.last_error = None;
        }
        emit_status(&sink, &self.get_status().await);

        let engine = self.registry.get(engine_rec.kind)?;
        let res = start_with_oom_fallback(
            engine.as_ref(),
            Path::new(&engine_rec.binary_path),
            &model.path,
            &meta,
            &plan,
            "127.0.0.1",
            bind_port,
            Arc::clone(&sink),
        )
        .await;

        match res {
            Ok((proc, final_plan)) => {
                *self.upstream_override.lock().await = None;
                *self.last_launched_model_id.lock().await = Some(model.id.clone());
                *self.last_overrides.lock().await = overrides.cloned();
                self.process_slot.set(proc).await;
                self.governor.mark_gpu_holder(Some(WorkloadKind::Llm)).await;
                self.touch_activity().await;
                self.policy.record_audit(
                    None,
                    AuditEvent {
                        timestamp_ms: current_timestamp_ms(),
                        kind: AuditEventKind::ModelStarted,
                        actor_hash: None,
                        model_id: Some(model.id.clone()),
                        model_sha256: None,
                        knowledge_sources: Vec::new(),
                        document_names: Vec::new(),
                        prompt_tokens: None,
                        completion_tokens: None,
                        duration_ms: None,
                        policy_key: None,
                        detail: Some(model.display_name.clone()),
                        prompt_content: None,
                        response_content: None,
                    },
                );
                let mut st = self.status.lock().await;
                st.state = RuntimeStateKind::Running;
                st.supports_vision = final_plan.mmproj_path.is_some();
                st.plan = Some(final_plan);
                st.last_error = None;
                let snapshot = st.clone();
                drop(st);
                emit_status(&sink, &snapshot);
                Ok(snapshot)
            }
            Err(raw_err) => {
                let err = match (&raw_err, effective_hw.commit_available_bytes) {
                    (AppError::EngineStartFailed(msg), Some(avail))
                        if avail < 8 * GIB && msg.contains("Timed out waiting for /health") =>
                    {
                        AppError::InsufficientCommit(format!(
                            "Startup timed out under low Windows virtual memory (Commit Limit remaining: {:.2} GiB). Close background apps and retry.",
                            avail as f64 / GIB as f64
                        ))
                    }
                    _ => raw_err,
                };
                tracing::error!(
                    model = %model.display_name,
                    path = %model.path,
                    error = %err,
                    "Failed to start llama-server"
                );
                let mut st = self.status.lock().await;
                st.state = RuntimeStateKind::Error;
                st.last_error = Some(err.to_payload());
                let snapshot = st.clone();
                drop(st);
                emit_status(&sink, &snapshot);
                Err(err)
            }
        }
    }

    pub async fn stop_model(&self, sink: Arc<dyn EventSink>) -> Result<RuntimeStatus, AppError> {
        *self.upstream_override.lock().await = None;
        self.process_slot.stop_if_running().await;
        if self.governor.active_gpu_holder().await == Some(WorkloadKind::Llm) {
            self.governor.mark_gpu_holder(None).await;
        }
        let idle = idle_status();
        *self.status.lock().await = idle.clone();
        emit_status(&sink, &idle);
        Ok(idle)
    }

    pub async fn maybe_unload_if_idle_current(&self, sink: Arc<dyn EventSink>) -> bool {
        let threshold = *self.idle_threshold.lock().await;
        self.maybe_unload_if_idle(threshold, sink).await
    }

    pub async fn maybe_unload_if_idle(
        &self,
        threshold: Duration,
        sink: Arc<dyn EventSink>,
    ) -> bool {
        if threshold.is_zero() || !self.is_running().await || self.in_flight_count() > 0 {
            return false;
        }
        if self.idle_elapsed().await >= threshold {
            let _ = self.stop_model(sink).await;
            return true;
        }
        false
    }
}

pub struct InFlightGuard {
    counter: Arc<AtomicUsize>,
    last_activity: Arc<Mutex<Instant>>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.last_activity.try_lock() {
            *guard = Instant::now();
        }
    }
}

pub struct StudioHeavySlotGuard {
    _guard: GpuLeaseGuard,
}

fn idle_status() -> RuntimeStatus {
    RuntimeStatus {
        state: RuntimeStateKind::Idle,
        active_model_id: None,
        active_model_name: None,
        active_engine_id: None,
        active_profile: None,
        plan: None,
        last_error: None,
        idle_seconds_remaining: None,
        supports_vision: false,
    }
}

fn emit_status(sink: &Arc<dyn EventSink>, status: &RuntimeStatus) {
    if let Ok(val) = serde_json::to_value(status) {
        sink.emit_json("runtime://status", val);
    } else {
        sink.emit_json("runtime://status", json!({ "state": "error" }));
    }
}
