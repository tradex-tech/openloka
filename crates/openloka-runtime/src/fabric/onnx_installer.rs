use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::AppError;
use zip::ZipArchive;

use crate::events::EventSink;
use crate::paths::AppPaths;

pub use crate::fabric::download_stream::{
    download_stream_to_file, download_stream_to_file_accelerated,
    download_stream_to_file_controllable, download_stream_to_file_tracked,
};

const ORT_DIRECTML_NUGET_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg";
const DIRECTML_NUGET_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg";
const ORT_CPU_WIN_URL: &str =
    "https://github.com/microsoft/onnxruntime/releases/download/v1.24.4/onnxruntime-win-x64-1.24.4.zip";

/// Resolves the ONNX Runtime directory (`engines/onnx`, checking writable user dir then preloaded seed).
pub fn resolve_onnx_dir() -> PathBuf {
    AppPaths::global().resolve_overlay_dir_for_file("engines/onnx", onnx_dylib_filename())
}

pub fn onnx_dylib_filename() -> &'static str {
    #[cfg(windows)]
    {
        "onnxruntime.dll"
    }
    #[cfg(target_os = "macos")]
    {
        "libonnxruntime.dylib"
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        "libonnxruntime.so"
    }
}

/// Ensures `onnxruntime.dll` (DirectML on Windows, with CPU fallback) exists under `onnx_dir`.
pub async fn ensure_onnx_dylib(
    onnx_dir: &Path,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    let existing = onnx_dir.join(onnx_dylib_filename());
    if existing.exists() {
        return Ok(existing);
    }
    let writable_dir = AppPaths::global().redirect_to_writable_if_seed(onnx_dir);
    let onnx_dir = writable_dir.as_path();
    fs::create_dir_all(onnx_dir)?;
    let dylib_path = onnx_dir.join(onnx_dylib_filename());
    if dylib_path.exists() {
        return Ok(dylib_path);
    }

    #[cfg(windows)]
    {
        let tmp_dir = onnx_dir.join("_tmp_ort");
        fs::create_dir_all(&tmp_dir)?;
        let nupkg_path = tmp_dir.join("ort_dml.zip");

        let dml_res = download_stream_to_file(
            ORT_DIRECTML_NUGET_URL,
            &nupkg_path,
            None,
            job_id,
            "downloading_runtime",
            sink,
        )
        .await;

        if dml_res.is_ok() {
            let _ = extract_matching_dlls(&nupkg_path, "runtimes/win-x64/native/", onnx_dir);
            let _ = fs::remove_file(&nupkg_path);

            let dml_dll = onnx_dir.join("DirectML.dll");
            if !dml_dll.exists() {
                let dml_pkg = tmp_dir.join("directml.zip");
                if download_stream_to_file(
                    DIRECTML_NUGET_URL,
                    &dml_pkg,
                    None,
                    job_id,
                    "downloading_directml",
                    sink,
                )
                .await
                .is_ok()
                {
                    let _ = extract_matching_dlls(&dml_pkg, "bin/x64-win/", onnx_dir);
                    let _ = fs::remove_file(&dml_pkg);
                }
            }
        }

        if !dylib_path.exists() {
            let cpu_zip = tmp_dir.join("ort_cpu.zip");
            download_stream_to_file(
                ORT_CPU_WIN_URL,
                &cpu_zip,
                None,
                job_id,
                "downloading_runtime_cpu",
                sink,
            )
            .await?;
            extract_matching_dlls(&cpu_zip, "/lib/", onnx_dir)?;
            let _ = fs::remove_file(&cpu_zip);
        }
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    if !dylib_path.exists() {
        return Err(AppError::EngineNotFound(format!(
            "ONNX Runtime library missing at {}. Install or place {} there.",
            dylib_path.display(),
            onnx_dylib_filename()
        )));
    }

    Ok(dylib_path)
}

#[cfg(windows)]
fn extract_matching_dlls(
    zip_path: &Path,
    path_fragment: &str,
    out_dir: &Path,
) -> Result<(), AppError> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid zip archive: {e}")))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(e.to_string()))?;
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();
        if !lower.contains(&path_fragment.to_ascii_lowercase()) || !lower.ends_with(".dll") {
            continue;
        }
        let Some(fname) = Path::new(&name).file_name() else {
            continue;
        };
        let target = out_dir.join(fname);
        let mut out = File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        out.flush()?;
    }
    Ok(())
}
