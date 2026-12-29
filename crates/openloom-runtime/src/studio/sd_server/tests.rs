use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::events::{EventSink, RecordingEventSink};
use crate::studio::sd_server::{
    build_sd_server_args, build_sd_server_prompt_with_extra_args, SdServerManager,
};
use crate::studio::sdcpp::SdCppInvocation;

#[test]
fn builds_sd_server_args_with_warm_cache_and_ttl() {
    let inv = SdCppInvocation {
        primary_path: PathBuf::from("C:/m/z_image_turbo-Q4_K_M.gguf"),
        is_modular_diffusion: true,
        vae_path: Some(PathBuf::from("C:/m/ae.safetensors")),
        llm_path: Some(PathBuf::from("C:/m/Qwen3-4B-Q4_K_M.gguf")),
        prompt: "minimal desk".to_string(),
        width: 768,
        height: 1344,
        steps: 8,
        cfg_scale: 1.0,
        sampler: Some("euler".to_string()),
        seed: Some(42),
        flash_attention: true,
        offload_to_cpu: false,
        backend_override: Some("te=cpu".to_string()),
        cache_mode: Some("taylorseer".to_string()),
        cache_option: Some("threshold=0.16,warmup=3".to_string()),
        vae_tiling: true,
        threads: Some(6),
        ..Default::default()
    };
    let args = build_sd_server_args(&inv, Some(300));
    assert!(args.contains(&"--conditioning-cache-size".to_string()));
    assert!(args.contains(&"16".to_string()));
    assert!(args.contains(&"--mmap".to_string()));
    assert!(args.contains(&"--conv-direct".to_string()));
    assert!(args.contains(&"--weight-residency-ttl".to_string()));
    assert!(args.contains(&"300".to_string()));
    assert!(args.contains(&"-t".to_string()));
    assert!(args.contains(&"6".to_string()));
    assert!(args.windows(2).any(|w| w == ["--backend", "te=cpu"]));
    // Cache mode is passed per-request in `<sd_cpp_extra_args>` so 4-step LoRA toggles never restart sd-server.
    assert!(!args.contains(&"--cache-mode".to_string()));
    assert!(args.contains(&"--vae-tiling".to_string()));
    assert!(args.contains(&"--diffusion-fa".to_string()));
    assert!(!args.contains(&"--offload-to-cpu".to_string()));

    let mut modern = inv.clone();
    modern.attn_type = Some("diffusion=sage".to_string());
    let modern_args = build_sd_server_args(&modern, Some(300));
    assert!(modern_args
        .windows(2)
        .any(|w| w == ["--attn-type", "diffusion=sage"]));
    assert!(!modern_args.contains(&"--diffusion-fa".to_string()));

    let prompt_env = build_sd_server_prompt_with_extra_args(&inv);
    assert!(prompt_env.starts_with("minimal desk<sd_cpp_extra_args>"));
    assert!(prompt_env.contains("\"sample_params\":{"));
    assert!(prompt_env.contains("\"sample_steps\":8"));
    assert!(prompt_env.contains("\"sample_method\":\"euler\""));
    assert!(prompt_env.contains("\"txt_cfg\":1.0"));
    assert!(prompt_env.contains("\"seed\":42"));
    assert!(prompt_env.contains("\"cache_mode\":\"taylorseer\""));
    assert!(prompt_env.contains("\"cache_option\":\"threshold=0.16,warmup=3\""));
}

