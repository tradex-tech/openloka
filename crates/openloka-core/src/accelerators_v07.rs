use serde::{Deserialize, Serialize};

pub const DIRECT_IO_SECTOR_SIZE: u64 = 4096;

/// Active auxiliary compute lane executing zero-VRAM-contention RAG & OCR workloads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum AuxAcceleratorKind {
    #[default]
    CpuPcore,
    #[serde(rename = "intel_npu_openvino")]
    IntelNpuOpenVino,
}

/// Live status of the hot-pluggable OpenVINO C++ NPU FP16 Static-Bucket accelerator plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct NpuAcceleratorStatus {
    pub hardware_detected: bool,
    pub device_name: Option<String>,
    pub runtime_installed: bool,
    pub fp16_models_installed: bool,
    pub enabled: bool,
    pub compiled_blobs_ready: bool,
    pub active_lane: AuxAcceleratorKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bundle_size_bytes: u64,
    pub fallback_reason: Option<String>,
}

/// Specialized engine variant classification managed by `EngineManager`'s 5-second auto-fallback sentinel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum EngineVariantKind {
    #[default]
    OfficialBaseline,
    IoRingMoeOptimized,
    CustomImported,
}

/// Live capability, verification, and benchmark snapshot for the Windows 11 `IoRing` (`QD=24`)
/// Direct-I/O oversized sparse-MoE streaming engine (`ggml-ioring-moe`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct IoRingMoeStatus {
    pub os_ioring_supported: bool,
    pub negotiated_ioring_version: Option<u32>,
    pub plugin_compiled: bool,
    pub plugin_path: Option<String>,
    pub enabled: bool,
    pub sentinel_verified: bool,
    pub queue_depth: u32,
    pub hot_cache_budget_mib: u32,
    pub measured_ioring_gbps: Option<f64>,
    pub measured_mmap_gbps: Option<f64>,
    pub speedup_ratio: Option<f64>,
    pub fallback_engine_id: Option<String>,
    pub last_fallback_reason: Option<String>,
}

/// 4096-byte aligned Direct-I/O read envelope wrapping an arbitrary 32-byte-aligned GGUF tensor slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectorEnvelope {
    pub aligned_offset: u64,
    pub aligned_len: usize,
    pub head_padding: usize,
    pub payload_len: usize,
}

/// Maps a raw GGUF tensor `[raw_offset .. raw_offset + raw_len)` (typically 32-byte aligned)
/// into a strict `4096-byte` sector-aligned envelope required by Windows `FILE_FLAG_NO_BUFFERING`,
/// preventing `ERROR_INVALID_PARAMETER (87)` without re-packing any GGUF file on disk.
pub fn compute_direct_io_sector_envelope(raw_offset: u64, raw_len: usize) -> SectorEnvelope {
    if raw_len == 0 {
        let aligned_offset = raw_offset & !(DIRECT_IO_SECTOR_SIZE - 1);
        return SectorEnvelope {
            aligned_offset,
            aligned_len: 0,
            head_padding: 0,
            payload_len: 0,
        };
    }
    let mask = DIRECT_IO_SECTOR_SIZE - 1;
    let aligned_offset = raw_offset & !mask;
    let head_padding = (raw_offset - aligned_offset) as usize;
    let unaligned_end = head_padding.saturating_add(raw_len) as u64;
    let aligned_len = ((unaligned_end + mask) & !mask) as usize;
    SectorEnvelope {
        aligned_offset,
        aligned_len,
        head_padding,
        payload_len: raw_len,
    }
}

/// Selects the smallest static NPU compilation bucket `>= actual_len` (clamping to the largest bucket).
pub fn select_static_seq_bucket(actual_len: usize, sorted_buckets: &[usize]) -> usize {
    debug_assert!(!sorted_buckets.is_empty());
    let len = actual_len.max(1);
    for &b in sorted_buckets {
        if len <= b {
            return b;
        }
    }
    *sorted_buckets.last().unwrap_or(&256)
}

/// Returns `true` when a filename inside a watched folder is an Office lockfile, browser partial download,
/// editor swap file, or temporary scratch file that must NEVER trigger RAG ingestion.
pub fn is_ignored_watched_filename(file_name: &str) -> bool {
    let trimmed = file_name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("~$")
        || lower.starts_with(".~")
        || lower.starts_with('.')
        || lower.ends_with('~')
    {
        return true;
    }
    const IGNORED_SUFFIXES: &[&str] = &[
        ".tmp",
        ".temp",
        ".part",
        ".crdownload",
        ".partial",
        ".swp",
        ".swo",
        ".bak",
        ".lock",
        ".lck",
        ".db-wal",
        ".db-shm",
        ".db-journal",
    ];
    IGNORED_SUFFIXES.iter().any(|ext| lower.ends_with(ext))
}

/// Returns `true` when a subdirectory inside a watched folder is a build/VCS/dependency cache.
pub fn is_ignored_watched_dirname(dir_name: &str) -> bool {
    let trimmed = dir_name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "node_modules"
            | "target"
            | "dist"
            | "build"
            | "out"
            | "venv"
            | "__pycache__"
            | "oem-dist"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sector_envelope_handles_unaligned_32byte_gguf_offsets_accurately() {
        // Exact 4KB aligned tensor
        let e0 = compute_direct_io_sector_envelope(4096 * 10, 8192);
        assert_eq!(e0.aligned_offset, 40_960);
        assert_eq!(e0.head_padding, 0);
        assert_eq!(e0.aligned_len, 8192);

        // 32-byte aligned GGUF tensor starting at 4096 + 96, length 524_288 (512 KiB)
        let e1 = compute_direct_io_sector_envelope(4192, 524_288);
        assert_eq!(e1.aligned_offset, 4096);
        assert_eq!(e1.head_padding, 96);
        assert_eq!(e1.aligned_len, 528_384); // 512 KiB + 1 extra 4KB sector
        assert_eq!(e1.aligned_offset & 4095, 0);
        assert_eq!(e1.aligned_len & 4095, 0);
        assert!(e1.head_padding + e1.payload_len <= e1.aligned_len);
    }

    #[test]
    fn static_bucket_selector_picks_tightest_npu_bucket() {
        let buckets = [128, 256, 512];
        assert_eq!(select_static_seq_bucket(0, &buckets), 128);
        assert_eq!(select_static_seq_bucket(42, &buckets), 128);
        assert_eq!(select_static_seq_bucket(128, &buckets), 128);
        assert_eq!(select_static_seq_bucket(129, &buckets), 256);
        assert_eq!(select_static_seq_bucket(900, &buckets), 512);
    }

    #[test]
    fn filters_office_lockfiles_and_build_dirs() {
        assert!(is_ignored_watched_filename("~$2026_Contract.docx"));
        assert!(is_ignored_watched_filename(".~lock.Budget.xlsx#"));
        assert!(is_ignored_watched_filename("report.pdf.crdownload"));
        assert!(is_ignored_watched_filename("draft.md.swp"));
        assert!(!is_ignored_watched_filename("2026_Contract.docx"));
        assert!(!is_ignored_watched_filename("Budget_Q4.xlsx"));

        assert!(is_ignored_watched_dirname(".git"));
        assert!(is_ignored_watched_dirname("node_modules"));
        assert!(is_ignored_watched_dirname("target"));
        assert!(!is_ignored_watched_dirname("Contracts_2026"));
    }
}
