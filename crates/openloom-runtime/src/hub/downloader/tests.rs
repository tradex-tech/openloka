use super::*;
use super::sidecar::{part_path_for, sidecar_path_for, write_sidecar, PartSidecar};

    use crate::events::RecordingEventSink;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn expands_sharded_gguf_filenames_in_order() {
        assert_eq!(
            expand_shard_filenames("Qwen3-70B-Q4_K_M-00001-of-00003.gguf"),
            vec![
                "Qwen3-70B-Q4_K_M-00001-of-00003.gguf",
                "Qwen3-70B-Q4_K_M-00002-of-00003.gguf",
                "Qwen3-70B-Q4_K_M-00003-of-00003.gguf",
            ]
        );
        assert_eq!(
            expand_shard_filenames("single-model.gguf"),
            vec!["single-model.gguf"]
        );
    }

    #[tokio::test]
    async fn resumes_from_existing_part_offset_via_http_range() {
        let dir = std::env::temp_dir().join(format!("openloom_dl_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let payload: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let initial_part = payload[..4000].to_vec();
        let dest = dir.join("model.gguf");
        fs::write(part_path_for(&dest), &initial_part).unwrap();
        write_sidecar(
            &sidecar_path_for(&dest),
            &PartSidecar {
                offset: 4000,
                etag: Some("\"etag-v1\"".to_string()),
                total_bytes: payload.len() as u64,
                url: "placeholder".to_string(),
                repo_id: None,
                filename: None,
                mirror: None,
                chunk_size: None,
                completed_chunks: None,
            },
        );

        let observed_offset = Arc::new(AtomicU64::new(u64::MAX));
        let obs_clone = observed_offset.clone();
        let data = Arc::new(payload.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let start = req
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                .and_then(|l| l.split("bytes=").nth(1))
                .and_then(|r| r.split('-').next())
                .and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(0);
            obs_clone.store(start as u64, Ordering::SeqCst);

            let slice = &data[start..];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\nETag: \"etag-v1\"\r\nConnection: close\r\n\r\n",
                data.len() - 1,
                data.len(),
                slice.len()
            );
            sock.write_all(header.as_bytes()).await.unwrap();
            sock.write_all(slice).await.unwrap();
        });

        let sink = Arc::new(RecordingEventSink::new());
        let mgr = DownloadManager::new();
        let task = mgr
            .start_download_url(
                "org/repo".to_string(),
                "model.gguf".to_string(),
                MirrorId::HuggingFace,
                format!("http://{addr}/model.gguf"),
                dir.clone(),
                sink.clone(),
            )
            .await
            .unwrap();

        // Wait for completion
        let mut completed = false;
        for _ in 0..50 {
            let t = mgr.get_task(&task.task_id).await.unwrap();
            if t.status == DownloadStatus::Completed {
                completed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(completed, "download should complete");
        assert_eq!(observed_offset.load(Ordering::SeqCst), 4000);
        assert_eq!(fs::read(&dest).unwrap(), payload);
        assert!(!part_path_for(&dest).exists());
        assert!(!sidecar_path_for(&dest).exists());
        assert!(!sink.events_named("hub://download-progress").is_empty());

        let _ = srv.await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn remove_download_cleans_task_and_partial_files() {
        let dir = std::env::temp_dir().join(format!("openloom_rm_dl_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("model.gguf");
        let part = part_path_for(&dest);
        let sidecar = sidecar_path_for(&dest);
        fs::write(&part, b"partial-bytes").unwrap();
        fs::write(
            &sidecar,
            serde_json::to_string(&PartSidecar {
                offset: 13,
                etag: None,
                total_bytes: 100,
                url: "http://example.invalid/model.gguf".to_string(),
                repo_id: Some("org/repo".to_string()),
                filename: Some("model.gguf".to_string()),
                mirror: Some(MirrorId::HuggingFace),
                chunk_size: None,
                completed_chunks: None,
            })
            .unwrap(),
        )
        .unwrap();

        let mgr = DownloadManager::new();
        mgr.discover_resumable_tasks(&dir).await;
        let tasks = mgr.list_tasks().await;
        assert_eq!(tasks.len(), 1);
        let tid = tasks[0].task_id.clone();

        mgr.remove_download(&tid).await.unwrap();
        assert!(mgr.list_tasks().await.is_empty());
        assert!(!part.exists());
        assert!(!sidecar.exists());
        // Idempotent second removal
        mgr.remove_download(&tid).await.unwrap();

        // Multi-shard incomplete download cleanup + duplicate-download guard
        let shard1 = dir.join("big-00001-of-00002.gguf");
        let shard2 = dir.join("big-00002-of-00002.gguf");
        let shard2_part = part_path_for(&shard2);
        let shard2_sc = sidecar_path_for(&shard2);
        fs::write(&shard1, b"finished-shard-1").unwrap();
        fs::write(&shard2_part, b"partial-shard-2").unwrap();
        fs::write(&shard2_sc, b"{}").unwrap();
        cleanup_incomplete_shards(
            &shard1,
            &[
                ("big-00001-of-00002.gguf".to_string(), "http://a".to_string()),
                ("big-00002-of-00002.gguf".to_string(), "http://b".to_string()),
            ],
        );
        assert!(!shard1.exists(), "completed shard 1 must be removed when multi-shard download is cancelled");
        assert!(!shard2_part.exists());
        assert!(!shard2_sc.exists());

        // Duplicate-download guard returns existing paused task instead of creating a second one
        let sink = Arc::new(RecordingEventSink::new());
        fs::write(&part, b"partial").unwrap();
        fs::write(
            &sidecar,
            serde_json::to_string(&PartSidecar {
                offset: 7,
                etag: None,
                total_bytes: 100,
                url: "http://example.invalid/model.gguf".to_string(),
                repo_id: Some("org/repo".to_string()),
                filename: Some("model.gguf".to_string()),
                mirror: Some(MirrorId::HuggingFace),
                chunk_size: None,
                completed_chunks: None,
            })
            .unwrap(),
        )
        .unwrap();
        mgr.discover_resumable_tasks(&dir).await;
        let existing_id = mgr.list_tasks().await[0].task_id.clone();
        let dup = mgr
            .start_download_url(
                "org/repo".to_string(),
                "model.gguf".to_string(),
                MirrorId::HuggingFace,
                "http://example.invalid/model.gguf".to_string(),
                dir.clone(),
                sink,
            )
            .await
            .unwrap();
        assert_eq!(dup.task_id, existing_id);
        assert_eq!(mgr.list_tasks().await.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
