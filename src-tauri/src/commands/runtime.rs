use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use openloka_core::planner::{build_llama_cli_args, compute_launch_plan as core_compute_plan};
use openloka_core::{
    builtin_llm_accelerator_packs, classify_gpu_placement_mode, compute_gpu_direct_budget,
    shorten_gpu_name, AppError, BenchmarkResult, ComputeLanesSnapshot, DraftPairCandidate,
    DualBrainConfig, HardwareSnapshot, LaunchPlan, LlmAcceleratorPack,
    LlmSpeculativeGateVerdict, MemoryTierMode, MirrorId, PlanOverrides, RuntimeStateKind,
    RuntimeStatus,
};
use openloka_runtime::create_hardware_probe;
use openloka_runtime::engine::controller::{
    apply_saved_calibration, auto_pair_sibling_engram, auto_pair_sibling_mmproj,
    ensure_fresh_model_metadata, resolve_auto_overrides_with_hw_fp,
};
use openloka_runtime::engine::llm_accelerators::{
    install_llm_accelerator_pack, list_llm_accelerator_packs, list_speculative_gate_verdicts,
    remove_llm_accelerator_pack, resolve_llm_drafters_dir, verify_speculative_speedup,
};
use openloka_runtime::engine::speculative::find_compatible_drafters_for_model;
use openloka_runtime::fabric::{compute_hardware_fingerprint, KvCachePool, WorkloadKind};
use openloka_runtime::store::resolve_slot_cache_dir;
use tauri::{AppHandle, State};
use tokio::sync::RwLock;

use crate::event_sink::TauriEventSink;
use crate::AppState;

static HW_SNAPSHOT_CACHE: OnceLock<RwLock<Option<HardwareSnapshot>>> = OnceLock::new();

async fn get_cached_hardware_snapshot(force_refresh: bool) -> Result<HardwareSnapshot, AppError> {
    let lock = HW_SNAPSHOT_CACHE.get_or_init(|| RwLock::new(None));
    if !force_refresh {
        if let Some(hw) = lock.read().await.clone() {
            return Ok(hw);
        }
    }
    let hw = create_hardware_probe().snapshot().await?;
    *lock.write().await = Some(hw.clone());
    Ok(hw)
}

