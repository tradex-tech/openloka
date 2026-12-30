use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use openloka_core::arena::{
    build_anonymous_hardware_spec, sanitize_model_display_name,
    validate_arena_request,
};
use openloka_core::profiles::resolve_thinking_directive;
use openloka_core::{
    AppError, ArenaEntry, ArenaEntryStatus, ArenaRun, ArenaRunRequest, ArenaScorecardBundle,
    BackendKind, ModelRecord,
};
use serde_json::{json, Value};
use sysinfo::System;
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::chat::payload::sample_memory;
use crate::chat::stream::{round1, StreamTimings};
use crate::chat::ThinkStreamParser;
use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::{create_hardware_probe, current_timestamp_ms};
use crate::store::Store;

const ARENA_TOKEN_INTERVAL: Duration = Duration::from_millis(20);
const ARENA_MEMORY_INTERVAL: Duration = Duration::from_millis(500);

fn normalized_os_family() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// Formats today's UTC date as `YYYY-MM-DD` without leaking exact wall-clock timestamps.
fn utc_date_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

fn emit_entry_update(sink: &Arc<dyn EventSink>, entry: &ArenaEntry) {
    sink.emit_json(
        "arena://entry-update",
        json!({ "runId": entry.run_id, "entry": entry }),
    );
}

type ActiveArenaHandle = (String, watch::Sender<bool>);

#[derive(Clone)]
pub struct ArenaService {
    http_client: reqwest::Client,
    active_run: Arc<Mutex<Option<ActiveArenaHandle>>>,
}

impl Default for ArenaService {
    fn default() -> Self {
        Self::new()
    }
}

