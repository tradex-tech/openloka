mod releases;
pub mod variant_sentinel;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use openloka_core::{
    AppError, BackendKind, BackendManifest, EngineKind, EngineRecord, EngineReleaseInfo,
};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::engine::capabilities::smoke_probe_binary;
use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;

pub use self::releases::parse_llama_cpp_releases_json;
use self::releases::{compute_file_sha256, extract_zip_and_locate_binary, sanitize_dir_name};
pub use self::variant_sentinel::{
    last_sentinel_verdict, resolve_binary_with_5s_sentinel, run_specialized_variant_sentinel,
    SentinelVerdict, SPECIALIZED_SENTINEL_TIMEOUT,
};

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10";
const MANIFEST_FILENAME: &str = "engines.json";

/// Resolves the default engine installation directory (`%LOCALAPPDATA%\<DataDirName>\engines`,
/// falling back to `preloaded_seed_dir\engines` when pre-provisioned).
pub fn resolve_engines_dir() -> PathBuf {
    crate::paths::AppPaths::global().resolve_overlay_subdir("engines")
}

/// Manages hot-pluggable engine binaries, SHA-256 verification, version switching, and offline `.zip` import.
pub struct EngineManager {
    root_dir: PathBuf,
}

impl EngineManager {
    pub fn new() -> Self {
        Self {
            root_dir: resolve_engines_dir(),
        }
    }