#[test]
fn extracts_single_and_high_noise_lora_tags_into_extra_args_json() {
    let mut inv = SdCppInvocation {
        prompt: "cozy cafe <lora:qwen-image-2.1-lightning-4step:1.00> <lora:|high_noise|hi:0.80>"
            .to_string(),
        lora_model_dir: Some(PathBuf::from("C:/loras")),
        steps: 4,
        cfg_scale: 1.0,
        sampler: Some("euler".to_string()),
        seed: Some(42),
        ..Default::default()
    };
    let env = build_sd_server_prompt_with_extra_args(&inv);
    assert!(env.starts_with("cozy cafe<sd_cpp_extra_args>"));
    assert!(!env.contains("<lora:"));
    let json_str = env
        .split("<sd_cpp_extra_args>")
        .nth(1)
        .and_then(|s| s.strip_suffix("</sd_cpp_extra_args>"))
        .unwrap();
    let val: serde_json::Value = serde_json::from_str(json_str).unwrap();
    let loras = val["lora"].as_array().unwrap();
    assert_eq!(loras.len(), 2);
    assert_eq!(loras[0]["is_high_noise"], false);
    assert_eq!(loras[0]["multiplier"], 1.0);
    assert!(loras[0]["path"]
        .as_str()
        .unwrap()
        .ends_with("qwen-image-2.1-lightning-4step.safetensors"));
    assert_eq!(loras[1]["is_high_noise"], true);
    assert_eq!(loras[1]["multiplier"], 0.8);
    assert!(loras[1]["path"].as_str().unwrap().ends_with("hi.safetensors"));
    assert_eq!(val["cache_mode"], "disabled");

    inv.prompt = "plain prompt".to_string();
    let plain_env = build_sd_server_prompt_with_extra_args(&inv);
    assert!(!plain_env.contains("\"lora\""));
}

#[test]
fn parses_nested_features_capabilities_json() {
    let sample = serde_json::json!({
        "current_mode": "img_gen",
        "supported_modes": ["img_gen", "vid_gen"],
        "features": {
            "cache": true,
            "cancel_generating": true,
            "cancel_queued": true,
            "lora": true
        }
    });
    let caps = SdServerManager::parse_capabilities_json(&sample);
    assert!(caps.cancel_generating);
    assert!(caps.cache);
    assert!(caps.vid_gen);
}