#[tauri::command]
pub async fn get_compute_lanes_snapshot(
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ComputeLanesSnapshot, AppError> {
    let hw = get_cached_hardware_snapshot(force_refresh.unwrap_or(false)).await?;
    let mem = create_hardware_probe().refresh_memory().await.ok();
    let ram_total_bytes = mem
        .as_ref()
        .map(|m| m.total_ram_bytes)
        .unwrap_or(hw.total_ram_bytes);
    let ram_available_bytes = mem
        .as_ref()
        .map(|m| m.free_ram_bytes)
        .unwrap_or(hw.free_ram_bytes);

    let selected_gpu = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
        .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter));
    let gpu_device_name = selected_gpu
        .map(|g| g.name.clone())
        .unwrap_or_else(|| "CPU".to_string());
    let gpu_short_name = shorten_gpu_name(&gpu_device_name);
    let gpu_unified_memory = selected_gpu.is_some_and(|g| g.is_integrated);
    let gpu_budget_bytes = compute_gpu_direct_budget(&hw);

    let rt_status = state.runtime.get_status().await;
    let studio_status = state.studio.get_runtime_status().await;
    let gov_holder = state.governor.active_gpu_holder().await;
    let (aux_active, aux_active_task, last_aux) = state.governor.aux_telemetry();
    let (aux_last_task, aux_last_elapsed_ms) = match last_aux {
        Some((task, ms)) => (Some(task), Some(ms)),
        None => (None, None),
    };
    let (kv_cached_count, kv_cached_bytes) = KvCachePool::stats(&state.store);

    let llm_active = matches!(
        rt_status.state,
        RuntimeStateKind::Running | RuntimeStateKind::Starting | RuntimeStateKind::FallingBack
    );
    let (gpu_holder, gpu_active_label, gpu_placement_mode, gpu_backend, nvme_stream_active) =
        if llm_active {
            let mode = rt_status.plan.as_ref().map(classify_gpu_placement_mode);
            let backend = rt_status
                .plan
                .as_ref()
                .map(|p| p.backend.as_str().to_string());
            let nvme = rt_status
                .plan
                .as_ref()
                .is_some_and(|p| p.memory_tier_mode == Some(MemoryTierMode::NvmeStretchMoE));
            (
                Some("llm".to_string()),
                rt_status.active_model_name.clone(),
                mode.map(str::to_string),
                backend,
                nvme,
            )
        } else if studio_status.active {
            (
                Some("studio".to_string()),
                Some(
                    studio_status
                        .model_name
                        .clone()
                        .unwrap_or_else(|| "sd-server".to_string()),
                ),
                Some("full_gpu".to_string()),
                studio_status.backend.clone(),
                false,
            )
        } else if gov_holder == Some(WorkloadKind::OnnxGpu) {
            (
                Some("onnx_gpu".to_string()),
                Some("ONNX DirectML".to_string()),
                Some("full_gpu".to_string()),
                Some("directml".to_string()),
                false,
            )
        } else {
            (None, None, None, None, false)
        };

    let npu_st = openloka_runtime::fabric::npu_openvino::get_npu_accelerator_status();
    let ioring_st = openloka_runtime::engine::ioring_moe::get_ioring_moe_status();
    let ioring_moe_active = nvme_stream_active && ioring_st.os_ioring_supported && ioring_st.enabled;

    Ok(ComputeLanesSnapshot {
        gpu_device_name,
        gpu_short_name,
        gpu_unified_memory,
        gpu_budget_bytes,
        gpu_holder,
        gpu_active_label,
        gpu_placement_mode,
        gpu_backend,
        pcore_count: hw.p_core_count.max(1) as u32,
        aux_accelerator_kind: npu_st.active_lane,
        npu_device_name: npu_st.device_name,
        aux_active,
        aux_active_task,
        aux_last_task,
        aux_last_elapsed_ms,
        nvme_stream_active,
        ioring_moe_active,
        ram_total_bytes,
        ram_available_bytes,
        kv_cached_count,
        kv_cached_bytes,
    })
}

#[tauri::command]
pub async fn list_compatible_drafters(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<DraftPairCandidate>, AppError> {
    let model = state.store.get_model(&model_id)?;
    let meta = ensure_fresh_model_metadata(&state.store, &model)?;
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
    let mut model = state.store.get_model(&model_id)?;
    let hw = create_hardware_probe().snapshot().await?;
    let meta = ensure_fresh_model_metadata(&state.store, &model)?;
    model.metadata = Some(meta.clone());
    let hw_class = openloka_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let hw_fp = compute_hardware_fingerprint(&hw);
    let effective_ov = resolve_auto_overrides_with_hw_fp(
        &state.store,
        &model,
        overrides.as_ref(),
        Some(hw_class),
        Some(&hw_fp),
    );
    let mut plan = core_compute_plan(&hw, &meta, effective_ov.as_ref());
    auto_pair_sibling_mmproj(&model, &hw, &mut plan);
    auto_pair_sibling_engram(&model, &meta, &hw, &mut plan);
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
    let mut model = state.store.get_model(&model_id)?;
    let fresh_meta = ensure_fresh_model_metadata(&state.store, &model)?;
    model.metadata = Some(fresh_meta);
    let hw = create_hardware_probe().snapshot().await?;
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    let engine = state
        .engine_manager
        .ensure_recommended_llama_engine(&state.store, &hw, Arc::clone(&sink))
        .await?;
    let hw_class = openloka_core::acceleration::classify_hardware(&hw, hw.recommended_backend);
    let hw_fp = compute_hardware_fingerprint(&hw);
    let effective_ov = resolve_auto_overrides_with_hw_fp(
        &state.store,
        &model,
        overrides.as_ref(),
        Some(hw_class),
        Some(&hw_fp),
    );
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
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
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
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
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
