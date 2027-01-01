mod cleanup;
mod download;
mod registry;
mod scanner;
mod search;

pub(crate) const GIB: u64 = 1024 * 1024 * 1024;
pub(crate) const MIB: u64 = 1024 * 1024;

pub use cleanup::{
    cleanup_incomplete_catalog_download, cleanup_incomplete_remote_download,
    discover_resumable_studio_downloads, shared_companions_dir, studio_part_paths,
    ResumableStudioDownload,
};
pub use download::{download_catalog_model, download_remote_studio_model, StudioFileProgress};
pub use registry::{
    build_studio_catalog, catalog_companion_filenames, catalog_display_name,
    remote_companion_filenames, shared_companions_for_family,
};
pub use scanner::scan_local_studio_models;
pub use search::{
    build_scored_studio_repo_results, build_studio_modelscope_body, build_studio_search_url,
    normalize_studio_search_query, parse_studio_repo_files_json, search_remote_studio_models,
};

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use openloka_core::{
        BackendKind, GpuAdapter, HardwareSnapshot, MirrorId, StudioEngineKind,
        StudioModelRecord, StudioModelRole, StudioModelSource,
    };
    use super::cleanup::read_studio_part_bytes;
    use super::*;

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Ultra 9".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * MIB,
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

    #[test]
    fn catalog_computes_hardware_fit_and_marks_installed() {
        let hw = sample_hw();
        let installed = vec![StudioModelRecord {
            id: "m1".to_string(),
            display_name: "SDXL Turbo".to_string(),
            family: "sdxl-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/sd_xl_turbo_1.0_fp16.safetensors".to_string(),
            components_json: "{}".to_string(),
            total_size_bytes: 7 * GIB,
            quant_label: Some("FP16".to_string()),
            created_at_ms: 0,
        }];
        let items = build_studio_catalog(&hw, &installed);
        assert!(items.len() >= 5);
        let turbo = items.iter().find(|i| i.id == "sdxl-turbo-fp16").unwrap();
        assert!(turbo.installed);
        assert_eq!(turbo.installed_model_id.as_deref(), Some("m1"));
    }

    #[test]
    fn scanner_discovers_diffusion_models_and_skips_auxiliary_files() {
        let tmp = std::env::temp_dir().join(format!(
            "openloka_studio_scan_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(tmp.join("diffusion_models")).unwrap();
        fs::create_dir_all(tmp.join("vae")).unwrap();

        fs::write(tmp.join("diffusion_models/flux1-schnell-Q4_K_M.gguf"), b"123").unwrap();
        fs::write(tmp.join("diffusion_models/mmproj-F16.gguf"), b"skip").unwrap();
        fs::write(tmp.join("vae/ae.safetensors"), b"vae").unwrap();

        let found = scan_local_studio_models(&tmp).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].family, "flux1-schnell");
        assert_eq!(found[0].quant_label.as_deref(), Some("Q4_K_M"));
        assert!(found[0].components_json.contains("ae.safetensors"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn studio_remote_file_parser_filters_auxiliary_and_scores_fit() {
        let json = r#"[
            {"type":"file","path":"flux1-schnell-Q4_K_S.gguf","size":6783943712,"lastCommit":{"title":"Dynamic v2","date":"2026-12-28T10:00:00.000Z"}},
            {"type":"file","path":"flux1-schnell-Q8_0.gguf","size":12700000000,"lastCommit":{"title":"Initial quant","date":"2026-12-01T10:00:00.000Z"}},
            {"type":"file","path":"ae.safetensors","size":335000000},
            {"type":"file","path":"t5xxl_fp8_e4m3fn.safetensors","size":4890000000},
            {"type":"file","path":"README.md","size":1200}
        ]"#;
        let files = parse_studio_repo_files_json(MirrorId::HuggingFace, json).unwrap();
        assert_eq!(files.len(), 2);

        let hw = sample_hw();
        let tmp = std::env::temp_dir().join(format!(
            "openloka_studio_cat_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let scored = build_scored_studio_repo_results(
            &hw,
            &tmp,
            MirrorId::HuggingFace,
            "city96/FLUX.1-schnell-gguf",
            99999,
            None,
            files,
            openloka_core::RemoteFitFilter::All,
        );
        assert_eq!(scored.len(), 2);
        assert!(scored[0].is_best_for_hardware);
        assert!(scored[0].is_latest_update);
        assert_eq!(scored[0].update_summary.as_deref(), Some("Dynamic v2"));
        assert!(!scored[1].is_best_for_hardware);
        assert!(!scored[1].is_latest_update);
        assert_eq!(scored[0].family, "flux1-schnell");
        assert_eq!(scored[0].auto_pair_mode, "auto_paired");
        assert_eq!(scored[0].companion_count, 3);
        assert!(scored[0].missing_companion_bytes > 0);
        assert_eq!(normalize_studio_search_query("千問改圖"), "Qwen-Image-Edit GGUF");
        assert_eq!(normalize_studio_search_query("flux"), "flux GGUF");
        assert_eq!(shared_companions_for_family("sdxl-turbo").len(), 0);
        assert!(build_studio_search_url(
            MirrorId::HuggingFace,
            "flux schnell",
            8,
            openloka_core::RemoteSortBy::BestFit
        )
        .contains("search=flux%20schnell"));
        assert!(build_studio_search_url(
            MirrorId::HuggingFace,
            "flux schnell",
            8,
            openloka_core::RemoteSortBy::Recent
        )
        .contains("sort=lastModified"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cleanup_incomplete_catalog_removes_temp_and_unreferenced_companions() {
        let managed = std::env::temp_dir().join(format!(
            "openloka_studio_cleanup_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let target_dir = managed.join("studio").join("flux2-klein-4b-q4");
        let shared_dir = shared_companions_dir(&managed);
        fs::create_dir_all(&target_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();

        let primary = target_dir.join("flux-2-klein-4b-Q4_K_M.gguf");
        let (p_part, p_sc) = studio_part_paths(&primary);
        let qwen4b = shared_dir.join("Qwen3-4B-Q4_K_M.gguf"); // referenced by installed z-image
        let flux2_vae = shared_dir.join("flux2-vae.safetensors"); // unreferenced!
        let (v_part, v_sc) = studio_part_paths(&flux2_vae);

        fs::write(&p_part, b"part").unwrap();
        fs::write(&p_sc, b"{}").unwrap();
        fs::write(&qwen4b, b"shared-keep").unwrap();
        fs::write(&flux2_vae, b"shared-drop").unwrap();
        fs::write(&v_part, b"vpart").unwrap();
        fs::write(&v_sc, b"{}").unwrap();

        let installed = vec![StudioModelRecord {
            id: "z".to_string(),
            display_name: "Z-Image-Turbo".to_string(),
            family: "z-image-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: managed
                .join("studio/z-image-turbo-q4/z_image_turbo-Q4_K_M.gguf")
                .to_string_lossy()
                .into_owned(),
            components_json: serde_json::json!({ "llm": qwen4b.to_string_lossy() }).to_string(),
            total_size_bytes: 1,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 0,
        }];

        cleanup_incomplete_catalog_download(
            &managed,
            "flux2-klein-4b-q4",
            &installed,
            &HashSet::new(),
        );
        assert!(!p_part.exists());
        assert!(!p_sc.exists());
        assert!(!target_dir.exists(), "empty model dir should be removed");
        assert!(!v_part.exists());
        assert!(!v_sc.exists());
        assert!(!flux2_vae.exists(), "unreferenced shared companion must be removed");
        assert!(qwen4b.exists(), "shared companion used by installed model must stay");

        let _ = fs::remove_dir_all(&managed);
    }

    #[test]
    fn read_studio_part_bytes_parses_sidecar_chunks() {
        let tmp = std::env::temp_dir().join(format!(
            "openloka_studio_part_meta_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let dest = tmp.join("z_image_turbo-Q4_K_M.gguf");
        let (part, sidecar) = studio_part_paths(&dest);
        let chunk = 16 * MIB;
        fs::write(&part, b"placeholder").unwrap();
        fs::write(
            &sidecar,
            serde_json::json!({
                "total_bytes": 10 * chunk,
                "chunk_size": chunk,
                "etag": null,
                "completed_chunks": [0, 1, 2, 2],
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(read_studio_part_bytes(&dest), Some(3 * chunk));
        let _ = fs::remove_dir_all(&tmp);
    }
}
