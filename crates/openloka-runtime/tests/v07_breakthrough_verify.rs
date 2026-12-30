use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloka_core::{
    AuxAcceleratorKind, EngineVariantKind, RagSelectionOutcome, RagWatchedFolderStatus,
    RAG_EMBEDDING_DIM,
};
use openloka_runtime::engine::ioring_moe::{
    get_ioring_moe_status, run_ioring_moe_micro_benchmark, ExpertSliceRequest,
    IoRingExpertStreamer,
};
use openloka_runtime::engine::manager::run_specialized_variant_sentinel;
use openloka_runtime::fabric::npu_openvino::{
    get_npu_accelerator_status, set_npu_accelerator_enabled, try_embed_texts_npu_fp16,
};
use openloka_runtime::{
    FolderWatchService, HybridSearchParams, NoopEventSink, RagService, ResourceGovernor,
    ScopedTempDir, Store, WorkloadKind,
};

fn make_counting_embedder() -> (
    Arc<AtomicUsize>,
    openloka_runtime::rag::CustomRagEmbedder,
) {
    let counter = Arc::new(AtomicUsize::new(0));
    let counter_cb = Arc::clone(&counter);
    let embedder: openloka_runtime::rag::CustomRagEmbedder = Arc::new(move |texts: &[String]| {
        counter_cb.fetch_add(texts.len(), Ordering::SeqCst);
        let out = texts
            .iter()
            .map(|t| {
                let mut v = vec![0.0f32; RAG_EMBEDDING_DIM];
                for (i, b) in t.bytes().enumerate() {
                    let slot = (i.wrapping_mul(17).wrapping_add(b as usize)) % RAG_EMBEDDING_DIM;
                    v[slot] += 1.0;
                }
                let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
                for x in &mut v {
                    *x /= norm;
                }
                v
            })
            .collect();
        Ok(out)
    });
    (counter, embedder)
}

#[tokio::test]
async fn stage1_chunk_level_vector_reuse_reembeds_only_changed_paragraph() {
    let tmp = ScopedTempDir::create(&std::env::temp_dir(), "v07_chunk_reuse").unwrap();
    let store = Store::open_in_memory().unwrap();
    let proj = store.create_project("Stage1 Reuse KB", None).unwrap();
    let (embedded_calls, embedder) = make_counting_embedder();
    let rag = RagService::new(ResourceGovernor::new()).with_custom_embedder(embedder);
    let sink = Arc::new(NoopEventSink);

    let doc_path = tmp.path().join("architecture_spec.md");
    let sec1 = format!(
        "# Section Alpha\n\n{}\n\n",
        "Alpha invariant security policy paragraph with deterministic offline key rotation. ".repeat(18)
    );
    let sec2_v1 = format!(
        "# Section Beta\n\n{}\n\n",
        "Beta legacy payment settlement threshold is 50,000 TWD per invoice. ".repeat(18)
    );
    let sec3 = format!(
        "# Section Gamma\n\n{}\n",
        "Gamma disaster recovery RTO target remains 15 minutes across standby nodes. ".repeat(18)
    );
    fs::write(&doc_path, format!("{sec1}{sec2_v1}{sec3}")).unwrap();

    let docs1 = rag
        .ingest_paths(&store, &proj.id, vec![doc_path.clone()], sink.clone())
        .await
        .unwrap();
    assert_eq!(docs1.len(), 1);
    let first_embedded = embedded_calls.load(Ordering::SeqCst);
    assert!(
        first_embedded >= 3,
        "expected >= 3 chunks embedded on initial ingest, got {first_embedded}"
    );

    // Modify ONLY Section Beta while keeping Alpha & Gamma byte-identical!
    embedded_calls.store(0, Ordering::SeqCst);
    let sec2_v2 = format!(
        "# Section Beta\n\n{}\n\n",
        "Beta upgraded instant settlement threshold is 880,000 TWD with hardware HSM signoff. "
            .repeat(18)
    );
    // Bump mtime/size so file-level fast skip triggers delta chunk-level reuse.
    fs::write(&doc_path, format!("{sec1}{sec2_v2}{sec3}")).unwrap();

    let docs2 = rag
        .ingest_paths(&store, &proj.id, vec![doc_path.clone()], sink)
        .await
        .unwrap();
    assert_eq!(docs2.len(), 1);
    let delta_embedded = embedded_calls.load(Ordering::SeqCst);
    assert!(
        delta_embedded > 0 && delta_embedded < first_embedded,
        "chunk-level reuse must re-embed strictly fewer chunks than full file ({delta_embedded} vs {first_embedded})"
    );

    // Verify FTS5 + parent content immediately reflects 880,000 TWD and purges 50,000 TWD.
    let hit_new = rag
        .hybrid_search(
            &store,
            HybridSearchParams {
                project_id: &proj.id,
                query: "880,000 TWD HSM",
                only_tables: false,
                file_filter: None,
                token_budget: 2048,
                max_parents: 4,
                strict_grounding: false,
                sink: None,
            },
        )
        .await
        .unwrap();
    match hit_new {
        RagSelectionOutcome::Injected { citations, .. } => {
            assert!(citations
                .iter()
                .any(|c| c.parent_content.contains("880,000 TWD")));
            assert!(!citations
                .iter()
                .any(|c| c.parent_content.contains("50,000 TWD")));
        }
        other => panic!("expected Injected citation for updated paragraph, got {other:?}"),
    }
}

