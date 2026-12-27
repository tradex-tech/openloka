use std::path::{Path, PathBuf};
use std::process::Command;

use openloom_core::{
    parse_llama_bench_avg_ts, AppError, HardwareCalibrationProfile, HardwareSnapshot,
};

use crate::hardware::current_timestamp_ms;

/// Finds `llama-bench` next to the active `llama-server` binary.
pub fn find_llama_bench_binary(llama_server_path: &Path) -> Option<PathBuf> {
    let parent = llama_server_path.parent()?;
    #[cfg(windows)]
    let name = "llama-bench.exe";
    #[cfg(not(windows))]
    let name = "llama-bench";
    let candidate = parent.join(name);
    candidate.exists().then_some(candidate)
}

/// Runs a quick (~15s) 3-point `llama-bench` sweep (`fa=0 f16`, `fa=1 f16`, `fa=1 q8_0`)
/// to calibrate this machine's real KV/Flash-Attention speed profile.
pub async fn run_llama_bench_calibration(
    llama_server_path: &Path,
    model_path: &Path,
    model_name: &str,
    hw: &HardwareSnapshot,
) -> Result<HardwareCalibrationProfile, AppError> {
    let bench_bin = find_llama_bench_binary(llama_server_path).ok_or_else(|| {
        AppError::EngineNotFound(format!(
            "llama-bench not found next to {}",
            llama_server_path.display()
        ))
    })?;
    if !model_path.exists() {
        return Err(AppError::NotFound(format!(
            "Calibration model not found: {}",
            model_path.display()
        )));
    }

    let model_owned = model_path.to_path_buf();
    let gpu_name = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
        .map(|g| g.name.clone())
        .unwrap_or_else(|| "CPU".to_string());
    let cpu_brand = hw.cpu_brand.clone();
    let backend = hw.recommended_backend;
    let model_name_owned = model_name.to_string();

    tokio::task::spawn_blocking(move || {
        let fa0_f16 = run_single_bench(&bench_bin, &model_owned, "0", "f16")?;
        let fa1_f16 = run_single_bench(&bench_bin, &model_owned, "1", "f16")?;
        let fa1_q8 = run_single_bench(&bench_bin, &model_owned, "1", "q8_0")?;

        Ok(HardwareCalibrationProfile::from_measurements(
            cpu_brand,
            gpu_name,
            backend,
            model_name_owned,
            fa0_f16,
            fa1_f16,
            fa1_q8,
            current_timestamp_ms(),
        ))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Calibration task panicked: {e}")))?
}

fn run_single_bench(
    bench_bin: &Path,
    model_path: &Path,
    fa: &str,
    kv_type: &str,
) -> Result<f64, AppError> {
    let mut cmd = Command::new(bench_bin);
    cmd.args([
        "-m",
        &model_path.to_string_lossy(),
        "-p",
        "0",
        "-n",
        "32",
        "-r",
        "2",
        "-ngl",
        "99",
        "-fa",
        fa,
        "-ctk",
        kv_type,
        "-ctv",
        kv_type,
        "-o",
        "json",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed running llama-bench: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(AppError::EngineStartFailed(format!(
            "llama-bench (fa={fa}, kv={kv_type}) failed: {stderr}"
        )));
    }
    parse_llama_bench_avg_ts(&stdout).ok_or_else(|| {
        AppError::EngineStartFailed(format!(
            "Could not parse avg_ts from llama-bench output (fa={fa}, kv={kv_type}): {stdout}"
        ))
    })
}
