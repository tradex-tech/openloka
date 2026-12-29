use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use openloom_core::{
    match_studio_model_profile, resolve_studio_acceleration, AppError, StudioAsset,
    StudioGenerateRequest, StudioOperation,
};
use serde_json::json;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::create_hardware_probe;
use crate::store::Store;
use crate::studio::StudioService;
use crate::studio::sdcpp::{
    find_sd_server_binary, find_sdcpp_binary, install_sdcpp_release, resolve_sd_attn_type,
    resolve_sdcpp_dir, run_sdcpp_cli, SdCppInvocation,
};

/// Parses component paths stored in `StudioModelRecord.components_json`.
pub fn parse_components_map(components_json: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, String>>(components_json).unwrap_or_default()
}

/// Runs Text-to-Image or Image-to-Image generation via `stable-diffusion.cpp`.
/// Acquires the heavy Studio VRAM slot (gracefully unloading idle `llama-server` when enabled).
pub async fn run_generate_image(
    studio: &StudioService,
    store: &Store,
    runtime: &RuntimeController,
    req: &StudioGenerateRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<Vec<StudioAsset>, AppError> {
    let prompt = req.prompt.trim();
    if prompt.is_empty() {
        return Err(AppError::InvalidArgument("Prompt cannot be empty".to_string()));
    }

    let models = store.list_studio_models(None)?;
    let model = models
        .iter()
        .find(|m| m.id == req.model_id || m.family == req.model_id)
        .or_else(|| models.iter().find(|m| m.role == openloom_core::StudioModelRole::T2i))
        .ok_or_else(|| {
            AppError::NotFound(
                "No Studio image generation model installed. Open Models -> Image to download one."
                    .to_string(),
            )
        })?
        .clone();

    let auto_unload = store
        .get_setting("studio_auto_unload_llm")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let _heavy_slot = runtime
        .acquire_heavy_studio_slot(auto_unload, Arc::clone(sink))
        .await?;

    let sdcpp_dir = resolve_sdcpp_dir();
    let binary = match find_sdcpp_binary(&sdcpp_dir) {
        Some(b) => b,
        None => {
            let hw = create_hardware_probe().snapshot().await?;
            let status =
                install_sdcpp_release(&sdcpp_dir, hw.recommended_backend, job_id, sink).await?;
            PathBuf::from(status.binary_path.ok_or_else(|| {
                AppError::EngineNotFound("sd-cli binary missing after install".to_string())
            })?)
        }
    };

    let profile = match_studio_model_profile(&model.family);
    let comp = parse_components_map(&model.components_json);
    let is_modular = comp
        .get("is_modular")
        .map(|v| v == "true")
        .unwrap_or_else(|| model.primary_path.to_ascii_lowercase().ends_with(".gguf"));

    let hw_snap = create_hardware_probe().snapshot().await.ok();

    let loras_dir = crate::studio::lora::resolve_studio_loras_dir();
    let allow_turbo = req.use_accelerator_lora == Some(true)
        || (req.use_accelerator_lora.is_none() && req.steps.is_none());
    let lightning_lora = if allow_turbo {
        crate::studio::lora::detect_matching_lightning_lora(&loras_dir, &model.family)
    } else {
        None
    };
    let steps = lightning_lora
        .as_ref()
        .map(|l| l.recommended_steps)
        .unwrap_or_else(|| req.steps.unwrap_or(profile.default_steps).max(1));
    let cfg_scale = lightning_lora
        .as_ref()
        .map(|l| l.recommended_cfg)
        .unwrap_or_else(|| req.cfg_scale.unwrap_or(profile.default_cfg));
    let effective_prompt = match &lightning_lora {
        Some(l) => format!("{prompt} <lora:{}:{:.2}>", l.name, l.weight),
        None => prompt.to_string(),
    };
    let sampler = req
        .sampler
        .clone()
        .unwrap_or_else(|| profile.default_sampler.clone());
    let width = if req.width >= 64 {
        req.width
    } else {
        profile.default_width
    };
    let height = if req.height >= 64 {
        req.height
    } else {
        profile.default_height
    };
    let accel = resolve_studio_acceleration(
        hw_snap.as_ref(),
        &model.family,
        comp.contains_key("llm"),
        comp.contains_key("llm_vision"),
        model.total_size_bytes,
        width,
        height,
        steps,
    );
    tracing::debug!(reason = %accel.reason, "Resolved Studio T2I acceleration plan");
    let batch_count = req.batch_count.unwrap_or(1).clamp(1, 4);
    let base_seed = req.seed.unwrap_or_else(|| {
        (Uuid::new_v4().as_u128() % 2_147_483_647) as i64
    });

    let ref_asset = req
        .reference_asset_id
        .as_deref()
        .and_then(|id| store.get_studio_asset(id).ok());
    let init_image = ref_asset.as_ref().map(|a| PathBuf::from(&a.file_path));
    let operation = if init_image.is_some() {
        StudioOperation::I2i
    } else {
        StudioOperation::T2i
    };

    let session_id = match req.session_id.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(id) => Some(id.to_string()),
        None => {
            let short_title: String = prompt.chars().take(28).collect();
            store.create_studio_session(&short_title).ok().map(|s| s.id)
        }
    };
    let idle_mins = studio.studio_idle_unload_minutes(store);
    let idle_ttl_secs = if idle_mins > 0 {
        Some((idle_mins as u64).saturating_mul(60))
    } else {
        None
    };
    let server_bin = if init_image.is_none() && idle_mins != 0 {
        find_sd_server_binary(&sdcpp_dir)
    } else {
        None
    };
    let threads = hw_snap.as_ref().map(|h| h.p_core_count.max(1));

    let mut created_assets = Vec::new();
    for idx in 0..batch_count {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Internal("Cancelled".to_string()));
        }
        let item_start = Instant::now();
        let seed = base_seed.saturating_add(idx as i64);
        let tmp_out =
            std::env::temp_dir().join(format!("openloom_gen_{}.png", Uuid::new_v4().simple()));
        let tmp_preview =
            std::env::temp_dir().join(format!("openloom_prev_{}.png", Uuid::new_v4().simple()));

        let inv = SdCppInvocation {
            primary_path: PathBuf::from(&model.primary_path),
            is_modular_diffusion: is_modular,
            vae_path: comp.get("vae").map(PathBuf::from),
            clip_l_path: comp.get("clip_l").map(PathBuf::from),
            t5xxl_path: comp.get("t5xxl").map(PathBuf::from),
            llm_path: comp.get("llm").map(PathBuf::from),
            llm_vision_path: comp.get("llm_vision").map(PathBuf::from),
            prompt: effective_prompt.clone(),
            negative_prompt: if profile.supports_negative_prompt {
                req.negative_prompt.clone()
            } else {
                None
            },
            width,
            height,
            steps,
            cfg_scale,
            sampler: Some(sampler.clone()),
            seed: Some(seed),
            init_image: init_image.clone(),
            strength: init_image.as_ref().map(|_| req.denoise_strength.unwrap_or(0.75)),
            mask_image: None,
            reference_images: vec![],
            output_path: tmp_out.clone(),
            flash_attention: true,
            attn_type: hw_snap
                .as_ref()
                .and_then(|h| resolve_sd_attn_type(&binary, h.recommended_backend)),
            offload_to_cpu: accel.placement.offload_to_cpu(),
            backend_override: accel.placement.backend_override().map(str::to_string),
            cache_mode: accel.cache_mode.as_cli_value().map(str::to_string),
            cache_option: accel.cache_option.clone(),
            model_args: accel.model_args.clone(),
            lora_model_dir: lightning_lora.as_ref().map(|_| loras_dir.clone()),
            vae_tiling: accel.vae_tiling,
            threads,
            preview_path: Some(tmp_preview),
        };

        let (bytes, used_engine): (Vec<u8>, &'static str) = if let Some(ref srv_bin) = server_bin {
            match studio
                .sd_server()
                .generate_t2i(
                    srv_bin,
                    &model.id,
                    &model.display_name,
                    &inv,
                    idle_ttl_secs,
                    cancel,
                    job_id,
                    (idx + 1) as usize,
                    batch_count as usize,
                    sink,
                )
                .await
            {
                Ok(img_bytes) => (img_bytes, "sd-server"),
                Err(err) if cancel.load(Ordering::SeqCst) => return Err(err),
                Err(err) => {
                    tracing::warn!(error = %err, "sd-server failed, falling back to sd-cli");
                    studio.sd_server().unload(Some(sink)).await;
                    run_sdcpp_cli(
                        &binary,
                        &inv,
                        cancel,
                        job_id,
                        (idx + 1) as usize,
                        batch_count as usize,
                        sink,
                    )
                    .await?;
                    let data = fs::read(&tmp_out)?;
                    let _ = fs::remove_file(&tmp_out);
                    (data, "sd-cli")
                }
            }
        } else {
            studio.sd_server().unload(Some(sink)).await;
            run_sdcpp_cli(
                &binary,
                &inv,
                cancel,
                job_id,
                (idx + 1) as usize,
                batch_count as usize,
                sink,
            )
            .await?;
            let data = fs::read(&tmp_out)?;
            let _ = fs::remove_file(&tmp_out);
            (data, "sd-cli")
        };

        tracing::info!(
            engine = used_engine,
            model = %model.family,
            width,
            height,
            steps,
            elapsed_ms = item_start.elapsed().as_millis() as u64,
            "Studio image generated"
        );

        let params_json = json!({
            "modelId": model.id,
            "family": model.family,
            "seed": seed,
            "steps": steps,
            "cfg": cfg_scale,
            "sampler": sampler,
            "denoiseStrength": req.denoise_strength,
        })
        .to_string();

        let asset = studio.save_new_asset_in_session(
            store,
            req.collection_id.as_deref(),
            session_id.as_deref(),
            ref_asset.as_ref(),
            operation,
            &bytes,
            "png",
            Some(model.id.clone()),
            Some(prompt.to_string()),
            None,
            req.negative_prompt.clone(),
            &params_json,
            Some(item_start.elapsed().as_millis() as i64),
        )?;
        created_assets.push(asset);
    }

    Ok(created_assets)
}
