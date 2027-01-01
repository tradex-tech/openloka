use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::planner::moe_tier::check_commit_preflight_block;
use openloka_core::planner::GIB;
use openloka_core::{
    apply_calibration_to_plan, AppError, EngineKind, EngineRecord, EngineVariantKind, GgufMetadata,
    HardwareSnapshot, LaunchPlan, MemoryTierMode, ModelRecord, PlanOverrides,
};
use serde_json::json;

use crate::engine::ioring_moe::{is_ioring_moe_enabled, resolve_ioring_sidecar_binary};
use crate::engine::manager::resolve_binary_with_5s_sentinel;
use crate::events::EventSink;
use crate::store::Store;

/// Decides whether true NVMe out-of-core / low-free-RAM pressure warrants switching from
/// in-RAM `mmap` (`OfficialBaseline`) to Zero-Copy `IoRing (QD=24)` Direct-I/O (`llama-server-ioring.exe`).
pub(crate) fn should_activate_ioring_out_of_core(
    plan: &LaunchPlan,
    meta: &GgufMetadata,
    hw: &HardwareSnapshot,
) -> bool {
    if plan.memory_tier_mode != Some(MemoryTierMode::NvmeStretchMoE) || !is_ioring_moe_enabled() {
        return false;
    }
    if std::env::var("OPENLOKA_FORCE_IORING_MOE")
        .ok()
        .as_deref()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return true;
    }
    meta.resident_model_bytes().saturating_add(4 * GIB) > hw.free_ram_bytes
}

/// Resolves the active `llama-server` executable for `plan`, guarding any `llama-server-ioring.exe`
/// sidecar upgrade with the 5-second health sentinel and instant `OfficialBaseline` fallback.
pub(crate) async fn select_llama_binary_for_launch(
    engine_rec: &EngineRecord,
    plan: &LaunchPlan,
    meta: &GgufMetadata,
    hw: &HardwareSnapshot,
    sink: &Arc<dyn EventSink>,
) -> PathBuf {
    let baseline = Path::new(&engine_rec.binary_path);
    if engine_rec.kind != EngineKind::LlamaCpp
        || !should_activate_ioring_out_of_core(plan, meta, hw)
    {
        return baseline.to_path_buf();
    }
    let sidecar = resolve_ioring_sidecar_binary(Some(baseline));
    if sidecar.is_none() {
        return baseline.to_path_buf();
    }
    let (chosen, verdict) = resolve_binary_with_5s_sentinel(
        baseline,
        sidecar.as_deref(),
        EngineVariantKind::IoRingMoeOptimized,
        engine_rec.backend,
        Some(sink),
    )
    .await;
    if !verdict.fell_back && chosen != baseline {
        sink.emit_json(
            "runtime://log",
            json!({
                "level": "info",
                "line": format!(
                    "Activated Zero-Copy IoRing (QD=24) Direct-I/O MoE engine in {} ms ({})",
                    verdict.elapsed_ms,
                    chosen.display()
                )
            }),
        );
    }
    chosen
}

/// Verifies Windows Commit Limit headroom before spawning a large GGUF engine process.
pub(crate) async fn verify_commit_preflight(
    hw: &HardwareSnapshot,
    plan: &LaunchPlan,
    model_name: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<HardwareSnapshot, AppError> {
    let effective_hw = if hw.commit_available_bytes.is_some_and(|a| a < 8 * GIB) {
        crate::hardware::create_hardware_probe()
            .snapshot()
            .await
            .unwrap_or_else(|_| hw.clone())
    } else {
        hw.clone()
    };
    if let Some((avail, req)) = check_commit_preflight_block(&effective_hw, plan) {
        let err = AppError::InsufficientCommit(format!(
            "Available virtual memory (Commit Limit): {:.2} GiB < minimum {:.2} GiB required. Close memory-heavy background apps and retry.",
            avail as f64 / GIB as f64,
            req as f64 / GIB as f64
        ));
        tracing::warn!(
            model = %model_name,
            avail_gib = avail as f64 / GIB as f64,
            req_gib = req as f64 / GIB as f64,
            "Blocked LLM startup due to critical Windows Commit Limit"
        );
        return Err(err);
    }
    if let Some(avail) = effective_hw.commit_available_bytes.filter(|&a| a < 8 * GIB) {
        sink.emit_json(
            "runtime://log",
            json!({
                "level": "warn",
                "line": format!(
                    "Low Windows Commit Limit ({:.2} GiB available); startup protection active.",
                    avail as f64 / GIB as f64
                )
            }),
        );
    }
    Ok(effective_hw)
}

/// Auto-pairs a sibling `mmproj*.gguf` vision projector when launching a multimodal GGUF.
pub(crate) fn auto_pair_sibling_mmproj(
    model: &ModelRecord,
    hw: &HardwareSnapshot,
    plan: &mut LaunchPlan,
) {
    if plan.mmproj_path.is_some() {
        return;
    }
    let Some(parent_dir) = Path::new(&model.path).parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent_dir) else {
        return;
    };
    let siblings: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let model_fname = Path::new(&model.path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&model.path);
    let Some(matched) = openloka_core::vision::match_mmproj_candidate(model_fname, &siblings) else {
        return;
    };
    let mmproj_full = parent_dir.join(matched);
    if !mmproj_full.exists() {
        return;
    }
    plan.mmproj_path = Some(mmproj_full.to_string_lossy().into_owned());
    if plan.image_max_tokens.is_none() {
        let hw_class = openloka_core::acceleration::classify_hardware(hw, plan.backend);
        plan.image_max_tokens =
            openloka_core::capabilities::default_image_max_tokens_for_hardware(hw_class);
    }
    tracing::info!(
        model = %model.display_name,
        mmproj = ?plan.mmproj_path,
        image_max_tokens = ?plan.image_max_tokens,
        "Auto-paired multimodal projector (mmproj)"
    );
}

