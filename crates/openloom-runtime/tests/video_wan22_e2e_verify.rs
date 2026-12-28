use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use base64::Engine as _;
use openloom_core::{MirrorId, StudioGenerateVideoRequest, StudioMediaType};
use openloom_runtime::engine::controller::RuntimeController;
use openloom_runtime::engine::ActiveProcessSlot;
use openloom_runtime::events::{EventSink, RecordingEventSink};
use openloom_runtime::hardware::create_hardware_probe;
use openloom_runtime::store::{resolve_managed_models_dir, Store};
use openloom_runtime::studio::accelerators::install_accelerator_pack;
use openloom_runtime::studio::catalog::download_catalog_model;
use openloom_runtime::studio::lora::{detect_matching_turbo_lora, resolve_studio_loras_dir};
use openloom_runtime::studio::video::{extract_video_frame_asset, run_generate_video};
use openloom_runtime::studio::StudioService;
use serde_json::json;

fn scratch_dir() -> PathBuf {
    std::env::temp_dir().join("openloom_wan22_e2e")
}

fn is_valid_mp4_bytes(bytes: &[u8]) -> (bool, bool, bool) {
    let has_ftyp = bytes.windows(4).any(|w| w == b"ftyp");
    let has_moov = bytes.windows(4).any(|w| w == b"moov");
    let has_avc1 = bytes.windows(4).any(|w| w == b"avc1");
    (has_ftyp, has_moov, has_avc1)
}

