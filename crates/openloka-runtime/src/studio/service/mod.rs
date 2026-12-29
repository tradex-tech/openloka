mod downloads;
mod engines;
mod library;
mod tools;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::{
    AppError, MirrorId, StudioAcceleratorPack, StudioAsset, StudioDownloadTask,
    StudioRuntimeStatus, StudioSession,
};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::events::EventSink;
use crate::fabric::DerivedArtifactCache;
use crate::store::{resolve_default_studio_root, Store};
use crate::studio::sd_server::SdServerManager;

use downloads::StudioDownloadSpec;

pub(super) const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

/// High-level coordinator for Studio assets, collections, instant editing tools, and batch queues.
#[derive(Clone)]
pub struct StudioService {
    active_jobs: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    active_pauses: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    download_tasks: Arc<std::sync::Mutex<HashMap<String, StudioDownloadTask>>>,
    download_specs: Arc<std::sync::Mutex<HashMap<String, StudioDownloadSpec>>>,
    artifact_cache: Arc<DerivedArtifactCache>,
    sd_server: SdServerManager,
}

impl Default for StudioService {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioService {
    pub fn new() -> Self {
        Self {
            active_jobs: Arc::new(Mutex::new(HashMap::new())),
            active_pauses: Arc::new(Mutex::new(HashMap::new())),
            download_tasks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            download_specs: Arc::new(std::sync::Mutex::new(HashMap::new())),
            artifact_cache: Arc::new(DerivedArtifactCache::default()),
            sd_server: SdServerManager::new(),
        }
    }

    pub fn artifact_cache(&self) -> &Arc<DerivedArtifactCache> {
        &self.artifact_cache
    }

    pub fn sd_server(&self) -> &SdServerManager {
        &self.sd_server
    }

    pub async fn get_runtime_status(&self) -> StudioRuntimeStatus {
        self.sd_server.status().await
    }

    pub async fn unload_runtime(&self, sink: &Arc<dyn EventSink>) {
        self.sd_server.unload(Some(sink)).await;
        crate::studio::onnx_runtime::evict_all_onnx_sessions();
    }

    pub fn studio_idle_unload_minutes(&self, store: &Store) -> i64 {
        store
            .get_setting("studio_idle_unload_minutes")
            .ok()
            .flatten()
            .and_then(|v| v.as_i64())
            .unwrap_or(5)
    }

    // ── Studio Sessions (Left Sidebar History) ───────────────────────────────

    pub fn list_sessions(&self, store: &Store) -> Result<Vec<StudioSession>, AppError> {
        store.list_studio_sessions()
    }

    pub fn create_session(&self, store: &Store, title: &str) -> Result<StudioSession, AppError> {
        store.create_studio_session(title)
    }

    pub fn delete_session(&self, store: &Store, session_id: &str) -> Result<(), AppError> {
        store.delete_studio_session(session_id)
    }

    pub fn list_session_assets(
        &self,
        store: &Store,
        session_id: &str,
    ) -> Result<Vec<StudioAsset>, AppError> {
        store.list_studio_session_assets(session_id)
    }


    pub fn studio_root(&self, store: &Store) -> PathBuf {
        store
            .get_setting("studio_root")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(PathBuf::from))
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(resolve_default_studio_root)
    }

    pub fn default_mirror(&self, store: &Store) -> MirrorId {
        match store
            .get_setting("default_mirror")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .as_deref()
        {
            Some("hf-mirror") => MirrorId::HfMirror,
            Some("modelscope") => MirrorId::ModelScope,
            _ => MirrorId::HuggingFace,
        }
    }

