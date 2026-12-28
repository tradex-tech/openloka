use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloom_core::planner::{compute_launch_plan, DEFAULT_INTERNAL_PORT};
use openloom_core::profiles::match_model_profile;
use openloom_core::{
    apply_calibration_to_plan, AppError, EngineRecord, HardwareSnapshot, MemoryTierMode,
    ModelRecord, PlanOverrides, RuntimeStateKind, RuntimeStatus,
};
use serde_json::json;
use tokio::sync::Mutex;

use crate::engine::llamacpp::start_with_oom_fallback;
use crate::engine::{ActiveProcessSlot, EngineRegistry};
use crate::events::EventSink;
use crate::fabric::{GpuLeaseGuard, ResourceGovernor, WorkloadKind};
use crate::hardware::create_hardware_probe;
use crate::store::Store;

/// Callback invoked before launching an LLM so external GPU holders (e.g. Studio `sd-server`)
/// release VRAM cleanly without creating circular dependencies between services.
pub type ExternalGpuReleaseFn =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Coordinates model lifecycle, active process state, activity tracking, auto-wake, and idle auto-unload.
#[derive(Clone)]
pub struct RuntimeController {
    registry: Arc<EngineRegistry>,
    process_slot: ActiveProcessSlot,
    status: Arc<Mutex<RuntimeStatus>>,
    internal_port: u16,
    last_activity: Arc<Mutex<Instant>>,
    idle_threshold: Arc<Mutex<Duration>>,
    last_launched_model_id: Arc<Mutex<Option<String>>>,
    last_overrides: Arc<Mutex<Option<PlanOverrides>>>,
    start_mutex: Arc<Mutex<()>>,
    governor: ResourceGovernor,
    in_flight: Arc<AtomicUsize>,
    upstream_override: Arc<Mutex<Option<String>>>,
    external_gpu_release: Arc<Mutex<Option<ExternalGpuReleaseFn>>>,
}

