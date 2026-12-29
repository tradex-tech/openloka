use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use openloom_core::gguf::parse_gguf_file;
use openloom_core::planner::{build_llama_cli_args, compute_launch_plan as core_compute_plan};
use openloom_core::{
    builtin_llm_accelerator_packs, AppError, BenchmarkResult, DraftPairCandidate, DualBrainConfig,
    LaunchPlan, LlmAcceleratorPack, LlmSpeculativeGateVerdict, MirrorId, PlanOverrides,
    RuntimeStatus,
};
use openloom_runtime::create_hardware_probe;
use openloom_runtime::engine::controller::{
    apply_saved_calibration, resolve_auto_overrides_with_hw_fp,
};
use openloom_runtime::engine::llm_accelerators::{
    install_llm_accelerator_pack, list_llm_accelerator_packs, list_speculative_gate_verdicts,
    remove_llm_accelerator_pack, resolve_llm_drafters_dir, verify_speculative_speedup,
};
use openloom_runtime::engine::speculative::find_compatible_drafters_for_model;
use openloom_runtime::fabric::compute_hardware_fingerprint;
use openloom_runtime::store::resolve_slot_cache_dir;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_compatible_drafters(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<DraftPairCandidate>, AppError> {
    let model = state.store.get_model(&model_id)?;
    let meta = match model.metadata {
        Some(m) => m,
        None => parse_gguf_file(Path::new(&model.path))?,
    };
    Ok(find_compatible_drafters_for_model(&state.store, &meta))
}

#[tauri::command]
pub async fn get_dual_brain_config(
    state: State<'_, AppState>,
) -> Result<DualBrainConfig, AppError> {
    Ok(state.store.get_dual_brain_config())
}

#[tauri::command]
pub async fn set_dual_brain_config(
    config: DualBrainConfig,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.set_dual_brain_config(&config)
}

#[tauri::command]
pub async fn compute_launch_plan(
    model_id: String,
    overrides: Option<PlanOverrides>,
    state: State<'_, AppState>,
) -> Result<LaunchPlan, AppError> {
    let model = state.store.get_model(&model_id)?;
    let hw = create_hardware_probe().snapshot().await?;
    let meta = match &model.metadata {
        Some(m) => m.clone(),
        None => parse_gguf_file(Path::new(&model.path))?,
    };
    let hw_class = openloom_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let hw_fp = compute_hardware_fingerprint(&hw);
    let effective_ov = resolve_auto_overrides_with_hw_fp(
        &state.store,
        &model,
        overrides.as_ref(),
        Some(hw_class),
        Some(&hw_fp),
    );
    let mut plan = core_compute_plan(&hw, &meta, effective_ov.as_ref());
    apply_saved_calibration(&state.store, &mut plan, &meta, effective_ov.as_ref());
    let slot_dir = resolve_slot_cache_dir();
    plan.slot_save_path = Some(slot_dir.to_string_lossy().to_string());
    plan.cli_args = build_llama_cli_args(
        &plan,
        &model.path,
        "127.0.0.1",
        state.runtime.internal_port(),
    );
    Ok(plan)
}

#[tauri::command]
pub async fn start_model(
    model_id: String,
    overrides: Option<PlanOverrides>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let model = state.store.get_model(&model_id)?;
    let engine = state.store.get_active_engine()?.ok_or_else(|| {
        AppError::EngineNotFound("No active inference engine installed".to_string())
    })?;
    let hw = create_hardware_probe().snapshot().await?;
    let hw_class = openloom_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let hw_fp = compute_hardware_fingerprint(&hw);
    let effective_ov = resolve_auto_overrides_with_hw_fp(
        &state.store,
        &model,
        overrides.as_ref(),
        Some(hw_class),
        Some(&hw_fp),
    );
    let sink = Arc::new(TauriEventSink::new(app));
    let status = state
        .runtime
        .start_model(&model, &engine, &hw, effective_ov.as_ref(), sink)
        .await?;
    let _ = state.store.touch_model_used(&model_id);
    Ok(status)
}

#[tauri::command]
pub async fn stop_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state.runtime.stop_model(sink).await
}

#[tauri::command]
pub async fn get_runtime_status(state: State<'_, AppState>) -> Result<RuntimeStatus, AppError> {
    Ok(state.runtime.get_status().await)
}

#[tauri::command]
pub async fn get_engine_logs(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    Ok(state.runtime.get_engine_logs().await)
}

#[tauri::command]
pub async fn run_quick_benchmark(
    state: State<'_, AppState>,
) -> Result<BenchmarkResult, AppError> {
    state.chat.run_quick_benchmark(&state.runtime).await
}

#[tauri::command]
pub async fn llm_list_accelerator_packs() -> Result<Vec<LlmAcceleratorPack>, AppError> {
    let dir = resolve_llm_drafters_dir();
    Ok(list_llm_accelerator_packs(&dir))
}

#[tauri::command]
pub async fn llm_install_accelerator_pack(
    pack_id: String,
    mirror: Option<MirrorId>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LlmAcceleratorPack, AppError> {
    let dir = resolve_llm_drafters_dir();
    let hf_token = state.store.get_hf_token();
    let concurrency = state.store.get_download_concurrency();
    let cancel = Arc::new(AtomicBool::new(false));
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    install_llm_accelerator_pack(
        &dir,
        &pack_id,
        mirror.unwrap_or(MirrorId::HuggingFace),
        hf_token.as_deref(),
        concurrency,
        &cancel,
        &sink,
    )
    .await
}

#[tauri::command]
pub async fn llm_remove_accelerator_pack(pack_id: String) -> Result<(), AppError> {
    let dir = resolve_llm_drafters_dir();
    remove_llm_accelerator_pack(&dir, &pack_id)
}

#[tauri::command]
pub async fn llm_list_speculative_verdicts(
    state: State<'_, AppState>,
) -> Result<Vec<LlmSpeculativeGateVerdict>, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let hw_fp = compute_hardware_fingerprint(&hw);
    Ok(list_speculative_gate_verdicts(&state.store, &hw_fp))
}

#[tauri::command]
pub async fn llm_verify_speculative_speedup(
    model_id: String,
    pack_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LlmSpeculativeGateVerdict, AppError> {
    let target = state.store.get_model(&model_id)?;
    let pack = builtin_llm_accelerator_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown LLM accelerator pack: {pack_id}")))?;
    let draft_path = resolve_llm_drafters_dir().join(&pack.local_filename);
    let hw = create_hardware_probe().snapshot().await?;
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    verify_speculative_speedup(
        &state.store,
        &state.runtime,
        &hw,
        &target,
        &draft_path,
        Some(pack.id),
        pack.method.as_cli_value(),
        pack.recommended_draft_n_max,
        sink,
    )
    .await
}
