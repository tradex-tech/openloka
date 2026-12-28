use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::events::EventSink;

#[derive(Debug, Default, Clone)]
pub(super) struct PendingToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) arguments: String,
}


pub(super) fn merge_tool_call_delta(acc: &mut HashMap<usize, PendingToolCall>, delta_calls: &[Value]) {
    for item in delta_calls {
        let idx = item.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let entry = acc.entry(idx).or_default();
        if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
            if !id.is_empty() {
                entry.id = id.to_string();
            }
        }
        if let Some(func) = item.get("function") {
            if let Some(name) = func.get("name").and_then(|v| v.as_str()) {
                entry.name.push_str(name);
            }
            if let Some(args) = func.get("arguments").and_then(|v| v.as_str()) {
                entry.arguments.push_str(args);
            }
        }
    }
}


/// at high decode speeds while emitting the very first token immediately (0ms TTFT overhead).
pub(super) struct TokenCoalescer {
    pending_content: String,
    pending_thinking: String,
    flushed_any: bool,
    last_flush: Instant,
    interval: Duration,
    max_bytes: usize,
}

impl TokenCoalescer {
    pub(super) fn new(interval: Duration, max_bytes: usize) -> Self {
        Self {
            pending_content: String::new(),
            pending_thinking: String::new(),
            flushed_any: false,
            last_flush: Instant::now(),
            interval,
            max_bytes,
        }
    }

    pub(super) fn push(&mut self, content: &str, thinking: &str, sink: &Arc<dyn EventSink>, req_id: &str) {
        if content.is_empty() && thinking.is_empty() {
            return;
        }
        self.pending_content.push_str(content);
        self.pending_thinking.push_str(thinking);
        let buffered = self.pending_content.len() + self.pending_thinking.len();
        if !self.flushed_any
            || buffered >= self.max_bytes
            || self.last_flush.elapsed() >= self.interval
        {
            self.flush(sink, req_id);
        }
    }

    pub(super) fn flush(&mut self, sink: &Arc<dyn EventSink>, req_id: &str) {
        if self.pending_content.is_empty() && self.pending_thinking.is_empty() {
            return;
        }
        let dc = std::mem::take(&mut self.pending_content);
        let dt = std::mem::take(&mut self.pending_thinking);
        self.flushed_any = true;
        self.last_flush = Instant::now();
        sink.emit_json(
            "chat://token",
            json!({
                "requestId": req_id,
                "deltaContent": dc,
                "deltaThinking": dt,
            }),
        );
    }
}

/// Incrementally splits `<think>...</think>` tags across arbitrary streaming chunk boundaries.
#[derive(Debug, Default)]
pub struct ThinkStreamParser {
    in_think: bool,
    pending: String,
}

impl ThinkStreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Consumes a content chunk and returns `(delta_content, delta_thinking)`.
    pub fn push(&mut self, chunk: &str) -> (String, String) {
        self.pending.push_str(chunk);
        let mut out_content = String::new();
        let mut out_think = String::new();

        loop {
            if !self.in_think {
                if let Some(pos) = self.pending.find("<think>") {
                    out_content.push_str(&self.pending[..pos]);
                    self.pending.drain(..pos + "<think>".len());
                    self.in_think = true;
                } else {
                    let keep = partial_suffix_len(&self.pending, "<think>");
                    let emit_len = self.pending.len().saturating_sub(keep);
                    if emit_len > 0 {
                        out_content.push_str(&self.pending[..emit_len]);
                        self.pending.drain(..emit_len);
                    }
                    break;
                }
            } else if let Some(pos) = self.pending.find("</think>") {
                out_think.push_str(&self.pending[..pos]);
                self.pending.drain(..pos + "</think>".len());
                self.in_think = false;
            } else {
                let keep = partial_suffix_len(&self.pending, "</think>");
                let emit_len = self.pending.len().saturating_sub(keep);
                if emit_len > 0 {
                    out_think.push_str(&self.pending[..emit_len]);
                    self.pending.drain(..emit_len);
                }
                break;
            }
        }

        (out_content, out_think)
    }

    /// Flushes any trailing buffered text at end of stream.
    pub fn finish(&mut self) -> (String, String) {
        let rest = std::mem::take(&mut self.pending);
        if self.in_think {
            (String::new(), rest)
        } else {
            (rest, String::new())
        }
    }
}

fn partial_suffix_len(text: &str, tag: &str) -> usize {
    let max_check = text.len().min(tag.len().saturating_sub(1));
    for len in (1..=max_check).rev() {
        if text.is_char_boundary(text.len() - len) && tag.starts_with(&text[text.len() - len..]) {
            return len;
        }
    }
    0
}


pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[derive(Debug, Default)]
pub(crate) struct StreamTimings {
    pub(crate) prompt_n: Option<u32>,
    pub(crate) predicted_n: Option<u32>,
    pub(crate) prompt_per_second: Option<f64>,
    pub(crate) predicted_per_second: Option<f64>,
}

impl StreamTimings {
    pub(crate) fn update_from_json(&mut self, val: &Value) {
        let Some(t) = val.get("timings") else {
            return;
        };
        if let Some(v) = t.get("prompt_n").and_then(|v| v.as_u64()) {
            self.prompt_n = Some(v as u32);
        }
        if let Some(v) = t.get("predicted_n").and_then(|v| v.as_u64()) {
            self.predicted_n = Some(v as u32);
        }
        if let Some(v) = t.get("prompt_per_second").and_then(|v| v.as_f64()) {
            if v.is_finite() && v > 0.0 {
                self.prompt_per_second = Some(v);
            }
        }
        if let Some(v) = t.get("predicted_per_second").and_then(|v| v.as_f64()) {
            if v.is_finite() && v > 0.0 {
                self.predicted_per_second = Some(v);
            }
        }
    }
}

