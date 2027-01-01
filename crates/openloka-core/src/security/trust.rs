use super::{AuditFinding, AuditSeverity, RepoFileRisk, SecurityAuditReport, TrustTier};

/// Built-in transparent allowlist of official labs and high-reputation quantizers (lowercase).
pub const VERIFIED_ORGS: &[&str] = &[
    "qwen",
    "google",
    "meta-llama",
    "mistralai",
    "deepseek-ai",
    "unsloth",
    "bartowski",
    "ggml-org",
    "city96",
    "comfy-org",
    "black-forest-labs",
    "wan-ai",
    "square-zero-labs",
    "leejet",
    "lightx2v",
    "bytedance",
    "microsoft",
    "nvidia",
    "openai",
    "stabilityai",
    "ibm-granite",
    "allenai",
];

/// Normalizes an organization handle by resolving common homoglyphs and stripping phishing suffixes.
pub fn normalize_org_token(raw: &str) -> String {
    let mut mapped = String::with_capacity(raw.len());
    for ch in raw.trim().to_ascii_lowercase().chars() {
        let norm = match ch {
            '1' | '|' => 'l',
            '0' => 'o',
            '3' => 'e',
            '5' => 's',
            '@' => 'a',
            c => c,
        };
        mapped.push(norm);
    }
    let mut s = mapped.as_str();
    for suffix in ["-official", "_official", "-verified", "-ai", "-gguf", "-labs", "-org"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            if stripped.len() >= 3 {
                s = stripped;
            }
        }
    }
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
}

/// Computes standard Levenshtein edit distance between two ASCII/UTF-8 strings.
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() {
        return b_chars.len();
    }
    if b_chars.is_empty() {
        return a_chars.len();
    }
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];
    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_chars.len()]
}

