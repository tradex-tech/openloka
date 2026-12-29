use std::time::Instant;

use futures_util::StreamExt;
use openloka_core::{AppError, BackendKind, BenchmarkResult};
use serde_json::{json, Value};
use sysinfo::System;

use crate::engine::controller::RuntimeController;

use super::payload::{sample_memory};
use super::stream::{round1, StreamTimings};
use super::{ChatService, MEMORY_SAMPLE_INTERVAL};

const BENCHMARK_PROMPT: &str = "Write a concise Rust function that computes the Fibonacci sequence iteratively with overflow checking, explain its time and space complexity in two bullet points, and provide one unit test verifying the first ten values.";

impl ChatService {
    pub async fn run_quick_benchmark(
        &self,
        runtime: &RuntimeController,
    ) -> Result<BenchmarkResult, AppError> {
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Err(AppError::ModelNotLoaded(
                "Start a model before running a benchmark".to_string(),
            ));
        };
        let status = runtime.get_status().await;
        let model_name = status
            .active_model_name
            .unwrap_or_else(|| "openloka-local".to_string());
        let backend = status
            .plan
            .as_ref()
            .map(|p| p.backend)
            .unwrap_or(BackendKind::Cpu);

        let _guard = runtime.acquire_in_flight().await;
        let payload = json!({
            "model": model_name,
            "messages": [{ "role": "user", "content": BENCHMARK_PROMPT }],
            "max_tokens": 64,
            "temperature": 0.0,
            "stream": true,
            "stream_options": { "include_usage": true },
        });

        let mut sys = System::new();
        let mut peak_ram_mb = 0u32;
        let mut peak_vram_mb: Option<u32> = None;
        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let mut last_sample = Instant::now();

        let started = Instant::now();
        let resp = self
            .http_client
            .post(format!("{base_url}/v1/chat/completions"))
            .json(&payload)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Benchmark request failed: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::Network(format!("Benchmark HTTP error: {e}")))?;

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut first_token_at: Option<Instant> = None;
        let mut last_token_at: Option<Instant> = None;
        let mut prompt_tokens = 0u32;
        let mut completion_tokens = 0u32;
        let mut text_chars = 0usize;
        let mut timings = StreamTimings::default();

        'bench_loop: while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| AppError::Network(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(data_raw) = line.strip_prefix("data:") else {
                    continue;
                };
                let data_str = data_raw.trim();
                if data_str == "[DONE]" {
                    break 'bench_loop;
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
                let piece = val
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let reasoning = val
                    .pointer("/choices/0/delta/reasoning_content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !piece.is_empty() || !reasoning.is_empty() {
                    let now = Instant::now();
                    if first_token_at.is_none() {
                        first_token_at = Some(now);
                    }
                    last_token_at = Some(now);
                    text_chars += piece.len() + reasoning.len();
                }
            }
            if last_sample.elapsed() >= MEMORY_SAMPLE_INTERVAL {
                sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                last_sample = Instant::now();
            }
        }

        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let duration_ms = started.elapsed().as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(started).as_millis() as u64)
            .unwrap_or(duration_ms);
        let final_prompt = timings.prompt_n.unwrap_or(prompt_tokens);
        let final_completion = timings
            .predicted_n
            .or((completion_tokens > 0).then_some(completion_tokens))
            .unwrap_or(((text_chars / 4).max(1)) as u32);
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

        Ok(BenchmarkResult {
            model_name,
            backend,
            prompt_tokens: final_prompt,
            completion_tokens: final_completion,
            ttft_ms,
            prompt_tokens_per_sec: round1(prompt_tps),
            decode_tokens_per_sec: round1(decode_tps),
            peak_vram_mb,
            peak_ram_mb: Some(peak_ram_mb),
        })
    }

}
