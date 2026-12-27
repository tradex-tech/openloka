pub mod kv_cache;
pub mod moe_tier;
pub mod oom;

use crate::acceleration::{
    classify_hardware, default_batch_for_hardware, is_swa_architecture,
};
use crate::planner::kv_cache::estimate_kv_cache_bytes;
use crate::planner::moe_tier::{
    check_commit_guard, compute_moe_hybrid_cache, plan_moe_tiering, HINT_NVME_STRETCH_MOE,
};
use crate::profiles::match_model_profile;
use crate::speculative::{classify_drafter_method, SpeculativeMethod};
use crate::types::{
    BackendKind, ExperienceRating, GgufMetadata, GpuAdapter, HardwareSnapshot, KvCacheType,
    LaunchPlan, PlanOverrides,
};

pub const GIB: u64 = 1024 * 1024 * 1024;
pub const DGPU_VRAM_RESERVE: u64 = (1.2 * GIB as f64) as u64;
pub const IGPU_SHARED_RESERVE: u64 = (1.5 * GIB as f64) as u64;
pub const OS_RAM_RESERVE: u64 = 4 * GIB;
pub const COMPUTE_BUFFER_OVERHEAD: u64 = 512 * 1024 * 1024;

pub const DEFAULT_INTERNAL_PORT: u16 = 11436;
pub const HINT_INTEL_SHARED_MEM_OVERRIDE: &str = "HINT_INTEL_SHARED_MEM_OVERRIDE";
pub const WARN_LOW_MEMORY: &str = "WARN_LOW_MEMORY";