impl RuntimeController {
    pub fn new(process_slot: ActiveProcessSlot) -> Self {
        Self {
            registry: Arc::new(EngineRegistry::with_defaults()),
            process_slot,
            status: Arc::new(Mutex::new(idle_status())),
            internal_port: DEFAULT_INTERNAL_PORT,
            last_activity: Arc::new(Mutex::new(Instant::now())),
            idle_threshold: Arc::new(Mutex::new(Duration::from_secs(10 * 60))),
            last_launched_model_id: Arc::new(Mutex::new(None)),
            last_overrides: Arc::new(Mutex::new(None)),
            start_mutex: Arc::new(Mutex::new(())),
            governor: ResourceGovernor::new(),
            in_flight: Arc::new(AtomicUsize::new(0)),
            upstream_override: Arc::new(Mutex::new(None)),
            external_gpu_release: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_governor(mut self, governor: ResourceGovernor) -> Self {
        self.governor = governor;
        self
    }

    pub fn governor(&self) -> &ResourceGovernor {
        &self.governor
    }

    pub async fn set_external_gpu_release(&self, cb: ExternalGpuReleaseFn) {
        *self.external_gpu_release.lock().await = Some(cb);
    }

    pub fn internal_port(&self) -> u16 {
        self.internal_port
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

    /// Returns the OS process ID of the active inference engine child, if running.
    pub async fn active_pid(&self) -> Option<u32> {
        self.process_slot.active_pid().await
    }

    /// Returns a snapshot of the active engine's stderr tail log lines.
    pub async fn get_engine_logs(&self) -> Vec<String> {
        self.process_slot.get_logs().await
    }

    /// Ensures a model is running, serializing concurrent wake requests via `start_mutex`.
    pub async fn ensure_model_running(
        &self,
        store: &Store,
        requested_model: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let _wake_guard = self.start_mutex.lock().await;
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let models = store.list_models()?;
        if models.is_empty() {
            return Err(AppError::ModelNotLoaded(
                "No models indexed in OpenLoom for auto-wake".to_string(),
            ));
        }

        let last_id = self.last_launched_model_id.lock().await.clone();
        let target = requested_model
            .and_then(|req| {
                models
                    .iter()
                    .find(|m| m.display_name.eq_ignore_ascii_case(req) || m.id == req)
            })
            .or_else(|| {
                last_id
                    .as_deref()
                    .and_then(|id| models.iter().find(|m| m.id == id))
            })
            .or_else(|| models.first())
            .cloned()
            .ok_or_else(|| AppError::ModelNotLoaded("No model available".to_string()))?;

        let engine = store.get_active_engine()?.ok_or_else(|| {
            AppError::EngineNotFound("No active inference engine installed".to_string())
        })?;
        let overrides = self.last_overrides.lock().await.clone();
        let hw = create_hardware_probe().snapshot().await?;

        self.start_model(&target, &engine, &hw, overrides.as_ref(), sink)
            .await?;
        let _ = store.touch_model_used(&target.id);

        self.active_internal_base_url().await.ok_or_else(|| {
            AppError::ModelNotLoaded("Engine started but internal URL unavailable".to_string())
        })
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

    /// Ensures a specific model ID is running, performing a clean Hot-Swap Handoff
    /// if a different model is active and no request is currently in flight.
    pub async fn ensure_target_model_running(
        &self,
        store: &Store,
        target_model_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        if self.is_running().await && self.active_model_id().await.as_deref() == Some(target_model_id) {
            if let Some(url) = self.active_internal_base_url().await {
                return Ok(url);
            }
        }

        let _wake_guard = self.start_mutex.lock().await;
        if self.is_running().await && self.active_model_id().await.as_deref() == Some(target_model_id) {
            if let Some(url) = self.active_internal_base_url().await {
                return Ok(url);
            }
        }

        if self.is_running().await {
            if self.in_flight_count() > 0 {
                return Err(AppError::RuntimeBusy(
                    "Another model generation is currently in flight; please retry after it finishes.".to_string(),
                ));
            }
            let _ = self.stop_model(Arc::clone(&sink)).await?;
        }

        let target = store.get_model(target_model_id)?;
        let engine = store.get_active_engine()?.ok_or_else(|| {
            AppError::EngineNotFound("No active inference engine installed".to_string())
        })?;
        let hw = create_hardware_probe().snapshot().await?;
        let hw_class = openloom_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
        let effective_overrides = resolve_auto_overrides_for_hw(store, &target, None, Some(hw_class));
        self.start_model(
            &target,
            &engine,
            &hw,
            effective_overrides.as_ref(),
            sink,
        )
        .await?;
        let _ = store.touch_model_used(&target.id);

        self.active_internal_base_url().await.ok_or_else(|| {
            AppError::ModelNotLoaded("Engine started but internal URL unavailable".to_string())
        })
    }

    pub async fn active_internal_base_url(&self) -> Option<String> {
        if let Some(ov) = self.upstream_override.lock().await.clone() {
            return Some(ov);
        }
        if self.is_running().await {
            Some(format!("http://127.0.0.1:{}", self.internal_port))
        } else {
            None
        }
    }

    /// Used by integration tests to point gateway/chat at a mock upstream HTTP server.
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
        let Some(base_url) = self.active_internal_base_url().await else {
            return;
        };
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_millis(1500))
            .build()
        else {
            return;
        };
        let url = format!("{base_url}/slots/0?action=save");
        match client
            .post(&url)
            .json(&json!({ "filename": "openloom_hibernate_slot0.bin" }))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                tracing::debug!("Saved LLM slot 0 KV state before yielding GPU");
            }
            Ok(resp) => {
                tracing::debug!(status = %resp.status(), "LLM slot hibernation skipped");
            }
            Err(err) => {
                tracing::debug!(error = %err, "LLM slot hibernation timed out or failed");
            }
        }
    }

