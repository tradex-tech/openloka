use std::fs;
use std::path::PathBuf;

use openloka_core::AppError;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

use crate::paths::AppPaths;

/// Resolves the rolling log directory (`%LOCALAPPDATA%\<DataDirName>\logs` on Windows).
pub fn resolve_logs_dir() -> PathBuf {
    AppPaths::global().logs_dir()
}

/// Initializes daily rolling file logging without any sensitive payload fields.
/// Keep the returned `WorkerGuard` alive for the lifetime of the application.
pub fn init_logging() -> Result<(PathBuf, WorkerGuard), AppError> {
    let paths = AppPaths::global();
    let log_dir = paths.logs_dir();
    fs::create_dir_all(&log_dir)?;

    let file_appender = tracing_appender::rolling::daily(&log_dir, paths.log_filename());
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_ansi(false)
        .with_writer(non_blocking)
        .try_init();

    Ok((log_dir, guard))
}
