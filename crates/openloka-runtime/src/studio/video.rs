use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::{
    match_studio_model_profile, AppError, MirrorId, StudioAsset, StudioGenerateVideoRequest,
    StudioMediaType, StudioModelProfile, StudioModelRole, StudioOperation,
};
use serde_json::json;
use tokio::process::Command;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::engine::job::ChildJobGuard;
use crate::events::EventSink;
use crate::hardware::{create_hardware_probe, current_timestamp_ms};
use crate::store::Store;
use crate::studio::generate::parse_components_map;
use crate::studio::lora::{detect_matching_turbo_lora, resolve_studio_loras_dir};
use crate::studio::rife::{plan_keyframe_schedule, run_rife_interpolation};
use crate::studio::sdcpp::{
    find_sdcpp_binary, install_sdcpp_release, resolve_sd_attn_type, resolve_sdcpp_dir,
    stream_sdcpp_pipe_dynamic, SdJobContext,
};
use crate::studio::storage::StudioStorage;
use crate::studio::video_mux::encode_frames_to_mp4;
use crate::studio::StudioService;

pub struct VideoCliInvocation<'a> {
    pub primary_path: &'a Path,
    pub components: &'a HashMap<String, String>,
    pub profile: &'a StudioModelProfile,
    pub prompt: &'a str,
    pub negative_prompt: Option<&'a str>,
    pub init_image: Option<&'a Path>,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u32,
    pub steps: u32,
    pub high_noise_steps: Option<u32>,
    pub cfg_scale: f32,
    pub flow_shift_override: Option<f32>,
    pub seed: i64,
    pub attn_type: Option<&'a str>,
    pub lora_model_dir: Option<&'a Path>,
    pub offload_to_cpu: bool,
    pub mmap: bool,
    pub params_backend: Option<&'a str>,
    pub segmented_compute: Option<&'a str>,
    pub max_vram_gib: Option<u32>,
    pub batched_cfg_off: bool,
    pub conv_direct_override: Option<&'a str>,
    pub cache_mode: Option<&'a str>,
    pub cache_option: Option<&'a str>,
    pub preview_path: Option<&'a Path>,
    pub output_path: &'a Path,
}

