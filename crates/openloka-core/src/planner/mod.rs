pub mod kv_cache;
pub mod llama_args;
pub mod moe_tier;
pub mod oom;
mod placement;

pub use llama_args::build_llama_cli_args;

use crate::acceleration::{
    classify_hardware, default_batch_for_hardware, is_swa_architecture,
};
use crate::capabilities::default_image_max_tokens_for_hardware;
use crate::planner::kv_cache::estimate_kv_cache_bytes;
use crate::planner::moe_tier::{
    check_commit_guard, compute_moe_hybrid_cache, plan_moe_tiering_for_uma,
};
use crate::planner::placement::{compute_layer_placement, PlacementInputs, PlacementOutcome};
use crate::profiles::resolve_model_profile;
use crate::speculative::{classify_drafter_method, SpeculativeMethod};
use crate::types::{
    BackendKind, GgufMetadata, GpuAdapter, HardwareSnapshot, KvCacheType, LaunchPlan, PlanOverrides,
};

pub const GIB: u64 = 1024 * 1024 * 1024;
pub const DGPU_VRAM_RESERVE: u64 = (1.2 * GIB as f64) as u64;
pub const IGPU_SHARED_RESERVE: u64 = (1.5 * GIB as f64) as u64;
pub const OS_RAM_RESERVE: u64 = 4 * GIB;
/// Single-copy headroom above `free_ram_bytes` when UMA loads weights directly with `--load-mode none`
/// (avoiding duplicate `mmap` file-cache allocation).
pub const UMA_DIRECT_RAM_RESERVE: u64 = (1.5 * GIB as f64) as u64;
pub const COMPUTE_BUFFER_OVERHEAD: u64 = 512 * 1024 * 1024;

pub const DEFAULT_INTERNAL_PORT: u16 = 11436;
pub const HINT_INTEL_SHARED_MEM_OVERRIDE: &str = "HINT_INTEL_SHARED_MEM_OVERRIDE";
pub const WARN_LOW_MEMORY: &str = "WARN_LOW_MEMORY";

