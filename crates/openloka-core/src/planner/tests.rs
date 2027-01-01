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
            metadata_schema_version: 0,
            per_layer_embd_bytes: 0,
            kv_attention_layers: None,
            sliding_window: None,
            nextn_predict_layers: None,
            general_type: None,
            sampling_defaults: None,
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
            metadata_schema_version: 0,
            per_layer_embd_bytes: 0,
            kv_attention_layers: None,
            sliding_window: None,
            nextn_predict_layers: None,
            general_type: None,
            sampling_defaults: None,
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
        assert!(plan.no_warmup);
        assert!(plan.cli_args.contains(&"--no-warmup".to_string()));
    }

    #[test]
    fn t12_uma_full_gpu_direct_gemma4_26b_avoids_cpu_moe_and_double_mmap() {
        let total = 13_926_000_000u64; // ~12.97 GiB Gemma-4-26B-A4B-it-UD-IQ4_XS
        let expert = 11_400_000_000u64;
        let blocks = 42u32;
        let meta = GgufMetadata {
            file_path: "gemma-4-26B-A4B-it-UD-IQ4_XS.gguf".to_string(),
            general_name: Some("Gemma-4-26B-A4B".to_string()),
            architecture: "gemma4".to_string(),
            file_type: Some(15),
            quant_label: "IQ4_XS".to_string(),
            quant_quality_tier: QuantQualityTier::DynamicImatrix,
            gguf_version: 3,
            tensor_count: 520,
            metadata_kv_count: 32,
            block_count: blocks,
            context_length: 32768,
            embedding_length: 2560,
            head_count: Some(16),
            head_count_kv: Some(4),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: Some(64),
            expert_used_count: Some(8),
            is_moe: true,
            total_file_bytes: total,
            shard_count: 1,
            non_expert_bytes: total - expert,
            expert_bytes_total: expert,
            embedding_and_output_bytes: 600_000_000,
            per_layer_expert_bytes: expert / blocks as u64,
            per_layer_total_bytes: (total - 600_000_000) / blocks as u64,
            tokenizer_model: None,
            vocab_size: None,
            metadata_schema_version: 0,
            per_layer_embd_bytes: 0,
            kv_attention_layers: None,
            sliding_window: None,
            nextn_predict_layers: None,
            general_type: None,
            sampling_defaults: None,
        };

        // Simulate real 32 GB Zenbook Ultra 9 285H / Arc 140T (17.88 GiB WDDM shared budget)
        // under live desktop usage with only 16 GiB currently reported as free RAM.
        let mut hw = hw_ultra9_arc(16);
        hw.gpus[0].shared_system_memory_bytes = (17.88 * GIB as f64) as u64;

        let plan = compute_launch_plan(&hw, &meta, None);
        assert_eq!(plan.gpu_layers, 999);
        assert!(!plan.cpu_moe_all, "must NOT force slow --cpu-moe on 32 GB UMA");
        assert_eq!(plan.n_cpu_moe, None);
        assert!(plan.moe_cache_fit, "expected --moe-cache-fit safety net on UMA MoE");
        assert_eq!(plan.load_mode.as_deref(), Some("none"));
        assert_eq!(
            plan.memory_tier_mode,
            Some(crate::planner::moe_tier::MemoryTierMode::GpuResident)
        );
        assert!(plan.cli_args.contains(&"--moe-cache-fit".to_string()));
        assert!(plan.cli_args.windows(2).any(|w| w == ["--load-mode", "none"]));
        assert!(!plan.cli_args.contains(&"--cpu-moe".to_string()));
        assert!(plan.swa_full);
    }

    #[test]
    fn t13_generic_lazy_per_layer_embd_hybrid_kv_and_sampling_defaults() {
        let resident_bytes = (22.04 * GIB as f64) as u64;
        let lazy_embd_bytes = (10.73 * GIB as f64) as u64;
        let total = resident_bytes + lazy_embd_bytes;
        let expert = (19.29 * GIB as f64) as u64;
        let non_exp = resident_bytes - expert;
        let blocks = 41u32;
        let meta = GgufMetadata {
            file_path: "Qwen4-35B-A3B-UD-Q4_K_M-00001-of-00002.gguf".to_string(),
            general_name: Some("Qwen4-35B-A3B".to_string()),
            architecture: "qwen4exp".to_string(),
            file_type: Some(15),
            quant_label: "UD-Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::DynamicImatrix,
            gguf_version: 3,
            tensor_count: 912,
            metadata_kv_count: 70,
            block_count: blocks,
            context_length: 1_048_576,
            embedding_length: 2048,
            head_count: Some(16),
            head_count_kv: Some(2),
            key_length: Some(256),
            value_length: Some(256),
            expert_count: Some(256),
            expert_used_count: Some(8),
            is_moe: true,
            total_file_bytes: total,
            shard_count: 2,
            non_expert_bytes: non_exp,
            expert_bytes_total: expert,
            embedding_and_output_bytes: 900_000_000,
            per_layer_expert_bytes: expert / blocks as u64,
            per_layer_total_bytes: (resident_bytes - 900_000_000) / blocks as u64,
            tokenizer_model: Some("gpt2".to_string()),
            vocab_size: Some(248320),
            metadata_schema_version: crate::types::GGUF_METADATA_SCHEMA_VERSION,
            per_layer_embd_bytes: lazy_embd_bytes,
            kv_attention_layers: Some(11),
            sliding_window: None,
            nextn_predict_layers: Some(1),
            general_type: Some("model".to_string()),
            sampling_defaults: Some(crate::types::GgufSamplingDefaults {
                temperature: Some(1.0),
                top_p: Some(0.95),
                top_k: Some(20),
                min_p: None,
                repeat_penalty: None,
            }),
        };

        let mut hw = hw_ultra9_arc(20);
        hw.gpus[0].shared_system_memory_bytes = (17.88 * GIB as f64) as u64;
        let plan = compute_launch_plan(&hw, &meta, None);

        assert_eq!(plan.lazy_mode.as_deref(), Some("on"));
        assert_eq!(plan.load_mode.as_deref(), Some("mmap"));
        assert!(plan
            .tensor_overrides
            .iter()
            .any(|o| o == "per_layer_token_embd=CPU"));
        assert!(plan
            .cli_args
            .windows(2)
            .any(|w| w == ["--lazy-mode", "on"]));
        assert!(plan
            .cli_args
            .windows(2)
            .any(|w| w == ["--load-mode", "mmap"]));
        assert!(plan
            .cli_args
            .windows(2)
            .any(|w| w == ["-ot", "per_layer_token_embd=CPU"]));
        assert_eq!(plan.gpu_layers, 999);
        assert_eq!(plan.profile.temperature, 1.0);
        assert_eq!(plan.profile.top_p, 0.95);
        assert_eq!(plan.profile.top_k, 20);

        let kv_hybrid = crate::planner::kv_cache::estimate_kv_cache_bytes(&meta, 8192, KvCacheType::Q8_0);
        let mut full_attn_meta = meta.clone();
        full_attn_meta.kv_attention_layers = None;
        let kv_full = crate::planner::kv_cache::estimate_kv_cache_bytes(&full_attn_meta, 8192, KvCacheType::Q8_0);
        assert!(kv_hybrid < kv_full / 3, "hybrid KV ({kv_hybrid}) should be much smaller than full ({kv_full})");
    }

    #[test]
    fn t13_long_context_enables_asymmetric_q8_iq4_nl_kv_cache() {
        let ov = PlanOverrides {
            context_length: Some(32_768),
            ..Default::default()
        };
        let plan = compute_launch_plan(
            &hw_ultra9_arc(22),
            &meta_dense(5_000_000_000, 36),
            Some(&ov),
        );
        assert_eq!(plan.kv_cache_type, KvCacheType::Q8_0);
        assert_eq!(plan.kv_cache_type_v, Some(KvCacheType::Iq4Nl));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctk", "q8_0"]));
        assert!(plan.cli_args.windows(2).any(|w| w == ["-ctv", "iq4_nl"]));
    }

    #[test]
    fn t14_laptop_host_ram_guardrails_bound_ctx_checkpoints_and_cache_ram() {
        // 1. Standard dense non-SWA model on 32 GB UMA laptop: caps --cache-ram, omits --ctx-checkpoints
        let dense = meta_dense(5 * GIB, 36);
        let plan_dense = compute_launch_plan(&hw_ultra9_arc(20), &dense, None);
        assert_eq!(plan_dense.ctx_checkpoints, None);
        assert_eq!(plan_dense.cache_ram_mib, Some(1024));
        assert!(plan_dense
            .cli_args
            .windows(2)
            .any(|w| w == ["--cache-ram", "1024"]));
        assert!(!plan_dense
            .cli_args
            .contains(&"--ctx-checkpoints".to_string()));

        // 2. Hybrid recurrent/SWA model on 32 GB UMA laptop: caps --ctx-checkpoints to 4 (or 2 when tight)
        let mut hybrid = meta_dense(8 * GIB, 40);
        hybrid.kv_attention_layers = Some(10);
        let plan_hybrid = compute_launch_plan(&hw_ultra9_arc(20), &hybrid, None);
        assert_eq!(plan_hybrid.ctx_checkpoints, Some(4));
        assert!(plan_hybrid
            .cli_args
            .windows(2)
            .any(|w| w == ["--ctx-checkpoints", "4"]));

        // Tight RAM (< 1 GiB host headroom left): disables extra cache_ram (0) and clamps checkpoints to 2
        let plan_tight = compute_launch_plan(&hw_ultra9_arc(13), &hybrid, None);
        assert_eq!(plan_tight.ctx_checkpoints, Some(2));
        assert_eq!(plan_tight.cache_ram_mib, Some(0));

        // OOM downgrade also drops cache_ram_mib to 0 and clamps ctx_checkpoints <= 2
        let downgraded = downgrade_plan(&plan_hybrid, &hybrid).expect("level 1 downgrade");
        assert_eq!(downgraded.cache_ram_mib, Some(0));
        assert_eq!(downgraded.ctx_checkpoints, Some(2));

        // 3. 64 GB discrete CUDA workstation with generous host RAM headroom: keeps native defaults (None)
        let mut hw_workstation = hw_rtx_4060_laptop();
        hw_workstation.total_ram_bytes = 64 * GIB;
        hw_workstation.free_ram_bytes = 48 * GIB;
        hw_workstation.gpus[0].dedicated_vram_bytes = 24 * GIB;
        let plan_ws = compute_launch_plan(&hw_workstation, &hybrid, None);
        assert_eq!(plan_ws.ctx_checkpoints, None);
        assert_eq!(plan_ws.cache_ram_mib, None);

        // 4. Explicit PlanOverrides win
        let ov = PlanOverrides {
            ctx_checkpoints: Some(16),
            cache_ram_mib: Some(4096),
            ..Default::default()
        };
        let plan_ov = compute_launch_plan(&hw_workstation, &hybrid, Some(&ov));
        assert_eq!(plan_ov.ctx_checkpoints, Some(16));
        assert_eq!(plan_ov.cache_ram_mib, Some(4096));
    }