    /// Acquires exclusive VRAM access for heavy Studio jobs (`sd.cpp`).
    /// Lightweight ONNX / Rust quick-edit tools should NOT call this.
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
            .acquire_gpu_exclusive(WorkloadKind::StudioDiffusion, auto_unload_llm, Arc::clone(&sink))
            .await;
        // Fallback unload for standalone RuntimeController instances without registered evictors.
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
        let meta = match &model.metadata {
            Some(m) => m.clone(),
            None => openloom_core::gguf::parse_gguf_file(Path::new(&model.path))?,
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
        // Auto-pair sibling `mmproj*.gguf` projector if caller did not explicitly specify one.
        if plan.mmproj_path.is_none() {
            if let Some(parent_dir) = Path::new(&model.path).parent() {
                if let Ok(entries) = std::fs::read_dir(parent_dir) {
                    let siblings: Vec<String> = entries
                        .flatten()
                        .filter_map(|e| e.file_name().into_string().ok())
                        .collect();
                    let model_fname = Path::new(&model.path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&model.path);
                    if let Some(matched) =
                        openloom_core::vision::match_mmproj_candidate(model_fname, &siblings)
                    {
                        let mmproj_full = parent_dir.join(matched);
                        if mmproj_full.exists() {
                            plan.mmproj_path = Some(mmproj_full.to_string_lossy().into_owned());
                            if plan.image_max_tokens.is_none() {
                                let hw_class = openloom_core::acceleration::classify_hardware(
                                    hw,
                                    plan.backend,
                                );
                                plan.image_max_tokens =
                                    openloom_core::capabilities::default_image_max_tokens_for_hardware(
                                        hw_class,
                                    );
                            }
                            tracing::info!(
                                model = %model.display_name,
                                mmproj = ?plan.mmproj_path,
                                image_max_tokens = ?plan.image_max_tokens,
                                "Auto-paired multimodal projector (mmproj)"
                            );
                        }
                    }
                }
            }
        }
        let slot_dir = crate::store::resolve_slot_cache_dir();
        if std::fs::create_dir_all(&slot_dir).is_ok() {
            plan.slot_save_path = Some(slot_dir.to_string_lossy().to_string());
        }
        plan.cli_args = openloom_core::planner::build_llama_cli_args(
            &plan,
            &model.path,
            "127.0.0.1",
            self.internal_port,
        );
        if plan.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE) {
            let warmed = crate::engine::moe_guard::prefetch_model_hot_prefix(
                Path::new(&model.path),
                None,
            )
            .await;
            tracing::info!(
                model = %model.display_name,
                warmed_bytes = warmed,
                "Sequential hot-prefix warmup completed for NvmeStretchMoE model"
            );
        }
        let profile = plan.profile.clone();

        // Release any resident external GPU engine (e.g. Studio `sd-server`) before spawning LLM.
        self.governor
            .evict_other_gpu_holders(WorkloadKind::Llm, Arc::clone(&sink))
            .await;
        if let Some(release_cb) = self.external_gpu_release.lock().await.clone() {
            release_cb().await;
        }

