/// Window (24 hours) grouping files uploaded in the same release batch.
pub const LATEST_BATCH_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;

/// Window (14 days) used to highlight recently updated repositories.
pub const RECENT_REPO_WINDOW_MS: i64 = 14 * 24 * 60 * 60 * 1000;

/// Normalizes a raw Unix timestamp (in seconds or milliseconds) into UTC milliseconds.
pub fn normalize_unix_timestamp_ms(raw: i64) -> Option<i64> {
    if raw <= 0 {
        return None;
    }
    if raw >= 100_000_000_000 {
        Some(raw)
    } else {
        raw.checked_mul(1000)
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn max_days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Howard Hinnant's civil-to-days algorithm: days since 1970-01-01 UTC.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Parses an ISO-8601 / RFC-3339 timestamp (e.g. `"2026-12-28T14:18:33.000Z"`,
/// `"2026-12-28T22:18:33+08:00"`, or `"2026-12-28"`) into UTC Unix epoch milliseconds.
pub fn parse_iso8601_to_unix_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.len() < 10 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > max_days_in_month(year, month)
    {
        return None;
    }

    let days = days_from_civil(year, month, day);
    if s.len() == 10 {
        return days.checked_mul(86_400_000);
    }

    let sep = bytes[10];
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    let rest = s.get(11..)?;
    if rest.len() < 8 || rest.as_bytes()[2] != b':' || rest.as_bytes()[5] != b':' {
        return None;
    }
    let hour: i64 = rest.get(0..2)?.parse().ok()?;
    let min: i64 = rest.get(3..5)?.parse().ok()?;
    let sec: i64 = rest.get(6..8)?.parse().ok()?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&min) || !(0..=60).contains(&sec) {
        return None;
    }

    let mut tail = rest.get(8..)?;
    let mut millis: i64 = 0;
    if let Some(after_dot) = tail.strip_prefix('.') {
        let digit_len = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digit_len == 0 {
            return None;
        }
        let digits = &after_dot[..digit_len];
        let mut frac_ms: i64 = 0;
        for i in 0..3 {
            frac_ms *= 10;
            if let Some(&b) = digits.as_bytes().get(i) {
                frac_ms += i64::from(b - b'0');
            }
        }
        millis = frac_ms;
        tail = &after_dot[digit_len..];
    }

    let tz_offset_ms: i64 = if tail.is_empty() || tail == "Z" || tail == "z" {
        0
    } else {
        let sign: i64 = match tail.as_bytes().first()? {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let tz = &tail[1..];
        let (tz_h, tz_m): (i64, i64) = if tz.len() == 5 && tz.as_bytes()[2] == b':' {
            (tz.get(0..2)?.parse().ok()?, tz.get(3..5)?.parse().ok()?)
        } else if tz.len() == 4 {
            (tz.get(0..2)?.parse().ok()?, tz.get(2..4)?.parse().ok()?)
        } else {
            return None;
        };
        if !(0..=23).contains(&tz_h) || !(0..=59).contains(&tz_m) {
            return None;
        }
        sign * (tz_h * 3_600_000 + tz_m * 60_000)
    };

    let utc_ms = days
        .checked_mul(86_400_000)?
        .checked_add(hour * 3_600_000 + min * 60_000 + sec.min(59) * 1000 + millis)?
        .checked_sub(tz_offset_ms)?;
    Some(utc_ms)
}

fn is_generic_upload_boilerplate(lower: &str) -> bool {
    if matches!(
        lower,
        "initial commit"
            | "first commit"
            | "init"
            | "update"
            | "add files via upload"
            | "update readme.md"
            | "create readme.md"
    ) {
        return true;
    }
    if (lower.starts_with("upload ")
        || lower.starts_with("create ")
        || lower.starts_with("delete ")
        || lower.starts_with("update "))
        && (lower.ends_with(" using huggingface_hub") || lower.ends_with(" with huggingface_hub"))
    {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("upload ") {
        let rest = rest
            .strip_suffix(" files")
            .or_else(|| rest.strip_suffix(" file"));
        if let Some(num_part) = rest {
            if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

/// Cleans an upstream git commit title into a concise, meaningful single-line update note.
/// Suppresses generic upload tool boilerplate (`"Upload folder using huggingface_hub"`, etc.)
/// while preserving meaningful release notes such as `"Unsloth Dynamic v3.5"`.
pub fn normalize_commit_summary(raw: &str) -> Option<String> {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?;
    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let lower = collapsed.to_ascii_lowercase();
    if is_generic_upload_boilerplate(&lower) {
        return None;
    }
    let char_count = collapsed.chars().count();
    if char_count <= 80 {
        Some(collapsed)
    } else {
        let prefix: String = collapsed.chars().take(77).collect();
        Some(format!("{}...", prefix.trim_end()))
    }
}

/// Identifies variants belonging to the repository's newest update batch when a repository
/// contains multiple distinct release batches separated by more than [`LATEST_BATCH_WINDOW_MS`].
///
/// Single-batch repositories (where all files were uploaded within the same 24-hour window)
/// return `false` across all items so UI rows are not flooded with redundant badges.
pub fn compute_latest_batch_flags(timestamps: &[Option<i64>]) -> Vec<bool> {
    let mut min_ts: Option<i64> = None;
    let mut max_ts: Option<i64> = None;
    for &ts in timestamps.iter().flatten() {
        min_ts = Some(min_ts.map_or(ts, |cur| cur.min(ts)));
        max_ts = Some(max_ts.map_or(ts, |cur| cur.max(ts)));
    }
    let (Some(min_val), Some(max_val)) = (min_ts, max_ts) else {
        return vec![false; timestamps.len()];
    };
    if max_val.saturating_sub(min_val) <= LATEST_BATCH_WINDOW_MS {
        return vec![false; timestamps.len()];
    }
    timestamps
        .iter()
        .map(|opt| opt.is_some_and(|ts| max_val.saturating_sub(ts) <= LATEST_BATCH_WINDOW_MS))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso8601_and_unix_timestamps_accurately() {
        assert_eq!(parse_iso8601_to_unix_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601_to_unix_ms("2026-12-28T14:18:33.000Z"),
            Some(1_798_467_513_000)
        );
        // Same instant expressed in +08:00
        assert_eq!(
            parse_iso8601_to_unix_ms("2026-12-28T22:18:33+08:00"),
            Some(1_798_467_513_000)
        );
        assert_eq!(
            parse_iso8601_to_unix_ms("2026-12-07T14:04:57.250Z"),
            Some(1_796_652_297_250)
        );
        assert_eq!(parse_iso8601_to_unix_ms("2026-02-29T00:00:00Z"), None);
        assert_eq!(
            parse_iso8601_to_unix_ms("2024-02-29"),
            Some(1_709_164_800_000)
        );

        assert_eq!(
            normalize_unix_timestamp_ms(1_746_797_585),
            Some(1_746_797_585_000)
        );
        assert_eq!(
            normalize_unix_timestamp_ms(1_746_797_585_123),
            Some(1_746_797_585_123)
        );
        assert_eq!(normalize_unix_timestamp_ms(0), None);
    }

    #[test]
    fn filters_generic_upload_boilerplate_while_preserving_release_notes() {
        assert_eq!(
            normalize_commit_summary("Unsloth Dynamic v3.5\n\nExtra details"),
            Some("Unsloth Dynamic v3.5".to_string())
        );
        assert_eq!(
            normalize_commit_summary("  Official   Qwen4  MTP update "),
            Some("Official Qwen4 MTP update".to_string())
        );
        assert_eq!(
            normalize_commit_summary("Upload folder using huggingface_hub"),
            None
        );
        assert_eq!(
            normalize_commit_summary("Upload Qwen3-8B-Q4_K_M.gguf with huggingface_hub"),
            None
        );
        assert_eq!(normalize_commit_summary("Upload 12 files"), None);
        assert_eq!(normalize_commit_summary("initial commit"), None);
    }

    #[test]
    fn marks_latest_batch_only_when_repo_has_mixed_update_batches() {
        let dec07 = parse_iso8601_to_unix_ms("2026-12-07T14:04:57.000Z");
        let dec28_a = parse_iso8601_to_unix_ms("2026-12-28T14:18:33.000Z");
        let dec28_b = parse_iso8601_to_unix_ms("2026-12-28T14:19:19.000Z");

        // Mixed Dec 7 vs Dec 28 repo -> Dec 28 variants marked true, Dec 7 marked false
        let mixed = compute_latest_batch_flags(&[dec07, dec28_a, dec28_b, None]);
        assert_eq!(mixed, vec![false, true, true, false]);

        // Single-day upload batch -> none marked as partial update
        let same_day = compute_latest_batch_flags(&[dec28_a, dec28_b]);
        assert_eq!(same_day, vec![false, false]);
    }
}
