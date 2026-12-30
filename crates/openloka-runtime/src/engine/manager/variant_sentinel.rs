use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use openloka_core::{BackendKind, EngineVariantKind};
use serde_json::json;

use crate::engine::capabilities::smoke_probe_binary;
use crate::events::EventSink;

pub const SPECIALIZED_SENTINEL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct SentinelVerdict {
    pub active_variant: EngineVariantKind,
    pub fell_back: bool,
    pub fallback_reason: Option<String>,
    pub elapsed_ms: u64,
}

static LAST_SENTINEL_VERDICT: OnceLock<Mutex<Option<SentinelVerdict>>> = OnceLock::new();

fn record_verdict(verdict: SentinelVerdict) {
    let lock = LAST_SENTINEL_VERDICT.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(verdict);
    }
}

pub fn last_sentinel_verdict() -> Option<SentinelVerdict> {
    LAST_SENTINEL_VERDICT
        .get()
        .and_then(|m| m.lock().ok().and_then(|g| g.clone()))
}

/// 5-second health sentinel guarding specialized engine variants (`IoRingMoe` / custom sidecars).
/// If the probe returns `Err` or exceeds `timeout` (default `5s`), immediately falls back to
/// `EngineVariantKind::OfficialBaseline` so the user never experiences an unrecoverable start crash.
pub async fn run_specialized_variant_sentinel<F, Fut>(
    requested_variant: EngineVariantKind,
    timeout: Duration,
    sink: Option<&Arc<dyn EventSink>>,
    probe_fn: F,
) -> SentinelVerdict
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    if requested_variant == EngineVariantKind::OfficialBaseline {
        let v = SentinelVerdict {
            active_variant: EngineVariantKind::OfficialBaseline,
            fell_back: false,
            fallback_reason: None,
            elapsed_ms: 0,
        };
        record_verdict(v.clone());
        return v;
    }

    let started = Instant::now();
    let outcome = tokio::time::timeout(timeout, probe_fn()).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;

    let verdict = match outcome {
        Ok(Ok(())) => SentinelVerdict {
            active_variant: requested_variant,
            fell_back: false,
            fallback_reason: None,
            elapsed_ms,
        },
        Ok(Err(reason)) => SentinelVerdict {
            active_variant: EngineVariantKind::OfficialBaseline,
            fell_back: true,
            fallback_reason: Some(reason),
            elapsed_ms,
        },
        Err(_) => SentinelVerdict {
            active_variant: EngineVariantKind::OfficialBaseline,
            fell_back: true,
            fallback_reason: Some(format!(
                "Specialized engine sentinel exceeded {} ms health deadline",
                timeout.as_millis()
            )),
            elapsed_ms,
        },
    };

    if verdict.fell_back {
        if let Some(s) = sink {
            s.emit_json(
                "runtime://log",
                json!({
                    "level": "warn",
                    "line": format!(
                        "Specialized engine sentinel auto-fallback -> OfficialBaseline in {} ms ({})",
                        verdict.elapsed_ms,
                        verdict.fallback_reason.as_deref().unwrap_or("health probe failed")
                    )
                }),
            );
        }
    }

    record_verdict(verdict.clone());
    verdict
}

/// Resolves an optional specialized sidecar binary next to `baseline_binary`, running a 5-second
/// smoke sentinel before allowing it to supersede `baseline_binary`.
pub async fn resolve_binary_with_5s_sentinel(
    baseline_binary: &Path,
    specialized_binary: Option<&Path>,
    requested_variant: EngineVariantKind,
    backend: BackendKind,
    sink: Option<&Arc<dyn EventSink>>,
) -> (std::path::PathBuf, SentinelVerdict) {
    let Some(spec_path) = specialized_binary else {
        let v = SentinelVerdict {
            active_variant: EngineVariantKind::OfficialBaseline,
            fell_back: false,
            fallback_reason: None,
            elapsed_ms: 0,
        };
        record_verdict(v.clone());
        return (baseline_binary.to_path_buf(), v);
    };

    let spec_owned = spec_path.to_path_buf();
    let verdict = run_specialized_variant_sentinel(
        requested_variant,
        SPECIALIZED_SENTINEL_TIMEOUT,
        sink,
        move || async move {
            if !spec_owned.exists() {
                return Err(format!(
                    "Specialized binary not found: {}",
                    spec_owned.display()
                ));
            }
            let probe =
                smoke_probe_binary(&spec_owned, backend, SPECIALIZED_SENTINEL_TIMEOUT).await;
            if probe.passed {
                Ok(())
            } else {
                Err(probe
                    .error
                    .unwrap_or_else(|| "Specialized smoke probe failed".to_string()))
            }
        },
    )
    .await;

    let chosen = if verdict.fell_back {
        baseline_binary.to_path_buf()
    } else {
        spec_path.to_path_buf()
    };
    (chosen, verdict)
}
