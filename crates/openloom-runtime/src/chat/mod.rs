mod benchmark;
mod payload;
mod stream;
#[cfg(test)]
mod tests;

pub use stream::ThinkStreamParser;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::profiles::{match_model_profile, strip_history_thinking};
use openloom_core::{AppError, ChatImageAttachment, ChatMetrics, MessageRole, SamplingOverrides};
use serde_json::{json, Value};
use sysinfo::System;
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::mcp::McpManager;
use crate::store::Store;

use payload::{
    apply_sampling_overrides, build_openai_message_content, build_openai_tools_payload,
    emit_chat_error, make_auto_title, sample_memory, validate_chat_images,
};
use stream::{merge_tool_call_delta, round1, PendingToolCall, StreamTimings, TokenCoalescer};

pub(super) const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
const TOKEN_COALESCE_INTERVAL: Duration = Duration::from_millis(20);
const TOKEN_COALESCE_MAX_BYTES: usize = 256;
const MAX_MCP_ROUNDS: usize = 5;

#[derive(Clone)]
pub struct ChatService {
    aborts: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    prewarm_abort: Arc<Mutex<Option<watch::Sender<bool>>>>,
    http_client: reqwest::Client,
}

impl Default for ChatService {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatService {
    pub fn new() -> Self {
        let http_client = reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            aborts: Arc::new(Mutex::new(HashMap::new())),
            prewarm_abort: Arc::new(Mutex::new(None)),
            http_client,
        }
    }

    pub async fn cancel_prewarm(&self) {
        if let Some(tx) = self.prewarm_abort.lock().await.take() {
            let _ = tx.send(true);
        }
    }

    /// Best-effort background VLM image-prefix warmup while the user is still typing.
    /// Places `image_url` tokens into slot 0 KV cache so submit hits ~98%+ prefix cache.
    pub async fn prewarm_images(
        &self,
        runtime: RuntimeController,
        images: Vec<ChatImageAttachment>,
    ) -> Result<bool, AppError> {
        if images.is_empty() || !runtime.is_running().await || runtime.in_flight_count() > 0 {
            return Ok(false);
        }
        let status = runtime.get_status().await;
        if !status.supports_vision {
            return Ok(false);
        }
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Ok(false);
        };
        validate_chat_images(&images)?;

        self.cancel_prewarm().await;
        let (abort_tx, mut abort_rx) = watch::channel(false);
        *self.prewarm_abort.lock().await = Some(abort_tx);