#[tokio::test]
async fn stage1_live_folder_watch_filters_temp_files_and_auto_syncs_crud() {
    let tmp = ScopedTempDir::create(&std::env::temp_dir(), "v07_live_watch").unwrap();
    let watch_dir = tmp.path().join("team_handbook");
    fs::create_dir_all(&watch_dir).unwrap();
    fs::write(watch_dir.join("~$draft.docx"), b"office-lock-noise").unwrap();
    fs::write(
        watch_dir.join("onboarding.md"),
        "# Onboarding\n\nWelcome to OpenLoka local knowledge sync v1.",
    )
    .unwrap();

    let store = Store::open_in_memory().unwrap();
    let proj = store.create_project("Watched Project", None).unwrap();
    let (calls, embedder) = make_counting_embedder();
    let rag = RagService::new(ResourceGovernor::new()).with_custom_embedder(embedder);
    let watcher = FolderWatchService::new(store.clone(), rag).with_debounce_ms(100);
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(NoopEventSink);

    let rec = watcher
        .bind_and_start_folder(&proj.id, &watch_dir, true, Arc::clone(&sink))
        .await
        .unwrap();
    assert!(watcher.is_watching(&rec.id));

    // Wait for initial async reconciliation
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let docs = store.list_rag_documents(&proj.id).unwrap();
        if docs.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    let docs = store.list_rag_documents(&proj.id).unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].file_name, "onboarding.md");

    // Writing an Office lock file & node_modules noise must trigger ZERO embedder calls!
    let before_noise = calls.load(Ordering::SeqCst);
    fs::write(watch_dir.join("~$budget.xlsx"), b"temp-lock").unwrap();
    let nm = watch_dir.join("node_modules");
    fs::create_dir_all(&nm).unwrap();
    fs::write(nm.join("pkg.md"), "# Ignored dependency").unwrap();
    tokio::time::sleep(Duration::from_millis(320)).await;
    assert_eq!(calls.load(Ordering::SeqCst), before_noise);

    // Creating a new valid file auto-ingests via ReadDirectoryChangesW!
    let policy_md = watch_dir.join("security_policy.md");
    fs::write(
        &policy_md,
        "# Security Policy\n\nAll enterprise audit logs use Ed25519 hash chains.",
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if store.list_rag_documents(&proj.id).unwrap().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    assert_eq!(store.list_rag_documents(&proj.id).unwrap().len(), 2);

    // Deleting `security_policy.md` on disk automatically purges it from SQLite!
    fs::remove_file(&policy_md).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if store.list_rag_documents(&proj.id).unwrap().len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    let remaining = store.list_rag_documents(&proj.id).unwrap();
    println!(
        "After remove_file({}): remaining docs = {:?}",
        policy_md.display(),
        remaining
            .iter()
            .map(|d| (&d.file_name, &d.source_path))
            .collect::<Vec<_>>()
    );
    assert_eq!(remaining.len(), 1);

    // Pausing & unbinding stops watcher cleanly
    let paused = watcher
        .set_folder_enabled(&rec.id, false, Arc::clone(&sink))
        .await
        .unwrap();
    assert_eq!(paused.status, RagWatchedFolderStatus::Paused);
    assert!(!watcher.is_watching(&rec.id));
    watcher.remove_folder(&rec.id, true, &sink).unwrap();
    assert!(store.list_rag_documents(&proj.id).unwrap().is_empty());
}

