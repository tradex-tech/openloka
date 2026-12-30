use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openloka_core::security::ModelArtifactKind;
use openloka_core::{AppError, MirrorId};
use serde_json::json;
use zip::ZipArchive;

use crate::events::EventSink;
use crate::fabric::onnx_installer::download_stream_to_file_tracked;
use crate::hub::security::SecurityGate;
use crate::paths::AppPaths;

/// Official Intel `Apache-2.0` OpenVINO 2026.5.1 Windows x64 runtime archive (SHA-256 pinned).
pub const OPENVINO_WIN64_URL: &str = "https://files.pythonhosted.org/packages/c1/02/ffe17492fab61ad4de51874a8821ec4eda88113547c6467b8229eba28105/openvino-2026.5.1-23908-cp311-cp311-win_amd64.whl";
pub const OPENVINO_WIN64_SIZE: u64 = 87_595_689;
pub const OPENVINO_WIN64_SHA256: &str =
    "f5a3de8eca410d150e807a40118e67331b0053e133a375dfce87dc8b7aa914fb";

/// Clean FP16 `IBM Granite-Embedding-97M-Multilingual-R2` ONNX (`Apache-2.0`, zero ORT dynamic-INT8 nodes).
pub const GRANITE_FP16_REPO: &str = "onnx-community/granite-embedding-97m-multilingual-r2-ONNX";
pub const GRANITE_FP16_REMOTE_PATH: &str = "onnx/model_fp16.onnx";
pub const GRANITE_FP16_LOCAL_FILENAME: &str = "granite_embed_97m_r2_fp16.onnx";
pub const GRANITE_FP16_SIZE: u64 = 195_200_670;
pub const GRANITE_FP16_SHA256: &str =
    "15a914a2ff40bd45bb3348f35e51359f83b00a3e39d4e20c4bdeabab567dd7dc";

pub const GRANITE_TOK_REMOTE_PATH: &str = "tokenizer.json";
pub const GRANITE_TOK_SIZE: u64 = 25_301_671;
pub const GRANITE_TOK_SHA256: &str =
    "51947676cae1f991fa51c6b9a24e14ee5460e5f0b9f692f13bb3159829d1592a";

const REQUIRED_OV_DLLS: &[&str] = &[
    "openvino.dll",
    "openvino_c.dll",
    "openvino_onnx_frontend.dll",
    "openvino_ir_frontend.dll",
    "openvino_intel_npu_plugin.dll",
    "openvino_intel_npu_compiler.dll",
    "openvino_intel_npu_compiler_loader.dll",
    "openvino_intel_npu_vm_runtime.dll",
    "tbb12.dll",
    "tbbmalloc.dll",
    "tbbbind_2_5.dll",
];

pub fn resolve_openvino_npu_runtime_dir() -> PathBuf {
    AppPaths::global().resolve_overlay_subdir("engines/openvino_npu")
}

pub fn resolve_npu_fp16_models_dir() -> PathBuf {
    AppPaths::global().resolve_overlay_subdir("models/rag_npu_fp16")
}

pub fn resolve_npu_blob_cache_dir(driver_ver: Option<&str>) -> PathBuf {
    let tag = driver_ver
        .unwrap_or("default")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>();
    AppPaths::global()
        .compiled_cache_dir()
        .join("openvino_npu")
        .join(tag)
}

pub fn is_openvino_npu_runtime_installed() -> bool {
    let dir = resolve_openvino_npu_runtime_dir();
    REQUIRED_OV_DLLS.iter().all(|dll| dir.join(dll).exists())
}

pub fn is_npu_fp16_models_installed() -> bool {
    let dir = resolve_npu_fp16_models_dir();
    let fp16_ok = dir.join(GRANITE_FP16_LOCAL_FILENAME).exists();
    let tok_ok = dir.join("tokenizer.json").exists()
        || AppPaths::global()
            .resolve_overlay_subdir("models/rag")
            .join("embed")
            .join("tokenizer.json")
            .exists();
    fp16_ok && tok_ok
}

pub fn total_npu_bundle_bytes() -> u64 {
    OPENVINO_WIN64_SIZE + GRANITE_FP16_SIZE
}

