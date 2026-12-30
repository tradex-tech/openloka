use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use openloka_core::gguf::parse_gguf_file;
use openloka_core::security::{validate_artifact_filename, ModelArtifactKind};
use openloka_core::{
    builtin_llm_accelerator_packs, evaluate_speculative_speedup_gate, AppError, HardwareSnapshot,
    LlmAcceleratorPack, LlmSpeculativeGateVerdict, MirrorId, ModelRecord, PlanOverrides,
};
use serde_json::json;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::fabric::onnx_installer::download_stream_to_file_controllable;
use crate::fabric::perf::{compute_hardware_fingerprint, record_perf_sample, PerfRunSample};
use crate::hardware::current_timestamp_ms;
use crate::hub::build_remote_file_url;
use crate::hub::security::SecurityGate;
use crate::store::Store;

const GATE_SETTING_PREFIX: &str = "spec_gate:";
const GATE_BENCH_PROMPT: &str = "Write an idiomatic Rust function `merge_intervals(mut ranges: Vec<(i64, i64)>) -> Vec<(i64, i64)>` with unit tests and explain its time and space complexity.";

/// Resolves `models/drafters` (checking writable user dir then preloaded seed).
/// Stored in a dedicated subdirectory so 0.5B–1B speculative drafters are automatically
/// discovered by `engine::speculative` without cluttering the user's primary Chat model list.
pub fn resolve_llm_drafters_dir() -> PathBuf {
    crate::paths::AppPaths::global().resolve_overlay_subdir("models/drafters")
}

pub fn is_llm_accelerator_installed(drafters_dir: &Path, pack: &LlmAcceleratorPack) -> bool {
    let p = drafters_dir.join(&pack.local_filename);
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub fn list_llm_accelerator_packs(drafters_dir: &Path) -> Vec<LlmAcceleratorPack> {
    builtin_llm_accelerator_packs()
        .into_iter()
        .map(|mut p| {
            p.installed = is_llm_accelerator_installed(drafters_dir, &p);
            p
        })
        .collect()
}

fn safe_drafter_target(drafters_dir: &Path, local_filename: &str) -> Result<PathBuf, AppError> {
    if let Err(finding) = validate_artifact_filename(local_filename, ModelArtifactKind::Llm) {
        return Err(AppError::InvalidArgument(format!(
            "ERR_SECURITY_FORMAT_BLOCKED: {}",
            finding.detail
        )));
    }
    Ok(drafters_dir.join(local_filename))
}

/// Verifies a downloaded `.part` GGUF against both its pinned 64-char Git LFS SHA-256 digest
/// and OpenLoka's GGUF structural parser before atomic rename.
pub fn verify_and_finalize_drafter_gguf(
    part_path: &Path,
    final_path: &Path,
    expected_sha256: &str,
    check_gguf_header: bool,
) -> Result<String, AppError> {
    let computed = SecurityGate::compute_file_sha256(part_path)?;
    if !computed.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = fs::remove_file(part_path);
        return Err(AppError::InvalidArgument(format!(
            "ERR_SECURITY_SHA256_MISMATCH: expected {expected_sha256}, got {computed}"
        )));
    }
    if check_gguf_header {
        if let Err(e) = parse_gguf_file(part_path) {
            let _ = fs::remove_file(part_path);
            return Err(AppError::InvalidArgument(format!(
                "ERR_SECURITY_GGUF_INVALID: {e}"
            )));
        }
    }
    if final_path.exists() {
        let _ = fs::remove_file(final_path);
    }
    fs::rename(part_path, final_path)?;
    Ok(computed)
}

