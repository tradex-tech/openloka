use serde::{Deserialize, Serialize};

use crate::acceleration::HardwareClass;
use crate::types::LaunchPlan;

/// Feature flags probed once from a `llama-server --help` invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlamaCliCapabilities {
    pub cache_reuse: bool,
    pub swa_full: bool,
    pub moe_cache: bool,
    pub moe_cache_fit: bool,
    pub slot_save_path: bool,
    pub tensor_override: bool,
    pub load_mode: bool,
    pub lazy_mode: bool,
    pub mmproj: bool,
    pub speculative: bool,
    pub draft_kv_quant: bool,
    pub dflash: bool,
    pub mtp: bool,
    pub image_max_tokens: bool,
    pub no_warmup: bool,
    pub ctx_checkpoints: bool,
    pub cache_ram: bool,
    pub ple: bool,
}

impl LlamaCliCapabilities {
    /// Returns a permissive capability set assuming all known modern flags exist.
    pub fn all_enabled() -> Self {
        Self {
            cache_reuse: true,
            swa_full: true,
            moe_cache: true,
            moe_cache_fit: true,
            slot_save_path: true,
            tensor_override: true,
            load_mode: true,
            lazy_mode: true,
            mmproj: true,
            speculative: true,
            draft_kv_quant: true,
            dflash: true,
            mtp: true,
            image_max_tokens: true,
            no_warmup: true,
            ctx_checkpoints: true,
            cache_ram: true,
            ple: true,
        }
    }
}

impl Default for LlamaCliCapabilities {
    fn default() -> Self {
        Self::all_enabled()
    }
}

/// Feature flags probed once from an `sd-cli --help` invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SdCliCapabilities {
    pub attn_type_sage: bool,
    pub cache_mode: bool,
    pub cache_option: bool,
    pub lora_model_dir: bool,
    pub high_noise_diffusion_model: bool,
    pub video_gen: bool,
}

impl SdCliCapabilities {
    /// Returns a permissive capability set assuming all known modern flags exist.
    pub fn all_enabled() -> Self {
        Self {
            attn_type_sage: true,
            cache_mode: true,
            cache_option: true,
            lora_model_dir: true,
            high_noise_diffusion_model: true,
            video_gen: true,
        }
    }
}

impl Default for SdCliCapabilities {
    fn default() -> Self {
        Self::all_enabled()
    }
}

/// Parses `llama-server --help` output into a structured capability set.
pub fn parse_llama_help_capabilities(help: &str) -> LlamaCliCapabilities {
    let lower = help.to_ascii_lowercase();
    LlamaCliCapabilities {
        cache_reuse: lower.contains("--cache-reuse"),
        swa_full: lower.contains("--swa-full"),
        moe_cache: lower.contains("--moe-cache-mib"),
        moe_cache_fit: lower.contains("--moe-cache-fit"),
        slot_save_path: lower.contains("--slot-save-path"),
        tensor_override: lower.contains("--override-tensor") || lower.contains(" -ot"),
        load_mode: lower.contains("--load-mode"),
        lazy_mode: lower.contains("--lazy-mode"),
        mmproj: lower.contains("--mmproj"),
        speculative: lower.contains("--spec-type"),
        draft_kv_quant: lower.contains("-ctkd") || lower.contains("--spec-draft-type-k"),
        dflash: lower.contains("draft-dflash"),
        mtp: lower.contains("draft-mtp"),
        image_max_tokens: lower.contains("--image-max-tokens"),
        no_warmup: lower.contains("--no-warmup"),
        ctx_checkpoints: lower.contains("--ctx-checkpoints"),
        cache_ram: lower.contains("--cache-ram"),
        ple: lower.contains("--ple") || lower.contains("--shard"),
    }
}

/// Parses `sd-cli --help` output into a structured capability set.
pub fn parse_sd_help_capabilities(help: &str) -> SdCliCapabilities {
    let lower = help.to_ascii_lowercase();
    SdCliCapabilities {
        attn_type_sage: lower.contains("--attn-type") || lower.contains("--sage-attn"),
        cache_mode: lower.contains("--cache-mode"),
        cache_option: lower.contains("--cache-option"),
        lora_model_dir: lower.contains("--lora-model-dir"),
        high_noise_diffusion_model: lower.contains("--high-noise-diffusion-model"),
        video_gen: lower.contains("vid_gen"),
    }
}