        {
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Starting;
            st.active_model_id = Some(model.id.clone());
            st.active_model_name = Some(model.display_name.clone());
            st.active_engine_id = Some(engine_rec.id.clone());
            st.active_profile = Some(profile.clone());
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
            self.internal_port,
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
            Err(err) => {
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

    /// Checks whether an idle running model should be unloaded using the configured threshold.
    pub async fn maybe_unload_if_idle_current(&self, sink: Arc<dyn EventSink>) -> bool {
        let threshold = *self.idle_threshold.lock().await;
        self.maybe_unload_if_idle(threshold, sink).await
    }

    /// Checks whether an idle running model should be unloaded; returns `true` if stopped.
    pub async fn maybe_unload_if_idle(
        &self,
        threshold: Duration,
        sink: Arc<dyn EventSink>,
    ) -> bool {
        if threshold.is_zero() {
            return false;
        }
        if !self.is_running().await || self.in_flight_count() > 0 {
            return false;
        }
        if self.idle_elapsed().await >= threshold {
            let _ = self.stop_model(sink).await;
            return true;
        }
        false
    }
}

/// RAII guard preventing idle auto-unload while a request or SSE stream is active.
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

/// RAII guard serializing heavy Studio (`sd.cpp`) inference jobs.
pub struct StudioHeavySlotGuard {
    _guard: GpuLeaseGuard,
}

/// Applies saved hardware calibration and automatic compatible speculative drafter
/// selection without overriding explicit user choices.
pub fn resolve_auto_overrides(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
) -> Option<PlanOverrides> {
    resolve_auto_overrides_for_hw(store, model, user_overrides, None)
}

/// Hardware-aware variant gating `DFlash`/`MTP` auto-pairing using Phase 0 empirical ratios.
pub fn resolve_auto_overrides_for_hw(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
    hw_class: Option<openloom_core::acceleration::HardwareClass>,
) -> Option<PlanOverrides> {
    let mut ov = user_overrides.cloned().unwrap_or_default();
    let wants_auto_spec = store.get_auto_speculative_enabled()
        && ov.draft_model_path.is_none()
        && ov.spec_type.as_deref() != Some("none");
    if wants_auto_spec || model.force_safe_template || model.template_audit_status.as_deref() == Some("flagged") {
        let meta = match &model.metadata {
            Some(m) => Some(m.clone()),
            None => openloom_core::gguf::parse_gguf_file(Path::new(&model.path)).ok(),
        };
        if let Some(m) = meta {
            if wants_auto_spec {
                if let Some(best) =
                    crate::engine::speculative::find_compatible_drafters_for_model_with_hw(
                        store, &m, hw_class,
                    )
                    .into_iter()
                    .next()
                {
                    ov.draft_model_path = Some(best.path);
                    ov.spec_type = Some(best.method.as_cli_value().to_string());
                    ov.spec_draft_n_max = Some(best.suggested_draft_n_max);
                }
            }
            if (model.force_safe_template
                || model.template_audit_status.as_deref() == Some("flagged"))
                && ov.chat_template_override.is_none()
            {
                ov.chat_template_override = Some(
                    openloom_core::security::safe_builtin_template_for_arch(&m.architecture)
                        .to_string(),
                );
            }
        }
    }
    Some(ov)
}

/// Applies persisted `llama-bench` calibration profile to a `LaunchPlan` if safe.
pub fn apply_saved_calibration(
    store: &Store,
    plan: &mut openloom_core::LaunchPlan,
    meta: &openloom_core::GgufMetadata,
    overrides: Option<&PlanOverrides>,
) {
    if let Some(cal) = store.get_hardware_calibration() {
        apply_calibration_to_plan(plan, &cal, meta, overrides);
    }
}

/// Detects speculative-decoding drafters, MTP prediction heads, or adapter GGUFs
/// that cannot be started as standalone chat models in `llama-server`.
pub fn detect_non_standalone_model(path: &str, architecture: &str) -> Option<&'static str> {
    let arch = architecture.to_ascii_lowercase();
    let filename = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    if arch == "dflash" || filename.starts_with("dflash-") || filename.starts_with("dflash_") {
        return Some("dflash");
    }
    if filename.starts_with("mtp-") || filename.starts_with("mtp_") || arch == "qwen4exp" {
        return Some("mtp");
    }
    if filename.contains("mmproj") || filename.contains("imatrix") {
        return Some("auxiliary");
    }
    if crate::hub::search::contains_auxiliary_token(path) {
        if filename.contains("dflash") {
            return Some("dflash");
        }
        if filename.contains("mtp") {
            return Some("mtp");
        }
        return Some("auxiliary");
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;

    fn make_controller() -> RuntimeController {
        RuntimeController::new(ActiveProcessSlot::default())
    }

    #[tokio::test]
    async fn heavy_studio_slot_unloads_idle_llm_when_enabled() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;
        assert!(ctrl.is_running().await);

        let _slot = ctrl.acquire_heavy_studio_slot(true, sink).await.unwrap();
        assert!(!ctrl.is_running().await);
    }

    #[tokio::test]
    async fn heavy_studio_slot_keeps_llm_when_auto_unload_disabled() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;

        let _slot = ctrl.acquire_heavy_studio_slot(false, sink).await.unwrap();
        assert!(ctrl.is_running().await);
    }

    #[tokio::test]
    async fn heavy_studio_slot_rejects_when_llm_stream_is_in_flight() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;
        let _active = ctrl.acquire_in_flight().await;

        let err = ctrl.acquire_heavy_studio_slot(true, sink).await.err().unwrap();
        assert_eq!(err.code(), "ERR_RUNTIME_BUSY");
        assert!(ctrl.is_running().await);
    }

    #[test]
    fn detect_non_standalone_model_blocks_drafters_and_mtp_heads() {
        assert_eq!(
            detect_non_standalone_model("C:/m/dflash-Muse-Glimmer-1.5-30B-Q8_0.gguf", "dflash"),
            Some("dflash")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/mtp-Qwen4-35B-A3B-Uncensored-Q8_0.gguf", "qwen4exp"),
            Some("mtp")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/mmproj-F16.gguf", "clip"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Dflash2-Q8_0.gguf", "qwen3"),
            Some("dflash")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-engram-IQ4_NL.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Huihui-Qwen4-35B-A3B-patch-all-5.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Heretic-V2-DenseOnly.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(detect_non_standalone_model("C:/m/Qwen3-8B-Q4_K_M.gguf", "qwen3"), None);
        assert_eq!(
            detect_non_standalone_model("C:/m/granite-3b-code-instruct-Q4_K_M.gguf", "granite"),
            None
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Hermes-3-Llama-3.1-8B-Q4_K_M.gguf", "llama"),
            None
        );
    }
}