/// Downloads (`4 MiB` chunked resumable) and SHA-256 + GGUF verifies a curated LLM drafter pack.
#[allow(clippy::too_many_arguments)]
pub async fn install_llm_accelerator_pack(
    drafters_dir: &Path,
    pack_id: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    concurrency: usize,
    cancel: &Arc<AtomicBool>,
    sink: &Arc<dyn EventSink>,
) -> Result<LlmAcceleratorPack, AppError> {
    let mut pack = builtin_llm_accelerator_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown LLM accelerator pack: {pack_id}")))?;

    fs::create_dir_all(drafters_dir)?;
    let final_path = safe_drafter_target(drafters_dir, &pack.local_filename)?;
    if fs::metadata(&final_path).is_ok_and(|m| m.is_file() && m.len() > 0) {
        let existing_hash = SecurityGate::compute_file_sha256(&final_path)?;
        if existing_hash.eq_ignore_ascii_case(&pack.expected_sha256) {
            pack.installed = true;
            sink.emit_json(
                "hub://llm-accelerator-progress",
                json!({ "packId": pack.id, "phase": "done", "percent": 100 }),
            );
            return Ok(pack);
        }
        let _ = fs::remove_file(&final_path);
    }

    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    let part_path = drafters_dir.join(format!("{}.part", pack.local_filename));
    let url = build_remote_file_url(mirror, &pack.repo_id, &pack.remote_path);
    let total_bytes = pack.size_bytes.max(1);
    let sink_p = Arc::clone(sink);
    let pid = pack.id.clone();

    download_stream_to_file_controllable(
        &url,
        &part_path,
        auth,
        &pack.id,
        "downloading_llm_accelerator",
        Some(cancel),
        None,
        concurrency,
        sink,
        move |cur_done, _cur_tot, speed_bps| {
            let pct = ((cur_done as f64 / total_bytes as f64) * 95.0).clamp(0.0, 95.0) as u32;
            sink_p.emit_json(
                "hub://llm-accelerator-progress",
                json!({
                    "packId": pid,
                    "phase": "downloading",
                    "percent": pct,
                    "speedBps": speed_bps,
                }),
            );
        },
    )
    .await?;

    if cancel.load(Ordering::SeqCst) {
        return Err(AppError::Internal("LLM accelerator install cancelled".to_string()));
    }

    sink.emit_json(
        "hub://llm-accelerator-progress",
        json!({
            "packId": pack.id,
            "phase": "verifying_sha256",
            "percent": 97,
        }),
    );
    verify_and_finalize_drafter_gguf(&part_path, &final_path, &pack.expected_sha256, true)?;

    pack.installed = true;
    sink.emit_json(
        "hub://llm-accelerator-progress",
        json!({
            "packId": pack.id,
            "phase": "done",
            "percent": 100,
        }),
    );
    Ok(pack)
}