impl ArenaService {
    pub fn new() -> Self {
        let http_client = reqwest::Client::builder()
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http_client,
            active_run: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn start_run(
        &self,
        req: ArenaRunRequest,
        store: Store,
        runtime: RuntimeController,
        sink: Arc<dyn EventSink>,
    ) -> Result<ArenaRun, AppError> {
        let mut active_guard = self.active_run.lock().await;
        if active_guard.is_some() {
            return Err(AppError::RuntimeBusy(
                "Another serial benchmark comparison is already running.".to_string(),
            ));
        }

        let model_ids = validate_arena_request(&req)?;
        let mut models: Vec<ModelRecord> = Vec::with_capacity(model_ids.len());
        for mid in &model_ids {
            models.push(store.get_model(mid)?);
        }

        let hw = create_hardware_probe().snapshot().await?;
        let hw_spec = build_anonymous_hardware_spec(
            &hw,
            env!("CARGO_PKG_VERSION"),
            normalized_os_family(),
            std::env::consts::ARCH,
        );
        let active_engine_version = store
            .get_active_engine()
            .ok()
            .flatten()
            .map(|e| e.version)
            .unwrap_or_else(|| "unknown".to_string());

        let run_id = Uuid::new_v4().to_string();
        let entries: Vec<ArenaEntry> = models
            .iter()
            .map(|m| {
                let quant = m
                    .quant_label
                    .clone()
                    .or_else(|| m.metadata.as_ref().map(|meta| meta.quant_label.clone()))
                    .unwrap_or_else(|| "UNKNOWN".to_string());
                ArenaEntry {
                    id: Uuid::new_v4().to_string(),
                    run_id: run_id.clone(),
                    model_id: m.id.clone(),
                    model_name: sanitize_model_display_name(&m.display_name),
                    quant,
                    file_size_bytes: m.file_size_bytes,
                    backend: hw.recommended_backend,
                    engine_version: active_engine_version.clone(),
                    status: ArenaEntryStatus::Pending,
                    load_time_ms: None,
                    ttft_ms: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    prompt_tokens_per_sec: None,
                    decode_tokens_per_sec: None,
                    duration_ms: None,
                    peak_vram_mb: None,
                    peak_ram_mb: None,
                    thinking_text: None,
                    output_text: String::new(),
                    error_message: None,
                }
            })
            .collect();

        let run = ArenaRun {
            id: run_id.clone(),
            created_at: current_timestamp_ms(),
            prompt: req.prompt.trim().to_string(),
            system_prompt: req
                .system_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            max_tokens: req.max_tokens,
            temperature: req.temperature,
            thinking_budget: req.thinking_budget,
            winner_model_id: None,
            hardware_summary: hw_spec,
            entries,
        };

        store.insert_arena_run(&run)?;

        let (abort_tx, abort_rx) = watch::channel(false);
        *active_guard = Some((run_id.clone(), abort_tx));
        drop(active_guard);

        let svc = self.clone();
        let run_clone = run.clone();
        tokio::spawn(async move {
            svc.execute_serial(run_clone, store, runtime, sink, abort_rx)
                .await;
        });

        Ok(run)
    }

    pub async fn cancel_run(&self, run_id: &str) -> Result<(), AppError> {
        let guard = self.active_run.lock().await;
        if let Some((active_id, tx)) = guard.as_ref() {
            if active_id == run_id {
                let _ = tx.send(true);
            }
        }
        Ok(())
    }

    pub fn build_scorecard(
        &self,
        store: &Store,
        run_id: &str,
    ) -> Result<ArenaScorecardBundle, AppError> {
        self.build_scorecard_branded(store, run_id, crate::paths::AppPaths::global().brand())
    }

    pub fn build_scorecard_branded(
        &self,
        store: &Store,
        run_id: &str,
        brand: &openloka_core::BrandManifest,
    ) -> Result<ArenaScorecardBundle, AppError> {
        let run = store.get_arena_run(run_id)?;
        Ok(openloka_core::build_scorecard_bundle_branded(
            &run,
            &utc_date_iso(),
            brand,
        ))
    }

    async fn execute_serial(
        self,
        mut run: ArenaRun,
        store: Store,
        runtime: RuntimeController,
        sink: Arc<dyn EventSink>,
        abort_rx: watch::Receiver<bool>,
    ) {
        let was_running = runtime.is_running().await;
        let directive = resolve_thinking_directive(run.thinking_budget, &run.prompt, 0, false);

        for idx in 0..run.entries.len() {
            if *abort_rx.borrow() {
                for rem in idx..run.entries.len() {
                    run.entries[rem].status = ArenaEntryStatus::Cancelled;
                    let _ = store.upsert_arena_entry(&run.entries[rem], rem);
                    emit_entry_update(&sink, &run.entries[rem]);
                }
                break;
            }

            let entry = &mut run.entries[idx];
            entry.status = ArenaEntryStatus::Loading;
            let _ = store.upsert_arena_entry(entry, idx);
            emit_entry_update(&sink, entry);

            let load_started = Instant::now();
            let base_url_res = if runtime.is_running().await
                && runtime.active_model_id().await.as_deref() == Some(entry.model_id.as_str())
            {
                runtime
                    .active_internal_base_url()
                    .await
                    .ok_or_else(|| AppError::ModelNotLoaded("Active URL missing".to_string()))
            } else {
                runtime
                    .ensure_target_model_running(&store, &entry.model_id, Arc::clone(&sink))
                    .await
            };

            let base_url = match base_url_res {
                Ok(url) => {
                    entry.load_time_ms = Some(load_started.elapsed().as_millis() as u64);
                    let rt_status = runtime.get_status().await;
                    if let Some(plan) = rt_status.plan.as_ref() {
                        entry.backend = plan.backend;
                    }
                    url
                }
                Err(err) => {
                    entry.status = if *abort_rx.borrow() {
                        ArenaEntryStatus::Cancelled
                    } else {
                        ArenaEntryStatus::Error
                    };
                    entry.error_message = Some(err.to_string());
                    let _ = store.upsert_arena_entry(entry, idx);
                    emit_entry_update(&sink, entry);
                    continue;
                }
            };

            if *abort_rx.borrow() {
                entry.status = ArenaEntryStatus::Cancelled;
                let _ = store.upsert_arena_entry(entry, idx);
                emit_entry_update(&sink, entry);
                continue;
            }

            entry.status = ArenaEntryStatus::Generating;
            let _ = store.upsert_arena_entry(entry, idx);
            emit_entry_update(&sink, entry);

            let res = self
                .stream_entry(
                    &base_url,
                    &run.prompt,
                    run.system_prompt.as_deref(),
                    run.max_tokens,
                    run.temperature,
                    directive.enable_thinking,
                    directive.reasoning_budget,
                    entry,
                    &runtime,
                    &sink,
                    abort_rx.clone(),
                )
                .await;

            match res {
                Ok(cancelled) => {
                    entry.status = if cancelled {
                        ArenaEntryStatus::Cancelled
                    } else {
                        ArenaEntryStatus::Done
                    };
                }
                Err(err) => {
                    entry.status = ArenaEntryStatus::Error;
                    entry.error_message = Some(err.to_string());
                }
            }
            let _ = store.upsert_arena_entry(entry, idx);
            emit_entry_update(&sink, entry);
        }

        if !was_running && runtime.is_running().await {
            let _ = runtime.stop_model(Arc::clone(&sink)).await;
        }

        {
            let mut active_guard = self.active_run.lock().await;
            if active_guard
                .as_ref()
                .is_some_and(|(id, _)| id == &run.id)
            {
                *active_guard = None;
            }
        }

        sink.emit_json("arena://run-done", json!({ "runId": run.id }));
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_entry(
        &self,
        base_url: &str,
        prompt: &str,
        system_prompt: Option<&str>,
        max_tokens: u32,
        temperature: f32,
        enable_thinking: Option<bool>,
        reasoning_budget: Option<u32>,
        entry: &mut ArenaEntry,
        runtime: &RuntimeController,
        sink: &Arc<dyn EventSink>,
        mut abort_rx: watch::Receiver<bool>,
    ) -> Result<bool, AppError> {
        let _guard = runtime.acquire_in_flight().await;

        let mut messages = Vec::new();
        if let Some(sys) = system_prompt {
            messages.push(json!({ "role": "system", "content": sys }));
        }
        messages.push(json!({ "role": "user", "content": prompt }));

        let mut payload = json!({
            "model": entry.model_name,
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "stream": true,
            "stream_options": { "include_usage": true },
        });
        if let Some(en) = enable_thinking {
            payload["chat_template_kwargs"] = json!({ "enable_thinking": en });
        }
        if let Some(budget) = reasoning_budget {
            payload["reasoning_budget"] = json!(budget);
        }

        let mut sys = System::new();
        let mut peak_ram_mb = 0u32;
        let mut peak_vram_mb: Option<u32> = None;
        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let mut last_mem_sample = Instant::now();

        let started = Instant::now();
        let resp = self
            .http_client
            .post(format!("{base_url}/v1/chat/completions"))
            .json(&payload)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Arena request failed: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::Network(format!("Arena HTTP error: {e}")))?;

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut parser = ThinkStreamParser::new();
        let mut timings = StreamTimings::default();
        let mut prompt_tokens = 0u32;
        let mut completion_tokens = 0u32;
        let mut first_token_at: Option<Instant> = None;
        let mut last_token_at: Option<Instant> = None;
        let mut pending_content = String::new();
        let mut pending_thinking = String::new();
        let mut last_emit = Instant::now();
        let mut thinking_acc = String::new();
        let mut output_acc = String::new();
        let mut cancelled = false;

        'outer: loop {
            tokio::select! {
                _ = abort_rx.changed() => {
                    if *abort_rx.borrow() {
                        cancelled = true;
                        break 'outer;
                    }
                }
                chunk_opt = stream.next() => {
                    let Some(chunk_res) = chunk_opt else {
                        break 'outer;
                    };
                    let bytes = chunk_res.map_err(|e| AppError::Network(e.to_string()))?;
                    buffer.push_str(&String::from_utf8_lossy(&bytes));
                    while let Some(pos) = buffer.find('\n') {
                        let line = buffer[..pos].trim().to_string();
                        buffer.drain(..=pos);
                        let Some(data_raw) = line.strip_prefix("data:") else {
                            continue;
                        };
                        let data_str = data_raw.trim();
                        if data_str == "[DONE]" {
                            break 'outer;
                        }
                        let Ok(val) = serde_json::from_str::<Value>(data_str) else {
                            continue;
                        };
                        timings.update_from_json(&val);
                        if let Some(u) = val.get("usage") {
                            if let Some(pt) = u.get("prompt_tokens").and_then(|v| v.as_u64()) {
                                prompt_tokens = pt as u32;
                            }
                            if let Some(ct) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                                completion_tokens = ct as u32;
                            }
                        }
                        let raw_content = val
                            .pointer("/choices/0/delta/content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let raw_reasoning = val
                            .pointer("/choices/0/delta/reasoning_content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");

                        let (dc, dt_inline) = if !raw_content.is_empty() {
                            parser.push(raw_content)
                        } else {
                            (String::new(), String::new())
                        };
                        let dt = if !raw_reasoning.is_empty() {
                            format!("{raw_reasoning}{dt_inline}")
                        } else {
                            dt_inline
                        };

                        if !dc.is_empty() || !dt.is_empty() {
                            let now = Instant::now();
                            if first_token_at.is_none() {
                                first_token_at = Some(now);
                            }
                            last_token_at = Some(now);
                            output_acc.push_str(&dc);
                            thinking_acc.push_str(&dt);
                            pending_content.push_str(&dc);
                            pending_thinking.push_str(&dt);

                            if last_emit.elapsed() >= ARENA_TOKEN_INTERVAL
                                || pending_content.len() + pending_thinking.len() >= 256
                            {
                                sink.emit_json(
                                    "arena://token",
                                    json!({
                                        "runId": entry.run_id,
                                        "entryId": entry.id,
                                        "contentDelta": std::mem::take(&mut pending_content),
                                        "thinkingDelta": std::mem::take(&mut pending_thinking),
                                    }),
                                );
                                last_emit = Instant::now();
                            }
                        }
                    }
                    if last_mem_sample.elapsed() >= ARENA_MEMORY_INTERVAL {
                        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                        last_mem_sample = Instant::now();
                    }
                }
            }
        }

        let (tail_c, tail_t) = parser.finish();
        if !tail_c.is_empty() || !tail_t.is_empty() {
            output_acc.push_str(&tail_c);
            thinking_acc.push_str(&tail_t);
            pending_content.push_str(&tail_c);
            pending_thinking.push_str(&tail_t);
        }
        if !pending_content.is_empty() || !pending_thinking.is_empty() {
            sink.emit_json(
                "arena://token",
                json!({
                    "runId": entry.run_id,
                    "entryId": entry.id,
                    "contentDelta": pending_content,
                    "thinkingDelta": pending_thinking,
                }),
            );
        }

        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let duration_ms = started.elapsed().as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(started).as_millis() as u64)
            .unwrap_or(duration_ms);
        let text_chars = output_acc.len() + thinking_acc.len();
        let final_prompt = timings.prompt_n.unwrap_or(prompt_tokens);
        let final_completion = timings
            .predicted_n
            .or((completion_tokens > 0).then_some(completion_tokens))
            .unwrap_or(((text_chars / 4).max(usize::from(text_chars > 0))) as u32);
        let prompt_tps = timings.prompt_per_second.unwrap_or(
            if final_prompt > 0 && ttft_ms > 0 {
                final_prompt as f64 / (ttft_ms as f64 / 1000.0)
            } else {
                0.0
            },
        );
        let decode_tps = timings.predicted_per_second.unwrap_or_else(|| {
            match (first_token_at, last_token_at) {
                (Some(f), Some(l)) if l > f && final_completion > 1 => {
                    (final_completion - 1) as f64 / l.duration_since(f).as_secs_f64()
                }
                _ => {
                    let gen_s = (duration_ms.saturating_sub(ttft_ms) as f64 / 1000.0).max(0.001);
                    final_completion as f64 / gen_s
                }
            }
        });

