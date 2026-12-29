use std::path::Path;
use std::time::Duration;

use openloom_core::{
    apply_calibration_to_plan, GgufMetadata, HardwareSnapshot, LaunchPlan, ModelRecord,
    PlanOverrides,
};
use serde_json::json;

use crate::store::Store;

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
    let Some(matched) = openloom_core::vision::match_mmproj_candidate(model_fname, &siblings) else {
        return;
    };
    let mmproj_full = parent_dir.join(matched);
    if !mmproj_full.exists() {
        return;
    }
    plan.mmproj_path = Some(mmproj_full.to_string_lossy().into_owned());
    if plan.image_max_tokens.is_none() {
        let hw_class = openloom_core::acceleration::classify_hardware(hw, plan.backend);
        plan.image_max_tokens =
            openloom_core::capabilities::default_image_max_tokens_for_hardware(hw_class);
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
        .json(&json!({ "filename": "openloom_hibernate_slot0.bin" }))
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
    hw_class: Option<openloom_core::acceleration::HardwareClass>,
) -> Option<PlanOverrides> {
    resolve_auto_overrides_with_hw_fp(store, model, user_overrides, hw_class, None)
}

/// Variant accepting an optional hardware fingerprint to enforce persisted Empirical Speedup Gate verdicts.
pub fn resolve_auto_overrides_with_hw_fp(
    store: &Store,
    model: &ModelRecord,
    user_overrides: Option<&PlanOverrides>,
    hw_class: Option<openloom_core::acceleration::HardwareClass>,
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
            None => openloom_core::gguf::parse_gguf_file(Path::new(&model.path)).ok(),
        };
        if let Some(m) = meta {
            // Sparse MoE auto-speculation is strictly blocked unless an empirical gate explicitly passed.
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
                    openloom_core::security::safe_builtin_template_for_arch(&m.architecture)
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
    if filename.starts_with("mtp-") || filename.starts_with("mtp_") || arch == "qwen4exp" {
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