#[tokio::test]
#[ignore = "Real-hardware SdServerManager TaylorSeer + non-destructive interrupt + <1s hot resume verify"]
async fn real_sd_server_non_destructive_cancel_and_hot_resume() {
    let local_app = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
    let base = PathBuf::from(&local_app).join("OpenLoom");
    let srv_bin = base.join("engines").join("sd.cpp").join("sd-server.exe");
    let studio_models = base.join("models").join("studio");
    let diff = studio_models
        .join("qwen-image-2.1-q4")
        .join("qwen_image_2.1-Q4_K.gguf");
    let vae = studio_models
        .join("shared")
        .join("qwen_image_2.1_vae_bf16.safetensors");
    let llm = studio_models
        .join("shared")
        .join("Qwen3VL-8B-Instruct-Q4_K_M.gguf");
    let mmproj = studio_models
        .join("shared")
        .join("mmproj-Qwen3VL-8B-Instruct-F16.gguf");
    assert!(srv_bin.exists(), "missing {}", srv_bin.display());
    assert!(diff.exists(), "missing {}", diff.display());

    let mgr = SdServerManager::new();
    let rec_sink = Arc::new(RecordingEventSink::default());
    let sink: Arc<dyn EventSink> = rec_sink.clone();

    let inv1 = SdCppInvocation {
        primary_path: diff.clone(),
        is_modular_diffusion: true,
        vae_path: Some(vae.clone()),
        llm_path: Some(llm.clone()),
        llm_vision_path: Some(mmproj.clone()),
        prompt: "minimal ceramic teacup on oak table, warm morning light".to_string(),
        width: 384,
        height: 384,
        steps: 18,
        cfg_scale: 2.5,
        sampler: Some("euler".to_string()),
        seed: Some(101),
        attn_type: Some("off,diffusion=flash".to_string()),
        cache_mode: Some("taylorseer".to_string()),
        cache_option: Some("threshold=0.16,warmup=3".to_string()),
        threads: Some(6),
        ..Default::default()
    };

    let cancel1 = Arc::new(AtomicBool::new(false));
    let cancel_trigger = Arc::clone(&cancel1);
    let rec_watch = Arc::clone(&rec_sink);
    let cancel_ts = Arc::new(std::sync::Mutex::new(None::<Instant>));
    let cancel_ts_w = Arc::clone(&cancel_ts);

    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(80)).await;
            let saw_step2 = rec_watch
                .events_named("studio://job-progress")
                .iter()
                .any(|payload| {
                    payload["jobId"] == "job-cancel-1"
                        && payload["phase"] == "generating"
                        && payload["totalSteps"].as_u64() == Some(18)
                        && payload["currentStep"].as_u64().unwrap_or(0) >= 2
                });
            if saw_step2 {
                *cancel_ts_w.lock().unwrap() = Some(Instant::now());
                cancel_trigger.store(true, Ordering::SeqCst);
                break;
            }
        }
    });

    let res1 = mgr
        .generate_t2i(
            &srv_bin,
            "qwen-image-2.1",
            "Qwen-Image-2.1",
            &inv1,
            Some(300),
            &cancel1,
            "job-cancel-1",
            1,
            1,
            &sink,
        )
        .await;
    let cancel_elapsed_ms = cancel_ts
        .lock()
        .unwrap()
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(99999);
    println!(
        "V5-201 Cancel Result: res={:?}, cancel_elapsed_ms={cancel_elapsed_ms}",
        res1.as_ref().map(|b| b.len())
    );
    let active_after_cancel = mgr.status().await.active;
    if res1.is_ok() || !active_after_cancel {
        mgr.unload(None).await;
    }
    assert!(res1.is_err(), "expected Cancelled error");
    assert!(
        active_after_cancel,
        "sd-server must remain alive and warm after non-destructive cancel!"
    );

    // Immediate hot resume with cache_mode=None (simulating 4-step toggle without server restart!)
    let mut inv2 = inv1.clone();
    inv2.steps = 4;
    inv2.cfg_scale = 1.0;
    inv2.cache_mode = None;
    inv2.cache_option = None;
    inv2.seed = Some(202);

    let cancel2 = Arc::new(AtomicBool::new(false));
    let hot_start = Instant::now();
    let rec_watch2 = Arc::clone(&rec_sink);
    let first_sample_ms = Arc::new(std::sync::Mutex::new(None::<u64>));
    let first_sample_w = Arc::clone(&first_sample_ms);
    tokio::spawn(async move {
        for _ in 0..200 {
            tokio::time::sleep(Duration::from_millis(30)).await;
            let saw_sample = rec_watch2
                .events_named("studio://job-progress")
                .iter()
                .any(|payload| {
                    payload["jobId"] == "job-hot-2" && payload["phase"] == "generating"
                });
            if saw_sample {
                *first_sample_w.lock().unwrap() = Some(hot_start.elapsed().as_millis() as u64);
                break;
            }
        }
    });

    let png_bytes = mgr
        .generate_t2i(
            &srv_bin,
            "qwen-image-2.1",
            "Qwen-Image-2.1",
            &inv2,
            Some(300),
            &cancel2,
            "job-hot-2",
            1,
            1,
            &sink,
        )
        .await
        .expect("hot resume 4-step generation");
    let hot_total_ms = hot_start.elapsed().as_millis() as u64;
    let first_step_ms = first_sample_ms.lock().unwrap().unwrap_or(hot_total_ms);
    mgr.unload(None).await;

    println!(
        "V5-201 Hot Resume: first_sampling_step_ms={first_step_ms} ms | total_4step_ms={hot_total_ms} ms | png_bytes={}",
        png_bytes.len()
    );
    assert!(png_bytes.starts_with(b"\x89PNG"), "expected valid PNG output");
    assert!(
        first_step_ms <= 4500 && hot_total_ms <= 16000,
        "expected immediate hot sampling without 40s+ model reload, got first_step={first_step_ms} ms, total={hot_total_ms} ms"
    );
}