    pub fn with_root(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    fn manifest_path(&self) -> PathBuf {
        self.root_dir.join(MANIFEST_FILENAME)
    }

    pub fn list_engines(&self) -> Result<Vec<EngineRecord>, AppError> {
        let path = self.manifest_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let content = fs::read_to_string(&path)?;
        serde_json::from_str(&content)
            .map_err(|e| AppError::Internal(format!("Corrupt engines manifest: {e}")))
    }

    fn save_engines(&self, records: &[EngineRecord]) -> Result<(), AppError> {
        fs::create_dir_all(&self.root_dir)?;
        let content = serde_json::to_string_pretty(records)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let tmp = self.root_dir.join("engines.json.tmp");
        fs::write(&tmp, content)?;
        fs::rename(&tmp, self.manifest_path())?;
        Ok(())
    }

    pub fn set_active_engine(&self, engine_id: &str) -> Result<EngineRecord, AppError> {
        let mut records = self.list_engines()?;
        let mut found = None;
        for rec in &mut records {
            if rec.id == engine_id {
                rec.is_active = true;
                found = Some(rec.clone());
            } else {
                rec.is_active = false;
            }
        }
        let active = found.ok_or_else(|| {
            AppError::EngineNotFound(format!("Engine ID not installed: {engine_id}"))
        })?;
        self.save_engines(&records)?;
        Ok(active)
    }

    pub fn active_engine(&self) -> Result<Option<EngineRecord>, AppError> {
        Ok(self.list_engines()?.into_iter().find(|r| r.is_active))
    }

    pub fn build_manifest(rec: &EngineRecord, smoke_verified: bool) -> BackendManifest {
        BackendManifest::from_engine_record(rec, smoke_verified)
    }

    pub async fn fetch_llama_cpp_releases(&self) -> Result<Vec<EngineReleaseInfo>, AppError> {
        crate::extensions::ensure_outbound_network_allowed("llama.cpp releases")?;
        let ua = crate::paths::AppPaths::global()
            .brand()
            .http_user_agent(env!("CARGO_PKG_VERSION"));
        let client = reqwest::Client::builder()
            .user_agent(ua)
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;
        let resp = client
            .get(GITHUB_RELEASES_URL)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Failed to fetch llama.cpp releases: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "GitHub Releases API returned status {}",
                resp.status()
            )));
        }
        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Network(format!("Failed reading releases body: {e}")))?;
        parse_llama_cpp_releases_json(&body)
    }

    pub async fn install_engine(
        &self,
        release: &EngineReleaseInfo,
        sink: Arc<dyn EventSink>,
    ) -> Result<EngineRecord, AppError> {
        crate::extensions::ensure_outbound_network_allowed(&release.asset_name)?;
        let writable_root =
            crate::paths::AppPaths::global().redirect_to_writable_if_seed(&self.root_dir);
        fs::create_dir_all(&writable_root)?;
        let safe_dir_name = sanitize_dir_name(&release.release_id);
        let install_dir = writable_root.join(&safe_dir_name);
        let temp_zip = writable_root.join(format!("{safe_dir_name}.zip.part"));

        let ua = crate::paths::AppPaths::global()
            .brand()
            .http_user_agent(env!("CARGO_PKG_VERSION"));
        let client = reqwest::Client::builder()
            .user_agent(ua)
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;
        let resp = client
            .get(&release.download_url)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Failed downloading engine: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "Engine download returned HTTP {}",
                resp.status()
            )));
        }

        let total = resp.content_length().unwrap_or(release.size_bytes);
        let mut file = File::create(&temp_zip)?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk
                .map_err(|e| AppError::Network(format!("Stream error during download: {e}")))?;
            file.write_all(&bytes)?;
            hasher.update(&bytes);
            downloaded = downloaded.saturating_add(bytes.len() as u64);
            sink.emit_json(
                "engine://install-progress",
                json!({
                    "releaseId": release.release_id,
                    "downloadedBytes": downloaded,
                    "totalBytes": total,
                    "phase": "downloading"
                }),
            );
        }
        file.flush()?;
        drop(file);

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "verifying"
            }),
        );

        let computed_sha = hex::encode(hasher.finalize());
        if let Some(expected) = release.sha256.as_deref() {
            if !computed_sha.eq_ignore_ascii_case(expected) {
                let _ = fs::remove_file(&temp_zip);
                return Err(AppError::ChecksumMismatch(format!(
                    "expected={expected}, actual={computed_sha}"
                )));
            }
        }

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "extracting"
            }),
        );

        let binary_path = match extract_zip_and_locate_binary(&temp_zip, &install_dir) {
            Ok(p) => p,
            Err(e) => {
                let _ = fs::remove_file(&temp_zip);
                return Err(e);
            }
        };
        let _ = fs::remove_file(&temp_zip);

        let probe = smoke_probe_binary(&binary_path, release.backend, Duration::from_secs(5)).await;
        if probe.passed {
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "info",
                    "line": format!(
                        "Smoke probe passed in {} ms ({})",
                        probe.elapsed_ms,
                        probe.detected_devices.join("; ")
                    ),
                }),
            );
        } else {
            let fallback_hint = probe
                .suggested_fallback
                .map(|fb| format!(" (suggested fallback: {})", fb.as_str()))
                .unwrap_or_default();
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "warn",
                    "line": format!(
                        "Smoke probe warning: {}{fallback_hint}",
                        probe.error.unwrap_or_else(|| "probe failed".to_string())
                    ),
                }),
            );
        }

        let record = self.register_record(
            release.release_id.clone(),
            release.kind,
            release.version.clone(),
            release.backend,
            binary_path,
            Some(computed_sha),
        )?;

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "done"
            }),
        );
        Ok(record)
    }

    pub fn import_engine_zip(
        &self,
        zip_path: &Path,
        backend: BackendKind,
        sink: Arc<dyn EventSink>,
    ) -> Result<EngineRecord, AppError> {
        if !zip_path.exists() {
            return Err(AppError::Io(format!("ZIP not found: {}", zip_path.display())));
        }
        let stem = zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported");
        let backend_str = backend.as_str();
        let version = format!("offline-{stem}");
        let id = format!("llama.cpp:{version}:{backend_str}");
        let install_dir = self.root_dir.join(sanitize_dir_name(&id));

        sink.emit_json(
            "engine://install-progress",
            json!({ "releaseId": id, "downloadedBytes": 0, "totalBytes": 0, "phase": "extracting" }),
        );

        let binary_path = extract_zip_and_locate_binary(zip_path, &install_dir)?;
        let sha256 = compute_file_sha256(zip_path).ok();
        let record = self.register_record(
            id.clone(),
            EngineKind::LlamaCpp,
            version,
            backend,
            binary_path,
            sha256,
        )?;

        sink.emit_json(
            "engine://install-progress",
            json!({ "releaseId": id, "downloadedBytes": 0, "totalBytes": 0, "phase": "done" }),
        );
        Ok(record)
    }

    fn register_record(
        &self,
        id: String,
        kind: EngineKind,
        version: String,
        backend: BackendKind,
        binary_path: PathBuf,
        sha256: Option<String>,
    ) -> Result<EngineRecord, AppError> {
        let mut records = self.list_engines()?;
        for rec in &mut records {
            rec.is_active = false;
        }
        records.retain(|r| r.id != id);

        let record = EngineRecord {
            id,
            kind,
            version,
            backend,
            binary_path: binary_path.to_string_lossy().into_owned(),
            sha256,
            is_active: true,
            installed_at_ms: current_timestamp_ms(),
        };
        records.push(record.clone());
        self.save_engines(&records)?;
        Ok(record)
    }
}