    pub fn hf_token(&self, store: &Store) -> Option<String> {
        store
            .get_setting("hf_token")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.trim().is_empty())
    }

    pub fn default_feather_px(&self, store: &Store) -> u32 {
        store
            .get_setting("studio_default_feather_px")
            .ok()
            .flatten()
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(16)
    }

    pub async fn register_job(&self) -> (String, Arc<AtomicBool>) {
        let id = Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_jobs
            .lock()
            .await
            .insert(id.clone(), Arc::clone(&cancel));
        (id, cancel)
    }

    pub async fn cancel_job(&self, job_id: &str) -> bool {
        if let Some(flag) = self.active_jobs.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub async fn finish_job(&self, job_id: &str) {
        self.active_jobs.lock().await.remove(job_id);
        self.active_pauses.lock().await.remove(job_id);
    }

    // ── Curated 4-Step Accelerator Packs (Lightning / LightX2V LoRA) ─────────

    pub fn list_accelerator_packs(&self) -> Vec<StudioAcceleratorPack> {
        let loras_dir = crate::studio::lora::resolve_studio_loras_dir();
        crate::studio::accelerators::list_accelerator_packs(&loras_dir)
    }

    pub async fn start_install_accelerator_pack(
        &self,
        store: Store,
        pack_id: String,
        mirror: Option<MirrorId>,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();
        tokio::spawn(async move {
            let loras_dir = crate::studio::lora::resolve_studio_loras_dir();
            let chosen_mirror = mirror.unwrap_or_else(|| svc.default_mirror(&store));
            let token = svc.hf_token(&store);
            let concurrency = store.get_download_concurrency();
            let res = crate::studio::accelerators::install_accelerator_pack(
                &loras_dir,
                &pack_id,
                chosen_mirror,
                token.as_deref(),
                concurrency,
                &cancel,
                &jid,
                &sink,
            )
            .await;
            svc.finish_job(&jid).await;
            if let Err(err) = res {
                sink.emit_json(
                    "studio://job-error",
                    serde_json::json!({ "jobId": jid, "error": err.to_payload() }),
                );
            }
        });
        job_id
    }

    pub fn remove_accelerator_pack(&self, pack_id: &str) -> Result<(), AppError> {
        let loras_dir = crate::studio::lora::resolve_studio_loras_dir();
        crate::studio::accelerators::remove_accelerator_pack(&loras_dir, pack_id)
    }


}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use crate::studio::image_ops::encode_image_bytes;
    use crate::studio::onnx_bg::run_remove_background;
    use crate::studio::onnx_erase::run_erase_object;
    use crate::studio::onnx_runtime::resolve_onnx_dir;
    use crate::studio::prompt_enhance::enhance_studio_prompt;
    use crate::studio::sdcpp::{install_sdcpp_release, resolve_sdcpp_dir};
    use crate::studio::upscale::{resolve_realesrgan_dir, run_upscale_image, UpscalePreset};
    use crate::RuntimeController;
    use image::ImageReader;
    use openloka_core::{
        BackendKind, DownloadStatus, QuickEditOps, StudioOperation, StudioPromptMode,
    };
    use std::fs;
    use std::time::Instant;
    use image::{Rgba, RgbaImage};
    use serde_json::json;

    #[tokio::test]
    async fn studio_service_collections_assets_quick_edit_and_cancel() {
        let root = std::env::temp_dir().join(format!(
            "openloka_studio_svc_test_{}",
            Uuid::new_v4().simple()
        ));
        let store = Store::open_in_memory().unwrap();
        store.set_setting("studio_root", &json!(root.to_string_lossy())).unwrap();
        let svc = StudioService::new();
        let _ = tracing_subscriber::fmt()
            .with_env_filter("info")
            .with_test_writer()
            .try_init();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);

        // Job registration and cancellation flag.
        let (jid, flag) = svc.register_job().await;
        assert!(!flag.load(Ordering::SeqCst));
        assert!(svc.cancel_job(&jid).await);
        assert!(flag.load(Ordering::SeqCst));
        svc.finish_job(&jid).await;
        assert!(!svc.cancel_job(&jid).await);

        // Collection create -> import -> quick edit -> rename -> move -> delete to inbox.
        let col = svc.create_collection(&store, "新品海報").unwrap();
        assert!(root.join("新品海報").exists());

        let img = RgbaImage::from_pixel(100, 100, Rgba([40, 80, 120, 255]));
        let (png, _) = encode_image_bytes(&img, "png", 100).unwrap();
        let v1 = svc
            .save_new_asset(
                &store,
                Some(&col.id),
                None,
                StudioOperation::Import,
                &png,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                None,
            )
            .unwrap();

        let v2 = svc
            .run_quick_edit(
                &store,
                &v1.id,
                &QuickEditOps {
                    crop_x: None,
                    crop_y: None,
                    crop_width: None,
                    crop_height: None,
                    resize_width: Some(50),
                    resize_height: Some(50),
                    bg_fill_hex: None,
                    output_format: Some("png".to_string()),
                    quality: Some(90),
                },
                &sink,
            )
            .unwrap();
        assert_eq!(v2.root_asset_id, v1.id);
        assert_eq!(v2.version_index, 2);
        assert_eq!((v2.width, v2.height), (50, 50));

        let renamed = svc.rename_collection(&store, &col.id, "簡報素材").unwrap();
        assert_eq!(renamed.folder_name, "簡報素材");
        assert!(PathBuf::from(store.get_studio_asset(&v1.id).unwrap().file_path).exists());

        svc.delete_collection(&store, &col.id, true).unwrap();
        let after = store.get_studio_asset(&v1.id).unwrap();
        assert!(after.collection_id.is_none());
        assert!(PathBuf::from(&after.file_path).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[ignore = "Live Intel Arc 140T E2E test: downloads ONNX/Real-ESRGAN/sd.cpp into %LOCALAPPDATA%\\OpenLoka\\engines and runs real GPU inference"]
    async fn live_intel_arc_studio_e2e() {
        use crate::engine::ActiveProcessSlot;
        use crate::studio::sdcpp::find_sdcpp_binary;
        use crate::studio::upscale::ensure_realesrgan_installed;
        use image::GrayImage;

        let _ = tracing_subscriber::fmt()
            .with_env_filter("info")
            .with_test_writer()
            .try_init();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        let onnx_dir = resolve_onnx_dir();
        let esrgan_dir = resolve_realesrgan_dir();
        let sdcpp_dir = resolve_sdcpp_dir();

        println!("=== [1/5] LIVE ONNX + DirectML + RMBG-1.4 ===");
        let src_512 = RgbaImage::from_fn(512, 512, |x, y| {
            let dx = x as i32 - 256;
            let dy = y as i32 - 256;
            if dx * dx + dy * dy <= 110 * 110 {
                Rgba([220, 60, 50, 255])
            } else {
                Rgba([240, 240, 240, 255])
            }
        });
        let t0 = Instant::now();
        let bg_out = run_remove_background(
            &onnx_dir,
            &src_512,
            MirrorId::HuggingFace,
            None,
            "live-rmbg",
            &sink,
        )
        .await
        .expect("RMBG-1.4 live run failed");
        let bg_ms = t0.elapsed().as_millis();
        assert_eq!(bg_out.dimensions(), (512, 512));
        let center_a = bg_out.get_pixel(256, 256)[3];
        let corner_a = bg_out.get_pixel(10, 10)[3];
        println!("RMBG-1.4 OK: elapsed={bg_ms}ms center_alpha={center_a} corner_alpha={corner_a}");
        assert!(center_a > 200 || corner_a < 50, "unexpected alpha center={center_a} corner={corner_a}");

        println!("=== [2/5] LIVE ONNX + LaMa-ONNX ===");
        let mut mask = GrayImage::new(512, 512);
        for y in 210..300 {
            for x in 210..300 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let t1 = Instant::now();
        let erase_out = run_erase_object(
            &onnx_dir,
            &src_512,
            &mask,
            16,
            MirrorId::HuggingFace,
            None,
            "live-lama",
            &sink,
        )
        .await
        .expect("LaMa-ONNX live run failed");
        let erase_ms = t1.elapsed().as_millis();
        assert_eq!(erase_out.dimensions(), (512, 512));
        // Unmasked corner pixels must remain bit-for-bit identical.
        assert_eq!(erase_out.get_pixel(10, 10), src_512.get_pixel(10, 10));
        assert_eq!(erase_out.get_pixel(500, 500), src_512.get_pixel(500, 500));
        let center_changed = erase_out.get_pixel(256, 256) != src_512.get_pixel(256, 256);
        println!("LaMa-ONNX OK: elapsed={erase_ms}ms center_changed={center_changed} corner_exact=true");
        assert!(center_changed, "expected masked center pixel to change after LaMa erase");

        println!("=== [3/5] LIVE Real-ESRGAN Vulkan 2x ===");
        let tmp_dir = std::env::temp_dir().join(format!(
            "openloka_live_e2e_{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp_dir).unwrap();
        let src_256 = RgbaImage::from_fn(256, 256, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 180, 255])
        });
        let esr_in = tmp_dir.join("in_256.png");
        let esr_out = tmp_dir.join("out_512.png");
        src_256.save(&esr_in).unwrap();
        let _esr_bin = ensure_realesrgan_installed(&esrgan_dir, "live-esrgan-install", &sink)
            .await
            .expect("Real-ESRGAN install failed");
        let cancel = Arc::new(AtomicBool::new(false));
        let t2 = Instant::now();
        run_upscale_image(
            &esrgan_dir,
            &esr_in,
            &esr_out,
            2,
            UpscalePreset::Photo,
            &cancel,
            "live-esrgan",
            &sink,
        )
        .await
        .expect("Real-ESRGAN upscale failed");
        let esr_ms = t2.elapsed().as_millis();
        let up_img = ImageReader::open(&esr_out).unwrap().decode().unwrap();
        println!("Real-ESRGAN 2x OK: elapsed={esr_ms}ms dims={}x{}", up_img.width(), up_img.height());
        assert_eq!((up_img.width(), up_img.height()), (512, 512));

        println!("=== [4/5] LIVE stable-diffusion.cpp Vulkan install + CLI flag audit ===");
        let t3 = Instant::now();
        let status = install_sdcpp_release(&sdcpp_dir, BackendKind::Vulkan, "live-sdcpp", &sink)
            .await
            .expect("sd.cpp Vulkan install failed");
        let sd_ms = t3.elapsed().as_millis();
        println!(
            "sd.cpp OK: elapsed={sd_ms}ms installed={} version={:?} backend={:?} bin={:?}",
            status.installed, status.version, status.backend, status.binary_path
        );
        let sd_bin = find_sdcpp_binary(&sdcpp_dir).expect("sd-cli binary missing");
        let help_out = std::process::Command::new(&sd_bin)
            .arg("--help")
            .output()
            .expect("failed running sd-cli --help");
        let help_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&help_out.stdout),
            String::from_utf8_lossy(&help_out.stderr)
        );
        let flags = [
            "-m,",
            "--diffusion-model",
            "--vae",
            "--clip_l",
            "--t5xxl",
            "--llm",
            "--llm_vision",
            "-p,",
            "-n,",
            "-W,",
            "-H,",
            "--steps",
            "--cfg-scale",
            "--sampling-method",
            "-s,",
            "-o,",
            "-i,",
            "--strength",
            "--mask",
            "-r,",
            "--diffusion-fa",
            "--offload-to-cpu",
            "--clip-on-cpu",
            "--vae-tiling",
        ];
        for flag in flags {
            let needle = flag.trim_end_matches(',');
            let ok = help_text.contains(needle);
            println!("  FLAG {needle}: {}", if ok { "OK" } else { "MISSING" });
        }

        println!("=== [5/5] LIVE Local LLM Prompt Enhance + VRAM Mutual Exclusion ===");
        let real_db = crate::store::resolve_db_path();
        if real_db.exists() {
            let db_copy = tmp_dir.join("openloka_copy.db");
            fs::copy(&real_db, &db_copy).unwrap();
            for suffix in ["-wal", "-shm"] {
                let sidecar = PathBuf::from(format!("{}{suffix}", real_db.display()));
                if sidecar.exists() {
                    let _ = fs::copy(&sidecar, format!("{}{suffix}", db_copy.display()));
                }
            }
            let store = Store::open(&db_copy).expect("failed opening copied DB");
            let slot = ActiveProcessSlot::new();
            let runtime = RuntimeController::new(slot);
            let t4 = Instant::now();
            let enhanced = enhance_studio_prompt(
                &store,
                &runtime,
                "一隻戴墨鏡的柴犬在東京街頭",
                StudioPromptMode::T2i,
                Some("flux1-schnell"),
                sink.clone(),
            )
            .await;
            let llm_ms = t4.elapsed().as_millis();
            match enhanced {
                Ok(text) => {
                    println!("LLM Enhance OK: elapsed={llm_ms}ms output={text:?}");
                    assert!(!text.trim().is_empty());
                }
                Err(e) => {
                    panic!("LLM Enhance FAILED: {e}");
                }
            }
            let _guard = runtime
                .acquire_heavy_studio_slot(true, sink.clone())
                .await
                .expect("acquire_heavy_studio_slot failed");
            tokio::time::sleep(Duration::from_millis(500)).await;
            let running_after = runtime.is_running().await;
            println!("VRAM Mutual Exclusion OK: running_after_slot={running_after}");
            assert!(!running_after, "expected llama-server to stop after acquiring heavy Studio slot");
        } else {
            println!("Skipped [5/5]: real DB not found at {}", real_db.display());
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[tokio::test]
    async fn discover_resumable_hydrates_paused_studio_download_and_removes_cleanly() {
        use crate::studio::catalog::studio_part_paths;

        let tmp = std::env::temp_dir().join(format!(
            "openloka_studio_resume_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let managed = tmp.join("models");
        let db_path = tmp.join("test.db");
        let store = Store::open(&db_path).unwrap();
        let _ = store.set_setting("managed_models_dir", &json!(managed.to_string_lossy()));

        let model_dir = managed.join("studio").join("z-image-turbo-q4");
        fs::create_dir_all(&model_dir).unwrap();
        let primary = model_dir.join("z_image_turbo-Q4_K_M.gguf");
        let (part, sidecar) = studio_part_paths(&primary);
        let chunk = 16 * 1024 * 1024u64;
        fs::write(&part, b"partial-bytes").unwrap();
        fs::write(
            &sidecar,
            json!({
                "total_bytes": 20 * chunk,
                "chunk_size": chunk,
                "etag": null,
                "completed_chunks": [0, 1, 2],
            })
            .to_string(),
        )
        .unwrap();

        let svc = StudioService::new();
        svc.discover_resumable_downloads(&managed, &store);
        let tasks = svc.list_download_tasks();
        assert_eq!(tasks.len(), 1);
        let task = &tasks[0];
        assert_eq!(task.status, DownloadStatus::Paused);
        assert_eq!(task.repo_id, "z-image-turbo-q4");
        assert_eq!(task.downloaded_bytes, 3 * chunk);

        // Calling discover again must be idempotent (dedup guard).
        svc.discover_resumable_downloads(&managed, &store);
        assert_eq!(svc.list_download_tasks().len(), 1);

        // Removing the hydrated task must delete .part, .part.meta.json, and empty model dir.
        svc.remove_download(&store, &task.job_id).await.unwrap();
        assert!(svc.list_download_tasks().is_empty());
        assert!(!part.exists());
        assert!(!sidecar.exists());
        assert!(!model_dir.exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn list_all_studio_engine_statuses_reports_all_five_engines() {
        let svc = StudioService::new();
        let statuses = svc.list_all_studio_engine_statuses();
        let kinds: Vec<&str> = statuses.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds, vec!["sd.cpp", "onnx", "realesrgan", "ocr", "face_restore"]);
    }
}