/// Best-effort KV slot persistence via `/slots/0?action=save` before yielding GPU VRAM.
pub(crate) async fn save_hibernate_slot_http(base_url: &str) {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(1500))
        .build()
    else {
        return;
    };
    let url = format!("{base_url}/slots/0?action=save");
    match client
        .post(&url)
        .json(&json!({ "filename": "openloka_hibernate_slot0.bin" }))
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

/// Applies saved hardware calibration and automatic compatible speculative drafter
/// selection without overriding explicit user choices.
pub fn resolve_auto_overrides(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
) -> Option<PlanOverrides> {
    resolve_auto_overrides_for_hw(store, model, user_overrides, None)
}

/// Hardware-aware variant gating speculative drafter auto-pairing using Phase 0 empirical ratios
/// and persisted 5-second Empirical Speedup Gate verdicts (`>= 1.15x` & `<= +350 ms` TTFT).
pub fn resolve_auto_overrides_for_hw(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
    hw_class: Option<openloka_core::acceleration::HardwareClass>,
) -> Option<PlanOverrides> {
    resolve_auto_overrides_with_hw_fp(store, model, user_overrides, hw_class, None)
}

/// Variant accepting an optional hardware fingerprint to enforce persisted Empirical Speedup Gate verdicts.
pub fn resolve_auto_overrides_with_hw_fp(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
    hw_class: Option<openloka_core::acceleration::HardwareClass>,
    hardware_fp: Option<&str>,
) -> Option<PlanOverrides> {
    let mut ov = user_overrides.cloned().unwrap_or_default();
    let gate_verdict = hardware_fp.and_then(|fp| {
        crate::engine::llm_accelerators::get_speculative_gate_verdict(store, fp, &model.id)
    });
    let gate_blocked = gate_verdict.as_ref().is_some_and(|v| !v.passed);
    let wants_auto_spec = store.get_auto_speculative_enabled()
        && !gate_blocked
        && ov.draft_model_path.is_none()
        && ov.spec_type.as_deref() != Some("none");
    if wants_auto_spec
        || model.force_safe_template
        || model.template_audit_status.as_deref() == Some("flagged")
    {
        let meta = match &model.metadata {
            Some(m) => Some(m.clone()),
            None => openloka_core::gguf::parse_gguf_file(Path::new(&model.path)).ok(),
        };
        if let Some(m) = meta {
            let moe_allowed = !m.is_moe || gate_verdict.as_ref().is_some_and(|v| v.passed);
            if wants_auto_spec && moe_allowed {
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
                    openloka_core::security::safe_builtin_template_for_arch(&m.architecture)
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
    plan: &mut LaunchPlan,
    meta: &GgufMetadata,
    overrides: Option<&PlanOverrides>,
) {
    if let Some(cal) = store.get_hardware_calibration() {
        apply_calibration_to_plan(plan, &cal, meta, overrides);
    }
}

/// Returns cached `GgufMetadata` when it matches the current schema version, or
/// re-parses the local GGUF header(s) and persists the refreshed metadata into SQLite.
pub fn ensure_fresh_model_metadata(
    store: &Store,
    model: &ModelRecord,
) -> Result<GgufMetadata, AppError> {
    if let Some(m) = &model.metadata {
        if m.metadata_schema_version >= openloka_core::GGUF_METADATA_SCHEMA_VERSION {
            return Ok(m.clone());
        }
    }
    let path = Path::new(&model.path);
    if path.exists() {
        let fresh = openloka_core::gguf::parse_gguf_file(path)?;
        let _ = store.update_model_metadata(&model.id, &fresh);
        return Ok(fresh);
    }
    if let Some(m) = &model.metadata {
        return Ok(m.clone());
    }
    openloka_core::gguf::parse_gguf_file(path)
}

/// Detects non-standalone GGUF `general.type` values (`adapter`, `lora`, `imatrix`, `mmproj`).
pub fn is_non_standalone_general_type(general_type: Option<&str>) -> Option<&'static str> {
    let gt = general_type?.trim().to_ascii_lowercase();
    match gt.as_str() {
        "adapter" | "lora" | "imatrix" | "mmproj" => Some("auxiliary"),
        _ => None,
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
    if filename.starts_with("mtp-") || filename.starts_with("mtp_") {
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