impl Default for EngineManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use zip::write::SimpleFileOptions;

    fn create_mock_engine_zip(zip_path: &Path, inner_name: &str, bytes: &[u8]) {
        let f = File::create(zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file(inner_name, SimpleFileOptions::default())
            .unwrap();
        zw.write_all(bytes).unwrap();
        zw.finish().unwrap();
    }

    #[test]
    fn parses_and_filters_github_releases_json() {
        let sample = r#"[
          {
            "tag_name": "b5500",
            "published_at": "2026-12-01T00:00:00Z",
            "prerelease": false,
            "draft": false,
            "assets": [
              { "name": "llama-b5500-bin-win-vulkan-x64.zip", "browser_download_url": "https://example/vulkan.zip", "size": 100, "digest": "sha256:ABCD1234" },
              { "name": "llama-b5500-bin-win-cuda-cu12.4-x64.zip", "browser_download_url": "https://example/cuda.zip", "size": 200 },
              { "name": "cudart-llama-bin-win-cuda-cu12.4-x64.zip", "browser_download_url": "https://example/cudart.zip", "size": 300 },
              { "name": "llama-b5500-bin-win-cpu-x64.zip", "browser_download_url": "https://example/cpu.zip", "size": 50 },
              { "name": "llama-b5500-bin-macos-arm64.zip", "browser_download_url": "https://example/mac.zip", "size": 50 }
            ]
          }
        ]"#;

        let parsed = parse_llama_cpp_releases_json(sample).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].backend, BackendKind::Vulkan);
        assert_eq!(parsed[0].sha256.as_deref(), Some("abcd1234"));
        assert_eq!(parsed[1].backend, BackendKind::Cuda);
        assert_eq!(parsed[2].backend, BackendKind::Cpu);
    }

    #[test]
    fn imports_offline_zip_and_supports_rollback() {
        let dir = std::env::temp_dir().join(format!("openloka_eng_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let z1 = dir.join("v1.zip");
        let z2 = dir.join("v2.zip");
        create_mock_engine_zip(&z1, "bin/llama-server.exe", b"mock-v1");
        create_mock_engine_zip(&z2, "llama-server.exe", b"mock-v2");

        let mgr = EngineManager::with_root(dir.join("engines"));
        let sink = Arc::new(NoopEventSink);
        let r1 = mgr.import_engine_zip(&z1, BackendKind::Vulkan, sink.clone()).unwrap();
        let r2 = mgr.import_engine_zip(&z2, BackendKind::Vulkan, sink).unwrap();

        assert_eq!(mgr.list_engines().unwrap().len(), 2);
        assert_eq!(mgr.active_engine().unwrap().unwrap().id, r2.id);

        mgr.set_active_engine(&r1.id).unwrap();
        assert_eq!(mgr.active_engine().unwrap().unwrap().id, r1.id);
        assert!(Path::new(&r1.binary_path).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn install_engine_rejects_sha256_mismatch() {
        let dir = std::env::temp_dir().join(format!("openloka_sha_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = sock.read(&mut buf).await;
            let body = b"corrupted-bytes";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.write_all(body).await.unwrap();
        });

        let rel = EngineReleaseInfo {
            release_id: "llama.cpp:b9999:vulkan".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b9999".to_string(),
            backend: BackendKind::Vulkan,
            asset_name: "bad.zip".to_string(),
            download_url: format!("http://{addr}/bad.zip"),
            size_bytes: 15,
            sha256: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            ),
            published_at: None,
        };

        let mgr = EngineManager::with_root(dir.join("engines"));
        let err = mgr
            .install_engine(&rel, Arc::new(NoopEventSink))
            .await
            .expect_err("checksum mismatch should error");
        assert_eq!(err.code(), "ERR_CHECKSUM_MISMATCH");

        let _ = server.await;
        let _ = fs::remove_dir_all(&dir);
    }
}