/// Pure Auto-Tiering planner implementing `docs/03-AUTO-TIERING-SPEC.md` §3.
pub fn compute_launch_plan(
    hw: &HardwareSnapshot,
    meta: &GgufMetadata,
    overrides: Option<&PlanOverrides>,
) -> LaunchPlan {
    let backend = overrides
        .and_then(|o| o.backend)
        .unwrap_or(hw.recommended_backend);
    let kv_cache_type = overrides
        .and_then(|o| o.kv_cache_type)
        .unwrap_or(KvCacheType::Q8_0);
    let flash_attention = overrides.and_then(|o| o.flash_attention).unwrap_or(true);
    let threads = overrides
        .and_then(|o| o.threads)
        .unwrap_or_else(|| hw.p_core_count.max(1) as u32);
    let threads_batch = overrides
        .and_then(|o| o.threads_batch)
        .unwrap_or_else(|| hw.physical_cores.max(1) as u32);

    let selected_gpu: Option<&GpuAdapter> = if backend == BackendKind::Cpu {
        None
    } else {
        hw.selected_gpu_index
            .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
            .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter))
    };

    let is_unified_memory = selected_gpu.is_some_and(|g| g.is_integrated);
    let safe_ram = hw.free_ram_bytes.saturating_sub(OS_RAM_RESERVE);
    let uma_direct_ram = hw
        .free_ram_bytes
        .saturating_sub(UMA_DIRECT_RAM_RESERVE)
        .min(hw.total_ram_bytes.saturating_sub(OS_RAM_RESERVE))
        .max(safe_ram);
    let uma_wddm_gpu_budget = selected_gpu
        .filter(|g| g.is_integrated)
        .map(|g| g.shared_system_memory_bytes.saturating_sub(IGPU_SHARED_RESERVE))
        .unwrap_or(0);

    let (safe_gpu, overflow_ram) = match (backend, selected_gpu) {
        (BackendKind::Cpu, _) | (_, None) => (0u64, safe_ram),
        (_, Some(gpu)) if gpu.is_integrated => {
            let sg = gpu
                .shared_system_memory_bytes
                .saturating_sub(IGPU_SHARED_RESERVE)
                .min(safe_ram);
            (sg, safe_ram.saturating_sub(sg))
        }
        (_, Some(gpu)) => {
            let sg = gpu.dedicated_vram_bytes.saturating_sub(DGPU_VRAM_RESERVE);
            (sg, safe_ram)
        }
    };

    let primary_budget = if backend == BackendKind::Cpu {
        safe_ram
    } else {
        safe_gpu
    };

    let effective_gpu_ceiling = safe_gpu.max(if is_unified_memory {
        uma_wddm_gpu_budget.min(uma_direct_ram)
    } else {
        0
    });
    let ple_path = overrides
        .and_then(|o| o.ple_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let prelim_need = meta.total_file_bytes.saturating_add(COMPUTE_BUFFER_OVERHEAD);
    let auto_lazy_per_layer_embd =
        ple_path.is_some() || (meta.per_layer_embd_bytes > 0 && prelim_need > effective_gpu_ceiling);
    let lazy_mode = overrides
        .and_then(|o| o.lazy_mode.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| auto_lazy_per_layer_embd.then(|| "on".to_string()));
    let lazy_embd_offloaded = (meta.per_layer_embd_bytes > 0 || ple_path.is_some())
        && lazy_mode
            .as_deref()
            .is_some_and(|m| !m.eq_ignore_ascii_case("off") && !m.eq_ignore_ascii_case("none"));
    let effective_model_bytes = if lazy_embd_offloaded {
        meta.resident_model_bytes()
    } else {
        meta.total_file_bytes
    };

    let context_length = overrides
        .and_then(|o| o.context_length)
        .unwrap_or_else(|| {
            choose_default_context(meta, effective_model_bytes, kv_cache_type, primary_budget)
        });

    let kv_bytes = estimate_kv_cache_bytes(meta, context_length, kv_cache_type);
    let fixed_gpu_cost = kv_bytes.saturating_add(COMPUTE_BUFFER_OVERHEAD);
    let full_need = effective_model_bytes.saturating_add(fixed_gpu_cost);

    let PlacementOutcome {
        mut gpu_layers,
        mut n_cpu_moe,
        mut cpu_moe_all,
        estimated_gpu_bytes,
        estimated_ram_bytes,
        experience_rating,
        nvme_stretch_active,
        mut warnings,
    } = compute_layer_placement(&PlacementInputs {
        backend,
        has_selected_gpu: selected_gpu.is_some(),
        is_unified_memory,
        meta,
        fixed_gpu_cost,
        full_need,
        safe_ram,
        safe_gpu,
        overflow_ram,
        uma_direct_ram,
        uma_wddm_gpu_budget,
        total_ram_bytes: hw.total_ram_bytes,
    });

    if let Some(ov) = overrides {
        if let Some(gl) = ov.gpu_layers {
            gpu_layers = gl;
        }
        if let Some(cm) = ov.cpu_moe_all {
            cpu_moe_all = cm;
            if cm {
                n_cpu_moe = None;
            }
        }
        if let Some(ncm) = ov.n_cpu_moe {
            n_cpu_moe = ncm;
            if ncm.is_some() {
                cpu_moe_all = false;
            }
        }
    }

    if let Some(gpu) = selected_gpu {
        let is_intel_igpu = gpu.vendor_id == 0x8086 && gpu.is_integrated;
        let default_wddm_cap = (hw.total_ram_bytes as f64 * 0.55) as u64;
        if is_intel_igpu
            && full_need > safe_gpu
            && full_need <= safe_ram
            && gpu.shared_system_memory_bytes <= default_wddm_cap
        {
            warnings.push(HINT_INTEL_SHARED_MEM_OVERRIDE.to_string());
        }
    }

    let profile = resolve_model_profile(meta);

    let hw_class = classify_hardware(hw, backend);
    let default_batch = default_batch_for_hardware(hw_class);
    let swa_full = meta.sliding_window.is_some_and(|w| w > 0)
        || is_swa_architecture(&meta.architecture);
    let has_cpu_moe = (cpu_moe_all || n_cpu_moe.is_some_and(|n| n > 0)) && !nvme_stretch_active;
    let auto_moe_cache =
        compute_moe_hybrid_cache(hw_class, safe_gpu, estimated_gpu_bytes, has_cpu_moe);
    let (moe_cache_mib, moe_cache_cpu_share) = match overrides.and_then(|o| o.moe_cache_mib) {
        Some(0) => (None, None),
        Some(explicit_mib) => (
            Some(explicit_mib),
            auto_moe_cache.map(|c| c.cpu_share).or(Some(0.0)),
        ),
        None => match auto_moe_cache {
            Some(c) => (Some(c.cache_mib), Some(c.cpu_share)),
            None => (None, None),
        },
    };
    let commit_need = if nvme_stretch_active {
        meta.non_expert_bytes.saturating_add(fixed_gpu_cost)
    } else {
        full_need
    };
    if let Some(commit_warn) = check_commit_guard(hw, commit_need) {
        warnings.push(commit_warn.to_string());
    }
    let (memory_tier_mode, mut tensor_overrides, kv_cache_type_v, mut default_load_mode) =
        plan_moe_tiering_for_uma(
            meta.is_moe,
            is_unified_memory,
            gpu_layers,
            nvme_stretch_active,
            full_need,
            effective_gpu_ceiling,
        );
    if lazy_embd_offloaded {
        if !tensor_overrides
            .iter()
            .any(|o| o.contains("per_layer_token_embd"))
        {
            tensor_overrides.push("per_layer_token_embd=CPU".to_string());
        }
        // `--lazy-mode on` requires file-backed mmap loading rather than `--load-mode none`.
        default_load_mode = Some("mmap".to_string());
    }
    let moe_cache_fit = is_unified_memory
        && meta.is_moe
        && gpu_layers > 0
        && !nvme_stretch_active
        && !cpu_moe_all
        && n_cpu_moe.is_none()
        && moe_cache_mib.is_none();
    let effective_ctv = if let Some(explicit_v) = overrides.and_then(|o| o.kv_cache_type_v) {
        Some(explicit_v)
    } else if overrides.and_then(|o| o.kv_cache_type).is_some() {
        None
    } else if kv_cache_type_v.is_some() {
        kv_cache_type_v
    } else if context_length >= 24_576 && kv_cache_type == KvCacheType::Q8_0 {
        // High-precision asymmetric long-context KV (`-ctk q8_0 -ctv iq4_nl`):
        // cuts V-cache footprint by ~47% vs q8_0 while preserving non-linear needle accuracy.
        Some(KvCacheType::Iq4Nl)
    } else {
        None
    };
    let load_mode = overrides
        .and_then(|o| o.load_mode.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(default_load_mode);
    let mmproj_path = overrides
        .and_then(|o| o.mmproj_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let image_max_tokens = overrides
        .and_then(|o| o.image_max_tokens)
        .filter(|&n| n > 0)
        .or_else(|| {
            mmproj_path
                .as_ref()
                .and_then(|_| default_image_max_tokens_for_hardware(hw_class))
        });
    let chat_template_override = overrides
        .and_then(|o| o.chat_template_override.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let draft_model_path = overrides
        .and_then(|o| o.draft_model_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let (spec_type, spec_draft_n_max, spec_draft_p_min, spec_draft_kv_type) =
        match &draft_model_path {
            Some(path) => {
                let inferred =
                    classify_drafter_method(path, "").unwrap_or(SpeculativeMethod::DraftSimple);
                let method = overrides
                    .and_then(|o| o.spec_type.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| inferred.as_cli_value())
                    .to_string();
                let n_max = overrides
                    .and_then(|o| o.spec_draft_n_max)
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| inferred.default_draft_n_max());
                (
                    Some(method),
                    Some(n_max),
                    Some(0.50),
                    Some(KvCacheType::Q4_0),
                )
            }
            None => (None, None, None, None),
        };
    let batch_size = overrides
        .and_then(|o| o.batch_size)
        .unwrap_or(default_batch.0);
    let ubatch_size = overrides
        .and_then(|o| o.ubatch_size)
        .unwrap_or(default_batch.1);
    let main_gpu_flag = if backend != BackendKind::Cpu && hw.gpus.len() > 1 {
        selected_gpu.map(|g| g.index)
    } else {
        None
    };

    let uses_recurrent_or_swa_checkpoints = swa_full
        || meta
            .kv_attention_layers
            .is_some_and(|kv| kv < meta.block_count);
    // Optional in-RAM prompt cache & recurrent checkpoints must never eat into OS_RAM_RESERVE,
    // so headroom is strictly measured against `safe_ram` rather than `uma_direct_ram`.
    let host_ram_used = if is_unified_memory || backend == BackendKind::Cpu {
        estimated_gpu_bytes.saturating_add(estimated_ram_bytes)
    } else {
        estimated_ram_bytes
    };
    let host_ram_headroom = safe_ram.saturating_sub(host_ram_used);
    let (default_ctx_checkpoints, default_cache_ram_mib) = compute_host_ram_guardrails(
        hw.total_ram_bytes,
        is_unified_memory,
        backend,
        nvme_stretch_active,
        uses_recurrent_or_swa_checkpoints,
        host_ram_headroom,
    );
    let ctx_checkpoints = overrides
        .and_then(|o| o.ctx_checkpoints)
        .or(default_ctx_checkpoints);
    let cache_ram_mib = overrides
        .and_then(|o| o.cache_ram_mib)
        .or(default_cache_ram_mib);

    let mut plan = LaunchPlan {
        backend,
        selected_gpu_index: selected_gpu.map(|g| g.index),
        main_gpu_flag,
        is_unified_memory,
        context_length,
        gpu_layers,
        n_cpu_moe,
        cpu_moe_all,
        flash_attention,
        kv_cache_type,
        threads,
        threads_batch,
        batch_size,
        ubatch_size,
        parallel_slots: 1,
        cache_reuse: 256,
        swa_full,
        mmap: true,
        estimated_kv_cache_bytes: kv_bytes,
        estimated_gpu_bytes,
        estimated_ram_bytes,
        safe_gpu_budget_bytes: safe_gpu,
        safe_ram_budget_bytes: safe_ram,
        os_reserve_bytes: OS_RAM_RESERVE,
        total_system_ram_bytes: hw.total_ram_bytes,
        experience_rating,
        warnings,
        profile,
        fallback_level: 0,
        draft_model_path,
        moe_cache_fit,
        moe_cache_mib,
        moe_cache_cpu_share,
        spec_type,
        spec_draft_n_max,
        spec_draft_p_min,
        spec_draft_kv_type,
        slot_save_path: None,
        memory_tier_mode: Some(memory_tier_mode),
        tensor_overrides,
        kv_cache_type_v: effective_ctv,
        load_mode,
        lazy_mode,
        mmproj_path,
        image_max_tokens,
        chat_template_override,
        no_warmup: memory_tier_mode == crate::MemoryTierMode::NvmeStretchMoE,
        ctx_checkpoints,
        cache_ram_mib,
        ple_path,
        cli_args: Vec::new(),
    };
    plan.cli_args = build_llama_cli_args(&plan, &meta.file_path, "127.0.0.1", DEFAULT_INTERNAL_PORT);
    plan
}

/// Bounds `llama-server`'s hidden host-RAM caches (`--ctx-checkpoints` default 32,
/// `--cache-ram` default 8192 MiB) based on real remaining host RAM headroom so
/// 16–32 GB laptops and UMA iGPUs do not silently page-thrash during multi-turn sessions.
fn compute_host_ram_guardrails(
    total_ram_bytes: u64,
    is_unified_memory: bool,
    backend: BackendKind,
    nvme_stretch_active: bool,
    uses_recurrent_or_swa_checkpoints: bool,
    host_ram_headroom: u64,
) -> (Option<u32>, Option<i32>) {
    let cache_ram_mib = if nvme_stretch_active || host_ram_headroom < GIB {
        Some(0)
    } else if is_unified_memory || backend == BackendKind::Cpu || total_ram_bytes <= 32 * GIB {
        let max_cap_mib = if is_unified_memory { 1024 } else { 2048 };
        let twenty_pct_mib = ((host_ram_headroom / (1024 * 1024)) / 5) as i32;
        Some(twenty_pct_mib.clamp(256, max_cap_mib))
    } else {
        None
    };

    let ctx_checkpoints = if !uses_recurrent_or_swa_checkpoints {
        None
    } else if nvme_stretch_active || host_ram_headroom < 2 * GIB {
        Some(2)
    } else if is_unified_memory || host_ram_headroom < 6 * GIB {
        Some(4)
    } else if total_ram_bytes <= 32 * GIB || host_ram_headroom < 12 * GIB {
        Some(8)
    } else {
        None
    };

    (ctx_checkpoints, cache_ram_mib)
}

fn choose_default_context(
    meta: &GgufMetadata,
    effective_model_bytes: u64,
    kv_type: KvCacheType,
    primary_budget: u64,
) -> u32 {
    let model_max = if meta.context_length > 0 {
        meta.context_length
    } else {
        8192
    };

    let need_16k = effective_model_bytes
        .saturating_add(estimate_kv_cache_bytes(meta, 16384, kv_type))
        .saturating_add(COMPUTE_BUFFER_OVERHEAD);
    if model_max >= 16384 && primary_budget >= (need_16k as f64 * 1.25) as u64 {
        return 16384;
    }

    let need_8k = effective_model_bytes
        .saturating_add(estimate_kv_cache_bytes(meta, 8192, kv_type))
        .saturating_add(COMPUTE_BUFFER_OVERHEAD);
    if model_max >= 8192 && primary_budget >= need_8k {
        return 8192;
    }

    model_max.clamp(512, 4096)
}

#[cfg(test)]
use crate::planner::moe_tier::HINT_NVME_STRETCH_MOE;
#[cfg(test)]
use crate::types::ExperienceRating;

#[cfg(test)]
mod tests;
