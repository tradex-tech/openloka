pub mod kv_cache;
pub mod llama_args;
pub mod moe_tier;
pub mod oom;

pub use llama_args::build_llama_cli_args;

use crate::acceleration::{
    classify_hardware, default_batch_for_hardware, is_swa_architecture,
};
use crate::capabilities::default_image_max_tokens_for_hardware;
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
        image_max_tokens,
        chat_template_override,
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
mod tests;