/// Evaluates repository publisher trust, typosquatting risk, and repository file risk.
pub fn evaluate_repo_trust(
    repo_id: &str,
    downloads: u64,
    repo_file_risk: RepoFileRisk,
    user_trusted_orgs: &[String],
    block_high_risk: bool,
) -> SecurityAuditReport {
    let publisher = repo_id
        .split('/')
        .next()
        .unwrap_or(repo_id)
        .trim()
        .to_string();
    let pub_lower = publisher.to_ascii_lowercase();

    let is_builtin = VERIFIED_ORGS.iter().any(|&o| o == pub_lower);
    let is_user_trusted = user_trusted_orgs
        .iter()
        .any(|o| o.trim().eq_ignore_ascii_case(&publisher));
    let is_verified = is_builtin || is_user_trusted;

    let mut findings = Vec::new();
    let mut trust_tier = if is_verified {
        TrustTier::Verified
    } else {
        TrustTier::Community
    };

    if !is_verified {
        let norm_pub = normalize_org_token(&publisher);
        if norm_pub.len() >= 4 {
            let suspect_target = VERIFIED_ORGS.iter().copied().find(|&org| {
                let norm_org = normalize_org_token(org);
                if norm_org.len() < 5 || norm_pub == norm_org {
                    return false;
                }
                let max_dist = if norm_org.len() >= 7 { 2 } else { 1 };
                norm_pub.len().abs_diff(norm_org.len()) <= 1
                    && levenshtein_distance(&norm_pub, &norm_org) <= max_dist
            });
            let phishing_suffix_impersonation = VERIFIED_ORGS.iter().copied().find(|&org| {
                let norm_org = normalize_org_token(org);
                norm_org.len() >= 4
                    && norm_pub == norm_org
                    && pub_lower != org
            });
            if let Some(target) = phishing_suffix_impersonation.or(suspect_target) {
                trust_tier = TrustTier::HighRisk;
                findings.push(AuditFinding {
                    code: "TYPOSQUAT_SUSPECT".to_string(),
                    severity: AuditSeverity::Critical,
                    detail: format!(
                        "Publisher '{publisher}' closely resembles verified organization '{target}'"
                    ),
                });
            }
        }
    }

    match repo_file_risk {
        RepoFileRisk::ExecutablePayload => {
            if is_verified {
                findings.push(AuditFinding {
                    code: "EXECUTABLE_REPO_FILES".to_string(),
                    severity: AuditSeverity::Warning,
                    detail: "Repository includes OS executable or dropper files (ignored by OpenLoka)"
                        .to_string(),
                });
            } else {
                trust_tier = TrustTier::HighRisk;
                findings.push(AuditFinding {
                    code: "EXECUTABLE_REPO_FILES".to_string(),
                    severity: AuditSeverity::Critical,
                    detail: "Unverified repository contains OS executable or dropper files (.exe/.dll/.bat/.ps1)"
                        .to_string(),
                });
            }
        }
        RepoFileRisk::IgnoredMlArtifacts => {
            findings.push(AuditFinding {
                code: "IGNORED_NON_GGUF_FILES".to_string(),
                severity: AuditSeverity::Info,
                detail: "Repository also contains scripts or legacy weights (.py/.bin/.pkl); OpenLoka ignores them and only downloads GGUF files"
                    .to_string(),
            });
        }
        RepoFileRisk::Clean => {}
    }

    if !is_verified
        && trust_tier == TrustTier::Community
        && downloads < 20
        && pub_lower.contains("official")
    {
        trust_tier = TrustTier::HighRisk;
        findings.push(AuditFinding {
            code: "LOW_REP_OFFICIAL_CLAIM".to_string(),
            severity: AuditSeverity::Critical,
            detail: format!(
                "Low-reputation publisher '{publisher}' claims 'official' status ({downloads} downloads)"
            ),
        });
    }

    let blocked_by_default = block_high_risk && trust_tier == TrustTier::HighRisk;
    SecurityAuditReport {
        trust_tier,
        publisher,
        is_verified_publisher: is_verified,
        sha256_expected: None,
        sha256_verified: false,
        template_audit_status: "clean".to_string(),
        findings,
        blocked_by_default,
        suggested_safe_template: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_verified_and_user_trusted_publishers() {
        let r = evaluate_repo_trust("unsloth/Qwen3-8B-GGUF", 50000, RepoFileRisk::Clean, &[], true);
        assert_eq!(r.trust_tier, TrustTier::Verified);
        assert!(r.is_verified_publisher);
        assert!(!r.blocked_by_default);

        let r_custom = evaluate_repo_trust(
            "my-team/Internal-Model-GGUF",
            5,
            RepoFileRisk::Clean,
            &["My-Team".to_string()],
            true,
        );
        assert_eq!(r_custom.trust_tier, TrustTier::Verified);
    }

    #[test]
    fn catches_homoglyph_and_phishing_suffix_typosquats() {
        for spoof in [
            "uns1oth/Qwen3-8B-GGUF",
            "unsltoh/Qwen3-8B-GGUF",
            "Qwen-Official/Qwen3-8B-GGUF",
            "bartowsk1/Llama-3-GGUF",
            "g00gle/Gemma-4-GGUF",
        ] {
            let r = evaluate_repo_trust(spoof, 100, RepoFileRisk::Clean, &[], true);
            assert_eq!(r.trust_tier, TrustTier::HighRisk, "missed spoof {spoof}");
            assert!(r.blocked_by_default);
            assert!(r.findings.iter().any(|f| f.code == "TYPOSQUAT_SUSPECT"));
        }

        // Unrelated short community handles near 4-char verified org names should not false-positive.
        for legit in [
            "owen/Qwen4-Uncensored-GGUF",
            "HauhauCS/Qwen4-35B-A3B-Uncensored",
        ] {
            let r = evaluate_repo_trust(legit, 500, RepoFileRisk::Clean, &[], true);
            assert_eq!(r.trust_tier, TrustTier::Community, "false positive for {legit}");
            assert!(!r.blocked_by_default);
        }
    }

    #[test]
    fn distinguishes_ignored_ml_artifacts_from_os_executables() {
        let r_ml = evaluate_repo_trust(
            "dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF",
            500,
            RepoFileRisk::IgnoredMlArtifacts,
            &[],
            true,
        );
        assert_eq!(r_ml.trust_tier, TrustTier::Community);
        assert!(!r_ml.blocked_by_default);
        assert!(r_ml
            .findings
            .iter()
            .any(|f| f.code == "IGNORED_NON_GGUF_FILES" && f.severity == AuditSeverity::Info));

        let r_exe = evaluate_repo_trust(
            "random-user/cool-llm",
            500,
            RepoFileRisk::ExecutablePayload,
            &[],
            true,
        );
        assert_eq!(r_exe.trust_tier, TrustTier::HighRisk);
        assert!(r_exe.blocked_by_default);
        assert!(r_exe
            .findings
            .iter()
            .any(|f| f.code == "EXECUTABLE_REPO_FILES" && f.severity == AuditSeverity::Critical));

        let r_official = evaluate_repo_trust(
            "some-official-mirror/llama-gguf",
            3,
            RepoFileRisk::Clean,
            &[],
            true,
        );
        assert_eq!(r_official.trust_tier, TrustTier::HighRisk);
        assert!(r_official
            .findings
            .iter()
            .any(|f| f.code == "LOW_REP_OFFICIAL_CLAIM"));

        // With Option A disabled by advanced user, still HighRisk but not blocked_by_default.
        let r_disabled = evaluate_repo_trust(
            "random-user/cool-llm",
            500,
            RepoFileRisk::ExecutablePayload,
            &[],
            false,
        );
        assert_eq!(r_disabled.trust_tier, TrustTier::HighRisk);
        assert!(!r_disabled.blocked_by_default);
    }
}