/// Pure CLI builder for `stable-diffusion.cpp` `-M vid_gen` (Wan 2.2 / Wan 2.1 / LTX-2).
pub fn build_sdcpp_video_args(inv: &VideoCliInvocation<'_>) -> Vec<String> {
    let mut args = vec![
        "-M".to_string(),
        "vid_gen".to_string(),
        "--diffusion-model".to_string(),
        inv.primary_path.to_string_lossy().into_owned(),
    ];

    if let Some(p) = inv.components.get("high_noise_diffusion") {
        args.push("--high-noise-diffusion-model".to_string());
        args.push(p.clone());
    }
    if let Some(p) = inv.components.get("t5xxl") {
        args.push("--t5xxl".to_string());
        args.push(p.clone());
    }
    if let Some(p) = inv.components.get("clip_vision") {
        args.push("--clip_vision".to_string());
        args.push(p.clone());
    }
    if let Some(p) = inv.components.get("vae") {
        args.push("--vae".to_string());
        args.push(p.clone());
    }
    if inv.profile.family.starts_with("wan") {
        args.push("--vae-format".to_string());
        args.push("wan".to_string());
    }
    if let Some(img) = inv.init_image {
        args.push("-i".to_string());
        args.push(img.to_string_lossy().into_owned());
    }

    args.push("-p".to_string());
    args.push(inv.prompt.to_string());

    if let Some(neg) = inv.negative_prompt.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-n".to_string());
        args.push(neg.to_string());
    }

    args.push("-W".to_string());
    args.push(inv.width.max(256).to_string());
    args.push("-H".to_string());
    args.push(inv.height.max(256).to_string());
    args.push("--video-frames".to_string());
    args.push(inv.frames.max(5).to_string());
    args.push("--fps".to_string());
    args.push(inv.fps.max(1).to_string());
    args.push("--steps".to_string());
    args.push(inv.steps.max(1).to_string());
    if let Some(hi_steps) = inv.high_noise_steps {
        args.push("--high-noise-steps".to_string());
        args.push(hi_steps.to_string());
    }
    args.push("--cfg-scale".to_string());
    args.push(format!("{:.2}", inv.cfg_scale));
    args.push("--sampling-method".to_string());
    args.push(inv.profile.default_sampler.clone());
    args.push("--seed".to_string());
    args.push(inv.seed.to_string());

    if let Some(shift) = inv.flow_shift_override.or(inv.profile.default_flow_shift) {
        args.push("--flow-shift".to_string());
        args.push(format!("{shift:.2}"));
    }

    if let Some(attn) = inv.attn_type.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--attn-type".to_string());
        args.push(attn.to_string());
    }
    if let Some(lora_dir) = inv.lora_model_dir {
        args.push("--lora-model-dir".to_string());
        args.push(lora_dir.to_string_lossy().into_owned());
        args.push("--lora-apply-mode".to_string());
        args.push("auto".to_string());
    }

    args.push("--vae-tiling".to_string());
    args.push("--temporal-tiling".to_string());
    if inv.offload_to_cpu {
        args.push("--offload-to-cpu".to_string());
    }
    if inv.mmap {
        args.push("--mmap".to_string());
    }
    if let Some(pb) = inv.params_backend.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--params-backend".to_string());
        args.push(pb.to_string());
    }
    if let Some(seg) = inv.segmented_compute.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--segmented-compute".to_string());
        args.push(seg.to_string());
    }
    if let Some(vram) = inv.max_vram_gib.filter(|&v| v > 0) {
        args.push("--max-vram".to_string());
        args.push(vram.to_string());
    }
    if inv.batched_cfg_off {
        args.push("--batched-cfg".to_string());
        args.push("off".to_string());
    }
    if let Some(cd) = inv.conv_direct_override.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--conv-direct".to_string());
        args.push(cd.to_string());
    }
    if let Some(cm) = inv.cache_mode.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--cache-mode".to_string());
        args.push(cm.to_string());
        if let Some(co) = inv.cache_option.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--cache-option".to_string());
            args.push(co.to_string());
        }
    }

    if let Some(preview) = inv.preview_path {
        args.push("--preview".to_string());
        args.push("proj".to_string());
        args.push("--preview-interval".to_string());
        args.push("1".to_string());
        args.push("--preview-path".to_string());
        args.push(preview.to_string_lossy().into_owned());
    }

    args.push("-o".to_string());
    args.push(inv.output_path.to_string_lossy().into_owned());
    args
}

async fn run_video_cli(
    binary: &Path,
    args: &[String],
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    let mut cmd = Command::new(binary);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed spawning sd-cli vid_gen: {e}")))?;
    let _guard = child.id().and_then(ChildJobGuard::attach);
    let log_buf = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
    let ctx = Arc::new(std::sync::Mutex::new(Some(SdJobContext {
        job_id: job_id.to_string(),
        batch_item_index: 1,
        batch_item_total: 1,
    })));

    let stdout_task = child.stdout.take().map(|out| {
        tokio::spawn(stream_sdcpp_pipe_dynamic(
            out,
            Arc::clone(sink),
            Arc::clone(&ctx),
            Arc::clone(&log_buf),
        ))
    });
    let stderr_task = child.stderr.take().map(|err| {
        tokio::spawn(stream_sdcpp_pipe_dynamic(
            err,
            Arc::clone(sink),
            Arc::clone(&ctx),
            Arc::clone(&log_buf),
        ))
    });

    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = child.wait().await;
            return Err(AppError::Internal("Video generation cancelled".to_string()));
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => tokio::time::sleep(Duration::from_millis(120)).await,
            Err(e) => return Err(AppError::Internal(format!("sd-cli wait error: {e}"))),
        }
    };

    if let Some(t) = stdout_task {
        let _ = t.await;
    }
    if let Some(t) = stderr_task {
        let _ = t.await;
    }
    if !status.success() {
        let tail = log_buf.lock().await.join(" | ");
        return Err(AppError::EngineStartFailed(format!(
            "sd-cli vid_gen exited with {status}: {tail}"
        )));
    }
    Ok(())
}

