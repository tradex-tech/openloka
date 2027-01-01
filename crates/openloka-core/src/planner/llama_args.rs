use crate::types::LaunchPlan;

/// Builds the full `llama-server` CLI argument list for a launch plan.
/// Kept in its own adapter-specific module so `planner/mod.rs` remains focused on
/// pure hardware budgeting and memory tiering.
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
    if let Some(cp) = plan.ctx_checkpoints {
        args.push("--ctx-checkpoints".to_string());
        args.push(cp.to_string());
    }
    if let Some(cram) = plan.cache_ram_mib {
        args.push("--cache-ram".to_string());
        args.push(cram.to_string());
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
    if let Some(lzm) = plan
        .lazy_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--lazy-mode".to_string());
        args.push(lzm.to_string());
    }
    if let Some(ple) = plan
        .ple_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--ple".to_string());
        args.push(ple.to_string());
    }
    if let Some(mmproj) = plan
        .mmproj_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--mmproj".to_string());
        args.push(mmproj.to_string());
        if let Some(max_tok) = plan.image_max_tokens.filter(|&n| n > 0) {
            args.push("--image-max-tokens".to_string());
            args.push(max_tok.to_string());
        }
    }
    // Modern llama.cpp (b13638+) uses `--load-mode auto` (mmap by default) and removed `--mmap`.
    let _ = plan.mmap;
    if let Some(tpl) = plan
        .chat_template_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--chat-template".to_string());
        args.push(tpl.to_string());
    }
    args.push("--no-webui".to_string());
    args.push("--metrics".to_string());
    if plan.no_warmup {
        args.push("--no-warmup".to_string());
    }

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

    if plan.moe_cache_fit {
        args.push("--moe-cache-fit".to_string());
    } else if let Some(cache_mib) = plan.moe_cache_mib {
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
        if let Some(dkv) = plan.spec_draft_kv_type {
            args.push("-ctkd".to_string());
            args.push(dkv.as_cli_value().to_string());
            args.push("-ctvd".to_string());
            args.push(dkv.as_cli_value().to_string());
        }
        args.push("-ngld".to_string());
        args.push(if plan.gpu_layers > 0 { "all" } else { "0" }.to_string());
    }

    args
}
