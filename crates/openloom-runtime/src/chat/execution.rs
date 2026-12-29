use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::profiles::ThinkingDirective;
use openloom_core::{
    estimate_text_tokens, ChatMetrics, MessageRole, ModelProfile, RagCitation,
    AGENTIC_RAG_MAX_STEPS,
};
use serde_json::{json, Value};
use sysinfo::System;
use tokio::sync::{watch, Mutex};

use crate::chat::payload::{emit_chat_error, sample_memory};
use crate::chat::stream::{
    merge_tool_call_delta, round1, PendingToolCall, StreamTimings, ThinkStreamParser,
    TokenCoalescer,
};
use crate::chat::tool_round::{execute_tool_calls_round, record_post_turn_telemetry};
use crate::chat::MEMORY_SAMPLE_INTERVAL;
use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::fabric::{
    compute_hardware_fingerprint, sample_process_page_faults, KvCachePool,
    DEFAULT_KV_POOL_MAX_BYTES,
};
use crate::hardware::create_hardware_probe;
use crate::mcp::McpManager;
use crate::rag::RagService;
use crate::store::Store;

const TOKEN_COALESCE_INTERVAL: Duration = Duration::from_millis(20);
const TOKEN_COALESCE_MAX_BYTES: usize = 256;
const MAX_MCP_ROUNDS: usize = 5;
static CACHED_HW_FP: OnceLock<String> = OnceLock::new();

pub(super) async fn cached_hardware_fingerprint() -> String {
    if let Some(fp) = CACHED_HW_FP.get() {
        return fp.clone();
    }
    let fp = match create_hardware_probe().snapshot().await {
        Ok(hw) => compute_hardware_fingerprint(&hw),
        Err(_) => "unknown-hw".to_string(),
    };
    let _ = CACHED_HW_FP.set(fp.clone());
    fp
}

pub(super) struct ChatExecutionContext {
    pub store: Store,
    pub runtime: RuntimeController,
    pub client: reqwest::Client,
    pub base_url: String,
    pub conversation_id: String,
    pub project_id: Option<String>,
    pub req_id_task: String,
    pub active_model_id: Option<String>,
    pub active_model_name: String,
    pub profile: ModelProfile,
    pub messages: Vec<Value>,
    pub openai_tools: Option<Vec<Value>>,
    pub max_tokens_opt: Option<u32>,
    pub thinking_directive: ThinkingDirective,
    pub has_slot_save_path: bool,
    pub prefix_hash: String,
    pub plan_backend_str: String,
    pub mcp: Option<Arc<McpManager>>,
    pub rag: Option<RagService>,
    pub initial_citations: Vec<RagCitation>,
    pub untrusted_rag_active: bool,
    pub agentic_kb_enabled: bool,
    pub aborts_map: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    pub last_kv_conv: Arc<Mutex<Option<(String, String)>>>,
    pub abort_rx: watch::Receiver<bool>,
    pub sink: Arc<dyn EventSink>,
}