/// Fast (`< 0.2 ms`), zero-process Windows 11 MCDM ComputeAccelerator NPU detector
/// reading `HKLM\SYSTEM\CurrentControlSet\Control\Class\{f01a9d53-3ff6-48d2-9f97-c8a7004be10c}`.
/// Returns `(device_name, driver_version)`, e.g. `("Intel(R) AI Boost", "32.0.100.4023")`.
pub fn detect_host_npu_hardware() -> Option<(String, Option<String>)> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE,
            KEY_READ, REG_SZ, REG_VALUE_TYPE,
        };

        unsafe fn query_reg_sz(key: HKEY, value_name: &str) -> Option<String> {
            let mut wname: Vec<u16> = value_name.encode_utf16().chain(Some(0)).collect();
            let mut val_type = REG_VALUE_TYPE::default();
            let mut byte_len: u32 = 0;
            if RegQueryValueExW(
                key,
                PCWSTR(wname.as_mut_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut byte_len),
            )
            .is_err()
                || val_type != REG_SZ
                || byte_len < 2
            {
                return None;
            }
            let mut buf = vec![0u8; byte_len as usize];
            if RegQueryValueExW(
                key,
                PCWSTR(wname.as_mut_ptr()),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut byte_len),
            )
            .is_err()
            {
                return None;
            }
            let u16s: Vec<u16> = buf
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&ch| ch != 0)
                .collect();
            let s = String::from_utf16_lossy(&u16s).trim().to_string();
            (!s.is_empty()).then_some(s)
        }

        unsafe {
            let class_path =
                r"SYSTEM\CurrentControlSet\Control\Class\{f01a9d53-3ff6-48d2-9f97-c8a7004be10c}";
            let wclass: Vec<u16> = class_path.encode_utf16().chain(Some(0)).collect();
            let mut h_class = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(wclass.as_ptr()),
                0,
                KEY_READ,
                &mut h_class,
            )
            .is_err()
            {
                return None;
            }

            let mut found: Option<(String, Option<String>)> = None;
            let mut idx = 0u32;
            loop {
                let mut sub_buf = [0u16; 64];
                let mut sub_len = sub_buf.len() as u32;
                if RegEnumKeyExW(
                    h_class,
                    idx,
                    windows::core::PWSTR(sub_buf.as_mut_ptr()),
                    &mut sub_len,
                    None,
                    windows::core::PWSTR::null(),
                    None,
                    None,
                )
                .is_err()
                {
                    break;
                }
                idx += 1;
                let sub_name = String::from_utf16_lossy(&sub_buf[..sub_len as usize]);
                if !sub_name.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let mut wsub: Vec<u16> = sub_name.encode_utf16().chain(Some(0)).collect();
                let mut h_sub = HKEY::default();
                if RegOpenKeyExW(
                    h_class,
                    PCWSTR(wsub.as_mut_ptr()),
                    0,
                    KEY_READ,
                    &mut h_sub,
                )
                .is_ok()
                {
                    if let Some(desc) = query_reg_sz(h_sub, "DriverDesc") {
                        let ver = query_reg_sz(h_sub, "DriverVersion");
                        let _ = RegCloseKey(h_sub);
                        found = Some((desc, ver));
                        break;
                    }
                    let _ = RegCloseKey(h_sub);
                }
            }
            let _ = RegCloseKey(h_class);
            found
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Installs the SHA-256-verified OpenVINO C/NPU runtime DLLs and clean FP16 Granite Embedding ONNX
/// into `%LOCALAPPDATA%\<Brand>\engines\openvino_npu` & `models\rag_npu_fp16`, honoring `OutboundNetworkGate`.
pub async fn install_npu_accelerator_assets(
    mirror: MirrorId,
    hf_token: Option<&str>,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    // 1. OpenVINO C/NPU runtime DLLs
    if !is_openvino_npu_runtime_installed() {
        let writable_dir = AppPaths::global()
            .writable_engines_dir()
            .join("openvino_npu");
        fs::create_dir_all(&writable_dir)?;
        let archive_part = writable_dir.join("openvino_npu_runtime.whl.part");

        let sink_ov = Arc::clone(sink);
        download_stream_to_file_tracked(
            OPENVINO_WIN64_URL,
            &archive_part,
            None,
            "npu-accelerator",
            "downloading_openvino_npu",
            None,
            sink,
            move |done, total, speed_bps| {
                let frac = if total > 0 {
                    done as f64 / total as f64
                } else {
                    0.0
                };
                sink_ov.emit_json(
                    "npu://install-progress",
                    json!({
                        "phase": "downloading_runtime",
                        "percent": frac * 42.0,
                        "speedBps": speed_bps,
                    }),
                );
            },
        )
        .await?;

        let actual_sha = SecurityGate::compute_file_sha256(&archive_part)?;
        if actual_sha != OPENVINO_WIN64_SHA256 {
            let _ = fs::remove_file(&archive_part);
            return Err(AppError::InvalidArgument(format!(
                "ERR_SECURITY_SHA256_MISMATCH: OpenVINO runtime expected {OPENVINO_WIN64_SHA256}, got {actual_sha}"
            )));
        }

        extract_openvino_npu_dlls(&archive_part, &writable_dir)?;
        let _ = fs::remove_file(&archive_part);
    }

    // 2. Clean FP16 Granite-Embedding-97M-R2 ONNX (avoids ORT DynamicQuantizeLinear NPU stall!)
    if !is_npu_fp16_models_installed() {
        let models_dir = AppPaths::global()
            .writable_managed_models_dir()
            .join("rag_npu_fp16");
        fs::create_dir_all(&models_dir)?;

        let base = match mirror {
            MirrorId::HfMirror => "https://hf-mirror.com",
            MirrorId::HuggingFace | MirrorId::ModelScope => "https://huggingface.co",
        };
        let token = if matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror) {
            hf_token
        } else {
            None
        };

        let fp16_dest = models_dir.join(GRANITE_FP16_LOCAL_FILENAME);
        if !fp16_dest.exists() {
            let fp16_url = format!("{base}/{GRANITE_FP16_REPO}/resolve/main/{GRANITE_FP16_REMOTE_PATH}");
            let fp16_part = fp16_dest.with_extension("onnx.part");
            let sink_m = Arc::clone(sink);
            download_stream_to_file_tracked(
                &fp16_url,
                &fp16_part,
                token,
                "npu-accelerator",
                "downloading_granite_fp16",
                None,
                sink,
                move |done, total, speed_bps| {
                    let frac = if total > 0 {
                        done as f64 / total as f64
                    } else {
                        0.0
                    };
                    sink_m.emit_json(
                        "npu://install-progress",
                        json!({
                            "phase": "downloading_fp16_model",
                            "percent": 45.0 + frac * 42.0,
                            "speedBps": speed_bps,
                        }),
                    );
                },
            )
            .await?;

            SecurityGate::verify_finalized_artifact(
                &fp16_part,
                Some(GRANITE_FP16_SHA256),
                ModelArtifactKind::StudioOnnx,
                "onnx",
            )?;
            fs::rename(&fp16_part, &fp16_dest)?;
        }

        let existing_rag_tok = AppPaths::global()
            .resolve_overlay_subdir("models/rag")
            .join("embed")
            .join("tokenizer.json");
        let tok_dest = models_dir.join("tokenizer.json");
        if !existing_rag_tok.exists() && !tok_dest.exists() {
            let tok_url = format!("{base}/{GRANITE_FP16_REPO}/resolve/main/{GRANITE_TOK_REMOTE_PATH}");
            let tok_part = tok_dest.with_extension("json.part");
            download_stream_to_file_tracked(
                &tok_url,
                &tok_part,
                token,
                "npu-accelerator",
                "downloading_granite_tok",
                None,
                sink,
                |_, _, _| {},
            )
            .await?;
            let sha = SecurityGate::compute_file_sha256(&tok_part)?;
            if sha != GRANITE_TOK_SHA256 {
                let _ = fs::remove_file(&tok_part);
                return Err(AppError::InvalidArgument(format!(
                    "ERR_SECURITY_SHA256_MISMATCH: Granite tokenizer expected {GRANITE_TOK_SHA256}, got {sha}"
                )));
            }
            fs::rename(&tok_part, &tok_dest)?;
        }
    }

    Ok(())
}

