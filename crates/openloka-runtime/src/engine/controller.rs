use std::path::Path;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::planner::{compute_launch_plan, DEFAULT_INTERNAL_PORT, GIB};
use openloka_core::profiles::match_model_profile;
use openloka_core::{
    AppError, EngineRecord, HardwareSnapshot, MemoryTierMode, ModelRecord, ModelSourceType,
    PlanOverrides, PolicyAction, RuntimeStateKind, RuntimeStatus,
};
use serde_json::json;
use tokio::sync::{Mutex, MutexGuard};

pub use crate::engine::controller_guards::{InFlightGuard, StudioHeavySlotGuard};
use crate::engine::controller_guards::{build_model_started_audit, emit_status, idle_status};
use crate::engine::ioring_moe::is_ioring_sidecar_binary;
pub use crate::engine::lifecycle::{
    apply_saved_calibration, auto_pair_sibling_engram, auto_pair_sibling_mmproj,
    detect_non_standalone_model, ensure_fresh_model_metadata, resolve_auto_overrides,
    resolve_auto_overrides_for_hw, resolve_auto_overrides_with_hw_fp,
};
use crate::engine::lifecycle::{
    is_non_standalone_general_type, select_llama_binary_for_launch, verify_commit_preflight,
};
use crate::engine::llamacpp::start_with_oom_fallback;
use crate::engine::{ActiveProcessSlot, EngineRegistry};
use crate::events::EventSink;
use crate::extensions::PolicyEngine;
use crate::fabric::{ResourceGovernor, WorkloadKind};

/// Coordinates model lifecycle, active process state, activity tracking, auto-wake, and idle auto-unload.
/// Heavy GPU mutual exclusion is coordinated exclusively via `ResourceGovernor`.
#[derive(Clone)]
pub struct RuntimeController {
    registry: Arc<EngineRegistry>,
    process_slot: ActiveProcessSlot,
    pub(crate) status: Arc<Mutex<RuntimeStatus>>,
    preferred_internal_port: u16,
    internal_port: Arc<AtomicU16>,
    last_activity: Arc<Mutex<Instant>>,
    idle_threshold: Arc<Mutex<Duration>>,
    last_launched_model_id: Arc<Mutex<Option<String>>>,
    last_overrides: Arc<Mutex<Option<PlanOverrides>>>,
    start_mutex: Arc<Mutex<()>>,
    pub(crate) governor: ResourceGovernor,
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
        st.idle_seconds_remaining = if st.state == RuntimeStateKind::Running {
            self.idle_seconds_remaining().await
        } else {
            None
        };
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
            Some(m)
                if m.metadata_schema_version >= openloka_core::GGUF_METADATA_SCHEMA_VERSION
                    || !Path::new(&model.path).exists() =>
            {
                m.clone()
            }
            _ => openloka_core::gguf::parse_gguf_file(Path::new(&model.path))?,
        };
        if let Some(kind) = is_non_standalone_general_type(meta.general_type.as_deref())
            .or_else(|| detect_non_standalone_model(&model.path, &meta.architecture))
        {
            let err = AppError::EngineStartFailed(format!(
                "This GGUF file is a non-standalone auxiliary {kind} module ({}) and cannot be launched by itself. Delete it from Local Library and download a complete base model (e.g. Qwen3-8B-Q4_K_M or granite-3.1-2b-instruct).",
                meta.architecture
            ));
            return self.record_startup_error(&sink, err).await;
        }
        let mut plan = compute_launch_plan(hw, &meta, overrides);
        auto_pair_sibling_mmproj(model, hw, &mut plan);
        auto_pair_sibling_engram(model, &meta, hw, &mut plan);

        let slot_dir = crate::store::resolve_slot_cache_dir();
        if std::fs::create_dir_all(&slot_dir).is_ok() {
            plan.slot_save_path = Some(slot_dir.to_string_lossy().to_string());
        }
        let profile = plan.profile.clone();

        self.governor
            .evict_other_gpu_holders(WorkloadKind::Llm, Arc::clone(&sink))
            .await;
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

        let effective_hw =
            match verify_commit_preflight(hw, &plan, &model.display_name, &sink).await {
                Ok(h) => h,
                Err(err) => return self.record_startup_error(&sink, err).await,
            };

        let baseline_bin = Path::new(&engine_rec.binary_path);
        let chosen_bin =
            select_llama_binary_for_launch(engine_rec, &plan, &meta, &effective_hw, &sink).await;
        if plan.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE)
            && !is_ioring_sidecar_binary(&chosen_bin)
        {
            let warmed =
                crate::engine::moe_guard::prefetch_model_hot_prefix(Path::new(&model.path), None)
                    .await;
            tracing::info!(
                model = %model.display_name,
                warmed_bytes = warmed,
                "Sequential hot-prefix warmup completed for NvmeStretchMoE model"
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
        let mut res = start_with_oom_fallback(
            engine.as_ref(),
            &chosen_bin,
            &model.path,
            &meta,
            &plan,
            "127.0.0.1",
            bind_port,
            Arc::clone(&sink),
        )
        .await;

        if res.is_err() && chosen_bin != baseline_bin {
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "warn",
                    "line": "Specialized IoRing engine failed during model startup; falling back immediately to official llama-server."
                }),
            );
            res = start_with_oom_fallback(
                engine.as_ref(),
                baseline_bin,
                &model.path,
                &meta,
                &plan,
                "127.0.0.1",
                bind_port,
                Arc::clone(&sink),
            )
            .await;
        }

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
                    build_model_started_audit(&model.id, &model.display_name),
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
                tracing::error!(model = %model.display_name, path = %model.path, error = %err, "Failed to start llama-server");
                self.record_startup_error(&sink, err).await
            }
        }
    }

    async fn record_startup_error<T>(
        &self,
        sink: &Arc<dyn EventSink>,
        err: AppError,
    ) -> Result<T, AppError> {
        tracing::error!(error = %err, "Model startup failed");
        let mut st = self.status.lock().await;
        st.state = RuntimeStateKind::Error;
        st.last_error = Some(err.to_payload());
        let snapshot = st.clone();
        drop(st);
        emit_status(sink, &snapshot);
        Err(err)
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