        entry.output_text = output_acc;
        entry.thinking_text = (!thinking_acc.is_empty()).then_some(thinking_acc);
        entry.duration_ms = Some(duration_ms);
        entry.ttft_ms = Some(ttft_ms);
        entry.prompt_tokens = Some(final_prompt);
        entry.completion_tokens = Some(final_completion);
        entry.prompt_tokens_per_sec = Some(round1(prompt_tps));
        entry.decode_tokens_per_sec = Some(round1(decode_tps));
        entry.peak_ram_mb = Some(peak_ram_mb);
        entry.peak_vram_mb = peak_vram_mb;
        let _ = BackendKind::Cpu;

        Ok(cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ActiveProcessSlot;
    use crate::events::RecordingEventSink;
    use axum::{routing::post, Router};
    use openloka_core::{
        AnonymousHardwareSpec, HardwareClass, ModelSourceType, ThinkingBudget,
    };

    fn test_hw_spec() -> AnonymousHardwareSpec {
        AnonymousHardwareSpec {
            schema_version: "1.0".to_string(),
            openloka_version: "0.4.2".to_string(),
            os_family: "Windows".to_string(),
            arch: "x86_64".to_string(),
            cpu_model: "Test CPU".to_string(),
            cpu_physical_cores: 8,
            cpu_p_cores: Some(4),
            ram_total_gb: 32,
            gpu_vendor: "Intel".to_string(),
            gpu_name: "Intel Arc 140T".to_string(),
            gpu_is_integrated: true,
            gpu_vram_gb: 18.0,
            hardware_class: HardwareClass::UnifiedMemoryIgpu,
        }
    }

    #[test]
    fn arena_store_roundtrip_winner_and_delete() {
        let store = Store::open_in_memory().expect("in-memory store");
        let run = ArenaRun {
            id: "run-1".to_string(),
            created_at: 1000,
            prompt: "SECRET PROMPT".to_string(),
            system_prompt: Some("SYS".to_string()),
            max_tokens: 256,
            temperature: 0.2,
            thinking_budget: ThinkingBudget::Off,
            winner_model_id: None,
            hardware_summary: test_hw_spec(),
            entries: vec![ArenaEntry {
                id: "e-1".to_string(),
                run_id: "run-1".to_string(),
                model_id: "m-1".to_string(),
                model_name: "Qwen3-4B-Q4_K_M".to_string(),
                quant: "Q4_K_M".to_string(),
                file_size_bytes: 2_500_000_000,
                backend: BackendKind::Vulkan,
                engine_version: "b13733".to_string(),
                status: ArenaEntryStatus::Done,
                load_time_ms: Some(1200),
                ttft_ms: Some(250),
                prompt_tokens: Some(20),
                completion_tokens: Some(80),
                prompt_tokens_per_sec: Some(80.0),
                decode_tokens_per_sec: Some(24.5),
                duration_ms: Some(3500),
                peak_vram_mb: Some(3200),
                peak_ram_mb: Some(9000),
                thinking_text: None,
                output_text: "SECRET OUTPUT".to_string(),
                error_message: None,
            }],
        };

        store.insert_arena_run(&run).expect("insert run");
        let list = store.list_arena_runs(10).expect("list runs");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].entries.len(), 1);
        assert_eq!(list[0].entries[0].decode_tokens_per_sec, Some(24.5));