/// Runs Text-to-Video or Image-to-Video generation via `stable-diffusion.cpp`.
pub async fn run_generate_video(
    studio: &StudioService,
    store: &Store,
    runtime: &RuntimeController,
    req: &StudioGenerateVideoRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioAsset, AppError> {
    let prompt = req.prompt.trim();
    if prompt.is_empty() {
        return Err(AppError::InvalidArgument("Prompt cannot be empty".to_string()));
    }

    let models = store.list_studio_models(Some(StudioModelRole::Video))?;
    let model = models
        .iter()
        .find(|m| m.id == req.model_id || m.family == req.model_id)
        .or_else(|| models.first())
        .ok_or_else(|| {
            AppError::NotFound(
                "No Studio video model installed. Open Models -> Video to download one.".to_string(),
            )
        })?
        .clone();

    let auto_unload = store
        .get_setting("studio_auto_unload_llm")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    studio.sd_server().unload(Some(sink)).await;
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

    let hw = create_hardware_probe().snapshot().await.ok();
    let is_uma_or_tight = hw.as_ref().is_none_or(|snap| {
        let gpu = snap.selected_gpu_index.and_then(|i| snap.gpus.get(i));
        gpu.is_none_or(|g| g.is_integrated || g.dedicated_vram_bytes < 16 * 1024 * 1024 * 1024)
    });

    let profile = match_studio_model_profile(&model.family);
    let components = parse_components_map(&model.components_json);
    let width = if req.width >= 256 { req.width } else { profile.default_width };
    let height = if req.height >= 256 { req.height } else { profile.default_height };
    let fps = if req.fps > 0 {
        req.fps.min(30)
    } else {
        profile.default_fps.unwrap_or(16)
    };
    let target_frames = if req.frames >= 5 {
        req.frames.min(121)
    } else {
        profile.default_frames.unwrap_or(33)
    };
    let rife_factor = match req.interpolate_factor.unwrap_or(1) {
        2 => 2u8,
        3 => 3u8,
        _ => 1u8,
    };
    let (render_frames, render_fps) = if rife_factor > 1 {
        plan_keyframe_schedule(target_frames, fps, rife_factor)
    } else {
        (target_frames, fps)
    };

    let loras_dir = resolve_studio_loras_dir();
    let allow_turbo = req.use_accelerator_lora == Some(true)
        || (req.use_accelerator_lora.is_none() && req.steps.is_none());
    let turbo_lora = if allow_turbo {
        detect_matching_turbo_lora(&loras_dir, &model.family)
    } else {
        None
    };
    let steps = turbo_lora
        .as_ref()
        .map(|t| t.recommended_steps)
        .unwrap_or_else(|| req.steps.unwrap_or(profile.default_steps).max(1));
    let high_noise_steps = turbo_lora
        .as_ref()
        .and_then(|t| t.recommended_high_noise_steps);
    let cfg_scale = turbo_lora
        .as_ref()
        .map(|t| t.recommended_cfg)
        .unwrap_or_else(|| req.cfg_scale.unwrap_or(profile.default_cfg));
    let flow_shift_override = turbo_lora.as_ref().and_then(|t| t.recommended_flow_shift);
    let effective_prompt = match &turbo_lora {
        Some(t) => format!("{prompt} {}", t.format_prompt_tags()),
        None => prompt.to_string(),
    };
    let attn_type = hw
        .as_ref()
        .and_then(|snap| resolve_sd_attn_type(&binary, snap.recommended_backend));
    let seed = req
        .seed
        .unwrap_or_else(|| (Uuid::new_v4().as_u128() % 2_147_483_647) as i64);

    let source_asset = req
        .source_asset_id
        .as_deref()
        .and_then(|id| store.get_studio_asset(id).ok());
    let init_image = source_asset.as_ref().map(|a| PathBuf::from(&a.file_path));

    let tmp_dir = std::env::temp_dir().join(format!("openloka_vid_{job_id}"));
    fs::create_dir_all(&tmp_dir)?;
    let use_rife_mp4 = rife_factor > 1;
    let tmp_out = if use_rife_mp4 {
        tmp_dir.join("frame_%04d.png")
    } else {
        tmp_dir.join("output.webm")
    };
    let tmp_preview = tmp_dir.join("preview.png");

    let is_heavy_video_model = components.contains_key("high_noise_diffusion")
        || model.total_size_bytes > 10 * 1024 * 1024 * 1024;
    let total_ram_gib = hw
        .as_ref()
        .map(|s| s.total_ram_bytes / (1024 * 1024 * 1024))
        .unwrap_or(16);
    let use_disk_streaming = is_heavy_video_model && is_uma_or_tight;
    let max_vram_gib = use_disk_streaming.then_some(if total_ram_gib >= 24 { 8 } else { 6 });
    let is_vulkan_wan = profile.family.starts_with("wan")
        && hw
            .as_ref()
            .is_some_and(|s| s.recommended_backend == openloka_core::BackendKind::Vulkan);
    let total_sampling_steps = steps.saturating_add(high_noise_steps.unwrap_or(0));
    let use_video_taylorseer = total_sampling_steps > 6
        && hw
            .as_ref()
            .is_some_and(|s| s.recommended_backend != openloka_core::BackendKind::Cpu);

    let primary_path = PathBuf::from(&model.primary_path);
    let inv = VideoCliInvocation {
        primary_path: &primary_path,
        components: &components,
        profile: &profile,
        prompt: &effective_prompt,
        negative_prompt: req.negative_prompt.as_deref(),
        init_image: init_image.as_deref(),
        width,
        height,
        frames: render_frames,
        fps: render_fps,
        steps,
        high_noise_steps,
        cfg_scale,
        flow_shift_override,
        seed,
        attn_type: attn_type.as_deref(),
        lora_model_dir: turbo_lora.as_ref().map(|_| loras_dir.as_path()),
        offload_to_cpu: is_uma_or_tight,
        mmap: use_disk_streaming,
        params_backend: use_disk_streaming.then_some("diffusion=disk"),
        segmented_compute: use_disk_streaming.then_some("on"),
        max_vram_gib,
        batched_cfg_off: use_disk_streaming,
        conv_direct_override: is_vulkan_wan.then_some("auto,vae=off"),
        cache_mode: use_video_taylorseer.then_some("taylorseer"),
        cache_option: use_video_taylorseer.then_some(openloka_core::TAYLORSEER_DEFAULT_OPTION),
        preview_path: Some(&tmp_preview),
        output_path: &tmp_out,
    };
    let args = build_sdcpp_video_args(&inv);

    let started = Instant::now();
    let run_res = run_video_cli(&binary, &args, cancel, job_id, sink).await;
    if let Err(err) = run_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err);
    }

    let (final_tmp, out_ext, mime_type, final_frames_count, keyframe_thumb) = if use_rife_mp4 {
        let mut frame_paths: Vec<PathBuf> = fs::read_dir(&tmp_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("frame_") && n.ends_with(".png"))
            })
            .collect();
        frame_paths.sort();
        if frame_paths.is_empty() {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(AppError::EngineStartFailed(
                "sd-cli did not produce any PNG frames for RIFE interpolation".to_string(),
            ));
        }
        let mid_thumb = frame_paths
            .get(frame_paths.len() / 2)
            .cloned()
            .or_else(|| frame_paths.first().cloned());
        let mut key_imgs = Vec::with_capacity(frame_paths.len());
        for p in &frame_paths {
            let img = image::ImageReader::open(p)
                .map_err(|e| AppError::Io(e.to_string()))?
                .decode()
                .map_err(|e| AppError::InvalidArgument(format!("Invalid video frame PNG: {e}")))?
                .to_rgb8();
            key_imgs.push(img);
        }
        let interp_res = run_rife_interpolation(
            key_imgs,
            rife_factor,
            MirrorId::HuggingFace,
            Arc::clone(cancel),
            job_id.to_string(),
            Arc::clone(sink),
        )
        .await;
        let smooth_frames = match interp_res {
            Ok(f) => f,
            Err(err) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(err);
            }
        };
        let count = smooth_frames.len() as u32;
        let tmp_mp4 = tmp_dir.join("output.mp4");
        if let Err(err) = encode_frames_to_mp4(&smooth_frames, fps, &tmp_mp4) {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(err);
        }
        (tmp_mp4, "mp4", "video/mp4", count, mid_thumb)
    } else {
        (tmp_out, "webm", "video/webm", render_frames, None)
    };
    let frames = final_frames_count;

    let root = studio.studio_root(store);
    let folder = req
        .collection_id
        .as_deref()
        .and_then(|cid| store.get_studio_collection(cid).ok())
        .map(|c| c.folder_name);
    let (inbox, thumbs) = StudioStorage::ensure_layout(&root)?;
    let target_dir = match folder.as_deref() {
        Some(f) if !f.trim().is_empty() => {
            let d = root.join(StudioStorage::sanitize_folder_name(f));
            fs::create_dir_all(&d)?;
            d
        }
        _ => inbox,
    };

    let asset_id = Uuid::new_v4().to_string();
    let filename = StudioStorage::build_asset_filename(StudioOperation::Video, &asset_id, out_ext);
    let dest_path = target_dir.join(filename);
    if fs::rename(&final_tmp, &dest_path).is_err() {
        fs::copy(&final_tmp, &dest_path)?;
        let _ = fs::remove_file(&final_tmp);
    }

    let thumb_source = keyframe_thumb
        .as_deref()
        .filter(|p| p.exists())
        .or_else(|| tmp_preview.exists().then_some(tmp_preview.as_path()))
        .or(init_image.as_deref());
    let thumb_path = thumb_source
        .and_then(|src| StudioStorage::generate_thumbnail(src, &thumbs, &asset_id, 384).ok())
        .map(|p| p.to_string_lossy().into_owned());
    let file_size_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
    let _ = fs::remove_dir_all(&tmp_dir);

    let session_id = match req.session_id.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(id) => Some(id.to_string()),
        None => {
            let short_title: String = prompt.chars().take(28).collect();
            store.create_studio_session(&short_title).ok().map(|s| s.id)
        }
    };
    let duration_ms = ((frames as u64 * 1000) / fps.max(1) as u64) as i64;
    let params_json = json!({
        "modelId": model.id,
        "family": model.family,
        "seed": seed,
        "steps": steps,
        "cfg": cfg_scale,
        "frames": frames,
        "fps": fps,
        "rifeFactor": rife_factor,
        "turboLora": turbo_lora.is_some(),
        "mode": if init_image.is_some() { "i2v" } else { "t2v" },
    })
    .to_string();

    let asset = StudioAsset {
        id: asset_id.clone(),
        collection_id: req.collection_id.clone(),
        session_id,
        media_type: StudioMediaType::Video,
        root_asset_id: source_asset
            .as_ref()
            .map(|p| p.root_asset_id.clone())
            .unwrap_or_else(|| asset_id.clone()),
        parent_asset_id: source_asset.as_ref().map(|p| p.id.clone()),
        version_index: 1,
        operation: StudioOperation::Video,
        file_path: dest_path.to_string_lossy().into_owned(),
        thumb_path,
        mime_type: mime_type.to_string(),
        width,
        height,
        duration_ms: Some(duration_ms),
        file_size_bytes,
        model_id: Some(model.id),
        prompt: Some(prompt.to_string()),
        enhanced_prompt: None,
        negative_prompt: req.negative_prompt.clone(),
        params_json,
        elapsed_ms: Some(started.elapsed().as_millis() as i64),
        is_favorite: false,
        tags: Vec::new(),
        created_at_ms: current_timestamp_ms(),
    };
    store.insert_studio_asset(&asset)?;
    Ok(asset)
}