pub fn remove_llm_accelerator_pack(drafters_dir: &Path, pack_id: &str) -> Result<(), AppError> {
    let pack = builtin_llm_accelerator_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown LLM accelerator pack: {pack_id}")))?;
    let target = safe_drafter_target(drafters_dir, &pack.local_filename)?;
    for p in [
        target,
        drafters_dir.join(format!("{}.part", pack.local_filename)),
        drafters_dir.join(format!("{}.part.meta.json", pack.local_filename)),
    ] {
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

fn gate_setting_key(hardware_fp: &str, target_model_id: &str) -> String {
    format!("{GATE_SETTING_PREFIX}{hardware_fp}:{target_model_id}")
}

pub fn save_speculative_gate_verdict(
    store: &Store,
    verdict: &LlmSpeculativeGateVerdict,
) -> Result<(), AppError> {
    let key = gate_setting_key(&verdict.hardware_fp, &verdict.target_model_id);
    let val = serde_json::to_value(verdict).map_err(|e| AppError::Internal(e.to_string()))?;
    store.set_setting(&key, &val)
}

pub fn get_speculative_gate_verdict(
    store: &Store,
    hardware_fp: &str,
    target_model_id: &str,
) -> Option<LlmSpeculativeGateVerdict> {
    let key = gate_setting_key(hardware_fp, target_model_id);
    store
        .get_setting(&key)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok())
}

pub fn list_speculative_gate_verdicts(
    store: &Store,
    hardware_fp: &str,
) -> Vec<LlmSpeculativeGateVerdict> {
    let Ok(models) = store.list_models() else {
        return Vec::new();
    };
    models
        .into_iter()
        .filter_map(|m| get_speculative_gate_verdict(store, hardware_fp, &m.id))
        .collect()
}

async fn measure_64tok_pass(base_url: &str) -> Result<(f64, f64, f64), AppError> {
    let client = reqwest::Client::new();
    let url = format!("{base_url}/v1/chat/completions");
    // Quick 8-token warmup so shader compilation does not skew TTFT/Decode.
    let _ = client
        .post(&url)
        .json(&json!({
            "model": "bench",
            "temperature": 0.0,
            "max_tokens": 8,
            "messages": [{ "role": "user", "content": "Reply OK." }]
        }))
        .send()
        .await;

    let started = Instant::now();
    let resp: serde_json::Value = client
        .post(&url)
        .json(&json!({
            "model": "bench",
            "temperature": 0.0,
            "max_tokens": 64,
            "messages": [{ "role": "user", "content": GATE_BENCH_PROMPT }]
        }))
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Speedup gate request failed: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Speedup gate JSON error: {e}")))?;
    let total_ms = started.elapsed().as_secs_f64() * 1000.0;
    let timings = &resp["timings"];
    let prompt_ms = timings["prompt_ms"].as_f64().unwrap_or(total_ms * 0.25);
    let prefill_tps = timings["prompt_per_second"].as_f64().unwrap_or(0.0);
    let decode_tps = timings["predicted_per_second"].as_f64().unwrap_or(0.0);
    Ok((prompt_ms, prefill_tps, decode_tps))
}

/// Runs the Empirical Speedup Gate (64-token Baseline vs Speculative A/B pass), records both
/// samples in `perf_profiles`, persists the gate verdict, and restores idle state cleanly.
#[allow(clippy::too_many_arguments)]
pub async fn verify_speculative_speedup(
    store: &Store,
    runtime: &RuntimeController,
    hw: &HardwareSnapshot,
    target: &ModelRecord,
    draft_path: &Path,
    pack_id: Option<String>,
    method_cli: &str,
    draft_n_max: u32,
    sink: Arc<dyn EventSink>,
) -> Result<LlmSpeculativeGateVerdict, AppError> {
    if runtime.in_flight_count() > 0 {
        return Err(AppError::RuntimeBusy(
            "Cannot run speculative speedup verification while a generation is in flight."
                .to_string(),
        ));
    }
    if !draft_path.exists() {
        return Err(AppError::NotFound(format!(
            "Drafter GGUF not found: {}",
            draft_path.display()
        )));
    }
    let engine = store.get_active_engine()?.ok_or_else(|| {
        AppError::EngineNotFound("No active llama.cpp engine installed".to_string())
    })?;
    if runtime.is_running().await {
        let _ = runtime.stop_model(Arc::clone(&sink)).await;
    }

    let hw_fp = compute_hardware_fingerprint(hw);
    let arch = target
        .architecture
        .clone()
        .unwrap_or_else(|| "unknown".to_string());
    let quant = target
        .quant_label
        .clone()
        .unwrap_or_else(|| "Q4_K_M".to_string());

    // Pass 1: Baseline (no speculative decoding)
    let base_ov = PlanOverrides {
        spec_type: Some("none".to_string()),
        ..Default::default()
    };
    runtime
        .start_model(target, &engine, hw, Some(&base_ov), Arc::clone(&sink))
        .await?;
    let base_url = runtime
        .active_internal_base_url()
        .await
        .ok_or_else(|| AppError::ModelNotLoaded("Engine URL unavailable".to_string()))?;
    let base_res = measure_64tok_pass(&base_url).await;
    let _ = runtime.stop_model(Arc::clone(&sink)).await;
    let (base_ttft, base_prefill, base_decode) = base_res?;

    let _ = record_perf_sample(
        store,
        &PerfRunSample {
            hardware_fp: hw_fp.clone(),
            backend_kind: hw.recommended_backend.as_str().to_string(),
            model_arch: arch.clone(),
            quant_label: quant.clone(),
            ttft_ms: base_ttft,
            prefill_tps: base_prefill,
            decode_tps: base_decode,
            swap_fault_detected: false,
        },
    );

    // Pass 2: Speculative (`-ctkd q4_0 -ctvd q4_0 --spec-draft-n-max`)
    let spec_ov = PlanOverrides {
        draft_model_path: Some(draft_path.to_string_lossy().into_owned()),
        spec_type: Some(method_cli.to_string()),
        spec_draft_n_max: Some(draft_n_max),
        ..Default::default()
    };
    runtime
        .start_model(target, &engine, hw, Some(&spec_ov), Arc::clone(&sink))
        .await?;
    let spec_url = runtime
        .active_internal_base_url()
        .await
        .ok_or_else(|| AppError::ModelNotLoaded("Engine URL unavailable".to_string()))?;
    let spec_res = measure_64tok_pass(&spec_url).await;
    let _ = runtime.stop_model(Arc::clone(&sink)).await;
    let (spec_ttft, spec_prefill, spec_decode) = spec_res?;

    let _ = record_perf_sample(
        store,
        &PerfRunSample {
            hardware_fp: hw_fp.clone(),
            backend_kind: hw.recommended_backend.as_str().to_string(),
            model_arch: arch,
            quant_label: format!("{quant}+SPEC"),
            ttft_ms: spec_ttft,
            prefill_tps: spec_prefill,
            decode_tps: spec_decode,
            swap_fault_detected: false,
        },
    );

    let draft_filename = draft_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("drafter.gguf")
        .to_string();
    let verdict = evaluate_speculative_speedup_gate(
        target.id.clone(),
        target.display_name.clone(),
        pack_id,
        draft_filename,
        hw_fp,
        base_decode,
        spec_decode,
        base_ttft,
        spec_ttft,
        current_timestamp_ms(),
    );
    save_speculative_gate_verdict(store, &verdict)?;
    sink.emit_json(
        "runtime://speculative-gate",
        serde_json::to_value(&verdict).unwrap_or_else(|_| json!({})),
    );
    Ok(verdict)
}