#[tokio::test]
async fn stage1_governor_foreground_query_preempts_background_sync_batches() {
    let gov = ResourceGovernor::new();
    let bg1 = gov.acquire_aux_cpu_background_batch("rag_watch_sync", None).await;

    let gov_fg = gov.clone();
    let fg_acquired_at = Arc::new(tokio::sync::Mutex::new(None));
    let fg_stamp = Arc::clone(&fg_acquired_at);
    let fg_task = tokio::spawn(async move {
        let _fg = gov_fg
            .acquire_aux_cpu_named(WorkloadKind::OnnxAuxCpu, "rag_query", None)
            .await;
        *fg_stamp.lock().await = Some(Instant::now());
        tokio::time::sleep(Duration::from_millis(30)).await;
    });

    // Give `fg_task` a moment to register itself in `foreground_aux_waiters`.
    tokio::time::sleep(Duration::from_millis(15)).await;
    drop(bg1);

    // Immediately try acquiring next background micro-batch: it MUST yield behind `fg_task`!
    let _bg2 = gov.acquire_aux_cpu_background_batch("rag_watch_sync", None).await;
    let bg2_at = Instant::now();
    fg_task.await.unwrap();
    let fg_at = fg_acquired_at.lock().await.expect("fg must have run");
    assert!(
        fg_at <= bg2_at,
        "foreground query must acquire AuxCpuPcore before next background sync batch"
    );
}

#[test]
fn stage2_npu_detector_and_sub_millisecond_cpu_fallback() {
    set_npu_accelerator_enabled(false);
    let t0 = Instant::now();
    let st = get_npu_accelerator_status();
    let detect_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Host NPU status ({detect_ms:.2} ms): detected={}, name={:?}, active_lane={:?}",
        st.hardware_detected, st.device_name, st.active_lane
    );
    assert!(
        detect_ms < 25.0,
        "Registry NPU detection should complete quickly, took {detect_ms:.2} ms"
    );
    assert_eq!(st.active_lane, AuxAcceleratorKind::CpuPcore);

    // Fallback check must take < 1 ms when disabled or uninstalled.
    let t1 = Instant::now();
    let fb = try_embed_texts_npu_fp16(&["hello fallback".to_string()]);
    let fb_us = t1.elapsed().as_micros();
    assert!(fb.is_none());
    assert!(
        fb_us < 1_000,
        "NPU -> CpuPcore fallback check must be < 1000 us, got {fb_us} us"
    );
}

