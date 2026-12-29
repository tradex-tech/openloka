use std::fs::File;
use std::io::Read;
use std::path::Path;

const DEFAULT_PREFETCH_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB bounded warmup
const PREFETCH_CHUNK_BYTES: usize = 4 * 1024 * 1024; // 4 MiB sequential reads

/// Warms the OS page cache sequentially for the first portion of a stretched MoE model
/// (headers, embeddings, and early attention/router tensors) to reduce first-turn page faults.
pub async fn prefetch_model_hot_prefix(path: &Path, max_bytes: Option<u64>) -> u64 {
    let target = path.to_path_buf();
    let limit = max_bytes.unwrap_or(DEFAULT_PREFETCH_BYTES);
    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = File::open(&target) else {
            return 0;
        };
        let mut buf = vec![0u8; PREFETCH_CHUNK_BYTES];
        let mut total = 0u64;
        while total < limit {
            let want = ((limit - total) as usize).min(buf.len());
            match file.read(&mut buf[..want]) {
                Ok(0) => break,
                Ok(n) => total += n as u64,
                Err(_) => break,
            }
        }
        total
    })
    .await
    .unwrap_or(0)
}

/// Detects severe memory-thrashing when recent decode throughput drops below 40% of baseline.
pub fn detect_thrashing(recent_tps: &[f64], baseline_tps: f64) -> bool {
    if baseline_tps <= 0.0 || recent_tps.len() < 3 {
        return false;
    }
    let avg = recent_tps.iter().sum::<f64>() / recent_tps.len() as f64;
    avg < baseline_tps * 0.40
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_thrashing_only_after_sustained_drop() {
        assert!(!detect_thrashing(&[2.0, 2.0], 12.0));
        assert!(!detect_thrashing(&[8.0, 7.5, 9.0], 12.0));
        assert!(detect_thrashing(&[3.5, 3.0, 2.8], 12.0));
        assert!(!detect_thrashing(&[0.5, 0.5, 0.5], 0.0));
    }
}
