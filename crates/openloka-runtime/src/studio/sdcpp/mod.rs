pub mod cli_args;
pub mod installer;
pub mod pipe_progress;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use openloka_core::AppError;
use serde_json::json;
use tokio::process::Command;

use crate::engine::job::ChildJobGuard;
use crate::events::EventSink;

pub use cli_args::{
    build_sdcpp_args, resolve_sd_attn_type, should_offload_to_cpu, SdCppInvocation,
};
pub use installer::{
    find_sd_server_binary, find_sdcpp_binary, get_sdcpp_status, import_sdcpp_zip,
    install_sdcpp_release, parse_sdcpp_releases_json, resolve_sdcpp_dir,
};
pub(crate) use pipe_progress::stream_sdcpp_pipe_dynamic;
pub use pipe_progress::{detect_sdcpp_phase, parse_sdcpp_progress_line, SdJobContext};

use pipe_progress::{spawn_preview_watcher, stream_sdcpp_pipe};

/// Runs `sd-cli` asynchronously, streaming parsed step progress and guarding child lifetime
/// via Windows `ChildJobGuard`.
pub async fn run_sdcpp_cli(
    binary_path: &Path,
    inv: &SdCppInvocation,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    batch_item_index: usize,
    batch_item_total: usize,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    let args = build_sdcpp_args(inv);
    let mut cmd = Command::new(binary_path);
    cmd.args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(dir) = binary_path.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed spawning sd-cli: {e}")))?;
    let _job_guard = child.id().and_then(ChildJobGuard::attach);

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "loading_model",
            "currentStep": 0,
            "totalSteps": inv.steps,
            "percent": 5.0,
            "itemIndex": batch_item_index,
            "itemTotal": batch_item_total,
        }),
    );

    let last_stderr = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

    let preview_stop = Arc::new(AtomicBool::new(false));
    let preview_task = inv.preview_path.clone().map(|p| {
        spawn_preview_watcher(
            p,
            job_id.to_string(),
            Arc::clone(sink),
            Arc::clone(&preview_stop),
        )
    });

    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(stream_sdcpp_pipe(
            stdout,
            Arc::clone(sink),
            job_id.to_string(),
            batch_item_index,
            batch_item_total,
            Arc::clone(&last_stderr),
        ));
    }

    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(stream_sdcpp_pipe(
            stderr,
            Arc::clone(sink),
            job_id.to_string(),
            batch_item_index,
            batch_item_total,
            Arc::clone(&last_stderr),
        ));
    }

    let wait_res: Result<(), AppError> = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = fs::remove_file(&inv.output_path);
            break Err(AppError::Internal("Cancelled".to_string()));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(&inv.output_path);
                    let tail = last_stderr.lock().await.join(" | ");
                    break Err(AppError::EngineStartFailed(format!(
                        "sd-cli exited with status {status}: {tail}"
                    )));
                }
                break Ok(());
            }
            Ok(None) => tokio::time::sleep(Duration::from_millis(120)).await,
            Err(e) => {
                let _ = child.kill().await;
                break Err(AppError::EngineStartFailed(e.to_string()));
            }
        }
    };

    preview_stop.store(true, Ordering::SeqCst);
    if let Some(task) = preview_task {
        let _ = task.await;
    }
    if let Some(preview_path) = &inv.preview_path {
        let _ = fs::remove_file(preview_path);
    }

    wait_res?;

    if !inv.output_path.exists() {
        return Err(AppError::EngineStartFailed(
            "sd-cli finished without creating output image".to_string(),
        ));
    }
    Ok(())
}