/// Builds the full `llama-server` CLI argument list for a launch plan.
pub fn build_llama_cli_args(
    plan: &LaunchPlan,
    model_path: &str,
    bind_host: &str,
    bind_port: u16,
) -> Vec<String> {
    let mut args = vec![
        "-m".to_string(),
        model_path.to_string(),
        "--host".to_string(),
        bind_host.to_string(),
        "--port".to_string(),
        bind_port.to_string(),
        "-c".to_string(),
        plan.context_length.to_string(),
        "-ngl".to_string(),
        plan.gpu_layers.to_string(),
    ];

    if plan.flash_attention {
        args.push("-fa".to_string());
        args.push("on".to_string());
    } else {
        args.push("-fa".to_string());
        args.push("off".to_string());
    }

    args.push("-ctk".to_string());
    args.push(plan.kv_cache_type.as_cli_value().to_string());
    let ctv = plan.kv_cache_type_v.unwrap_or(plan.kv_cache_type);
    args.push("-ctv".to_string());
    args.push(ctv.as_cli_value().to_string());

    args.push("-t".to_string());
    args.push(plan.threads.to_string());
    if plan.threads_batch > 0 {
        args.push("-tb".to_string());
        args.push(plan.threads_batch.to_string());
    }
    if let Some(gpu_idx) = plan.main_gpu_flag {
        if plan.gpu_layers > 0 {
            args.push("--main-gpu".to_string());
            args.push(gpu_idx.to_string());
        }
    }
    args.push("-b".to_string());
    args.push(plan.batch_size.to_string());
    args.push("-ub".to_string());
    args.push(plan.ubatch_size.to_string());
    args.push("-np".to_string());
    args.push(plan.parallel_slots.to_string());

    if plan.cache_reuse > 0 {
        args.push("--cache-reuse".to_string());
        args.push(plan.cache_reuse.to_string());
    }
    if plan.swa_full {
        args.push("--swa-full".to_string());
    }
    if let Some(slot_dir) = plan
        .slot_save_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--slot-save-path".to_string());
        args.push(slot_dir.to_string());
    }
    if let Some(lm) = plan
        .load_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--load-mode".to_string());
        args.push(lm.to_string());
    }
    if let Some(mmproj) = plan
        .mmproj_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--mmproj".to_string());
        args.push(mmproj.to_string());
    }
    // Modern llama.cpp (b13638+) uses `--load-mode auto` (mmap by default) and removed `--mmap`.
    let _ = plan.mmap;
    args.push("--no-webui".to_string());
    args.push("--metrics".to_string());

    if plan.cpu_moe_all {
        args.push("--cpu-moe".to_string());
    } else if let Some(n) = plan.n_cpu_moe {
        if n > 0 {
            args.push("--n-cpu-moe".to_string());
            args.push(n.to_string());
        }
    }

    for ot in &plan.tensor_overrides {
        let trimmed = ot.trim();
        if !trimmed.is_empty() {
            args.push("-ot".to_string());
            args.push(trimmed.to_string());
        }
    }

    if let Some(cache_mib) = plan.moe_cache_mib {
        if cache_mib > 0 {
            args.push("--moe-cache-mib".to_string());
            args.push(cache_mib.to_string());
            if let Some(share) = plan.moe_cache_cpu_share {
                args.push("--moe-cache-cpu-share".to_string());
                args.push(format!("{:.2}", share.clamp(0.0, 1.0)));
            }
        }
    }

    if let Some(draft_path) = plan
        .draft_model_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let spec_type = plan
            .spec_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("draft-simple");
        args.push("--spec-type".to_string());
        args.push(spec_type.to_string());
        args.push("-md".to_string());
        args.push(draft_path.to_string());
        if let Some(n_max) = plan.spec_draft_n_max {
            if n_max > 0 {
                args.push("--spec-draft-n-max".to_string());
                args.push(n_max.to_string());
            }
        }
        if let Some(p_min) = plan.spec_draft_p_min {
            args.push("--spec-draft-p-min".to_string());
            args.push(format!("{:.2}", p_min.clamp(0.0, 1.0)));
        }
        args.push("-ngld".to_string());
        args.push(if plan.gpu_layers > 0 { "all" } else { "0" }.to_string());
    }

    args
}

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

    let context_length = overrides
        .and_then(|o| o.context_length)
        .unwrap_or_else(|| choose_default_context(meta, kv_cache_type, primary_budget));

    let kv_bytes = estimate_kv_cache_bytes(meta, context_length, kv_cache_type);
    let fixed_gpu_cost = kv_bytes.saturating_add(COMPUTE_BUFFER_OVERHEAD);
    let full_need = meta.total_file_bytes.saturating_add(fixed_gpu_cost);

    let mut warnings = Vec::new();
    let mut gpu_layers: u32;
    let mut n_cpu_moe: Option<u32> = None;
    let mut cpu_moe_all = false;
    let mut estimated_gpu_bytes: u64;
    let mut estimated_ram_bytes: u64;
    let reclaimable_ram = hw
        .total_ram_bytes
        .saturating_sub(5 * GIB)
        .max(safe_ram);
    let moe_nvme_ceiling = (hw.total_ram_bytes as f64 * 2.5) as u64;
    let experience_rating: ExperienceRating;
    let mut nvme_stretch_active = false;

    if backend == BackendKind::Cpu || selected_gpu.is_none() {
        gpu_layers = 0;
        estimated_gpu_bytes = 0;
        estimated_ram_bytes = full_need;
        if full_need <= safe_ram {
            experience_rating = ExperienceRating::UsableSlow;
        } else if meta.is_moe
            && meta.non_expert_bytes.saturating_add(fixed_gpu_cost) <= reclaimable_ram
            && full_need <= moe_nvme_ceiling
        {
            nvme_stretch_active = true;
            experience_rating = ExperienceRating::NvmeStretch;
            warnings.push(HINT_NVME_STRETCH_MOE.to_string());
        } else {
            experience_rating = ExperienceRating::NotRecommended;
            warnings.push(WARN_LOW_MEMORY.to_string());
        }
    } else if meta.is_moe {
        if full_need <= safe_gpu {
            gpu_layers = 999;
            n_cpu_moe = None;
            estimated_gpu_bytes = full_need;
            estimated_ram_bytes = 0;
            experience_rating = ExperienceRating::Fast;
        } else {
            let base_gpu = meta.non_expert_bytes.saturating_add(fixed_gpu_cost);
            if base_gpu <= safe_gpu && meta.block_count > 0 {
                let per_layer_exp = meta.per_layer_expert_bytes.max(1);
                let avail_for_experts = safe_gpu.saturating_sub(base_gpu);
                let gpu_expert_layers =
                    (avail_for_experts / per_layer_exp).min(meta.block_count as u64) as u32;
                let cpu_expert_layers = meta.block_count.saturating_sub(gpu_expert_layers);

                gpu_layers = 999;
                n_cpu_moe = Some(cpu_expert_layers);

                let ram_experts =
                    (cpu_expert_layers as u64).saturating_mul(meta.per_layer_expert_bytes);
                let gpu_experts = meta.expert_bytes_total.saturating_sub(ram_experts);
                estimated_gpu_bytes = base_gpu.saturating_add(gpu_experts);
                estimated_ram_bytes = ram_experts;

                let fits = if is_unified_memory {
                    estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= safe_ram
                } else {
                    estimated_ram_bytes <= overflow_ram
                };

                if fits {
                    experience_rating = if cpu_expert_layers <= meta.block_count / 2 {
                        ExperienceRating::Smooth
                    } else {
                        ExperienceRating::UsableSlow
                    };
                } else if base_gpu <= reclaimable_ram && full_need <= moe_nvme_ceiling {
                    // Sparse MoE exceeds physical RAM: unlock NVMe three-tier streaming!
                    // Empirical verification: `--cpu-moe` + `--load-mode mmap` keeps experts
                    // file-backed (avoiding Windows Commit Limit exhaustion) and beats `-ot`
                    // in load time, prefill, and decode throughput across architectures.
                    nvme_stretch_active = true;
                    n_cpu_moe = None;
                    cpu_moe_all = true;
                    estimated_gpu_bytes = base_gpu.min(safe_gpu);
                    estimated_ram_bytes = meta.expert_bytes_total.min(reclaimable_ram.saturating_sub(estimated_gpu_bytes));
                    experience_rating = ExperienceRating::NvmeStretch;
                    warnings.push(HINT_NVME_STRETCH_MOE.to_string());
                } else {
                    experience_rating = ExperienceRating::NotRecommended;
                    warnings.push(WARN_LOW_MEMORY.to_string());
                }
            } else {
                // base_gpu exceeds safe_gpu: push all routed experts to CPU and offload partial layers
                cpu_moe_all = true;
                n_cpu_moe = None;
                let non_exp_fixed = meta
                    .embedding_and_output_bytes
                    .saturating_add(fixed_gpu_cost);
                let layers_by_budget = if safe_gpu > non_exp_fixed && meta.block_count > 0 {
                    let non_exp_per_layer = meta
                        .non_expert_bytes
                        .saturating_sub(meta.embedding_and_output_bytes)
                        / (meta.block_count as u64);
                    let denom = non_exp_per_layer.max(1);
                    ((safe_gpu - non_exp_fixed) / denom).min(meta.block_count as u64) as u32
                } else {
                    0
                };
                gpu_layers = layers_by_budget;

                let gpu_non_exp = if meta.block_count > 0 {
                    meta.embedding_and_output_bytes
                        .saturating_add(
                            (gpu_layers as u64).saturating_mul(
                                meta.non_expert_bytes
                                    .saturating_sub(meta.embedding_and_output_bytes)
                                    / (meta.block_count as u64),
                            ),
                        )
                        .min(meta.non_expert_bytes)
                } else {
                    0
                };
                estimated_gpu_bytes = gpu_non_exp
                    .saturating_add(fixed_gpu_cost)
                    .min(safe_gpu);
                estimated_ram_bytes = full_need.saturating_sub(estimated_gpu_bytes);

                let fits = if is_unified_memory {
                    estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= safe_ram
                } else {
                    estimated_ram_bytes <= overflow_ram
                };
                if fits {
                    experience_rating = ExperienceRating::UsableSlow;
                } else if meta.non_expert_bytes.saturating_add(fixed_gpu_cost) <= reclaimable_ram
                    && full_need <= moe_nvme_ceiling
                {
                    nvme_stretch_active = true;
                    n_cpu_moe = None;
                    cpu_moe_all = true;
                    experience_rating = ExperienceRating::NvmeStretch;
                    warnings.push(HINT_NVME_STRETCH_MOE.to_string());
                } else {
                    experience_rating = ExperienceRating::NotRecommended;
                    warnings.push(WARN_LOW_MEMORY.to_string());
                }
            }
        }
    } else {
        // Dense model
        if full_need <= safe_gpu {
            gpu_layers = 999;
            estimated_gpu_bytes = full_need;
            estimated_ram_bytes = 0;
            experience_rating = ExperienceRating::Fast;
        } else {
            let fixed_dense = meta
                .embedding_and_output_bytes
                .saturating_add(fixed_gpu_cost);
            let per_layer = meta.per_layer_total_bytes.max(1);
            let layers = if safe_gpu > fixed_dense && meta.block_count > 0 {
                ((safe_gpu - fixed_dense) / per_layer).min(meta.block_count as u64) as u32
            } else {
                0
            };
            gpu_layers = layers;
            let gpu_weights = meta
                .embedding_and_output_bytes
                .saturating_add((layers as u64).saturating_mul(meta.per_layer_total_bytes))
                .min(meta.total_file_bytes);
            estimated_gpu_bytes = if layers > 0 {
                gpu_weights.saturating_add(fixed_gpu_cost).min(safe_gpu)
            } else {
                0
            };
            estimated_ram_bytes = if layers > 0 {
                meta.total_file_bytes.saturating_sub(gpu_weights)
            } else {
                full_need
            };

            let fits = if is_unified_memory {
                estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= safe_ram
            } else {
                estimated_ram_bytes <= overflow_ram
            };

            if fits {
                let ratio = if meta.block_count > 0 {
                    layers as f64 / meta.block_count as f64
                } else {
                    0.0
                };
                experience_rating = if ratio >= 0.7 {
                    ExperienceRating::Smooth
                } else {
                    ExperienceRating::UsableSlow
                };
            } else {
                experience_rating = ExperienceRating::NotRecommended;
                warnings.push(WARN_LOW_MEMORY.to_string());
            }
        }
    }

    // Apply explicit user overrides for layer placement.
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

    // Intel Arc shared memory override hint (§3.5.4)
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

    let profile_name = meta.general_name.as_deref().unwrap_or(&meta.file_path);
    let profile = match_model_profile(&meta.architecture, profile_name);

    let hw_class = classify_hardware(hw, backend);
    let default_batch = default_batch_for_hardware(hw_class);
    let swa_full = is_swa_architecture(&meta.architecture);
    let has_cpu_moe = (cpu_moe_all || n_cpu_moe.is_some_and(|n| n > 0)) && !nvme_stretch_active;
    let auto_moe_cache = compute_moe_hybrid_cache(hw_class, safe_gpu, estimated_gpu_bytes, has_cpu_moe);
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
    let (memory_tier_mode, tensor_overrides, kv_cache_type_v, default_load_mode) =
        plan_moe_tiering(meta.is_moe, full_need, safe_gpu, safe_ram);
    let effective_ctv = if overrides.and_then(|o| o.kv_cache_type).is_some() {
        None
    } else {
        kv_cache_type_v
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
    let draft_model_path = overrides
        .and_then(|o| o.draft_model_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let (spec_type, spec_draft_n_max, spec_draft_p_min) = match &draft_model_path {
        Some(path) => {
            let inferred = classify_drafter_method(path, "").unwrap_or(SpeculativeMethod::DraftSimple);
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
            (Some(method), Some(n_max), Some(0.50))
        }
        None => (None, None, None),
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
        moe_cache_mib,
        moe_cache_cpu_share,
        spec_type,
        spec_draft_n_max,
        spec_draft_p_min,
        slot_save_path: None,
        memory_tier_mode: Some(memory_tier_mode),
        tensor_overrides,
        kv_cache_type_v: effective_ctv,
        load_mode,
        mmproj_path,
        cli_args: Vec::new(),
    };
    plan.cli_args = build_llama_cli_args(&plan, &meta.file_path, "127.0.0.1", DEFAULT_INTERNAL_PORT);
    plan
}

fn choose_default_context(meta: &GgufMetadata, kv_type: KvCacheType, primary_budget: u64) -> u32 {
    let model_max = if meta.context_length > 0 {
        meta.context_length
    } else {
        8192
    };

    let need_16k = meta
        .total_file_bytes
        .saturating_add(estimate_kv_cache_bytes(meta, 16384, kv_type))
        .saturating_add(COMPUTE_BUFFER_OVERHEAD);
    if model_max >= 16384 && primary_budget >= (need_16k as f64 * 1.25) as u64 {
        return 16384;
    }

    let need_8k = meta
        .total_file_bytes
        .saturating_add(estimate_kv_cache_bytes(meta, 8192, kv_type))
        .saturating_add(COMPUTE_BUFFER_OVERHEAD);
    if model_max >= 8192 && primary_budget >= need_8k {
        return 8192;
    }

    model_max.clamp(512, 4096)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::oom::{classify_oom, downgrade_plan};
    use crate::profiles::{match_model_profile, strip_history_thinking};
    use crate::quant::classify_quant_tier;
    use crate::types::QuantQualityTier;

    fn hw_ultra9_arc(free_ram_gb: u64) -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 185H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 22,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: free_ram_gb * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) Graphics".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D55,
                dedicated_vram_bytes: 512 * 1024 * 1024,
                shared_system_memory_bytes: 16 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn hw_rtx_4060_laptop() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Core i7-13700H".to_string(),
            physical_cores: 14,
            p_core_count: 6,
            logical_cores: 20,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 12 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4060 Laptop GPU".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x28A0,
                dedicated_vram_bytes: 8 * GIB,
                shared_system_memory_bytes: 8 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn hw_rtx_4090() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "AMD Ryzen 9 7950X".to_string(),
            physical_cores: 16,
            p_core_count: 8,
            logical_cores: 32,
            total_ram_bytes: 64 * GIB,
            free_ram_bytes: 48 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4090".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x2684,
                dedicated_vram_bytes: 24 * GIB,
                shared_system_memory_bytes: 32 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn hw_cpu_only() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Generic 8-Core CPU".to_string(),
            physical_cores: 8,
            p_core_count: 8,
            logical_cores: 16,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 11 * GIB,
            gpus: Vec::new(),
            selected_gpu_index: None,
            available_backends: vec![BackendKind::Cpu],
            recommended_backend: BackendKind::Cpu,
            captured_at_ms: 0,
            commit_total_bytes: None,
            commit_available_bytes: None,
        }
    }

    fn meta_dense(size_bytes: u64, blocks: u32) -> GgufMetadata {
        let emb = 400_000_000u64;
        GgufMetadata {
            file_path: "qwen-dense.gguf".to_string(),
            general_name: Some("Qwen3-Dense".to_string()),
            architecture: "qwen3".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 300,
            metadata_kv_count: 25,
            block_count: blocks,
            context_length: 32768,
            embedding_length: 4096,
            head_count: Some(32),
            head_count_kv: Some(8),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: None,
            expert_used_count: None,
            is_moe: false,
            total_file_bytes: size_bytes,
            shard_count: 1,
            non_expert_bytes: size_bytes,
            expert_bytes_total: 0,
            embedding_and_output_bytes: emb,
            per_layer_expert_bytes: 0,
            per_layer_total_bytes: size_bytes.saturating_sub(emb) / blocks as u64,
            tokenizer_model: None,
            vocab_size: None,
        }
    }

    fn meta_moe_30b() -> GgufMetadata {
        let total = 17_500_000_000u64; // 17.5 GB (~16.30 GiB)
        let expert = 15_000_000_000u64; // ~15 GB
        let blocks = 48u32;
        GgufMetadata {
            file_path: "Qwen3-30B-A3B-Q4_K_M.gguf".to_string(),
            general_name: Some("Qwen3-30B-A3B".to_string()),
            architecture: "qwen3moe".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 500,
            metadata_kv_count: 30,
            block_count: blocks,
            context_length: 32768,
            embedding_length: 2048,
            head_count: Some(32),
            head_count_kv: Some(4),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: Some(128),
            expert_used_count: Some(8),
            is_moe: true,
            total_file_bytes: total,
            shard_count: 1,
            non_expert_bytes: total - expert,
            expert_bytes_total: expert,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: expert / blocks as u64,
            per_layer_total_bytes: (total - 500_000_000) / blocks as u64,
            tokenizer_model: None,
            vocab_size: None,
        }
    }

    // T1: Ultra 9 + Intel Arc + Qwen 8B Dense (~5.0 GB)
    #[test]
    fn t1_intel_arc_qwen_8b_dense_fast() {
        let plan = compute_launch_plan(&hw_ultra9_arc(22), &meta_dense(5_000_000_000, 36), None);
        assert_eq!(plan.backend, BackendKind::Vulkan);
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.threads, 6);
        assert_eq!(plan.threads_batch, 16);
        assert_eq!(plan.batch_size, 1024);
        assert_eq!(plan.ubatch_size, 256);
        assert_eq!(plan.main_gpu_flag, None);
        assert_eq!(plan.experience_rating, ExperienceRating::Fast);
        assert!(plan.cli_args.windows(2).any(|w| w == ["-fa", "on"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctk", "q8_0"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctv", "q8_0"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-tb", "16"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-b", "1024"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ub", "256"]));
        assert!(!plan.cli_args.contains(&"--main-gpu".to_string()));
        assert!(plan.cli_args.windows(2).any(|w| w == ["--cache-reuse", "256"]));
    }

    #[test]
    fn multi_gpu_emits_main_gpu_flag() {
        let mut hw = hw_rtx_4060_laptop();
        hw.gpus.push(GpuAdapter {
            index: 1,
            name: "Intel UHD Graphics".to_string(),
            vendor_id: 0x8086,
            device_id: 0xA7A0,
            dedicated_vram_bytes: 128 * 1024 * 1024,
            shared_system_memory_bytes: 8 * GIB,
            is_integrated: true,
            is_software_adapter: false,
        });
        let plan = compute_launch_plan(&hw, &meta_dense(5_000_000_000, 36), None);
        assert_eq!(plan.main_gpu_flag, Some(0));
        assert!(plan.cli_args.windows(2).any(|w| w == ["--main-gpu", "0"]));
    }

    // T2: Ultra 9 + Intel Arc + Qwen 14B Dense (~9.0 GB)
    #[test]
    fn t2_intel_arc_qwen_14b_dense_fast() {
        let plan = compute_launch_plan(&hw_ultra9_arc(22), &meta_dense(9_000_000_000, 48), None);
        assert_eq!(plan.backend, BackendKind::Vulkan);
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.threads, 6);
        assert_eq!(plan.experience_rating, ExperienceRating::Fast);
    }

    // T3: Ultra 9 + Intel Arc (22GB free) + Qwen 30B-A3B MoE (~17.5 GB)
    #[test]
    fn t3_intel_arc_qwen_30b_moe_hybrid() {
        let plan = compute_launch_plan(&hw_ultra9_arc(22), &meta_moe_30b(), None);
        assert_eq!(plan.backend, BackendKind::Vulkan);
        assert_eq!(plan.gpu_layers, 999);
        assert!(plan.n_cpu_moe.unwrap_or(0) > 0);
        assert!(
            plan.warnings
                .contains(&HINT_INTEL_SHARED_MEM_OVERRIDE.to_string()),
            "expected HINT_INTEL_SHARED_MEM_OVERRIDE, got {:?}",
            plan.warnings
        );
        assert!(
            plan.estimated_gpu_bytes + plan.estimated_ram_bytes <= 18 * GIB,
            "unified memory invariant violated: gpu={} ram={} safe_ram={}",
            plan.estimated_gpu_bytes,
            plan.estimated_ram_bytes,
            plan.safe_ram_budget_bytes
        );
        assert!(matches!(
            plan.experience_rating,
            ExperienceRating::Smooth | ExperienceRating::UsableSlow
        ));
    }

    // T4: Ultra 9 + Intel Arc (10GB free) + Qwen 30B-A3B MoE (~17.5 GB)
    // Sparse MoE now upgrades to NvmeStretch (GPU + RAM + NVMe paging via mmap + --cpu-moe),
    // while Dense 70B on the same hardware stays strictly NotRecommended.
    #[test]
    fn t4_intel_arc_low_ram_not_recommended() {
        let moe_plan = compute_launch_plan(&hw_ultra9_arc(10), &meta_moe_30b(), None);
        assert_eq!(moe_plan.backend, BackendKind::Vulkan);
        assert_eq!(moe_plan.experience_rating, ExperienceRating::NvmeStretch);
        assert_eq!(
            moe_plan.memory_tier_mode,
            Some(crate::planner::moe_tier::MemoryTierMode::NvmeStretchMoE)
        );
        assert!(moe_plan.warnings.contains(&HINT_NVME_STRETCH_MOE.to_string()));
        assert!(moe_plan.cpu_moe_all);
        assert!(moe_plan.cli_args.contains(&"--cpu-moe".to_string()));
        assert!(!moe_plan.cli_args.contains(&"-ot".to_string()));
        assert!(moe_plan.cli_args.windows(2).any(|w| w == ["--load-mode", "mmap"]));

        let dense_70b_plan =
            compute_launch_plan(&hw_ultra9_arc(10), &meta_dense(42_000_000_000, 80), None);
        assert_eq!(dense_70b_plan.experience_rating, ExperienceRating::NotRecommended);
        assert!(dense_70b_plan.warnings.contains(&WARN_LOW_MEMORY.to_string()));
    }

    // T5: RTX 4060 Laptop (8GB VRAM / 12GB free RAM, 16GB total RAM) + Qwen 30B-A3B MoE
    // Upgrades to NvmeStretchMoE using `--cpu-moe` + `--load-mode mmap` (skipping --moe-cache-mib).
    #[test]
    fn t5_rtx_4060_laptop_moe_hybrid() {
        let plan = compute_launch_plan(&hw_rtx_4060_laptop(), &meta_moe_30b(), None);
        assert_eq!(plan.backend, BackendKind::Cuda);
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.n_cpu_moe, None);
        assert!(plan.cpu_moe_all);
        assert_eq!(plan.moe_cache_mib, None);
        assert_eq!(plan.experience_rating, ExperienceRating::NvmeStretch);
        assert_eq!(
            plan.memory_tier_mode,
            Some(crate::planner::moe_tier::MemoryTierMode::NvmeStretchMoE)
        );
        assert!(plan.cli_args.contains(&"--cpu-moe".to_string()));
        assert!(!plan.cli_args.contains(&"-ot".to_string()));
        assert!(plan.cli_args.windows(2).any(|w| w == ["--load-mode", "mmap"]));
        assert_eq!(plan.threads, 6);
        assert_eq!(plan.batch_size, 1024);
        assert_eq!(plan.ubatch_size, 256);
    }

    // T6: RTX 4090 (24GB VRAM / 48GB free RAM) + Qwen 30B-A3B MoE
    #[test]
    fn t6_rtx_4090_moe_full_gpu_fast() {
        let plan = compute_launch_plan(&hw_rtx_4090(), &meta_moe_30b(), None);
        assert_eq!(plan.backend, BackendKind::Cuda);
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.n_cpu_moe, None);
        assert_eq!(plan.experience_rating, ExperienceRating::Fast);
    }

    // T7: CPU-only (16GB RAM / 11GB free / 8 physical cores) + Qwen 8B Dense
    #[test]
    fn t7_cpu_only_usable_slow() {
        let plan = compute_launch_plan(&hw_cpu_only(), &meta_dense(5_000_000_000, 36), None);
        assert_eq!(plan.backend, BackendKind::Cpu);
        assert_eq!(plan.gpu_layers, 0);
        assert_eq!(plan.threads, 8);
        assert_eq!(plan.threads_batch, 8);
        assert_eq!(plan.batch_size, 512);
        assert_eq!(plan.ubatch_size, 128);
        assert_eq!(plan.experience_rating, ExperienceRating::UsableSlow);
    }

    // T8: OOM state machine (Level 0 -> 1 -> 2 -> None)
    #[test]
    fn t8_oom_classifier_and_downgrade_state_machine() {
        assert!(classify_oom("ggml_vulkan: vk::OutOfDeviceMemoryError"));
        assert!(classify_oom("CUDA out of memory while allocating buffer"));
        assert!(classify_oom("errorallocating tensor"));
        assert!(classify_oom("unable to allocate backend buffer"));
        assert!(!classify_oom("file not found: model.gguf"));

        let meta = meta_moe_30b();
        let l0 = compute_launch_plan(&hw_ultra9_arc(22), &meta, None);
        assert_eq!(l0.fallback_level, 0);
        let l0_n_cpu_moe = l0.n_cpu_moe.unwrap_or(0);

        let l1 = downgrade_plan(&l0, &meta).expect("level 0 -> 1");
        assert_eq!(l1.fallback_level, 1);
        assert_eq!(l1.n_cpu_moe, Some((l0_n_cpu_moe + 4).min(meta.block_count)));

        let l2 = downgrade_plan(&l1, &meta).expect("level 1 -> 2");
        assert_eq!(l2.fallback_level, 2);
        assert_eq!(l2.context_length, 4096);
        assert_eq!(l2.kv_cache_type, KvCacheType::Q4_0);
        assert!(l2.cpu_moe_all);
        assert!(l2.cli_args.contains(&"--cpu-moe".to_string()));

        assert!(downgrade_plan(&l2, &meta).is_none());

        // Dense downgrade check
        let dense_meta = meta_dense(9_000_000_000, 48);
        let d0 = compute_launch_plan(&hw_ultra9_arc(22), &dense_meta, None);
        let d1 = downgrade_plan(&d0, &dense_meta).expect("dense 0 -> 1");
        assert_eq!(d1.gpu_layers, 44);
        let d2 = downgrade_plan(&d1, &dense_meta).expect("dense 1 -> 2");
        assert_eq!(d2.gpu_layers, 22);
        assert!(downgrade_plan(&d2, &dense_meta).is_none());
    }

    // T9: ModelProfile matching, <think> stripping, and Quant quality tiering
    #[test]
    fn t9_profiles_thinking_strip_and_quant_tiers() {
        let qwen3_t = match_model_profile("qwen3", "Qwen3-8B-Thinking-Q4_K_M.gguf");
        assert_eq!(qwen3_t.profile_id, "qwen3-thinking");
        assert_eq!(qwen3_t.temperature, 0.6);
        assert_eq!(qwen3_t.top_p, 0.95);
        assert_eq!(qwen3_t.top_k, 20);
        assert!(qwen3_t.strip_history_thinking);

        let qwen_gen = match_model_profile("qwen2", "Qwen2.5-7B-Instruct-Q4_K_M.gguf");
        assert_eq!(qwen_gen.profile_id, "qwen-general");
        assert_eq!(qwen_gen.temperature, 0.7);
        assert_eq!(qwen_gen.top_p, 0.8);
        assert_eq!(qwen_gen.repeat_penalty, 1.05);

        let r1 = match_model_profile("qwen2", "DeepSeek-R1-Distill-Qwen-7B-Q4_K_M.gguf");
        assert_eq!(r1.profile_id, "deepseek-r1");
        assert_eq!(r1.top_k, 0);
        assert!(r1.strip_history_thinking);

        let gemma = match_model_profile("gemma3", "gemma-3-12b-it-Q4_K_M.gguf");
        assert_eq!(gemma.profile_id, "gemma");
        assert_eq!(gemma.temperature, 1.0);
        assert_eq!(gemma.top_k, 64);
        assert!(!gemma.strip_history_thinking);

        let llama = match_model_profile("llama", "Llama-3.1-8B-Instruct.gguf");
        assert_eq!(llama.profile_id, "llama");
        assert_eq!(llama.min_p, 0.05);
        assert!(!llama.strip_history_thinking);

        let fallback = match_model_profile("mistral", "unknown-model.gguf");
        assert_eq!(fallback.profile_id, "default");

        assert_eq!(
            strip_history_thinking("<think>reasoning</think>\n\nFinal answer."),
            "Final answer."
        );
        // Empty after strip -> keep original
        let only_think = "<think>only thought</think>";
        assert_eq!(strip_history_thinking(only_think), only_think);

        assert_eq!(classify_quant_tier("model-Q8_0.gguf"), QuantQualityTier::Lossless);
        assert_eq!(classify_quant_tier("model-BF16.gguf"), QuantQualityTier::Lossless);
        assert_eq!(
            classify_quant_tier("Qwen3-30B-A3B-UD-Q4_K_M.gguf"),
            QuantQualityTier::DynamicImatrix
        );
        assert_eq!(
            classify_quant_tier("model-IQ4_XS.gguf"),
            QuantQualityTier::DynamicImatrix
        );
        assert_eq!(
            classify_quant_tier("model-Q4_K_M.gguf"),
            QuantQualityTier::BalancedRecommended
        );
        assert_eq!(
            classify_quant_tier("model-Q2_K.gguf"),
            QuantQualityTier::DegradedWarning
        );
        assert_eq!(
            classify_quant_tier("model-IQ1_M.gguf"),
            QuantQualityTier::DegradedWarning
        );
    }

    #[test]
    fn t11_intel_arc_80b_moe_nvme_stretch() {
        let mut meta = meta_moe_30b();
        meta.file_path = "Qwen3-Next-80B-A3B-Instruct-Q3_K_M.gguf".to_string();
        meta.general_name = Some("Qwen3-Next-80B-A3B".to_string());
        meta.total_file_bytes = 35_670_000_000;
        meta.non_expert_bytes = 4_000_000_000;
        meta.expert_bytes_total = 31_670_000_000;
        meta.per_layer_expert_bytes = 31_670_000_000 / 48;
        meta.per_layer_total_bytes = 35_170_000_000 / 48;

        let plan = compute_launch_plan(&hw_ultra9_arc(22), &meta, None);
        assert_eq!(plan.experience_rating, ExperienceRating::NvmeStretch);
        assert_eq!(
            plan.memory_tier_mode,
            Some(crate::planner::moe_tier::MemoryTierMode::NvmeStretchMoE)
        );
        assert!(plan.warnings.contains(&HINT_NVME_STRETCH_MOE.to_string()));
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.n_cpu_moe, None);
        assert!(plan.cpu_moe_all);
        assert!(plan.cli_args.contains(&"--cpu-moe".to_string()));
        assert!(!plan.cli_args.contains(&"-ot".to_string()));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctk", "q8_0"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctv", "q4_0"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["--load-mode", "mmap"]));
    }
}
