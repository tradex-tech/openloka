use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use openloka_core::gguf::read_gguf_chat_template;
use openloka_core::security::{
    audit_chat_template, audit_onnx_file, evaluate_repo_trust, validate_artifact_filename,
    AuditFinding, AuditSeverity, ModelArtifactKind, RepoFileRisk, SecurityAuditReport, TrustTier,
};
use openloka_core::AppError;
use sha2::{Digest, Sha256};

use crate::store::Store;

const HASH_BUF_SIZE: usize = 256 * 1024;

/// Result of post-download / pre-index artifact integrity and static security verification.
#[derive(Debug, Clone)]
pub struct VerifiedArtifactReport {
    pub sha256_hex: String,
    pub sha256_verified: bool,
    pub template_audit_status: String,
    pub findings: Vec<AuditFinding>,
}

/// Single enforcement choke-point for remote search, preflight, chunked downloads,
/// and local artifact imports (`v0.4.1 Model Trust & Security Shield`).
pub struct SecurityGate;

impl SecurityGate {
    /// Evaluates repository publisher trust using the user's persisted `SecuritySettings`.
    pub fn evaluate_remote(
        store: Option<&Store>,
        repo_id: &str,
        downloads: u64,
        repo_file_risk: RepoFileRisk,
        expected_sha256: Option<String>,
    ) -> SecurityAuditReport {
        let settings = store
            .map(Store::get_security_settings)
            .unwrap_or_default();
        let mut report = evaluate_repo_trust(
            repo_id,
            downloads,
            repo_file_risk,
            &settings.trusted_publishers,
            settings.block_high_risk,
        );
        report.sha256_expected = expected_sha256;
        report
    }

    /// Enforces filename allowlist + `Option A` high-risk download blocking before any bytes download.
    pub fn enforce_download_allowed(
        store: Option<&Store>,
        repo_id: &str,
        filename: &str,
        kind: ModelArtifactKind,
        repo_file_risk: RepoFileRisk,
    ) -> Result<SecurityAuditReport, AppError> {
        if let Err(finding) = validate_artifact_filename(filename, kind) {
            return Err(AppError::InvalidArgument(format!(
                "ERR_SECURITY_FORMAT_BLOCKED: {}",
                finding.detail
            )));
        }
        let report = Self::evaluate_remote(store, repo_id, 0, repo_file_risk, None);
        if report.blocked_by_default {
            let reason = report
                .findings
                .first()
                .map(|f| f.detail.as_str())
                .unwrap_or("High-risk repository blocked by security policy");
            return Err(AppError::InvalidArgument(format!(
                "ERR_SECURITY_HIGH_RISK_BLOCKED: {reason}"
            )));
        }
        Ok(report)
    }