#[tokio::test]
async fn stage3_sentinel_falls_back_to_baseline_and_ioring_reads_unaligned_32b_gguf_exact() {
    // 1. Sentinel auto-fallback on simulated failing/timed-out specialized variant
    let fail_verdict = run_specialized_variant_sentinel(
        EngineVariantKind::IoRingMoeOptimized,
        Duration::from_millis(80),
        None,
        || async {
            tokio::time::sleep(Duration::from_millis(250)).await;
            Ok(())
        },
    )
    .await;
    assert!(fail_verdict.fell_back);
    assert_eq!(
        fail_verdict.active_variant,
        EngineVariantKind::OfficialBaseline
    );
    assert!(fail_verdict.fallback_reason.is_some());

    // 2. Unaligned 32-byte GGUF tensor Direct-I/O sector-envelope bit-exactness verification
    let tmp = ScopedTempDir::create(&std::env::temp_dir(), "v07_ioring_gguf").unwrap();
    let fake_gguf = tmp.path().join("mock_moe_32b_aligned.gguf");
    let file_len: usize = 2 * 1024 * 1024; // 2 MiB
    let truth: Vec<u8> = (0..file_len)
        .map(|i: usize| ((i.wrapping_mul(73).wrapping_add(19)) & 0xFF) as u8)
        .collect();
    fs::write(&fake_gguf, &truth).unwrap();

    // Pick awkward 32-byte GGUF tensor offsets that cross 4096-byte physical sector boundaries!
    let requests = vec![
        ExpertSliceRequest {
            layer_id: 0,
            expert_id: 3,
            raw_offset: 32,
            raw_len: 65_504,
        },
        ExpertSliceRequest {
            layer_id: 0,
            expert_id: 11,
            raw_offset: 4064, // starts 32 bytes before sector 1 boundary!
            raw_len: 131_104,
        },
        ExpertSliceRequest {
            layer_id: 1,
            expert_id: 27,
            raw_offset: 524_320, // 512 KiB + 32 bytes
            raw_len: 99_999,     // non-multiple-of-32 payload length
        },
    ];

    let mut streamer = IoRingExpertStreamer::open(&fake_gguf, 256 * 1024, 24, 8).unwrap();
    let payloads = streamer.read_experts_batch(&requests).unwrap();
    assert_eq!(payloads.len(), requests.len());
    assert_eq!(streamer.cache_hits, 0);
    assert_eq!(streamer.nvme_batches, 1);

    for (req, got) in requests.iter().zip(&payloads) {
        let expected = &truth[req.raw_offset as usize..req.raw_offset as usize + req.raw_len];
        assert_eq!(
            got.as_slice(),
            expected,
            "32B-aligned GGUF slice at offset={} len={} must match std::fs::read bit-for-bit!",
            req.raw_offset,
            req.raw_len
        );
    }

    // Re-reading the same experts must hit the LFU RAM pool with ZERO NVMe batches!
    let payloads_cached = streamer.read_experts_batch(&requests).unwrap();
    assert_eq!(payloads_cached, payloads);
    assert_eq!(streamer.cache_hits, 3);
    assert_eq!(streamer.nvme_batches, 1);

    // 3. Live Windows 11 IoRing (QD=24) vs cold mmap micro-benchmark
    let bench = run_ioring_moe_micro_benchmark().await.unwrap();
    println!(
        "Live IoRing Micro-Benchmark: supported={}, ver={:?}, mmap={:?} GB/s, ioring={:?} GB/s, speedup={:?}x",
        bench.os_ioring_supported,
        bench.negotiated_ioring_version,
        bench.measured_mmap_gbps,
        bench.measured_ioring_gbps,
        bench.speedup_ratio
    );
    let st = get_ioring_moe_status();
    #[cfg(windows)]
    if st.os_ioring_supported {
        assert_eq!(st.negotiated_ioring_version, Some(300));
        assert!(st.sentinel_verified);
        assert!(st.measured_ioring_gbps.unwrap_or(0.0) > 0.5);
        if let Some(sidecar) =
            openloka_runtime::engine::ioring_moe::resolve_ioring_sidecar_binary(None)
        {
            assert!(st.plugin_compiled);
            assert!(openloka_runtime::engine::ioring_moe::is_ioring_sidecar_binary(&sidecar));
            let dummy_base = sidecar.with_file_name("llama-server.exe");
            let (chosen, verdict) =
                openloka_runtime::engine::manager::resolve_binary_with_5s_sentinel(
                    &dummy_base,
                    Some(&sidecar),
                    EngineVariantKind::IoRingMoeOptimized,
                    openloka_core::BackendKind::Vulkan,
                    None,
                )
                .await;
            println!(
                "Real llama-server-ioring.exe 5s sentinel passed in {} ms -> {}",
                verdict.elapsed_ms,
                chosen.display()
            );
            assert!(!verdict.fell_back);
            assert_eq!(chosen, sidecar);
        }
    }
}
