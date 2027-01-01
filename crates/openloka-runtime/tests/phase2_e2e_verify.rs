use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::{ImageReader, RgbImage};
use openloka_core::acceleration::classify_hardware;
use openloka_core::fit::{estimate_remote_fit, pick_best_quant_for_repo, BEST_LINEAR_KQUANT_VULKAN};
use openloka_core::gguf::parse_gguf_file;
use openloka_core::speculative::{match_compatible_drafters_for_hardware, DraftCandidateInput};
use openloka_core::{
    BackendKind, EngineKind, EngineRecord, HardwareSnapshot, MirrorId, ModelRecord,
    ModelSourceType, RemoteModelResult, SamplingOverrides, ScannedModel, StudioEngineKind,
    StudioGenerateRequest, StudioModelRecord, StudioModelRole, StudioModelSource, ThinkingBudget,
};
use openloka_runtime::chat::ChatService;
use openloka_runtime::engine::controller::RuntimeController;
use openloka_runtime::engine::ActiveProcessSlot;
use openloka_runtime::events::{EventSink, RecordingEventSink};
use openloka_runtime::fabric::{list_perf_profiles, sample_process_page_faults};
use openloka_runtime::hardware::create_hardware_probe;
use openloka_runtime::store::{resolve_compiled_cache_dir, resolve_slot_cache_dir, Store};
use openloka_runtime::studio::generate::run_generate_image;
use openloka_runtime::studio::onnx_runtime::{
    acquire_cached_session, ensure_onnx_dylib, ensure_onnx_initialized, resolve_onnx_dir,
};
use openloka_runtime::studio::rife::{ensure_rife_model, run_rife_interpolation};
use openloka_runtime::studio::sdcpp::{find_sdcpp_binary, resolve_sd_attn_type, resolve_sdcpp_dir};
use openloka_runtime::studio::video_mux::encode_frames_to_mp4;
use openloka_runtime::studio::StudioService;
use serde_json::json;

const OUT_DIR: &str = r"C:\Users\fortu\.gemini\antigravity\brain\79723b5a-4391-4459-b589-41ecf1c68041\scratch\p2_e2e";

fn local_appdata() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA missing")).join("OpenLoka")
}