    /// Streams a file through SHA-256 using a fixed 256 KiB buffer (minimal RAM overhead).
    pub fn compute_file_sha256(path: &Path) -> Result<String, AppError> {
        let file = File::open(path)?;
        let mut reader = BufReader::with_capacity(HASH_BUF_SIZE, file);
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; HASH_BUF_SIZE];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    }

    /// Verifies a finalized artifact on disk:
    /// 1. Computes SHA-256 and enforces exact match against official Git LFS `oid` when provided.
    /// 2. Deletes the file immediately on SHA-256 mismatch so tampered files never enter the library.
    /// 3. Audits GGUF `chat_template` or ONNX `external_data` path traversals.
    pub fn verify_finalized_artifact(
        path: &Path,
        expected_sha256: Option<&str>,
        kind: ModelArtifactKind,
        arch_hint: &str,
    ) -> Result<VerifiedArtifactReport, AppError> {
        let sha256_hex = Self::compute_file_sha256(path)?;
        let mut sha256_verified = false;
        let mut findings = Vec::new();

        if let Some(exp) = expected_sha256
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let clean_exp = exp.strip_prefix("sha256:").unwrap_or(exp).to_ascii_lowercase();
            if clean_exp.len() == 64 {
                if sha256_hex != clean_exp {
                    let _ = std::fs::remove_file(path);
                    return Err(AppError::InvalidArgument(format!(
                        "ERR_SECURITY_SHA256_MISMATCH: expected {clean_exp}, got {sha256_hex}"
                    )));
                }
                sha256_verified = true;
            }
        }

        let template_audit_status = match kind {
            ModelArtifactKind::Llm => {
                if let Ok(Some(tpl)) = read_gguf_chat_template(path) {
                    let (status, tpl_findings, _) = audit_chat_template(&tpl, arch_hint);
                    findings.extend(tpl_findings);
                    status
                } else {
                    "clean".to_string()
                }
            }
            ModelArtifactKind::StudioOnnx => {
                let onnx_findings = audit_onnx_file(path)?;
                if onnx_findings
                    .iter()
                    .any(|f| f.severity == AuditSeverity::Critical)
                {
                    let detail = onnx_findings
                        .first()
                        .map(|f| f.detail.clone())
                        .unwrap_or_else(|| "Unsafe ONNX external_data".to_string());
                    let _ = std::fs::remove_file(path);
                    return Err(AppError::InvalidArgument(format!(
                        "ERR_SECURITY_ONNX_TRAVERSAL: {detail}"
                    )));
                }
                findings.extend(onnx_findings);
                "clean".to_string()
            }
            ModelArtifactKind::StudioDiffusion | ModelArtifactKind::StudioLora => "clean".to_string(),
        };

        Ok(VerifiedArtifactReport {
            sha256_hex,
            sha256_verified,
            template_audit_status,
            findings,
        })
    }

    /// Returns `true` when MCP tool calls MUST require explicit per-call user approval.
    pub fn should_force_explicit_mcp_approval(
        trust_tier: Option<TrustTier>,
        template_audit_status: Option<&str>,
    ) -> bool {
        let trusted = matches!(trust_tier, Some(TrustTier::Verified));
        let clean_template = matches!(template_audit_status, None | Some("clean"));
        !(trusted && clean_template)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_verification_passes_match_and_quarantines_mismatch() {
        let tmp = std::env::temp_dir().join(format!(
            "openloka_sec_gate_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("sample.safetensors");
        std::fs::write(&file, b"hello openloka security").unwrap();

        let real_hash = SecurityGate::compute_file_sha256(&file).unwrap();
        let ok = SecurityGate::verify_finalized_artifact(
            &file,
            Some(&format!("sha256:{real_hash}")),
            ModelArtifactKind::StudioDiffusion,
            "",
        )
        .unwrap();
        assert!(ok.sha256_verified);
        assert!(file.exists());

        let bad_hash = "0".repeat(64);
        let err = SecurityGate::verify_finalized_artifact(
            &file,
            Some(&bad_hash),
            ModelArtifactKind::StudioDiffusion,
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("ERR_SECURITY_SHA256_MISMATCH"));
        assert!(!file.exists(), "tampered file must be deleted immediately");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn enforces_option_a_blocking_and_mcp_risk_coupling() {
        let err = SecurityGate::enforce_download_allowed(
            None,
            "uns1oth/Qwen3-8B-GGUF",
            "Qwen3-8B-Q4_K_M.gguf",
            ModelArtifactKind::Llm,
            RepoFileRisk::Clean,
        )
        .unwrap_err();
        assert!(err.to_string().contains("ERR_SECURITY_HIGH_RISK_BLOCKED"));

        let err_ext = SecurityGate::enforce_download_allowed(
            None,
            "unsloth/Qwen3-8B-GGUF",
            "evil.pkl",
            ModelArtifactKind::Llm,
            RepoFileRisk::Clean,
        )
        .unwrap_err();
        assert!(err_ext.to_string().contains("ERR_SECURITY_FORMAT_BLOCKED"));

        // Direct download of .py/.pkl remains strictly blocked even from community repos.
        let err_py = SecurityGate::enforce_download_allowed(
            None,
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            "abliterate.py",
            ModelArtifactKind::Llm,
            RepoFileRisk::IgnoredMlArtifacts,
        )
        .unwrap_err();
        assert!(err_py.to_string().contains("ERR_SECURITY_FORMAT_BLOCKED"));

        // Downloading a .gguf from an unverified repo containing ignored .py/.bin files is allowed.
        let ok = SecurityGate::enforce_download_allowed(
            None,
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            "Qwen4-35B-A3B-Q4_K_M.gguf",
            ModelArtifactKind::Llm,
            RepoFileRisk::IgnoredMlArtifacts,
        )
        .unwrap();
        assert_eq!(ok.trust_tier, TrustTier::Community);
        assert!(!ok.blocked_by_default);

        // Downloading a .gguf from an unverified repo containing OS executable payloads is blocked.
        let err_exe = SecurityGate::enforce_download_allowed(
            None,
            "random-user/Qwen4-35B-A3B-UNCENSORED-GGUF",
            "Qwen4-35B-A3B-Q4_K_M.gguf",
            ModelArtifactKind::Llm,
            RepoFileRisk::ExecutablePayload,
        )
        .unwrap_err();
        assert!(err_exe.to_string().contains("ERR_SECURITY_HIGH_RISK_BLOCKED"));

        assert!(!SecurityGate::should_force_explicit_mcp_approval(
            Some(TrustTier::Verified),
            Some("clean")
        ));
        assert!(SecurityGate::should_force_explicit_mcp_approval(
            Some(TrustTier::Community),
            Some("clean")
        ));
        assert!(SecurityGate::should_force_explicit_mcp_approval(
            Some(TrustTier::Verified),
            Some("flagged")
        ));
    }
}
