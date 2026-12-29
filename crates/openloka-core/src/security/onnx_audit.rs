use std::path::Path;

use crate::error::AppError;

use super::{AuditFinding, AuditSeverity};

fn is_unsafe_external_location(loc: &str) -> bool {
    let trimmed = loc.trim();
    trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains(':')
        || trimmed.contains("://")
        || trimmed.split(['/', '\\']).any(|seg| seg == "..")
}

/// Scans ONNX protobuf bytes for `StringStringEntryProto` (`key="location"`, `value=<path>`)
/// entries referencing parent directories, absolute paths, drive letters, or remote URLs.
pub fn audit_onnx_bytes(bytes: &[u8]) -> Vec<AuditFinding> {
    // In ONNX protobuf wire format, StringStringEntryProto is:
    //   0x0a 0x08 "location" 0x12 <varint_len> <utf8_location_bytes>
    const KEY_NEEDLE: &[u8] = b"\x0a\x08location\x12";
    let mut findings = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = bytes[cursor..]
        .windows(KEY_NEEDLE.len())
        .position(|w| w == KEY_NEEDLE)
    {
        let len_start = cursor + rel + KEY_NEEDLE.len();
        if len_start >= bytes.len() {
            break;
        }
        let mut val_len = 0usize;
        let mut shift = 0u32;
        let mut pos = len_start;
        let mut valid_varint = false;
        while pos < bytes.len() && shift <= 28 {
            let b = bytes[pos];
            pos += 1;
            val_len |= ((b & 0x7f) as usize) << shift;
            if b & 0x80 == 0 {
                valid_varint = true;
                break;
            }
            shift += 7;
        }
        if valid_varint && val_len > 0 && val_len <= 1024 && pos + val_len <= bytes.len() {
            if let Ok(loc) = std::str::from_utf8(&bytes[pos..pos + val_len]) {
                if is_unsafe_external_location(loc) {
                    findings.push(AuditFinding {
                        code: "ONNX_EXTERNAL_DATA_TRAVERSAL".to_string(),
                        severity: AuditSeverity::Critical,
                        detail: format!("Unsafe ONNX external_data location blocked: '{loc}'"),
                    });
                }
            }
        }
        cursor = pos.max(len_start + 1);
    }

    findings
}

/// Reads an `.onnx` file and verifies it contains no unsafe `external_data` path traversals.
pub fn audit_onnx_file(path: &Path) -> Result<Vec<AuditFinding>, AppError> {
    let bytes = std::fs::read(path)?;
    Ok(audit_onnx_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_entry(location: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"\x0a\x08location\x12");
        out.push(location.len() as u8);
        out.extend_from_slice(location.as_bytes());
        out
    }

    #[test]
    fn blocks_onnx_external_data_traversal_and_allows_safe_sibling() {
        let safe = encode_entry("model_weights.bin");
        assert!(audit_onnx_bytes(&safe).is_empty());

        for bad in [
            "../../../Windows/System32/config/SAM",
            "/etc/passwd",
            "C:\\Users\\victim\\secret.txt",
            "https://evil.example/weights.bin",
        ] {
            let payload = encode_entry(bad);
            let findings = audit_onnx_bytes(&payload);
            assert_eq!(findings.len(), 1, "expected finding for {bad}");
            assert_eq!(findings[0].code, "ONNX_EXTERNAL_DATA_TRAVERSAL");
            assert_eq!(findings[0].severity, AuditSeverity::Critical);
        }
    }
}
