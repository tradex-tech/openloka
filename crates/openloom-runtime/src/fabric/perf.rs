use openloom_core::{AppError, HardwareSnapshot};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

pub const ADVICE_LOWER_CTX_OR_KV_QUANT: &str = "LOWER_CTX_OR_KV_QUANT";

const MIN_SWAP_SAMPLE_MS: u64 = 500;
const MIN_FAULT_DELTA: u64 = 25_000;
const MIN_FAULTS_PER_SEC: f64 = 4_000.0;

#[derive(Debug, Clone, PartialEq)]
pub struct PerfProfileRecord {
    pub profile_key: String,
    pub hardware_fp: String,
    pub backend_kind: String,
    pub model_arch: String,
    pub quant_label: String,
    pub avg_ttft_ms: f64,
    pub avg_prefill_tps: f64,
    pub avg_decode_tps: f64,
    pub swap_fault_events: u64,
    pub sample_count: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct PerfRunSample {
    pub hardware_fp: String,
    pub backend_kind: String,
    pub model_arch: String,
    pub quant_label: String,
    pub ttft_ms: f64,
    pub prefill_tps: f64,
    pub decode_tps: f64,
    pub swap_fault_detected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SwapGuardVerdict {
    Ok,
    SwapPressure {
        fault_delta: u64,
        faults_per_sec: f64,
        decode_tps: f64,
        baseline_decode_tps: Option<f64>,
        advice_code: &'static str,
    },
}

/// Computes a short deterministic hardware fingerprint (`16` hex chars) from non-PII device specs.
pub fn compute_hardware_fingerprint(hw: &HardwareSnapshot) -> String {
    let gpu_name = hw
        .selected_gpu_index
        .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
        .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter))
        .map(|g| g.name.as_str())
        .unwrap_or("cpu-only");
    let raw = format!(
        "{}|{}|{}|{}",
        hw.cpu_brand.trim(),
        hw.total_ram_bytes,
        gpu_name.trim(),
        hw.recommended_backend.as_str()
    );
    let digest = Sha256::digest(raw.as_bytes());
    hex::encode(&digest[..8])
}

/// Builds the deterministic SQLite primary key for `perf_profiles`.
pub fn make_profile_key(
    hardware_fp: &str,
    backend_kind: &str,
    model_arch: &str,
    quant_label: &str,
) -> String {
    format!(
        "{}:{}:{}:{}",
        hardware_fp.trim().to_ascii_lowercase(),
        backend_kind.trim().to_ascii_lowercase(),
        model_arch.trim().to_ascii_lowercase(),
        quant_label.trim().to_ascii_uppercase()
    )
}

fn db_err(e: rusqlite::Error) -> AppError {
    AppError::Database(e.to_string())
}

/// Fetches a single deterministic performance profile by key.
pub fn get_perf_profile(
    store: &Store,
    profile_key: &str,
) -> Result<Option<PerfProfileRecord>, AppError> {
    store.with_conn(|conn| {
        let row = conn
            .query_row(
                "SELECT profile_key, hardware_fp, backend_kind, model_arch, quant_label,
                        avg_ttft_ms, avg_prefill_tps, avg_decode_tps,
                        swap_fault_events, sample_count, updated_at
                 FROM perf_profiles
                 WHERE profile_key = ?1",
                params![profile_key],
                map_perf_row,
            )
            .optional()
            .map_err(db_err)?;
        Ok(row)
    })
}

