use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::json;
use tokio::io::AsyncReadExt;

use crate::events::EventSink;

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

/// Active job routing context shared with long-running `sd-server` pipe readers.
#[derive(Clone, Debug)]
pub struct SdJobContext {
    pub job_id: String,
    pub batch_item_index: usize,
    pub batch_item_total: usize,
}

/// Parses step progress lines emitted by `sd-cli` (e.g. `| 5/20 - 1.2s/it`, `step 5/20`, `5/20 [`).
pub fn parse_sdcpp_progress_line(line: &str) -> Option<(u32, u32)> {
    let bytes = line.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b != b'/' {
            continue;
        }
        let mut l = idx;
        while l > 0 && bytes[l - 1].is_ascii_digit() {
            l -= 1;
        }
        let mut r = idx + 1;
        while r < bytes.len() && bytes[r].is_ascii_digit() {
            r += 1;
        }
        if l == idx || r == idx + 1 {
            continue;
        }
        let cur: u32 = line[l..idx].parse().ok()?;
        let tot: u32 = line[idx + 1..r].parse().ok()?;
        if tot == 0 || cur > tot || tot > 1000 {
            continue;
        }
        let before = line[..l].trim_end();
        let after = line[r..].trim_start();
        let looks_progress = before.ends_with('|')
            || before.to_ascii_lowercase().ends_with("step")
            || before.to_ascii_lowercase().ends_with("steps")
            || after.starts_with('[')
            || after.starts_with('-')
            || after.contains("it/s")
            || after.contains("s/it");
        if looks_progress {
            return Some((cur, tot));
        }
    }
    None
}

/// Classifies non-step `sd-cli` console output into user-facing job phases.
pub fn detect_sdcpp_phase(line: &str) -> Option<&'static str> {
    let lower = line.to_ascii_lowercase();
    if lower.contains("decode_first_stage")
        || lower.contains("vae decode")
        || lower.contains("vae_decode")
        || lower.contains("decoding latent")
        || lower.contains("sampling completed")
    {
        Some("decoding_vae")
    } else if lower.contains("sampling started") || lower.contains("generate_image") {
        Some("generating")
    } else if lower.contains("loading model")
        || lower.contains("loading tensors")
        || lower.contains("loading diffusion")
        || lower.contains("loading llm")
        || lower.contains("loading vae")
        || lower.contains("loading clip")
        || lower.contains("encode_prompt")
    {
        Some("loading_model")
    } else {
        None
    }
}

/// Streams a raw stdout/stderr pipe splitting on both `\r` and `\n` so tqdm-style
/// carriage-return progress bars emitted by `sd-cli` / `sd-server` update live.
pub(crate) async fn stream_sdcpp_pipe_dynamic<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    sink: Arc<dyn EventSink>,
    job_ctx: Arc<std::sync::Mutex<Option<SdJobContext>>>,
    log_buf: Arc<tokio::sync::Mutex<Vec<String>>>,
) {
    let mut chunk = [0u8; 4096];
    let mut pending: Vec<u8> = Vec::with_capacity(512);
    let mut last_emit = Instant::now() - PROGRESS_THROTTLE;
    let mut last_step: Option<u32> = None;
    let mut last_job_id: Option<String> = None;
    let mut saw_step = false;
    let mut in_sampling = false;
    let mut last_phase: Option<&'static str> = None;

    let mut process_segment = |seg: &str| -> bool {
        let Some(ctx) = job_ctx.lock().ok().and_then(|g| g.clone()) else {
            return false;
        };
        if last_job_id.as_deref() != Some(ctx.job_id.as_str()) {
            last_job_id = Some(ctx.job_id.clone());
            last_step = None;
            saw_step = false;
            in_sampling = false;
            last_phase = None;
        }
        let seg_lower = seg.to_ascii_lowercase();
        if seg_lower.contains("sampling started") {
            in_sampling = true;
            last_step = None;
        }
        if let Some((cur, tot)) = parse_sdcpp_progress_line(seg) {
            let looks_sampling_step =
                in_sampling || seg_lower.contains("s/it") || seg_lower.contains("it/s");
            if !looks_sampling_step && last_phase == Some("loading_model") {
                let load_pct = 5.0 + (cur as f64 / tot.max(1) as f64) * 5.0;
                if last_emit.elapsed() >= PROGRESS_THROTTLE {
                    last_emit = Instant::now();
                    sink.emit_json(
                        "studio://job-progress",
                        json!({
                            "jobId": ctx.job_id,
                            "phase": "loading_model",
                            "currentStep": 0,
                            "totalSteps": 0,
                            "percent": load_pct.clamp(5.0, 10.0),
                            "itemIndex": ctx.batch_item_index,
                            "itemTotal": ctx.batch_item_total,
                        }),
                    );
                }
                return true;
            }
            saw_step = true;
            let step_changed = last_step != Some(cur);
            if step_changed || last_emit.elapsed() >= PROGRESS_THROTTLE || cur == tot {
                last_step = Some(cur);
                last_emit = Instant::now();
                let item_frac = cur as f64 / tot as f64;
                let overall_pct = ((ctx.batch_item_index.saturating_sub(1) as f64 + item_frac)
                    / ctx.batch_item_total.max(1) as f64)
                    * 82.0
                    + 10.0;
                let phase = if cur == tot {
                    "decoding_vae"
                } else {
                    "generating"
                };
                last_phase = Some(phase);
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": ctx.job_id,
                        "phase": phase,
                        "currentStep": cur,
                        "totalSteps": tot,
                        "percent": overall_pct.clamp(10.0, 95.0),
                        "itemIndex": ctx.batch_item_index,
                        "itemTotal": ctx.batch_item_total,
                    }),
                );
            }
            return true;
        }
        if let Some(phase) = detect_sdcpp_phase(seg) {
            if phase == "generating" {
                in_sampling = true;
                last_phase = Some("generating");
            } else if phase == "loading_model" && !saw_step && last_phase != Some("loading_model") {
                last_phase = Some("loading_model");
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": ctx.job_id,
                        "phase": "loading_model",
                        "currentStep": 0,
                        "totalSteps": 0,
                        "percent": 6.0,
                        "itemIndex": ctx.batch_item_index,
                        "itemTotal": ctx.batch_item_total,
                    }),
                );
            } else if phase == "decoding_vae" && last_phase != Some("decoding_vae") {
                last_phase = Some("decoding_vae");
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": ctx.job_id,
                        "phase": "decoding_vae",
                        "currentStep": last_step.unwrap_or(0),
                        "totalSteps": last_step.unwrap_or(0),
                        "percent": 95.0,
                        "itemIndex": ctx.batch_item_index,
                        "itemTotal": ctx.batch_item_total,
                    }),
                );
            }
        }
        false
    };

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                for &b in &chunk[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !pending.is_empty() {
                            let seg = String::from_utf8_lossy(&pending).trim().to_string();
                            pending.clear();
                            if !seg.is_empty() && !process_segment(&seg) {
                                let mut g = log_buf.lock().await;
                                g.push(seg);
                                if g.len() > 20 {
                                    g.remove(0);
                                }
                            }
                        }
                    } else if pending.len() < 4096 {
                        pending.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }

    if !pending.is_empty() {
        let seg = String::from_utf8_lossy(&pending).trim().to_string();
        if !seg.is_empty() && !process_segment(&seg) {
            let mut g = log_buf.lock().await;
            g.push(seg);
            if g.len() > 20 {
                g.remove(0);
            }
        }
    }
}