async fn wait_chat_done(sink: &RecordingEventSink, req_id: &str, timeout: Duration) -> serde_json::Value {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(payload) = sink
            .events_named("chat://done")
            .into_iter()
            .rev()
            .find(|p| p.get("requestId").and_then(|v| v.as_str()) == Some(req_id))
        {
            return payload;
        }
        if let Some(payload) = sink
            .events_named("chat://error")
            .into_iter()
            .rev()
            .find(|p| p.get("requestId").and_then(|v| v.as_str()) == Some(req_id))
        {
            panic!("chat://error for {req_id}: {payload}");
        }
        if Instant::now() > deadline {
            panic!("Timed out waiting for chat://done ({req_id})");
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

fn make_remote(filename: &str, size_bytes: u64, hw: &HardwareSnapshot) -> RemoteModelResult {
    let fit = estimate_remote_fit(hw, filename, size_bytes);
    let quant_label = openloka_core::quant::extract_quant_label(filename, None);
    RemoteModelResult {
        repo_id: "unsloth/Gemma-4-12B-GGUF".to_string(),
        filename: filename.to_string(),
        size_bytes,
        shard_count: 1,
        quant_label,
        quant_quality_tier: fit.quant_tier,
        downloads: 5000,
        mirror: MirrorId::HuggingFace,
        fit,
        is_best_for_hardware: false,
        expected_sha256: None,
        security: None,
        traits: Vec::new(),
        repo_updated_at_ms: None,
        updated_at_ms: None,
        update_summary: None,
        is_latest_update: false,
    }
}

#[tokio::test]
#[ignore = "Real-hardware Phase 2 E2E verification across local Qwen3-4B, Z-Image-Turbo, RIFE ONNX, and Media Foundation"]
async fn phase2_e2e_verify() {
    let out_dir = PathBuf::from(OUT_DIR);
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).expect("create out_dir");

    let db_path = out_dir.join("e2e_test.db");
    let store = Store::open(&db_path).expect("open temp store");
    let studio_root = out_dir.join("studio_root");
    fs::create_dir_all(&studio_root).unwrap();
    store
        .set_setting("studio_root", &json!(studio_root.to_string_lossy()))
        .unwrap();

    let hw = create_hardware_probe().snapshot().await.expect("hw probe");
    let hw_class = classify_hardware(&hw, hw.recommended_backend);
    println!(
        "=== HW: backend={:?}, class={:?}, cpu={}, ram={:.1} GiB ===",
        hw.recommended_backend,
        hw_class,
        hw.cpu_brand,
        hw.total_ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    );

    let root = local_appdata();
    let llama_bin = root
        .join("engines")
        .join("llama.cpp_b13638_vulkan")
        .join("llama-server.exe");
    let qwen_path = root
        .join("models")
        .join("studio")
        .join("shared")
        .join("Qwen3-4B-Q4_K_M.gguf");
    assert!(llama_bin.exists(), "missing {}", llama_bin.display());
    assert!(qwen_path.exists(), "missing {}", qwen_path.display());

    // ── SUITE C: Real OptimalVariantResolver + DFlash hardware-class guard ───
    println!("\n=== SUITE C: OptimalVariantResolver + DFlash Guard ===");
    let mut repo_files = vec![
        make_remote("Gemma-4-12B-UD-IQ4_XS.gguf", 6_500_000_000, &hw),
        make_remote("Gemma-4-12B-Q4_K_M.gguf", 7_200_000_000, &hw),
    ];
    pick_best_quant_for_repo(&hw, &mut repo_files);
    let winner = repo_files.iter().find(|r| r.is_best_for_hardware).expect("winner");
    println!(
        "OptimalVariant winner: {} | best_reason_code={:?}",
        winner.filename, winner.fit.best_reason_code
    );
    assert_eq!(winner.filename, "Gemma-4-12B-Q4_K_M.gguf");
    assert_eq!(
        winner.fit.best_reason_code.as_deref(),
        Some(BEST_LINEAR_KQUANT_VULKAN)
    );

    let qwen_meta = parse_gguf_file(&qwen_path).expect("parse Qwen3-4B gguf");
    let dflash_cand = vec![DraftCandidateInput {
        path: "Qwen3-4B-DFlash.Q8_0.gguf".to_string(),
        display_name: "Qwen3-4B-DFlash".to_string(),
        architecture: "dflash".to_string(),
        tokenizer_model: None,
        vocab_size: None,
        size_bytes: 550 * 1024 * 1024,
    }];
    let matched_dflash = match_compatible_drafters_for_hardware(&qwen_meta, &dflash_cand, Some(hw_class));
    println!(
        "DFlash guard on real Qwen3-4B ({:.2} GiB) + 550 MiB draft ({:?}): matched={}",
        qwen_meta.total_file_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        hw_class,
        matched_dflash.len()
    );
    assert!(matched_dflash.is_empty(), "DFlash should be gated out on UMA 4B");

    // ── SUITE A & B: Real Qwen3-4B ThinkingBudget + NVMe KV Pool + perf_profiles ───
    println!("\n=== SUITE A: ThinkingBudget (Deep vs Off vs Auto) ===");
    let engine_rec = EngineRecord {
        id: "eng-e2e".to_string(),
        kind: EngineKind::LlamaCpp,
        version: "b13638".to_string(),
        backend: BackendKind::Vulkan,
        binary_path: llama_bin.to_string_lossy().into_owned(),
        sha256: None,
        is_active: true,
        installed_at_ms: 1,
    };
    store.upsert_engine(&engine_rec).unwrap();
    store.set_active_engine(&engine_rec.id).unwrap();

    let model_id = "model-qwen3-4b-e2e".to_string();
    let scanned = ScannedModel {
        id: model_id.clone(),
        display_name: "Qwen3-4B-Q4_K_M".to_string(),
        path: qwen_path.to_string_lossy().into_owned(),
        source_type: ModelSourceType::Custom,
        directory_id: None,
        metadata: qwen_meta.clone(),
    };
    store.upsert_scanned_models(&[scanned]).unwrap();
    let model_rec: ModelRecord = store.get_model(&model_id).unwrap();

    let slot = ActiveProcessSlot::new();
    let runtime = RuntimeController::new(slot);
    let rec_sink = Arc::new(RecordingEventSink::default());
    let sink: Arc<dyn EventSink> = rec_sink.clone();
    let start_t = Instant::now();
    let status = runtime
        .start_model(&model_rec, &engine_rec, &hw, None, Arc::clone(&sink))
        .await
        .expect("start_model failed");
    println!(
        "llama-server started in {} ms | state={:?} | slot_save_path={:?}",
        start_t.elapsed().as_millis(),
        status.state,
        status.plan.as_ref().and_then(|p| p.slot_save_path.as_deref())
    );
    let compiled_cache = resolve_compiled_cache_dir();
    println!(
        "compiled_cache_dir exists={} ({})",
        compiled_cache.exists(),
        compiled_cache.display()
    );
    let active_pid = runtime.active_pid().await.expect("expected active pid");
    let pf_start = sample_process_page_faults(active_pid);
    println!("Windows PID={active_pid} initial PageFaultCount={pf_start:?}");
    assert!(pf_start.is_some_and(|n| n > 0));

    let chat = ChatService::new();
    let prompt = "請把「今天天氣很好，適合去公園散步。」翻譯成英文，只要給翻譯結果就好。";

    for (label, budget) in [
        ("Deep", ThinkingBudget::Deep),
        ("Off", ThinkingBudget::Off),
        ("Auto", ThinkingBudget::Auto),
    ] {
        let conv = store
            .create_conversation(Some(label), Some(&model_id), None, None)
            .unwrap();
        let ov = SamplingOverrides {
            temperature: Some(0.0),
            top_p: None,
            top_k: None,
            min_p: None,
            repeat_penalty: None,
            max_tokens: Some(512),
            strip_history_thinking: None,
            thinking_budget: Some(budget),
        };
        let req_id = chat
            .send_chat_message(
                store.clone(),
                runtime.clone(),
                conv.id.clone(),
                prompt.to_string(),
                Some(ov),
                None,
                None,
                Arc::clone(&sink),
            )
            .await
            .expect("send_chat_message failed");
        let done = wait_chat_done(&rec_sink, &req_id, Duration::from_secs(120)).await;
        let msgs = store.get_messages(&conv.id).unwrap();
        let assistant = msgs.last().unwrap();
        let think_len = assistant.thinking_content.as_deref().map(str::len).unwrap_or(0);
        println!(
            "  [{label}] metrics={} | think_chars={think_len} | content={:?}",
            done["metrics"],
            assistant.content.trim()
        );
    }

    // ── SUITE B: Multi-Project NVMe KV Cache Pool + perf_profiles ───
    println!("\n=== SUITE B: NVMe KV Cache Pool + SQLite perf_profiles ===");
    let slot_dir = resolve_slot_cache_dir();
    let static_sys_a = format!(
        "You are OpenLoka Architecture Assistant. Memorize this project manual carefully. {}",
        "Module A handles Vulkan shader caching, linear K-quant selection, and NVMe prefix slot persistence for low-latency local inference. "
            .repeat(28)
    );
    let conv_a = store
        .create_conversation(Some("KV-A"), Some(&model_id), Some(&static_sys_a), None)
        .unwrap();
    let off_ov = SamplingOverrides {
        temperature: Some(0.0),
        top_p: None,
        top_k: None,
        min_p: None,
        repeat_penalty: None,
        max_tokens: Some(48),
        strip_history_thinking: None,
        thinking_budget: Some(ThinkingBudget::Off),
    };
    let req_a1 = chat
        .send_chat_message(
            store.clone(),
            runtime.clone(),
            conv_a.id.clone(),
            "Briefly summarize Module A in one sentence.".to_string(),
            Some(off_ov.clone()),
            None,
            None,
            Arc::clone(&sink),
        )
        .await
        .unwrap();
    let done_a1 = wait_chat_done(&rec_sink, &req_a1, Duration::from_secs(120)).await;
    tokio::time::sleep(Duration::from_millis(2000)).await;
    println!("  [KV Conv-A Q1 cold] metrics={}", done_a1["metrics"]);

    let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite for kv check");
    let kv_rows: Vec<(String, i64)> = {
        let mut stmt = conn
            .prepare("SELECT slot_filename, size_bytes FROM kv_slot_entries WHERE conversation_id = ?1")
            .unwrap();
        stmt.query_map([&conv_a.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    drop(conn);
    println!("  kv_slot_entries for Conv-A: {kv_rows:?} (slot_dir={})", slot_dir.display());
    for (fname, sz) in &kv_rows {
        let p = slot_dir.join(fname);
        println!("    slot file exists={} disk_bytes={} ({:.2} MiB)", p.exists(), sz, *sz as f64 / (1024.0 * 1024.0));
    }

    // Evict slot 0 with Conv-B
    let conv_b = store
        .create_conversation(
            Some("KV-B"),
            Some(&model_id),
            Some("You are a culinary chef writing short French recipes. Ignore software engineering."),
            None,
        )
        .unwrap();
    let req_b1 = chat
        .send_chat_message(
            store.clone(),
            runtime.clone(),
            conv_b.id.clone(),
            "Name one French soup.".to_string(),
            Some(off_ov.clone()),
            None,
            None,
            Arc::clone(&sink),
        )
        .await
        .unwrap();
    let _ = wait_chat_done(&rec_sink, &req_b1, Duration::from_secs(120)).await;
    tokio::time::sleep(Duration::from_millis(800)).await;

    // Switch back to Conv-A -> should restore slot from NVMe!
    let req_a2 = chat
        .send_chat_message(
            store.clone(),
            runtime.clone(),
            conv_a.id.clone(),
            "Give one keyword from Module A.".to_string(),
            Some(off_ov),
            None,
            None,
            Arc::clone(&sink),
        )
        .await
        .unwrap();
    let done_a2 = wait_chat_done(&rec_sink, &req_a2, Duration::from_secs(120)).await;
    println!("  [KV Conv-A Q2 after switch-back] metrics={}", done_a2["metrics"]);

    let pf_end = sample_process_page_faults(active_pid);
    println!("Windows PID={active_pid} final PageFaultCount={pf_end:?}");

    let profiles = list_perf_profiles(&store, 10).unwrap();
    println!("SQLite perf_profiles rows ({}): {:?}", profiles.len(), profiles);
    assert!(!profiles.is_empty(), "expected perf_profiles rows written");

    let stop_status = runtime.stop_model(Arc::clone(&sink)).await.unwrap();
    println!("llama-server stopped: state={:?}", stop_status.state);
    assert!(!runtime.is_running().await);

    // ── SUITE D: Real Studio sd-server (--attn-type off,diffusion=flash) ───
    println!("\n=== SUITE D: Studio sd-server (--attn-type off,diffusion=flash) Cold vs Warm ===");
    let sd_bin = find_sdcpp_binary(&resolve_sdcpp_dir()).expect("sd-cli missing");
    let resolved_attn = resolve_sd_attn_type(&sd_bin, hw.recommended_backend);
    println!("resolve_sd_attn_type({:?}) = {:?}", hw.recommended_backend, resolved_attn);
    assert_eq!(resolved_attn.as_deref(), Some("off,diffusion=flash"));

    let z_path = root
        .join("models")
        .join("studio")
        .join("z-image-turbo-q4")
        .join("z_image_turbo-Q4_K_M.gguf");
    let ae_path = root
        .join("models")
        .join("studio")
        .join("shared")
        .join("ae.safetensors");
    let mut comps = HashMap::new();
    comps.insert("is_modular".to_string(), "true".to_string());
    comps.insert("llm".to_string(), qwen_path.to_string_lossy().into_owned());
    comps.insert("vae".to_string(), ae_path.to_string_lossy().into_owned());
    let z_model = StudioModelRecord {
        id: "z-image-turbo-e2e".to_string(),
        display_name: "Z-Image-Turbo".to_string(),
        family: "z-image-turbo".to_string(),
        role: StudioModelRole::T2i,
        engine_kind: StudioEngineKind::SdCpp,
        source_type: StudioModelSource::Downloaded,
        primary_path: z_path.to_string_lossy().into_owned(),
        components_json: serde_json::to_string(&comps).unwrap(),
        total_size_bytes: fs::metadata(&z_path).unwrap().len(),
        quant_label: Some("Q4_K_M".to_string()),
        created_at_ms: 1,
    };
    store.upsert_studio_model(&z_model).unwrap();

    let studio = StudioService::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let gen_req = StudioGenerateRequest {
        model_id: z_model.id.clone(),
        prompt: "a clean red ceramic mug on a warm oak desk, morning sunlight, minimal photography".to_string(),
        negative_prompt: None,
        reference_asset_id: None,
        width: 512,
        height: 512,
        steps: Some(6),
        cfg_scale: Some(1.0),
        sampler: Some("euler".to_string()),
        seed: Some(42),
        batch_count: Some(1),
        denoise_strength: None,
        collection_id: None,
        session_id: None,
        use_accelerator_lora: None,
    };
    let t1 = Instant::now();
    let r1 = run_generate_image(&studio, &store, &runtime, &gen_req, &cancel, "e2e-sd-1", &sink)
        .await
        .expect("Studio cold gen failed");
    println!(
        "  [Studio Run 1 cold] elapsed={} ms | file={}",
        t1.elapsed().as_millis(),
        r1[0].file_path
    );
    let t2 = Instant::now();
    let r2 = run_generate_image(&studio, &store, &runtime, &gen_req, &cancel, "e2e-sd-2", &sink)
        .await
        .expect("Studio warm gen failed");
    println!(
        "  [Studio Run 2 warm] elapsed={} ms | file={}",
        t2.elapsed().as_millis(),
        r2[0].file_path
    );
    let studio_warm_out = out_dir.join("studio_warm.png");
    fs::copy(&r2[0].file_path, &studio_warm_out).unwrap();
    studio.sd_server().unload(Some(&sink)).await;

    // ── SUITE E: Real 18.65 MB RIFE ONNX + Windows Media Foundation H.264 MP4 ───
    println!("\n=== SUITE E: Real RIFE ONNX + Windows Media Foundation H.264 MP4 ===");
    let onnx_dir = resolve_onnx_dir();
    let dylib = ensure_onnx_dylib(&onnx_dir, "e2e-rife", &sink)
        .await
        .expect("ensure_onnx_dylib failed");
    let rife_model = ensure_rife_model(MirrorId::HuggingFace, "e2e-rife", &sink)
        .await
        .expect("ensure_rife_model failed");
    println!(
        "RIFE model ready: {} ({:.2} MiB)",
        rife_model.display(),
        fs::metadata(&rife_model).unwrap().len() as f64 / (1024.0 * 1024.0)
    );

    // Inspect exact ONNX input/output metadata so we catch any tensor signature mismatch!
    {
        let dylib_c = dylib.clone();
        let rife_c = rife_model.clone();
        tokio::task::spawn_blocking(move || {
            ensure_onnx_initialized(&dylib_c).unwrap();
            let (sess_arc, _) = acquire_cached_session(&rife_c, true).unwrap();
            let sess = sess_arc.lock().unwrap();
            for (i, inp) in sess.inputs().iter().enumerate() {
                println!("  RIFE INPUT[{i}]: name={:?} dtype={:?}", inp.name(), inp.dtype());
            }
            for (i, out) in sess.outputs().iter().enumerate() {
                println!("  RIFE OUTPUT[{i}]: name={:?} dtype={:?}", out.name(), out.dtype());
            }
        })
        .await
        .unwrap();
    }

    let base_img = ImageReader::open(&studio_warm_out)
        .unwrap()
        .decode()
        .unwrap()
        .to_rgb8();
    let key_frames: Vec<RgbImage> = (0..5)
        .map(|i| {
            let x0 = i * 24;
            image::imageops::crop_imm(&base_img, x0, 64, 384, 384).to_image()
        })
        .collect();
    let rife_t = Instant::now();
    let smooth_frames = run_rife_interpolation(
        key_frames,
        2,
        MirrorId::HuggingFace,
        Arc::clone(&cancel),
        "e2e-rife".to_string(),
        Arc::clone(&sink),
    )
    .await
    .expect("run_rife_interpolation failed");
    let rife_ms = rife_t.elapsed().as_millis();
    println!(
        "  RIFE 2x OK: {} -> {} frames in {} ms ({:.1} ms/generated_frame)",
        5,
        smooth_frames.len(),
        rife_ms,
        rife_ms as f64 / 4.0
    );
    assert_eq!(smooth_frames.len(), 9);
    smooth_frames[0].save(out_dir.join("orig_0.png")).unwrap();
    smooth_frames[1].save(out_dir.join("rife_mid.png")).unwrap();
    smooth_frames[2].save(out_dir.join("orig_1.png")).unwrap();

    let mp4_path = out_dir.join("rife_test.mp4");
    let mux_t = Instant::now();
    encode_frames_to_mp4(&smooth_frames, 16, &mp4_path).expect("encode_frames_to_mp4 failed");
    let mp4_bytes = fs::read(&mp4_path).unwrap();
    println!(
        "  MP4 mux OK: {} bytes in {} ms | ftyp={:?}",
        mp4_bytes.len(),
        mux_t.elapsed().as_millis(),
        std::str::from_utf8(&mp4_bytes[4..8])
    );
    assert!(mp4_bytes.len() > 2000);
    assert_eq!(&mp4_bytes[4..8], b"ftyp");

    // Clean up KV slot files created inside real slot_cache_dir during this isolated E2E test
    for (fname, _) in &kv_rows {
        let _ = fs::remove_file(slot_dir.join(fname));
    }
    let _ = Path::new("");
}

#[tokio::test]
#[ignore = "Focused real RIFE ONNX 2x+3x + Windows Media Foundation H.264 MP4 verification"]
async fn phase2_rife_e2e_verify() {
    let out_dir = PathBuf::from(OUT_DIR);
    let src_path = out_dir.join("studio_warm.png");
    assert!(src_path.exists(), "missing studio_warm.png");
    let rec_sink = Arc::new(RecordingEventSink::default());
    let sink: Arc<dyn EventSink> = rec_sink.clone();
    let cancel = Arc::new(AtomicBool::new(false));

    let base_img = ImageReader::open(&src_path).unwrap().decode().unwrap().to_rgb8();
    let key_frames: Vec<RgbImage> = (0..5)
        .map(|i| image::imageops::crop_imm(&base_img, i * 24, 64, 384, 384).to_image())
        .collect();

    // Test 2x
    let t2 = Instant::now();
    let out_2x = run_rife_interpolation(
        key_frames.clone(),
        2,
        MirrorId::HuggingFace,
        Arc::clone(&cancel),
        "e2e-rife-2x".to_string(),
        Arc::clone(&sink),
    )
    .await
    .expect("RIFE 2x failed");
    let ms_2x = t2.elapsed().as_millis();
    println!("RIFE 2x OK: {} -> {} frames in {} ms ({:.1} ms/gen)", key_frames.len(), out_2x.len(), ms_2x, ms_2x as f64 / 4.0);
    assert_eq!(out_2x.len(), 9);
    out_2x[0].save(out_dir.join("orig_0.png")).unwrap();
    out_2x[1].save(out_dir.join("rife_mid.png")).unwrap();
    out_2x[2].save(out_dir.join("orig_1.png")).unwrap();

    // Test 3x (exercises timestep=[1,1,1,1] at 1/3 and 2/3!)
    let t3 = Instant::now();
    let out_3x = run_rife_interpolation(
        key_frames.clone(),
        3,
        MirrorId::HuggingFace,
        Arc::clone(&cancel),
        "e2e-rife-3x".to_string(),
        Arc::clone(&sink),
    )
    .await
    .expect("RIFE 3x failed");
    let ms_3x = t3.elapsed().as_millis();
    println!("RIFE 3x OK: {} -> {} frames in {} ms ({:.1} ms/gen)", key_frames.len(), out_3x.len(), ms_3x, ms_3x as f64 / 8.0);
    assert_eq!(out_3x.len(), 13);

    // Mux 3x smooth clip into real H.264 MP4
    let mp4_path = out_dir.join("rife_test.mp4");
    let mux_t = Instant::now();
    encode_frames_to_mp4(&out_3x, 24, &mp4_path).expect("MP4 mux failed");
    let mp4_bytes = fs::read(&mp4_path).unwrap();
    println!(
        "MP4 24fps mux OK: {} bytes in {} ms | ftyp={:?}",
        mp4_bytes.len(),
        mux_t.elapsed().as_millis(),
        std::str::from_utf8(&mp4_bytes[4..8])
    );
    assert!(mp4_bytes.len() > 2000);
    assert_eq!(&mp4_bytes[4..8], b"ftyp");
}