pub(super) async fn run_chat_stream_task(mut ctx: ChatExecutionContext) {
    let _guard = ctx.runtime.acquire_in_flight().await;
    if ctx.has_slot_save_path {
        if let Some(ref mid) = ctx.active_model_id {
            let key = (ctx.conversation_id.clone(), mid.clone());
            let needs_restore = *ctx.last_kv_conv.lock().await != Some(key.clone());
            if needs_restore {
                let _ = KvCachePool::try_restore(
                    &ctx.store,
                    &ctx.client,
                    &ctx.base_url,
                    &ctx.conversation_id,
                    mid,
                    &ctx.prefix_hash,
                )
                .await;
                *ctx.last_kv_conv.lock().await = Some(key);
            }
        }
    }

    let started = Instant::now();
    let active_pid = ctx.runtime.active_pid().await;
    let start_faults = active_pid.and_then(sample_process_page_faults);
    let mut first_token_at: Option<Instant> = None;
    let mut last_token_at: Option<Instant> = None;
    let mut full_content = String::new();
    let mut full_thinking = String::new();
    let mut prompt_tokens: u32 = 0;
    let mut completion_tokens: u32 = 0;
    let mut timings = StreamTimings::default();
    let mut parser = ThinkStreamParser::new();
    let mut coalescer = TokenCoalescer::new(TOKEN_COALESCE_INTERVAL, TOKEN_COALESCE_MAX_BYTES);

    let mut sys = System::new();
    let mut peak_ram_mb = 0u32;
    let mut peak_vram_mb: Option<u32> = None;
    sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
    let mut last_sample = Instant::now();

    let mut aborted = false;
    let mut accumulated_citations = std::mem::take(&mut ctx.initial_citations);
    let mut kb_tool_rounds_used = 0usize;
    let max_rounds = if ctx.agentic_kb_enabled && ctx.mcp.is_none() {
        AGENTIC_RAG_MAX_STEPS
    } else {
        MAX_MCP_ROUNDS
    };

    for round in 0..=max_rounds {
        let mut payload = json!({
            "model": ctx.active_model_name,
            "messages": ctx.messages,
            "stream": true,
            "stream_options": { "include_usage": true },
            "temperature": ctx.profile.temperature,
            "top_p": ctx.profile.top_p,
            "top_k": ctx.profile.top_k,
            "min_p": ctx.profile.min_p,
            "repeat_penalty": ctx.profile.repeat_penalty,
        });
        if let Some(max_tok) = ctx.max_tokens_opt {
            payload["max_tokens"] = json!(max_tok);
        }
        if ctx.thinking_directive.enable_thinking == Some(false) {
            payload["chat_template_kwargs"] = json!({ "enable_thinking": false });
            payload["reasoning_budget"] = json!(0);
        } else if let Some(budget_tok) = ctx.thinking_directive.reasoning_budget {
            payload["reasoning_budget"] = json!(budget_tok);
        }
        if let Some(ref tools) = ctx.openai_tools {
            if !(ctx.agentic_kb_enabled
                && kb_tool_rounds_used >= AGENTIC_RAG_MAX_STEPS
                && ctx.mcp.is_none())
            {
                payload["tools"] = Value::Array(tools.clone());
                payload["tool_choice"] = json!("auto");
            }
        }

        let resp_res = ctx
            .client
            .post(format!("{}/v1/chat/completions", ctx.base_url))
            .json(&payload)
            .send()
            .await;

        let resp = match resp_res {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                let msg = format!("Upstream engine returned HTTP {}", r.status());
                emit_chat_error(
                    &ctx.sink,
                    &ctx.req_id_task,
                    openloom_core::AppError::Network(msg),
                );
                ctx.aborts_map.lock().await.remove(&ctx.req_id_task);
                return;
            }
            Err(e) => {
                emit_chat_error(
                    &ctx.sink,
                    &ctx.req_id_task,
                    openloom_core::AppError::Network(e.to_string()),
                );
                ctx.aborts_map.lock().await.remove(&ctx.req_id_task);
                return;
            }
        };

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut round_content = String::new();
        let mut tool_calls_acc: HashMap<usize, PendingToolCall> = HashMap::new();

        'stream_loop: loop {
            tokio::select! {
                _ = ctx.abort_rx.changed() => {
                    if *ctx.abort_rx.borrow() {
                        aborted = true;
                        break 'stream_loop;
                    }
                }
                maybe_chunk = stream.next() => {
                    match maybe_chunk {
                        Some(Ok(bytes)) => {
                            buffer.push_str(&String::from_utf8_lossy(&bytes));
                            while let Some(pos) = buffer.find('\n') {
                                let line = buffer[..pos].trim().to_string();
                                buffer.drain(..=pos);
                                let Some(data_raw) = line.strip_prefix("data:") else {
                                    continue;
                                };
                                let data_str = data_raw.trim();
                                if data_str == "[DONE]" {
                                    break 'stream_loop;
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
                                if let Some(tcs) = val
                                    .pointer("/choices/0/delta/tool_calls")
                                    .and_then(|v| v.as_array())
                                {
                                    merge_tool_call_delta(&mut tool_calls_acc, tcs);
                                }
                                let reasoning = val
                                    .pointer("/choices/0/delta/reasoning_content")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let content_piece = val
                                    .pointer("/choices/0/delta/content")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");

                                let mut emit_c = String::new();
                                let mut emit_t = String::new();
                                if !reasoning.is_empty() {
                                    emit_t.push_str(reasoning);
                                }
                                if !content_piece.is_empty() {
                                    let (dc, dt) = parser.push(content_piece);
                                    emit_c.push_str(&dc);
                                    emit_t.push_str(&dt);
                                }
                                if !emit_c.is_empty() || !emit_t.is_empty() {
                                    let now = Instant::now();
                                    if first_token_at.is_none() {
                                        first_token_at = Some(now);
                                    }
                                    last_token_at = Some(now);
                                    full_content.push_str(&emit_c);
                                    round_content.push_str(&emit_c);
                                    full_thinking.push_str(&emit_t);
                                    coalescer.push(&emit_c, &emit_t, &ctx.sink, &ctx.req_id_task);
                                }
                            }
                            if last_sample.elapsed() >= MEMORY_SAMPLE_INTERVAL {
                                sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                                last_sample = Instant::now();
                            }
                        }
                        Some(Err(e)) => {
                            emit_chat_error(
                                &ctx.sink,
                                &ctx.req_id_task,
                                openloom_core::AppError::Network(e.to_string()),
                            );
                            ctx.aborts_map.lock().await.remove(&ctx.req_id_task);
                            return;
                        }
                        None => break 'stream_loop,
                    }
                }
            }
        }

        let (tail_c, tail_t) = parser.finish();
        if !tail_c.is_empty() || !tail_t.is_empty() {
            let now = Instant::now();
            if first_token_at.is_none() {
                first_token_at = Some(now);
            }
            last_token_at = Some(now);
            full_content.push_str(&tail_c);
            round_content.push_str(&tail_c);
            full_thinking.push_str(&tail_t);
            coalescer.push(&tail_c, &tail_t, &ctx.sink, &ctx.req_id_task);
        }
        coalescer.flush(&ctx.sink, &ctx.req_id_task);

        if aborted || tool_calls_acc.is_empty() || round == max_rounds {
            break;
        }
        if ctx.mcp.is_none() && !(ctx.agentic_kb_enabled && ctx.rag.is_some()) {
            break;
        }

        if execute_tool_calls_round(
            &mut ctx,
            round,
            &round_content,
            tool_calls_acc,
            &mut kb_tool_rounds_used,
            &mut accumulated_citations,
        )
        .await
        {
            aborted = true;
            break;
        }
    }

    sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);

    let duration_ms = started.elapsed().as_millis() as u64;
    let ttft_val = first_token_at
        .map(|t| t.duration_since(started).as_millis() as u64)
        .unwrap_or(duration_ms);

    let final_prompt_tokens = timings.prompt_n.unwrap_or(prompt_tokens);
    let est_completion = timings
        .predicted_n
        .or((completion_tokens > 0).then_some(completion_tokens))
        .unwrap_or_else(|| estimate_text_tokens(&format!("{full_content}{full_thinking}")));

    let tokens_per_sec = if let Some(pps) = timings.predicted_per_second {
        round1(pps)
    } else if est_completion > 1 {
        match (first_token_at, last_token_at) {
            (Some(f), Some(l)) if l > f => {
                let gen_secs = l.duration_since(f).as_secs_f64().max(0.001);
                round1((est_completion - 1) as f64 / gen_secs)
            }
            _ => {
                let gen_secs = (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
                round1(est_completion as f64 / gen_secs)
            }
        }
    } else if est_completion == 1 {
        let gen_secs = (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
        round1(1.0 / gen_secs)
    } else {
        0.0
    };

    let metrics = ChatMetrics {
        ttft_ms: ttft_val,
        duration_ms,
        prompt_tokens: final_prompt_tokens,
        completion_tokens: est_completion,
        prompt_tokens_per_sec: timings.prompt_per_second.map(round1),
        tokens_per_sec,
        peak_vram_mb,
        peak_ram_mb: Some(peak_ram_mb),
    };

    let thinking_opt = (!full_thinking.trim().is_empty()).then_some(full_thinking.as_str());
    let msg_id = ctx
        .store
        .insert_message_full(
            &ctx.conversation_id,
            MessageRole::Assistant,
            &full_content,
            thinking_opt,
            ctx.active_model_id.as_deref(),
            Some(&metrics),
            &[],
            &accumulated_citations,
        )
        .map(|m| m.id)
        .unwrap_or_default();

    if aborted {
        ctx.sink.emit_json(
            "chat://done",
            json!({
                "requestId": ctx.req_id_task,
                "messageId": msg_id,
                "metrics": metrics,
                "citations": accumulated_citations,
                "aborted": true
            }),
        );
    } else {
        ctx.sink.emit_json(
            "chat://done",
            json!({
                "requestId": ctx.req_id_task,
                "messageId": msg_id,
                "metrics": metrics,
                "citations": accumulated_citations
            }),
        );
        record_post_turn_telemetry(&ctx, active_pid, start_faults, &metrics).await;
        if ctx.has_slot_save_path && !full_content.is_empty() {
            if let Some(mid) = ctx.active_model_id.clone() {
                let save_store = ctx.store.clone();
                let save_client = ctx.client.clone();
                let save_url = ctx.base_url.clone();
                let save_conv = ctx.conversation_id.clone();
                let save_hash = ctx.prefix_hash.clone();
                tokio::spawn(async move {
                    let _ = KvCachePool::try_save(
                        &save_store,
                        &save_client,
                        &save_url,
                        &save_conv,
                        &mid,
                        &save_hash,
                        DEFAULT_KV_POOL_MAX_BYTES,
                    )
                    .await;
                });
            }
        }
    }
    ctx.aborts_map.lock().await.remove(&ctx.req_id_task);
}