pub(crate) async fn stream_sdcpp_pipe<R: tokio::io::AsyncRead + Unpin>(
    reader: R,
    sink: Arc<dyn EventSink>,
    job_id: String,
    batch_item_index: usize,
    batch_item_total: usize,
    log_buf: Arc<tokio::sync::Mutex<Vec<String>>>,
) {
    let ctx = Arc::new(std::sync::Mutex::new(Some(SdJobContext {
        job_id,
        batch_item_index,
        batch_item_total,
    })));
    stream_sdcpp_pipe_dynamic(reader, sink, ctx, log_buf).await;
}

pub(crate) fn spawn_preview_watcher(
    preview_path: PathBuf,
    job_id: String,
    sink: Arc<dyn EventSink>,
    stop: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last_mtime: Option<std::time::SystemTime> = None;
        while !stop.load(Ordering::SeqCst) {
            if let Ok(meta) = fs::metadata(&preview_path) {
                let len = meta.len();
                let mtime = meta.modified().ok();
                if len > 128 && len <= 4 * 1024 * 1024 && mtime != last_mtime {
                    if let Ok(bytes) = fs::read(&preview_path) {
                        if bytes.len() > 128 {
                            last_mtime = mtime;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            sink.emit_json(
                                "studio://job-preview",
                                json!({
                                    "jobId": job_id,
                                    "dataUrl": format!("data:image/png;base64,{b64}"),
                                }),
                            );
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_step_progress_lines() {
        assert_eq!(
            parse_sdcpp_progress_line("  |========  | 12/20 - 1.25s/it"),
            Some((12, 20))
        );
        assert_eq!(parse_sdcpp_progress_line("step 3/4 [### ]"), Some((3, 4)));
        assert_eq!(parse_sdcpp_progress_line("C:/foo/2026/12/24/bar.png"), None);
        assert_eq!(
            detect_sdcpp_phase("[INFO] loading diffusion model from ..."),
            Some("loading_model")
        );
        assert_eq!(
            detect_sdcpp_phase("[INFO] sampling completed, taking 12.3s"),
            Some("decoding_vae")
        );
        assert_eq!(
            detect_sdcpp_phase("[INFO] decode_first_stage completed"),
            Some("decoding_vae")
        );
    }

    #[tokio::test]
    async fn streams_carriage_return_progress_segments_in_real_time() {
        struct CollectingSink(std::sync::Mutex<Vec<serde_json::Value>>);
        impl EventSink for CollectingSink {
            fn emit_json(&self, _event: &str, payload: serde_json::Value) {
                self.0.lock().unwrap().push(payload);
            }
        }
        let sink = Arc::new(CollectingSink(std::sync::Mutex::new(Vec::new())));
        let sink_dyn: Arc<dyn EventSink> = sink.clone();
        let data = b"[INFO] loading model weights\n  |==  | 1/8 - 1.0s/it\r  |====| 4/8 - 1.0s/it\r  |====| 8/8 - 1.0s/it\r[INFO] decode_first_stage\n";
        let log_buf = Arc::new(tokio::sync::Mutex::new(Vec::new()));
        stream_sdcpp_pipe(&data[..], sink_dyn, "j1".to_string(), 1, 1, log_buf).await;

        let events = sink.0.lock().unwrap();
        let steps: Vec<u64> = events
            .iter()
            .filter_map(|v| v.get("currentStep").and_then(|s| s.as_u64()))
            .collect();
        assert!(steps.contains(&1), "events: {events:?}");
        assert!(steps.contains(&4), "events: {events:?}");
        assert!(steps.contains(&8), "events: {events:?}");
        assert!(events
            .iter()
            .any(|v| v.get("phase").and_then(|p| p.as_str()) == Some("loading_model")));
        assert!(events
            .iter()
            .any(|v| v.get("phase").and_then(|p| p.as_str()) == Some("decoding_vae")));
    }
}