fn extract_openvino_npu_dlls(archive_path: &Path, dest_dir: &Path) -> Result<(), AppError> {
    let file = File::open(archive_path)?;
    let mut zip =
        ZipArchive::new(file).map_err(|e| AppError::Io(format!("Invalid OpenVINO archive: {e}")))?;

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| AppError::Io(format!("OpenVINO zip entry error: {e}")))?;
        let name = entry.name().replace('\\', "/");
        let Some(base) = name.strip_prefix("openvino/libs/") else {
            continue;
        };
        if base.contains('/') || base.contains("..") {
            continue;
        }
        let wanted = base == "cache.json" || REQUIRED_OV_DLLS.contains(&base);
        if !wanted {
            continue;
        }
        let out_path = dest_dir.join(base);
        let tmp_path = out_path.with_extension("extract.tmp");
        let mut out_f = File::create(&tmp_path)?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out_f.write_all(&buf[..n])?;
        }
        drop(out_f);
        if out_path.exists() {
            let _ = fs::remove_file(&out_path);
        }
        fs::rename(&tmp_path, &out_path)?;
    }

    if !REQUIRED_OV_DLLS.iter().all(|dll| dest_dir.join(dll).exists()) {
        return Err(AppError::EngineStartFailed(
            "Extracted OpenVINO NPU runtime is missing required DLLs".to_string(),
        ));
    }
    Ok(())
}