/// Saves a frame captured from `VideoPlayerStage` as a linked image asset for downstream editing.
pub fn extract_video_frame_asset(
    store: &Store,
    root: &Path,
    video_asset_id: &str,
    png_base64: &str,
    timestamp_ms: i64,
) -> Result<StudioAsset, AppError> {
    let video = store.get_studio_asset(video_asset_id)?;
    let folder = video
        .collection_id
        .as_deref()
        .and_then(|cid| store.get_studio_collection(cid).ok())
        .map(|c| c.folder_name);
    let asset_id = Uuid::new_v4().to_string();
    let saved = StudioStorage::import_image_from_base64(
        root,
        folder.as_deref(),
        &asset_id,
        png_base64,
        Some("image/png"),
    )?;
    let next_ver = store
        .get_studio_lineage(&video.root_asset_id)
        .map(|l| l.len() as i64 + 1)
        .unwrap_or(2);
    let params_json = json!({
        "extractedFromVideoId": video.id,
        "timestampMs": timestamp_ms.max(0),
    })
    .to_string();
    let asset = StudioAsset {
        id: asset_id,
        collection_id: video.collection_id,
        session_id: video.session_id,
        media_type: StudioMediaType::Image,
        root_asset_id: video.root_asset_id,
        parent_asset_id: Some(video.id),
        version_index: next_ver,
        operation: StudioOperation::Import,
        file_path: saved.file_path.to_string_lossy().into_owned(),
        thumb_path: Some(saved.thumb_path.to_string_lossy().into_owned()),
        mime_type: saved.mime_type,
        width: saved.width,
        height: saved.height,
        duration_ms: None,
        file_size_bytes: saved.file_size_bytes,
        model_id: None,
        prompt: video.prompt,
        enhanced_prompt: None,
        negative_prompt: None,
        params_json,
        elapsed_ms: None,
        is_favorite: false,
        tags: vec!["video-frame".to_string()],
        created_at_ms: current_timestamp_ms(),
    };
    store.insert_studio_asset(&asset)?;
    Ok(asset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    #[test]
    fn builds_sdcpp_video_args_for_t2v_moe_and_i2v() {
        let mut comp = HashMap::new();
        comp.insert("high_noise_diffusion".to_string(), "C:\\m\\hi.gguf".to_string());
        comp.insert("t5xxl".to_string(), "C:\\m\\umt5.gguf".to_string());
        comp.insert("clip_vision".to_string(), "C:\\m\\clip_h.safetensors".to_string());
        comp.insert("vae".to_string(), "C:\\m\\wan_vae.safetensors".to_string());
        let profile = match_studio_model_profile("wan2.2-t2v-a14b");
        let primary = PathBuf::from("C:\\m\\lo.gguf");
        let init = PathBuf::from("C:\\m\\first.png");
        let out = PathBuf::from("C:\\m\\out.webm");
        let inv = VideoCliInvocation {
            primary_path: &primary,
            components: &comp,
            profile: &profile,
            prompt: "ocean waves at sunset <lora:low:1.00><lora:|high_noise|high:1.00>",
            negative_prompt: Some("blurry"),
            init_image: Some(&init),
            width: 832,
            height: 480,
            frames: 33,
            fps: 16,
            steps: 4,
            high_noise_steps: Some(4),
            cfg_scale: 3.5,
            flow_shift_override: Some(3.0),
            seed: 42,
            attn_type: Some("off,diffusion=flash"),
            lora_model_dir: Some(Path::new("C:\\m\\loras")),
            offload_to_cpu: true,
            mmap: true,
            params_backend: Some("diffusion=disk"),
            segmented_compute: Some("on"),
            max_vram_gib: Some(8),
            batched_cfg_off: true,
            conv_direct_override: Some("auto,vae=off"),
            cache_mode: None,
            cache_option: None,
            preview_path: None,
            output_path: &out,
        };
        let args = build_sdcpp_video_args(&inv);
        assert!(args.windows(2).any(|w| w == ["-M", "vid_gen"]));
        assert!(args.windows(2).any(|w| w == ["--high-noise-diffusion-model", "C:\\m\\hi.gguf"]));
        assert!(args.windows(2).any(|w| w == ["--clip_vision", "C:\\m\\clip_h.safetensors"]));
        assert!(args.windows(2).any(|w| w == ["--vae-format", "wan"]));
        assert!(args.windows(2).any(|w| w == ["-i", "C:\\m\\first.png"]));
        assert!(args.windows(2).any(|w| w == ["--video-frames", "33"]));
        assert!(args.windows(2).any(|w| w == ["--fps", "16"]));
        assert!(args.windows(2).any(|w| w == ["--high-noise-steps", "4"]));
        assert!(args.windows(2).any(|w| w == ["--flow-shift", "3.00"]));
        assert!(args.windows(2).any(|w| w == ["--attn-type", "off,diffusion=flash"]));
        assert!(args.windows(2).any(|w| w == ["--lora-model-dir", "C:\\m\\loras"]));
        assert!(args.contains(&"--temporal-tiling".to_string()));
        assert!(args.contains(&"--offload-to-cpu".to_string()));
        assert!(args.contains(&"--mmap".to_string()));
        assert!(args.windows(2).any(|w| w == ["--params-backend", "diffusion=disk"]));
        assert!(args.windows(2).any(|w| w == ["--segmented-compute", "on"]));
        assert!(args.windows(2).any(|w| w == ["--max-vram", "8"]));
        assert!(args.windows(2).any(|w| w == ["--batched-cfg", "off"]));
        assert!(args.windows(2).any(|w| w == ["--conv-direct", "auto,vae=off"]));
    }

    #[test]
    fn extract_video_frame_roundtrips_with_lineage() {
        let tmp = std::env::temp_dir().join(format!("openloka_vframe_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&tmp).unwrap();
        let store = Store::open_in_memory().unwrap();
        let video = StudioAsset {
            id: "vid-1".to_string(),
            collection_id: None,
            session_id: None,
            media_type: StudioMediaType::Video,
            root_asset_id: "vid-1".to_string(),
            parent_asset_id: None,
            version_index: 1,
            operation: StudioOperation::Video,
            file_path: tmp.join("demo.webm").to_string_lossy().into_owned(),
            thumb_path: None,
            mime_type: "video/webm".to_string(),
            width: 832,
            height: 480,
            duration_ms: Some(2000),
            file_size_bytes: 1234,
            model_id: None,
            prompt: Some("sunset".to_string()),
            enhanced_prompt: None,
            negative_prompt: None,
            params_json: "{}".to_string(),
            elapsed_ms: Some(500),
            is_favorite: false,
            tags: Vec::new(),
            created_at_ms: 1,
        };
        store.insert_studio_asset(&video).unwrap();

        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 120, 220, 255]));
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        let b64 = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png_bytes)
        );

        let frame = extract_video_frame_asset(&store, &tmp, "vid-1", &b64, 750).unwrap();
        assert_eq!(frame.media_type, StudioMediaType::Image);
        assert_eq!(frame.parent_asset_id.as_deref(), Some("vid-1"));
        assert_eq!(frame.root_asset_id, "vid-1");
        assert!(Path::new(&frame.file_path).exists());
        assert!(frame.thumb_path.as_deref().is_some_and(|p| Path::new(p).exists()));
        let _ = fs::remove_dir_all(&tmp);
    }
}