#[tokio::test]
#[ignore = "Real-hardware Wan 2.2 A14B + dual-expert 4-step LoRA + RIFE ONNX + MF MP4 verification"]
async fn video_wan22_e2e_verify() {
    let scratch = scratch_dir();
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).expect("create scratch dir");

    let db_path = scratch.join("e2e_video.db");
    let store = Store::open(&db_path).expect("open isolated temp store");
    let studio_root = scratch.join("studio_root");
    fs::create_dir_all(&studio_root).unwrap();
    store
        .set_setting("studio_root", &json!(studio_root.to_string_lossy()))
        .unwrap();

    let hw = create_hardware_probe().snapshot().await.expect("hw probe");
    println!(
        "=== HW: backend={:?}, cpu={}, ram={:.1} GiB ===",
        hw.recommended_backend,
        hw.cpu_brand,
        hw.total_ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    );

    let managed_models = resolve_managed_models_dir();
    let loras_dir = resolve_studio_loras_dir();
    let sink: Arc<dyn EventSink> = Arc::new(RecordingEventSink::new());
    let cancel = Arc::new(AtomicBool::new(false));

    // Step 1: Download Wan 2.2 A14B MoE catalog model (skips already-downloaded files).
    let dl_start = Instant::now();
    let mut last_pct_logged: u32 = 0;
    println!("=== Step 1: Ensuring wan2.2-t2v-a14b-q4 weights in {} ===", managed_models.display());
    let model_rec = download_catalog_model(
        &managed_models,
        "wan2.2-t2v-a14b-q4",
        MirrorId::HuggingFace,
        None,
        "wan22-dl",
        &cancel,
        None,
        8,
        &sink,
        move |p| {
            let pct = if p.total_bytes > 0 {
                ((p.downloaded_bytes as f64 / p.total_bytes as f64) * 100.0) as u32
            } else {
                0
            };
            if pct >= last_pct_logged + 10 || pct == 100 {
                last_pct_logged = pct;
                println!(
                    "  [DL {}/{}] {} — {}% ({:.1}/{:.1} MiB @ {:.1} MiB/s)",
                    p.completed_files,
                    p.total_files,
                    p.current_file,
                    pct,
                    p.downloaded_bytes as f64 / (1024.0 * 1024.0),
                    p.total_bytes as f64 / (1024.0 * 1024.0),
                    p.speed_bps as f64 / (1024.0 * 1024.0),
                );
            }
        },
    )
    .await
    .expect("wan2.2-t2v-a14b-q4 download failed");
    println!(
        "=== Step 1 DONE in {:.1}s: primary={} ===",
        dl_start.elapsed().as_secs_f64(),
        model_rec.primary_path
    );
    store
        .upsert_studio_model(&model_rec)
        .expect("insert video model into temp store");

    // Step 2: Install official SHA-256-pinned dual-expert 4-step LightX2V LoRA pack.
    let lora_start = Instant::now();
    println!("=== Step 2: Installing wan2.2-t2v-a14b-lightning-4step into {} ===", loras_dir.display());
    let pack = install_accelerator_pack(
        &loras_dir,
        "wan2.2-t2v-a14b-lightning-4step",
        MirrorId::HuggingFace,
        None,
        8,
        &cancel,
        "wan22-lora",
        &sink,
    )
    .await
    .expect("wan2.2 dual-expert LoRA install failed");
    assert!(pack.installed, "pack must report installed=true");
    let turbo = detect_matching_turbo_lora(&loras_dir, "wan2.2-t2v-a14b")
        .expect("expected dual-expert turbo lora to be detected");
    assert!(turbo.high_noise.is_some(), "expected high_noise expert LoRA");
    println!(
        "=== Step 2 DONE in {:.1}s: tags={} steps={} hi_steps={:?} cfg={} flow_shift={:?} ===",
        lora_start.elapsed().as_secs_f64(),
        turbo.format_prompt_tags(),
        turbo.recommended_steps,
        turbo.recommended_high_noise_steps,
        turbo.recommended_cfg,
        turbo.recommended_flow_shift,
    );

    // Step 3: Run real Wan 2.2 A14B + 4-step dual LoRA + RIFE ONNX 2x + MF H.264 MP4 generation.
    let studio = StudioService::new();
    let runtime = RuntimeController::new(ActiveProcessSlot::new());
    let req = StudioGenerateVideoRequest {
        model_id: model_rec.id.clone(),
        prompt: "A serene golden-hour mountain lake with gentle rippling water and drifting mist, cinematic lighting".to_string(),
        negative_prompt: None,
        source_asset_id: None,
        width: 640,
        height: 368,
        frames: 17,
        fps: 16,
        interpolate_factor: Some(2),
        use_accelerator_lora: Some(true),
        steps: None,
        cfg_scale: None,
        seed: Some(42),
        collection_id: None,
        session_id: None,
    };
    let gen_start = Instant::now();
    println!("=== Step 3: Running real Wan 2.2 A14B vid_gen (640x368, 17f @ 16fps, RIFE 2x -> 9 keyframes) ===");
    let asset = run_generate_video(
        &studio,
        &store,
        &runtime,
        &req,
        &cancel,
        "wan22-gen",
        &sink,
    )
    .await
    .expect("run_generate_video failed");
    println!(
        "=== Step 3 DONE in {:.1}s: file={} size={} B mime={} thumb={:?} ===",
        gen_start.elapsed().as_secs_f64(),
        asset.file_path,
        asset.file_size_bytes,
        asset.mime_type,
        asset.thumb_path,
    );

    assert_eq!(asset.media_type, StudioMediaType::Video);
    assert_eq!(asset.mime_type, "video/mp4");
    assert!(asset.file_size_bytes > 10_000, "MP4 too small: {}", asset.file_size_bytes);

    let mp4_bytes = fs::read(&asset.file_path).expect("read generated mp4");
    let (has_ftyp, has_moov, has_avc1) = is_valid_mp4_bytes(&mp4_bytes);
    println!("MP4 atoms: ftyp={has_ftyp} moov={has_moov} avc1={has_avc1}");
    assert!(has_ftyp && has_moov && has_avc1, "Invalid MP4 container atoms");

    // Copy MP4 and thumbnail into scratch for inspection
    let verified_mp4 = scratch.join("verified_wan22.mp4");
    fs::copy(&asset.file_path, &verified_mp4).unwrap();

    let thumb_path = PathBuf::from(asset.thumb_path.clone().expect("thumb_path missing"));
    assert!(thumb_path.exists(), "thumb file does not exist");
    let verified_thumb = scratch.join("verified_thumb.png");
    fs::copy(&thumb_path, &verified_thumb).unwrap();

    // Check thumbnail is not pure black / blank
    let thumb_img = image::ImageReader::open(&verified_thumb)
        .unwrap()
        .decode()
        .unwrap()
        .to_rgb8();
    let mut sum: u64 = 0;
    let mut min_v: u8 = 255;
    let mut max_v: u8 = 0;
    for p in thumb_img.pixels() {
        for c in p.0 {
            sum += c as u64;
            min_v = min_v.min(c);
            max_v = max_v.max(c);
        }
    }
    let avg = sum as f64 / (thumb_img.width() as f64 * thumb_img.height() as f64 * 3.0);
    println!(
        "Thumb stats: {}x{} avg_luma={:.1} min={min_v} max={max_v}",
        thumb_img.width(),
        thumb_img.height(),
        avg
    );
    assert!(max_v > min_v + 10, "Thumbnail looks uniform/blank!");

    // Step 4: Test extract_video_frame_asset lineage roundtrip
    let thumb_bytes = fs::read(&verified_thumb).unwrap();
    let b64 = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&thumb_bytes)
    );
    let extracted = extract_video_frame_asset(&store, &studio_root, &asset.id, &b64, 500)
        .expect("extract_video_frame_asset failed");
    assert_eq!(extracted.parent_asset_id.as_deref(), Some(asset.id.as_str()));
    assert_eq!(extracted.root_asset_id, asset.root_asset_id);
    println!("=== Step 4 DONE: extracted frame id={} parent={:?} ===", extracted.id, extracted.parent_asset_id);
}
