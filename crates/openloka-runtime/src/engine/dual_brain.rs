use openloka_core::{BrainRole, BrainRoutingPolicy, DualBrainMode, HeuristicRoutingPolicy};

use crate::store::Store;

pub const VIRTUAL_MODEL_AUTO: &str = "openloka/auto";
pub const VIRTUAL_MODEL_FAST: &str = "openloka/fast";
pub const VIRTUAL_MODEL_DEEP: &str = "openloka/deep";

/// Returns `true` when `model_name` is one of OpenLoka's virtual Dual-Brain aliases
/// (including custom OEM `<brand_namespace>/{auto,fast,deep}` and legacy `openloom/*` aliases).
pub fn is_dual_brain_alias(model_name: &str) -> bool {
    classify_dual_brain_alias_suffix(model_name).is_some()
}

fn classify_dual_brain_alias_suffix(model_name: &str) -> Option<&'static str> {
    let lower = model_name.trim().to_ascii_lowercase();
    let (ns, suffix) = lower.split_once('/')?;
    let brand_ns = &crate::paths::AppPaths::global()
        .brand()
        .virtual_model_namespace;
    if ns != "openloka" && ns != "openloom" && ns != brand_ns {
        return None;
    }
    match suffix {
        "auto" => Some("auto"),
        "fast" => Some("fast"),
        "deep" => Some("deep"),
        _ => None,
    }
}

/// Resolves a virtual Dual-Brain alias (`openloka/auto`, `openloka/fast`, `openloka/deep`)
/// into `(model_id, BrainRole)`. Returns `None` if `requested_model` is not a virtual alias
/// or if no suitable model is configured/installed.
pub fn resolve_dual_brain_target(
    store: &Store,
    requested_model: Option<&str>,
    prompt_hint: &str,
    history_len: usize,
    has_tools: bool,
) -> Option<(String, BrainRole)> {
    let raw = requested_model?.trim().to_ascii_lowercase();
    let alias_kind = classify_dual_brain_alias_suffix(&raw)?;

    let cfg = store.get_dual_brain_config();
    let models = store.list_models().ok()?;
    if models.is_empty() {
        return None;
    }

    let role = match alias_kind {
        "fast" => BrainRole::Fast,
        "deep" => BrainRole::Deep,
        _ => match cfg.routing_mode {
            DualBrainMode::Auto => {
                HeuristicRoutingPolicy.classify_prompt_complexity(prompt_hint, history_len, has_tools)
            }
            DualBrainMode::Manual => BrainRole::Fast,
        },
    };

    let pick_by_id = |opt_id: &Option<String>| -> Option<String> {
        let id = opt_id.as_deref()?;
        models.iter().find(|m| m.id == id).map(|m| m.id.clone())
    };

    let fast_fallback = || {
        models
            .iter()
            .min_by_key(|m| m.file_size_bytes)
            .map(|m| m.id.clone())
    };
    let deep_fallback = || {
        models
            .iter()
            .max_by_key(|m| m.file_size_bytes)
            .map(|m| m.id.clone())
    };

    let target_id = match role {
        BrainRole::Fast => pick_by_id(&cfg.fast_model_id)
            .or_else(fast_fallback)
            .or_else(|| pick_by_id(&cfg.deep_model_id)),
        BrainRole::Deep => pick_by_id(&cfg.deep_model_id)
            .or_else(deep_fallback)
            .or_else(|| pick_by_id(&cfg.fast_model_id)),
    }?;

    Some((target_id, role))
}
