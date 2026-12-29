use std::collections::HashMap;

use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::engine::controller::InFlightGuard;
use crate::gateway::anthropic::translate::map_finish_reason;

pub(crate) fn format_sse_event(event: &str, data: &Value) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

/// Bridges an upstream OpenAI `/v1/chat/completions` SSE byte stream into Anthropic
/// Messages SSE blocks (`thinking`, `text`, and `tool_use` / `input_json_delta`).
pub(crate) fn spawn_openai_to_anthropic_sse_bridge(
    resp: reqwest::Response,
    requested_model: String,
    guard: InFlightGuard,
) -> tokio::sync::mpsc::Receiver<Result<Bytes, std::io::Error>> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let mut upstream_stream = resp.bytes_stream();
    tokio::spawn(async move {
        let _keep = guard;
        let msg_start = json!({
            "type": "message_start",
            "message": {
                "id": "msg_openloom",
                "type": "message",
                "role": "assistant",
                "model": requested_model,
                "content": [],
                "stop_reason": null,
                "stop_sequence": null,
                "usage": { "input_tokens": 0, "output_tokens": 0 }
            }
        });
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event("message_start", &msg_start))))
            .await;

        let mut next_block_idx: usize = 0;
        let mut thinking_block_idx: Option<usize> = None;
        let mut text_block_idx: Option<usize> = None;
        let mut tool_block_indices: HashMap<usize, usize> = HashMap::new();
        let mut open_block_idx: Option<usize> = None;
        let mut finish_reason = "stop".to_string();
        let mut output_tokens: u64 = 0;
        let mut saw_tool_call = false;

        let mut buffer = String::new();
        'stream: while let Some(chunk) = upstream_stream.next().await {
            let Ok(bytes) = chunk else { break };
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(payload) = line.strip_prefix("data:") else {
                    continue;
                };
                let data_str = payload.trim();
                if data_str == "[DONE]" {
                    break 'stream;
                }
                let Ok(val) = serde_json::from_str::<Value>(data_str) else {
                    continue;
                };

                if let Some(u) = val.get("usage") {
                    if let Some(ct) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                        output_tokens = ct;
                    }
                }
                if let Some(fr) = val
                    .pointer("/choices/0/finish_reason")
                    .and_then(|v| v.as_str())
                {
                    finish_reason = fr.to_string();
                }

                // 1. reasoning_content -> Anthropic thinking block
                if let Some(reasoning) = val
                    .pointer("/choices/0/delta/reasoning_content")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let idx = match thinking_block_idx {
                        Some(i) => i,
                        None => {
                            if let Some(prev) = open_block_idx.take() {
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_stop",
                                        &json!({ "type": "content_block_stop", "index": prev }),
                                    ))))
                                    .await;
                            }
                            let i = next_block_idx;
                            next_block_idx += 1;
                            thinking_block_idx = Some(i);
                            open_block_idx = Some(i);
                            let _ = tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_start",
                                    &json!({
                                        "type": "content_block_start",
                                        "index": i,
                                        "content_block": { "type": "thinking", "thinking": "" }
                                    }),
                                ))))
                                .await;
                            i
                        }
                    };
                    let delta_evt = json!({
                        "type": "content_block_delta",
                        "index": idx,
                        "delta": { "type": "thinking_delta", "thinking": reasoning }
                    });
                    if tx
                        .send(Ok(Bytes::from(format_sse_event(
                            "content_block_delta",
                            &delta_evt,
                        ))))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }

                // 2. content -> Anthropic text block
                if let Some(delta_text) = val
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let idx = match text_block_idx {
                        Some(i) => i,
                        None => {
                            if let Some(prev) = open_block_idx.take() {
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_stop",
                                        &json!({ "type": "content_block_stop", "index": prev }),
                                    ))))
                                    .await;
                            }
                            let i = next_block_idx;
                            next_block_idx += 1;
                            text_block_idx = Some(i);
                            open_block_idx = Some(i);
                            let _ = tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_start",
                                    &json!({
                                        "type": "content_block_start",
                                        "index": i,
                                        "content_block": { "type": "text", "text": "" }
                                    }),
                                ))))
                                .await;
                            i
                        }
                    };
                    let delta_evt = json!({
                        "type": "content_block_delta",
                        "index": idx,
                        "delta": { "type": "text_delta", "text": delta_text }
                    });
                    if tx
                        .send(Ok(Bytes::from(format_sse_event(
                            "content_block_delta",
                            &delta_evt,
                        ))))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }

                // 3. tool_calls -> Anthropic tool_use + input_json_delta
                if let Some(tcs) = val
                    .pointer("/choices/0/delta/tool_calls")
                    .and_then(|v| v.as_array())
                {
                    for tc in tcs {
                        saw_tool_call = true;
                        let openai_idx =
                            tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        let block_idx =
                            if let Some(&existing) = tool_block_indices.get(&openai_idx) {
                                existing
                            } else {
                                if let Some(prev) = open_block_idx.take() {
                                    let _ = tx
                                        .send(Ok(Bytes::from(format_sse_event(
                                            "content_block_stop",
                                            &json!({ "type": "content_block_stop", "index": prev }),
                                        ))))
                                        .await;
                                }
                                let i = next_block_idx;
                                next_block_idx += 1;
                                tool_block_indices.insert(openai_idx, i);
                                open_block_idx = Some(i);

                                let tc_id = tc
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("call_openloom");
                                let name = tc
                                    .pointer("/function/name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_start",
                                        &json!({
                                            "type": "content_block_start",
                                            "index": i,
                                            "content_block": {
                                                "type": "tool_use",
                                                "id": tc_id,
                                                "name": name,
                                                "input": {}
                                            }
                                        }),
                                    ))))
                                    .await;
                                i
                            };

                        if let Some(partial_args) = tc
                            .pointer("/function/arguments")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                        {
                            let delta_evt = json!({
                                "type": "content_block_delta",
                                "index": block_idx,
                                "delta": {
                                    "type": "input_json_delta",
                                    "partial_json": partial_args
                                }
                            });
                            if tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_delta",
                                    &delta_evt,
                                ))))
                                .await
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
        }

        if let Some(last_idx) = open_block_idx.take() {
            let _ = tx
                .send(Ok(Bytes::from(format_sse_event(
                    "content_block_stop",
                    &json!({ "type": "content_block_stop", "index": last_idx }),
                ))))
                .await;
        }

        let stop_reason = if saw_tool_call && finish_reason == "stop" {
            "tool_use"
        } else {
            map_finish_reason(&finish_reason)
        };
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event(
                "message_delta",
                &json!({
                    "type": "message_delta",
                    "delta": { "stop_reason": stop_reason, "stop_sequence": null },
                    "usage": { "output_tokens": output_tokens }
                }),
            ))))
            .await;
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event(
                "message_stop",
                &json!({ "type": "message_stop" }),
            ))))
            .await;
    });
    rx
}