/// Lists the most recently updated performance profiles.
pub fn list_perf_profiles(
    store: &Store,
    limit: usize,
) -> Result<Vec<PerfProfileRecord>, AppError> {
    store.with_conn(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT profile_key, hardware_fp, backend_kind, model_arch, quant_label,
                        avg_ttft_ms, avg_prefill_tps, avg_decode_tps,
                        swap_fault_events, sample_count, updated_at
                 FROM perf_profiles
                 ORDER BY updated_at DESC
                 LIMIT ?1",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200) as i64], map_perf_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    })
}

/// Updates running averages inside `perf_profiles` for the given run sample.
pub fn record_perf_sample(
    store: &Store,
    sample: &PerfRunSample,
) -> Result<PerfProfileRecord, AppError> {
    let key = make_profile_key(
        &sample.hardware_fp,
        &sample.backend_kind,
        &sample.model_arch,
        &sample.quant_label,
    );
    let now = current_timestamp_ms();
    store.with_conn(|conn| {
        let existing = conn
            .query_row(
                "SELECT profile_key, hardware_fp, backend_kind, model_arch, quant_label,
                        avg_ttft_ms, avg_prefill_tps, avg_decode_tps,
                        swap_fault_events, sample_count, updated_at
                 FROM perf_profiles
                 WHERE profile_key = ?1",
                params![&key],
                map_perf_row,
            )
            .optional()
            .map_err(db_err)?;

        let next = match existing {
            Some(prev) => {
                let n = prev.sample_count as f64;
                let next_count = prev.sample_count.saturating_add(1);
                let denom = next_count as f64;
                PerfProfileRecord {
                    profile_key: key,
                    hardware_fp: sample.hardware_fp.clone(),
                    backend_kind: sample.backend_kind.clone(),
                    model_arch: sample.model_arch.clone(),
                    quant_label: sample.quant_label.clone(),
                    avg_ttft_ms: (prev.avg_ttft_ms * n + sample.ttft_ms) / denom,
                    avg_prefill_tps: if sample.prefill_tps > 0.0 {
                        (prev.avg_prefill_tps * n + sample.prefill_tps) / denom
                    } else {
                        prev.avg_prefill_tps
                    },
                    avg_decode_tps: (prev.avg_decode_tps * n + sample.decode_tps) / denom,
                    swap_fault_events: prev
                        .swap_fault_events
                        .saturating_add(u64::from(sample.swap_fault_detected)),
                    sample_count: next_count,
                    updated_at: now,
                }
            }
            None => PerfProfileRecord {
                profile_key: key,
                hardware_fp: sample.hardware_fp.clone(),
                backend_kind: sample.backend_kind.clone(),
                model_arch: sample.model_arch.clone(),
                quant_label: sample.quant_label.clone(),
                avg_ttft_ms: sample.ttft_ms,
                avg_prefill_tps: sample.prefill_tps.max(0.0),
                avg_decode_tps: sample.decode_tps,
                swap_fault_events: u64::from(sample.swap_fault_detected),
                sample_count: 1,
                updated_at: now,
            },
        };

        conn.execute(
            "INSERT INTO perf_profiles (
                profile_key, hardware_fp, backend_kind, model_arch, quant_label,
                avg_ttft_ms, avg_prefill_tps, avg_decode_tps,
                swap_fault_events, sample_count, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(profile_key) DO UPDATE SET
                avg_ttft_ms = excluded.avg_ttft_ms,
                avg_prefill_tps = excluded.avg_prefill_tps,
                avg_decode_tps = excluded.avg_decode_tps,
                swap_fault_events = excluded.swap_fault_events,
                sample_count = excluded.sample_count,
                updated_at = excluded.updated_at",
            params![
                &next.profile_key,
                &next.hardware_fp,
                &next.backend_kind,
                &next.model_arch,
                &next.quant_label,
                next.avg_ttft_ms,
                next.avg_prefill_tps,
                next.avg_decode_tps,
                next.swap_fault_events as i64,
                next.sample_count as i64,
                next.updated_at,
            ],
        )
        .map_err(db_err)?;

        Ok(next)
    })
}

/// Evaluates whether page-fault growth and decode slowdown indicate OS swap/paging thrash.
pub fn evaluate_swap_guard(
    prev_faults: Option<u64>,
    next_faults: Option<u64>,
    duration_ms: u64,
    decode_tps: f64,
    baseline_decode_tps: Option<f64>,
) -> SwapGuardVerdict {
    if duration_ms < MIN_SWAP_SAMPLE_MS {
        return SwapGuardVerdict::Ok;
    }
    let (Some(prev), Some(next)) = (prev_faults, next_faults) else {
        return SwapGuardVerdict::Ok;
    };
    let fault_delta = next.saturating_sub(prev);
    let faults_per_sec = fault_delta as f64 / (duration_ms as f64 / 1000.0);
    let slowed = decode_tps < 6.0
        || baseline_decode_tps.is_some_and(|b| b >= 8.0 && decode_tps < b * 0.55);

    if fault_delta >= MIN_FAULT_DELTA && faults_per_sec >= MIN_FAULTS_PER_SEC && slowed {
        SwapGuardVerdict::SwapPressure {
            fault_delta,
            faults_per_sec,
            decode_tps,
            baseline_decode_tps,
            advice_code: ADVICE_LOWER_CTX_OR_KV_QUANT,
        }
    } else {
        SwapGuardVerdict::Ok
    }
}

/// Samples cumulative OS page faults for `pid` (Windows `GetProcessMemoryInfo`).
#[cfg(windows)]
pub fn sample_process_page_faults(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let ok = K32GetProcessMemoryInfo(
            handle,
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .as_bool();
        let _ = CloseHandle(handle);
        if ok {
            Some(counters.PageFaultCount as u64)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
pub fn sample_process_page_faults(_pid: u32) -> Option<u64> {
    None
}

fn map_perf_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PerfProfileRecord> {
    Ok(PerfProfileRecord {
        profile_key: row.get(0)?,
        hardware_fp: row.get(1)?,
        backend_kind: row.get(2)?,
        model_arch: row.get(3)?,
        quant_label: row.get(4)?,
        avg_ttft_ms: row.get(5)?,
        avg_prefill_tps: row.get(6)?,
        avg_decode_tps: row.get(7)?,
        swap_fault_events: row.get::<_, i64>(8)?.max(0) as u64,
        sample_count: row.get::<_, i64>(9)?.max(0) as u64,
        updated_at: row.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_profiles_upsert_computes_running_averages() {
        let store = Store::open_in_memory().unwrap();
        let s1 = PerfRunSample {
            hardware_fp: "abc1234567890def".to_string(),
            backend_kind: "vulkan".to_string(),
            model_arch: "qwen3".to_string(),
            quant_label: "Q4_K_M".to_string(),
            ttft_ms: 400.0,
            prefill_tps: 900.0,
            decode_tps: 20.0,
            swap_fault_detected: false,
        };
        let r1 = record_perf_sample(&store, &s1).unwrap();
        assert_eq!(r1.sample_count, 1);
        assert_eq!(r1.swap_fault_events, 0);
        assert!((r1.avg_decode_tps - 20.0).abs() < 1e-6);

        let s2 = PerfRunSample {
            ttft_ms: 600.0,
            prefill_tps: 1100.0,
            decode_tps: 24.0,
            swap_fault_detected: true,
            ..s1.clone()
        };
        let r2 = record_perf_sample(&store, &s2).unwrap();
        assert_eq!(r2.sample_count, 2);
        assert_eq!(r2.swap_fault_events, 1);
        assert!((r2.avg_ttft_ms - 500.0).abs() < 1e-6);
        assert!((r2.avg_prefill_tps - 1000.0).abs() < 1e-6);
        assert!((r2.avg_decode_tps - 22.0).abs() < 1e-6);

        let loaded = get_perf_profile(&store, &r2.profile_key).unwrap().unwrap();
        assert_eq!(loaded.sample_count, 2);
        assert_eq!(list_perf_profiles(&store, 10).unwrap().len(), 1);
    }

    #[test]
    fn swap_guard_flags_paging_thrash_and_ignores_normal_runs() {
        assert_eq!(
            evaluate_swap_guard(Some(1000), Some(2000), 2000, 22.0, Some(22.0)),
            SwapGuardVerdict::Ok
        );
        // High faults but healthy speed -> OK
        assert_eq!(
            evaluate_swap_guard(Some(0), Some(40_000), 2000, 20.0, Some(22.0)),
            SwapGuardVerdict::Ok
        );
        // High faults AND sharp decode drop vs baseline -> SwapPressure
        match evaluate_swap_guard(Some(10_000), Some(50_000), 2000, 9.0, Some(22.0)) {
            SwapGuardVerdict::SwapPressure {
                fault_delta,
                advice_code,
                ..
            } => {
                assert_eq!(fault_delta, 40_000);
                assert_eq!(advice_code, ADVICE_LOWER_CTX_OR_KV_QUANT);
            }
            SwapGuardVerdict::Ok => panic!("expected SwapPressure"),
        }
        // Too short duration -> ignored
        assert_eq!(
            evaluate_swap_guard(Some(0), Some(50_000), 200, 3.0, Some(22.0)),
            SwapGuardVerdict::Ok
        );
    }

    #[cfg(windows)]
    #[test]
    fn samples_current_windows_process_page_faults() {
        let faults = sample_process_page_faults(std::process::id())
            .expect("expected Windows page fault counter");
        assert!(faults > 0);
    }
}