        store
            .set_arena_winner("run-1", Some("m-1"))
            .expect("set winner");
        assert_eq!(
            store.get_arena_run("run-1").expect("get").winner_model_id.as_deref(),
            Some("m-1")
        );

        let svc = ArenaService::new();
        let bundle = svc.build_scorecard(&store, "run-1").expect("scorecard");
        let json_str = serde_json::to_string(&bundle.scorecard).expect("serialize");
        assert!(!json_str.contains("SECRET PROMPT"));
        assert!(!json_str.contains("SECRET OUTPUT"));
        assert!(!json_str.contains("m-1"));

        store.delete_arena_run("run-1").expect("delete");
        assert!(store.list_arena_runs(10).expect("list").is_empty());
    }

    #[tokio::test]
    async fn streams_mock_sse_and_computes_metrics() {
        let app = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                let body = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"<think>plan</think>Hello world\"}}]}\n\n",
                    "data: {\"usage\":{\"prompt_tokens\":16,\"completion_tokens\":8},\"timings\":{\"prompt_n\":16,\"predicted_n\":8,\"prompt_per_second\":120.0,\"predicted_per_second\":28.4}}\n\n",
                    "data: [DONE]\n\n"
                );
                axum::response::Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(axum::body::Body::from(body))
                    .unwrap()
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("mock-model", format!("http://{addr}"))
            .await;
        let sink: Arc<dyn EventSink> = Arc::new(RecordingEventSink::new());
        let (_tx, rx) = watch::channel(false);
        let mut entry = ArenaEntry {
            id: "entry-mock".to_string(),
            run_id: "run-mock".to_string(),
            model_id: "m-mock".to_string(),
            model_name: "mock-model".to_string(),
            quant: "Q4_K_M".to_string(),
            file_size_bytes: 1_000_000_000,
            backend: BackendKind::Vulkan,
            engine_version: "test".to_string(),
            status: ArenaEntryStatus::Generating,
            load_time_ms: Some(100),
            ttft_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
            prompt_tokens_per_sec: None,
            decode_tokens_per_sec: None,
            duration_ms: None,
            peak_vram_mb: None,
            peak_ram_mb: None,
            thinking_text: None,
            output_text: String::new(),
            error_message: None,
        };
        let svc = ArenaService::new();
        let cancelled = svc
            .stream_entry(
                &format!("http://{addr}"),
                "Hi",
                None,
                64,
                0.0,
                Some(false),
                Some(0),
                &mut entry,
                &runtime,
                &sink,
                rx,
            )
            .await
            .expect("stream entry");
        assert!(!cancelled);
        assert_eq!(entry.output_text, "Hello world");
        assert_eq!(entry.thinking_text.as_deref(), Some("plan"));
        assert_eq!(entry.decode_tokens_per_sec, Some(28.4));
        assert_eq!(entry.prompt_tokens, Some(16));
        assert_eq!(entry.completion_tokens, Some(8));
        let _ = ModelSourceType::Custom;
    }
}
