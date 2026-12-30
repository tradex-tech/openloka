use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use openloka_core::{AppError, AuditEvent, AuditEventKind, RuntimeStateKind, RuntimeStatus};
use serde_json::json;
use tokio::sync::Mutex;

use crate::engine::controller::RuntimeController;
use crate::engine::lifecycle::save_hibernate_slot_http;
use crate::events::EventSink;
use crate::fabric::{GpuLeaseGuard, WorkloadKind};
use crate::hardware::current_timestamp_ms;

pub struct InFlightGuard {
    pub(crate) counter: Arc<AtomicUsize>,
    pub(crate) last_activity: Arc<Mutex<Instant>>,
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
    pub(crate) _guard: GpuLeaseGuard,
}

impl RuntimeController {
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
    pub async fn acquire_heavy_studio_slot(
        &self,
        auto_unload_llm: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<StudioHeavySlotGuard, AppError> {
        let busy_msg = "An LLM generation is currently in progress; wait for it to finish before starting a heavy Studio job.";
        if auto_unload_llm && self.is_running().await && self.in_flight_count() > 0 {
            return Err(AppError::RuntimeBusy(busy_msg.to_string()));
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
                return Err(AppError::RuntimeBusy(busy_msg.to_string()));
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
}

pub(crate) fn idle_status() -> RuntimeStatus {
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

pub(crate) fn emit_status(sink: &Arc<dyn EventSink>, status: &RuntimeStatus) {
    if let Ok(val) = serde_json::to_value(status) {
        sink.emit_json("runtime://status", val);
    } else {
        sink.emit_json("runtime://status", json!({ "state": "error" }));
    }
}

pub(crate) fn build_model_started_audit(model_id: &str, display_name: &str) -> AuditEvent {
    AuditEvent {
        timestamp_ms: current_timestamp_ms(),
        kind: AuditEventKind::ModelStarted,
        actor_hash: None,
        model_id: Some(model_id.to_string()),
        model_sha256: None,
        knowledge_sources: Vec::new(),
        document_names: Vec::new(),
        prompt_tokens: None,
        completion_tokens: None,
        duration_ms: None,
        policy_key: None,
        detail: Some(display_name.to_string()),
        prompt_content: None,
        response_content: None,
    }
}