/// Strips unsupported fields from `plan` based on probed `llama-server` capabilities.
/// Returns the names of gated features so the caller can emit a single concise log line.
pub fn apply_llama_capabilities(
    plan: &mut LaunchPlan,
    caps: &LlamaCliCapabilities,
) -> Vec<&'static str> {
    let mut gated = Vec::new();
    if !caps.cache_reuse && plan.cache_reuse > 0 {
        plan.cache_reuse = 0;
        gated.push("--cache-reuse");
    }
    if !caps.swa_full && plan.swa_full {
        plan.swa_full = false;
        gated.push("--swa-full");
    }
    if !caps.moe_cache && (plan.moe_cache_mib.is_some() || plan.moe_cache_cpu_share.is_some()) {
        plan.moe_cache_mib = None;
        plan.moe_cache_cpu_share = None;
        gated.push("--moe-cache");
    }
    if !caps.moe_cache_fit && plan.moe_cache_fit {
        plan.moe_cache_fit = false;
        gated.push("--moe-cache-fit");
    }
    if !caps.slot_save_path && plan.slot_save_path.is_some() {
        plan.slot_save_path = None;
        gated.push("--slot-save-path");
    }
    if !caps.tensor_override && !plan.tensor_overrides.is_empty() {
        plan.tensor_overrides.clear();
        gated.push("-ot");
    }
    if !caps.load_mode && plan.load_mode.is_some() {
        plan.load_mode = None;
        gated.push("--load-mode");
    }
    if !caps.lazy_mode && plan.lazy_mode.is_some() {
        plan.lazy_mode = None;
        gated.push("--lazy-mode");
    }
    if !caps.mmproj && plan.mmproj_path.is_some() {
        plan.mmproj_path = None;
        plan.image_max_tokens = None;
        gated.push("--mmproj");
    }
    if !caps.image_max_tokens && plan.image_max_tokens.is_some() {
        plan.image_max_tokens = None;
        gated.push("--image-max-tokens");
    }
    if !caps.no_warmup && plan.no_warmup {
        plan.no_warmup = false;
        gated.push("--no-warmup");
    }
    if !caps.ctx_checkpoints && plan.ctx_checkpoints.is_some() {
        plan.ctx_checkpoints = None;
        gated.push("--ctx-checkpoints");
    }
    if !caps.cache_ram && plan.cache_ram_mib.is_some() {
        plan.cache_ram_mib = None;
        gated.push("--cache-ram");
    }
    if !caps.ple && plan.ple_path.is_some() {
        plan.ple_path = None;
        gated.push("--ple");
    }
    if !caps.speculative && plan.draft_model_path.is_some() {
        plan.draft_model_path = None;
        plan.spec_type = None;
        plan.spec_draft_n_max = None;
        plan.spec_draft_p_min = None;
        plan.spec_draft_kv_type = None;
        gated.push("--spec-type");
    } else if !caps.draft_kv_quant && plan.spec_draft_kv_type.is_some() {
        plan.spec_draft_kv_type = None;
        gated.push("-ctkd");
    }
    gated
}