        let model_name = status
            .active_model_name
            .unwrap_or_else(|| "openloom-local".to_string());
        let content = build_openai_message_content("", &images, true);
        let payload = json!({
            "model": model_name,
            "messages": [{ "role": "user", "content": content }],
            "max_tokens": 1,
            "temperature": 0.0,
            "stream": false,
        });
        let client = self.http_client.clone();
        tokio::spawn(async move {
            let req = client
                .post(format!("{base_url}/v1/chat/completions"))
                .json(&payload)
                .send();
            tokio::select! {
                _ = abort_rx.changed() => {}
                res = req => {
                    if let Err(err) = res {
                        tracing::debug!(error = %err, "VLM paste-time prewarm skipped");
                    }
                }
            }
        });
        Ok(true)
    }

    pub async fn abort_generation(&self, request_id: &str) -> Result<(), AppError> {
        if let Some(tx) = self.aborts.lock().await.get(request_id) {
            let _ = tx.send(true);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_chat_message(
        &self,
        store: Store,
        runtime: RuntimeController,
        conversation_id: String,
        user_content: String,
        sampling_overrides: Option<SamplingOverrides>,
        images: Option<Vec<ChatImageAttachment>>,
        mcp: Option<Arc<McpManager>>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        let conv = store.get_conversation(&conversation_id)?;
        // Cancel any in-flight paste-time prewarm immediately so slot 0 serves the real prompt.
        self.cancel_prewarm().await;
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Err(AppError::ModelNotLoaded(
                "Start a model before sending chat messages".to_string(),
            ));
        };

        let clean_images = images.unwrap_or_default();
        if !clean_images.is_empty() {
            validate_chat_images(&clean_images)?;
        }

        let status = runtime.get_status().await;
        let supports_vision = status.supports_vision;
        let active_model_id = status.active_model_id.clone();
        let active_model_name = status
            .active_model_name
            .clone()
            .unwrap_or_else(|| "openloom-local".to_string());
        let base_profile = status
            .active_profile
            .unwrap_or_else(|| match_model_profile("", &active_model_name));
        let profile = apply_sampling_overrides(&base_profile, sampling_overrides.as_ref());

        // Auto-title conversation on first user message when still using default title.
        if conv.title == "New Chat" && !user_content.trim().is_empty() {
            let auto_title = make_auto_title(&user_content);
            if !auto_title.is_empty() {
                let _ = store.update_conversation(&conversation_id, Some(&auto_title), None);
            }
        }

        // Persist user message before building prompt history.
        store.insert_message_with_attachments(
            &conversation_id,
            MessageRole::User,
            &user_content,
            None,
            active_model_id.as_deref(),
            None,
            &clean_images,
        )?;

        let history = store.get_messages(&conversation_id)?;
        let mut messages = Vec::new();
        let effective_system_prompt: Option<String> = conv
            .system_prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                conv.project_id
                    .as_deref()
                    .and_then(|pid| store.get_project(pid).ok())
                    .and_then(|p| p.system_prompt)
                    .filter(|s| !s.trim().is_empty())
            });
        if let Some(sys) = effective_system_prompt.as_deref() {
            messages.push(json!({ "role": "system", "content": sys }));
        }
        for msg in &history {
            let content = if msg.role == MessageRole::Assistant && profile.strip_history_thinking {
                strip_history_thinking(&msg.content)
            } else {
                msg.content.clone()
            };
            let formatted = if msg.role == MessageRole::User {
                build_openai_message_content(&content, &msg.attachments, supports_vision)
            } else {
                json!(content)
            };
            messages.push(json!({
                "role": msg.role.as_str(),
                "content": formatted,
            }));
        }

        let mcp_tools = if let Some(ref mgr) = mcp {
            mgr.list_all_tools().await
        } else {
            Vec::new()
        };
        let openai_tools = if !mcp_tools.is_empty() {
            Some(build_openai_tools_payload(&mcp_tools))
        } else {
            None
        };

        let max_tokens_opt = sampling_overrides
            .as_ref()
            .and_then(|o| o.max_tokens)
            .filter(|&n| n > 0);

        let request_id = Uuid::new_v4().to_string();
        let (abort_tx, mut abort_rx) = watch::channel(false);
        self.aborts
            .lock()
            .await
            .insert(request_id.clone(), abort_tx);

        let aborts_map = Arc::clone(&self.aborts);
        let req_id_task = request_id.clone();
        let client = self.http_client.clone();
        tokio::spawn(async move {
            let _guard = runtime.acquire_in_flight().await;
            let started = Instant::now();
            let mut first_token_at: Option<Instant> = None;
            let mut last_token_at: Option<Instant> = None;
            let mut full_content = String::new();
            let mut full_thinking = String::new();
            let mut prompt_tokens: u32 = 0;
            let mut completion_tokens: u32 = 0;
            let mut timings = StreamTimings::default();
            let mut parser = ThinkStreamParser::new();
            let mut coalescer =
                TokenCoalescer::new(TOKEN_COALESCE_INTERVAL, TOKEN_COALESCE_MAX_BYTES);

            let mut sys = System::new();
            let mut peak_ram_mb = 0u32;
            let mut peak_vram_mb: Option<u32> = None;
            sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
            let mut last_sample = Instant::now();

            let mut aborted = false;

            for round in 0..=MAX_MCP_ROUNDS {
                let mut payload = json!({
                    "model": active_model_name,
                    "messages": messages,
                    "stream": true,
                    "stream_options": { "include_usage": true },
                    "temperature": profile.temperature,
                    "top_p": profile.top_p,
                    "top_k": profile.top_k,
                    "min_p": profile.min_p,
                    "repeat_penalty": profile.repeat_penalty,
                });
                if let Some(max_tok) = max_tokens_opt {
                    payload["max_tokens"] = json!(max_tok);
                }
                if let Some(ref tools) = openai_tools {
                    payload["tools"] = Value::Array(tools.clone());
                    payload["tool_choice"] = json!("auto");
                }

                let resp_res = client
                    .post(format!("{base_url}/v1/chat/completions"))
                    .json(&payload)
                    .send()
                    .await;

                let resp = match resp_res {
                    Ok(r) if r.status().is_success() => r,
                    Ok(r) => {
                        let msg = format!("Upstream engine returned HTTP {}", r.status());
                        emit_chat_error(&sink, &req_id_task, AppError::Network(msg));
                        aborts_map.lock().await.remove(&req_id_task);
                        return;
                    }
                    Err(e) => {
                        emit_chat_error(&sink, &req_id_task, AppError::Network(e.to_string()));
                        aborts_map.lock().await.remove(&req_id_task);
                        return;
                    }
                };

                let mut stream = resp.bytes_stream();
                let mut buffer = String::new();
                let mut round_content = String::new();
                let mut tool_calls_acc: HashMap<usize, PendingToolCall> = HashMap::new();

                'stream_loop: loop {
                    tokio::select! {
                        _ = abort_rx.changed() => {
                            if *abort_rx.borrow() {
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
                                            coalescer.push(&emit_c, &emit_t, &sink, &req_id_task);
                                        }
                                    }
                                    if last_sample.elapsed() >= MEMORY_SAMPLE_INTERVAL {
                                        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                                        last_sample = Instant::now();
                                    }
                                }
                                Some(Err(e)) => {
                                    emit_chat_error(&sink, &req_id_task, AppError::Network(e.to_string()));
                                    aborts_map.lock().await.remove(&req_id_task);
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
                    coalescer.push(&tail_c, &tail_t, &sink, &req_id_task);
                }
                coalescer.flush(&sink, &req_id_task);

                if aborted || tool_calls_acc.is_empty() || round == MAX_MCP_ROUNDS {
                    break;
                }
                let Some(ref mcp_mgr) = mcp else {
                    break;
                };

                let mut ordered: Vec<(usize, PendingToolCall)> =
                    tool_calls_acc.into_iter().collect();
                ordered.sort_by_key(|(idx, _)| *idx);
                let assistant_tool_calls: Vec<Value> = ordered
                    .iter()
                    .map(|(idx, tc)| {
                        let call_id = if tc.id.is_empty() {
                            format!("call_{round}_{idx}")
                        } else {
                            tc.id.clone()
                        };
                        json!({
                            "id": call_id,
                            "type": "function",
                            "function": {
                                "name": tc.name,
                                "arguments": if tc.arguments.is_empty() { "{}" } else { &tc.arguments },
                            }
                        })
                    })
                    .collect();
                messages.push(json!({
                    "role": "assistant",
                    "content": if round_content.is_empty() { Value::Null } else { json!(round_content) },
                    "tool_calls": assistant_tool_calls,
                }));

                // Step A: request user approval sequentially to avoid overlapping approval banners.
                enum PreparedToolCall {
                    Ready {
                        call_id: String,
                        client: Arc<crate::mcp::client::McpStdioClient>,
                        tool: openloom_core::McpToolInfo,
                        args_str: String,
                        approved: bool,
                    },
                    Immediate {
                        call_id: String,
                        record: openloom_core::McpToolCallRecord,
                    },
                }

                let mut prepared = Vec::with_capacity(ordered.len());
                for (idx, tc) in ordered {
                    if *abort_rx.borrow() {
                        aborted = true;
                        break;
                    }
                    let call_id = if tc.id.is_empty() {
                        format!("call_{round}_{idx}")
                    } else {
                        tc.id
                    };
                    let args_str = if tc.arguments.trim().is_empty() {
                        "{}".to_string()
                    } else {
                        tc.arguments
                    };
                    match mcp_mgr
                        .request_approval_only(&req_id_task, &tc.name, &args_str, &sink)
                        .await
                    {
                        Ok((client, tool, approved)) => {
                            prepared.push(PreparedToolCall::Ready {
                                call_id,
                                client,
                                tool,
                                args_str,
                                approved,
                            });
                        }
                        Err(record) => {
                            prepared.push(PreparedToolCall::Immediate { call_id, record });
                        }
                    }
                }

                if aborted {
                    break;
                }

                // Step B: execute all approved tool calls concurrently while preserving result order.
                let results = futures_util::future::join_all(prepared.into_iter().map(|item| {
                    let mgr = Arc::clone(mcp_mgr);
                    async move {
                        match item {
                            PreparedToolCall::Ready {
                                call_id,
                                client,
                                tool,
                                args_str,
                                approved,
                            } => {
                                let record = mgr
                                    .execute_approved_call(client, tool, &args_str, approved)
                                    .await;
                                (call_id, record)
                            }
                            PreparedToolCall::Immediate { call_id, record } => (call_id, record),
                        }
                    }
                }))
                .await;

                for (call_id, record) in results {
                    sink.emit_json(
                        "chat://tool-event",
                        json!({
                            "requestId": req_id_task,
                            "record": record,
                        }),
                    );
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id,
                        "content": record.result_text,
                    }));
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
                .unwrap_or_else(|| {
                    ((full_content.len() + full_thinking.len()) / 4)
                        .max(usize::from(!full_content.is_empty() || !full_thinking.is_empty()))
                        as u32
                });

            let tokens_per_sec = if let Some(pps) = timings.predicted_per_second {
                round1(pps)
            } else if est_completion > 1 {
                match (first_token_at, last_token_at) {
                    (Some(f), Some(l)) if l > f => {
                        let gen_secs = l.duration_since(f).as_secs_f64().max(0.001);
                        round1((est_completion - 1) as f64 / gen_secs)
                    }
                    _ => {
                        let gen_secs =
                            (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
                        round1(est_completion as f64 / gen_secs)
                    }
                }
            } else if est_completion == 1 {
                let gen_secs = (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
                round1(1.0 / gen_secs)
            } else {
                0.0
            };

            let prompt_tokens_per_sec = timings.prompt_per_second.map(round1);

            let metrics = ChatMetrics {
                ttft_ms: ttft_val,
                duration_ms,
                prompt_tokens: final_prompt_tokens,
                completion_tokens: est_completion,
                prompt_tokens_per_sec,
                tokens_per_sec,
                peak_vram_mb,
                peak_ram_mb: Some(peak_ram_mb),
            };

            let thinking_opt = if full_thinking.trim().is_empty() {
                None
            } else {
                Some(full_thinking.as_str())
            };
            let msg_id = store
                .insert_message(
                    &conversation_id,
                    MessageRole::Assistant,
                    &full_content,
                    thinking_opt,
                    active_model_id.as_deref(),
                    Some(&metrics),
                )
                .map(|m| m.id)
                .unwrap_or_default();

            if aborted {
                sink.emit_json(
                    "chat://done",
                    json!({ "requestId": req_id_task, "messageId": msg_id, "metrics": metrics, "aborted": true }),
                );
            } else {
                sink.emit_json(
                    "chat://done",
                    json!({ "requestId": req_id_task, "messageId": msg_id, "metrics": metrics }),
                );
            }
            aborts_map.lock().await.remove(&req_id_task);
        });

        Ok(request_id)
    }
}
