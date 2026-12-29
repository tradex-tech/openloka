use crate::planner::moe_tier::HINT_NVME_STRETCH_MOE;
use crate::planner::{GIB, WARN_LOW_MEMORY};
use crate::types::{BackendKind, ExperienceRating, GgufMetadata};

pub(super) struct PlacementInputs<'a> {
    pub backend: BackendKind,
    pub has_selected_gpu: bool,
    pub is_unified_memory: bool,
    pub meta: &'a GgufMetadata,
    pub fixed_gpu_cost: u64,
    pub full_need: u64,
    pub safe_ram: u64,
    pub safe_gpu: u64,
    pub overflow_ram: u64,
    pub uma_direct_ram: u64,
    pub uma_wddm_gpu_budget: u64,
    pub total_ram_bytes: u64,
}

pub(super) struct PlacementOutcome {
    pub gpu_layers: u32,
    pub n_cpu_moe: Option<u32>,
    pub cpu_moe_all: bool,
    pub estimated_gpu_bytes: u64,
    pub estimated_ram_bytes: u64,
    pub experience_rating: ExperienceRating,
    pub nvme_stretch_active: bool,
    pub warnings: Vec<String>,
}

pub(super) fn compute_layer_placement(inp: &PlacementInputs<'_>) -> PlacementOutcome {
    let meta = inp.meta;
    let mut warnings = Vec::new();
    let gpu_layers: u32;
    let mut n_cpu_moe: Option<u32> = None;
    let mut cpu_moe_all = false;
    let mut estimated_gpu_bytes: u64;
    let mut estimated_ram_bytes: u64;
    let reclaimable_ram = inp
        .total_ram_bytes
        .saturating_sub(5 * GIB)
        .max(inp.safe_ram);
    let moe_nvme_ceiling = (inp.total_ram_bytes as f64 * 2.5) as u64;
    let experience_rating: ExperienceRating;
    let mut nvme_stretch_active = false;

    if inp.backend == BackendKind::Cpu || !inp.has_selected_gpu {
        gpu_layers = 0;
        estimated_gpu_bytes = 0;
        estimated_ram_bytes = inp.full_need;
        if inp.full_need <= inp.safe_ram {
            experience_rating = ExperienceRating::UsableSlow;
        } else if meta.is_moe
            && meta.non_expert_bytes.saturating_add(inp.fixed_gpu_cost) <= reclaimable_ram
            && inp.full_need <= moe_nvme_ceiling
        {
            nvme_stretch_active = true;
            experience_rating = ExperienceRating::NvmeStretch;
            warnings.push(HINT_NVME_STRETCH_MOE.to_string());
        } else {
            experience_rating = ExperienceRating::NotRecommended;
            warnings.push(WARN_LOW_MEMORY.to_string());
        }
    } else if meta.is_moe {
        let uma_full_gpu_direct = inp.is_unified_memory
            && inp.full_need <= inp.uma_wddm_gpu_budget
            && inp.full_need <= inp.uma_direct_ram;
        if inp.full_need <= inp.safe_gpu || uma_full_gpu_direct {
            gpu_layers = 999;
            n_cpu_moe = None;
            estimated_gpu_bytes = inp.full_need;
            estimated_ram_bytes = 0;
            experience_rating = if inp.full_need <= inp.safe_gpu {
                ExperienceRating::Fast
            } else {
                ExperienceRating::Smooth
            };
        } else {
            let effective_uma_gpu = if inp.is_unified_memory {
                inp.uma_wddm_gpu_budget
                    .min(inp.uma_direct_ram)
                    .max(inp.safe_gpu)
            } else {
                inp.safe_gpu
            };
            let base_gpu = meta.non_expert_bytes.saturating_add(inp.fixed_gpu_cost);
            if base_gpu <= effective_uma_gpu && meta.block_count > 0 {
                let per_layer_exp = meta.per_layer_expert_bytes.max(1);
                let avail_for_experts = effective_uma_gpu.saturating_sub(base_gpu);
                let gpu_expert_layers =
                    (avail_for_experts / per_layer_exp).min(meta.block_count as u64) as u32;
                let cpu_expert_layers = meta.block_count.saturating_sub(gpu_expert_layers);

                gpu_layers = 999;
                n_cpu_moe = (cpu_expert_layers > 0).then_some(cpu_expert_layers);

                let ram_experts =
                    (cpu_expert_layers as u64).saturating_mul(meta.per_layer_expert_bytes);
                let gpu_experts = meta.expert_bytes_total.saturating_sub(ram_experts);
                estimated_gpu_bytes = base_gpu.saturating_add(gpu_experts);
                estimated_ram_bytes = ram_experts;

                let fits = if inp.is_unified_memory {
                    estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= inp.uma_direct_ram
                } else {
                    estimated_ram_bytes <= inp.overflow_ram
                };

                if fits {
                    experience_rating = if cpu_expert_layers <= meta.block_count / 2 {
                        ExperienceRating::Smooth
                    } else {
                        ExperienceRating::UsableSlow
                    };
                } else if base_gpu <= reclaimable_ram && inp.full_need <= moe_nvme_ceiling {
                    nvme_stretch_active = true;
                    n_cpu_moe = None;
                    cpu_moe_all = true;
                    estimated_gpu_bytes = base_gpu.min(inp.safe_gpu);
                    estimated_ram_bytes = meta
                        .expert_bytes_total
                        .min(reclaimable_ram.saturating_sub(estimated_gpu_bytes));
                    experience_rating = ExperienceRating::NvmeStretch;
                    warnings.push(HINT_NVME_STRETCH_MOE.to_string());
                } else {
                    experience_rating = ExperienceRating::NotRecommended;
                    warnings.push(WARN_LOW_MEMORY.to_string());
                }
            } else {
                cpu_moe_all = true;
                n_cpu_moe = None;
                let non_exp_fixed = meta
                    .embedding_and_output_bytes
                    .saturating_add(inp.fixed_gpu_cost);
                let layers_by_budget = if inp.safe_gpu > non_exp_fixed && meta.block_count > 0 {
                    let non_exp_per_layer = meta
                        .non_expert_bytes
                        .saturating_sub(meta.embedding_and_output_bytes)
                        / (meta.block_count as u64);
                    let denom = non_exp_per_layer.max(1);
                    ((inp.safe_gpu - non_exp_fixed) / denom).min(meta.block_count as u64) as u32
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
                    .saturating_add(inp.fixed_gpu_cost)
                    .min(inp.safe_gpu);
                estimated_ram_bytes = inp.full_need.saturating_sub(estimated_gpu_bytes);

                let fits = if inp.is_unified_memory {
                    estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= inp.safe_ram
                } else {
                    estimated_ram_bytes <= inp.overflow_ram
                };
                if fits {
                    experience_rating = ExperienceRating::UsableSlow;
                } else if meta.non_expert_bytes.saturating_add(inp.fixed_gpu_cost)
                    <= reclaimable_ram
                    && inp.full_need <= moe_nvme_ceiling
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
    } else if inp.full_need <= inp.safe_gpu {
        gpu_layers = 999;
        estimated_gpu_bytes = inp.full_need;
        estimated_ram_bytes = 0;
        experience_rating = ExperienceRating::Fast;
    } else {
        let fixed_dense = meta
            .embedding_and_output_bytes
            .saturating_add(inp.fixed_gpu_cost);
        let per_layer = meta.per_layer_total_bytes.max(1);
        let layers = if inp.safe_gpu > fixed_dense && meta.block_count > 0 {
            ((inp.safe_gpu - fixed_dense) / per_layer).min(meta.block_count as u64) as u32
        } else {
            0
        };
        gpu_layers = layers;
        let gpu_weights = meta
            .embedding_and_output_bytes
            .saturating_add((layers as u64).saturating_mul(meta.per_layer_total_bytes))
            .min(meta.total_file_bytes);
        estimated_gpu_bytes = if layers > 0 {
            gpu_weights
                .saturating_add(inp.fixed_gpu_cost)
                .min(inp.safe_gpu)
        } else {
            0
        };
        estimated_ram_bytes = if layers > 0 {
            meta.total_file_bytes.saturating_sub(gpu_weights)
        } else {
            inp.full_need
        };

        let fits = if inp.is_unified_memory {
            estimated_gpu_bytes.saturating_add(estimated_ram_bytes) <= inp.safe_ram
        } else {
            estimated_ram_bytes <= inp.overflow_ram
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

    PlacementOutcome {
        gpu_layers,
        n_cpu_moe,
        cpu_moe_all,
        estimated_gpu_bytes,
        estimated_ram_bytes,
        experience_rating,
        nvme_stretch_active,
        warnings,
    }
}