/// Returns the default VLM `--image-max-tokens` cap tuned per hardware class.
/// Cuts cold screenshot encoding ~2× vs `llama-server`'s 2116 default on UMA/mid GPUs.
pub fn default_image_max_tokens_for_hardware(class: HardwareClass) -> Option<u32> {
    match class {
        HardwareClass::DiscreteCudaHigh => None,
        HardwareClass::DiscreteGpuMid
        | HardwareClass::UnifiedMemoryIgpu
        | HardwareClass::CpuOnly => Some(1024),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::compute_launch_plan;
    use crate::types::{BackendKind, GgufMetadata, GpuAdapter, HardwareSnapshot, QuantQualityTier};

    fn sample_meta() -> GgufMetadata {
        GgufMetadata {
            file_path: "qwen3vl-8b.gguf".to_string(),
            general_name: Some("Qwen3VL-8B".to_string()),
            architecture: "qwen3vl".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 400,
            metadata_kv_count: 20,
            block_count: 36,
            context_length: 32768,
            embedding_length: 4096,
            head_count: Some(32),
            head_count_kv: Some(8),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: None,
            expert_used_count: None,
            is_moe: false,
            total_file_bytes: 5_000_000_000,
            shard_count: 1,
            non_expert_bytes: 5_000_000_000,
            expert_bytes_total: 0,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: 0,
            per_layer_total_bytes: 120_000_000,
            tokenizer_model: None,
            vocab_size: None,
            metadata_schema_version: 0,
            per_layer_embd_bytes: 0,
            kv_attention_layers: None,
            sliding_window: None,
            nextn_predict_layers: None,
            general_type: None,
            sampling_defaults: None,
        }
    }

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
            free_ram_bytes: 20 * 1024 * 1024 * 1024,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 16 * 1024 * 1024 * 1024,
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

    #[test]
    fn parses_modern_llama_help() {
        let help = "
            --cache-reuse N
            --swa-full
            --moe-cache-mib N
            --moe-cache-fit
            --slot-save-path DIR
            -ot, --override-tensor EXPR
            --load-mode MODE
            --lazy-mode MODE
            -mm, --mmproj FILE
            --spec-type none,draft-simple,draft-mtp,draft-dflash
            -ctkd, --spec-draft-type-k TYPE
            --image-max-tokens N
            --no-warmup
            -ctxcp, --ctx-checkpoints N
            -cram, --cache-ram MIB
            --ple, --shard FNAME
        ";
        assert_eq!(parse_llama_help_capabilities(help), LlamaCliCapabilities::all_enabled());
    }

    #[test]
    fn parses_minimal_old_llama_help() {
        let help = "-m, --model FILE\n-ngl, --n-gpu-layers N\n";
        let caps = parse_llama_help_capabilities(help);
        assert!(!caps.cache_reuse);
        assert!(!caps.swa_full);
        assert!(!caps.moe_cache);
        assert!(!caps.slot_save_path);
        assert!(!caps.tensor_override);
        assert!(!caps.load_mode);
        assert!(!caps.lazy_mode);
        assert!(!caps.mmproj);
        assert!(!caps.speculative);
        assert!(!caps.image_max_tokens);
        assert!(!caps.no_warmup);
        assert!(!caps.ctx_checkpoints);
        assert!(!caps.cache_ram);
        assert!(!caps.ple);
    }

    #[test]
    fn parses_sd_help_with_sage_and_video() {
        let help = "
            -M, --mode run mode [img_gen, vid_gen, upscale]
            --attn-type auto|flash|sage|sage2|int8|off
            --lora-model-dir <dir>
            --high-noise-diffusion-model <path>
            --cache-mode easycache|ucache|taylorseer
            --cache-option <opt>
        ";
        assert_eq!(parse_sd_help_capabilities(help), SdCliCapabilities::all_enabled());
    }

    #[test]
    fn apply_capabilities_strips_unsupported_fields() {
        let mut plan = compute_launch_plan(&sample_hw(), &sample_meta(), None);
        plan.swa_full = true;
        plan.cache_reuse = 256;
        plan.slot_save_path = Some("C:/slots".to_string());
        plan.load_mode = Some("mmap".to_string());
        plan.lazy_mode = Some("on".to_string());
        plan.mmproj_path = Some("mmproj.gguf".to_string());
        plan.image_max_tokens = Some(1024);
        plan.no_warmup = true;
        plan.ctx_checkpoints = Some(4);
        plan.cache_ram_mib = Some(512);
        plan.ple_path = Some("engram.gguf".to_string());
        plan.tensor_overrides = vec!["blk\\.0\\.ffn=CPU".to_string()];
        plan.moe_cache_mib = Some(512);
        plan.draft_model_path = Some("draft.gguf".to_string());
        plan.spec_type = Some("draft-simple".to_string());

        let old_caps = parse_llama_help_capabilities("-m FILE");
        let gated = apply_llama_capabilities(&mut plan, &old_caps);
        assert!(gated.contains(&"--cache-reuse"));
        assert!(gated.contains(&"--swa-full"));
        assert!(gated.contains(&"--moe-cache"));
        assert!(gated.contains(&"--slot-save-path"));
        assert!(gated.contains(&"-ot"));
        assert!(gated.contains(&"--load-mode"));
        assert!(gated.contains(&"--lazy-mode"));
        assert!(gated.contains(&"--mmproj"));
        assert!(gated.contains(&"--no-warmup"));
        assert!(gated.contains(&"--ctx-checkpoints"));
        assert!(gated.contains(&"--cache-ram"));
        assert!(gated.contains(&"--ple"));
        assert!(gated.contains(&"--spec-type"));
        assert_eq!(plan.cache_reuse, 0);
        assert!(!plan.swa_full);
        assert!(!plan.no_warmup);
        assert!(plan.ctx_checkpoints.is_none());
        assert!(plan.cache_ram_mib.is_none());
        assert!(plan.ple_path.is_none());
        assert!(plan.lazy_mode.is_none());
        assert!(plan.mmproj_path.is_none());
        assert!(plan.image_max_tokens.is_none());
        assert!(plan.draft_model_path.is_none());
        assert!(plan.tensor_overrides.is_empty());
    }

    #[test]
    fn default_image_max_tokens_scales_by_hardware() {
        assert_eq!(
            default_image_max_tokens_for_hardware(HardwareClass::DiscreteCudaHigh),
            None
        );
        assert_eq!(
            default_image_max_tokens_for_hardware(HardwareClass::UnifiedMemoryIgpu),
            Some(1024)
        );
        assert_eq!(
            default_image_max_tokens_for_hardware(HardwareClass::DiscreteGpuMid),
            Some(1024)
        );
        assert_eq!(
            default_image_max_tokens_for_hardware(HardwareClass::CpuOnly),
            Some(1024)
        );
    }
}
