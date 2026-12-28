use super::{AuditFinding, AuditSeverity, SecurityAuditReport, TrustTier};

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

/// Evaluates repository publisher trust, typosquatting risk, and suspicious file flags.
pub fn evaluate_repo_trust(
    repo_id: &str,
    downloads: u64,
    has_suspicious_files: bool,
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
                norm_org.len() >= 4
                    && norm_pub != norm_org
                    && levenshtein_distance(&norm_pub, &norm_org) <= 2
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

    if has_suspicious_files {
        if is_verified {
            findings.push(AuditFinding {
                code: "SUSPICIOUS_REPO_FILES".to_string(),
                severity: AuditSeverity::Warning,
                detail: "Repository includes non-tensor executable or pickle files (ignored by OpenLoom)"
                    .to_string(),
            });
        } else {
            trust_tier = TrustTier::HighRisk;
            findings.push(AuditFinding {
                code: "SUSPICIOUS_REPO_FILES".to_string(),
                severity: AuditSeverity::Critical,
                detail: "Unverified repository contains executable scripts or pickle weights"
                    .to_string(),
            });
        }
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
        let r = evaluate_repo_trust("unsloth/Qwen3-8B-GGUF", 50000, false, &[], true);
        assert_eq!(r.trust_tier, TrustTier::Verified);
        assert!(r.is_verified_publisher);
        assert!(!r.blocked_by_default);

        let r_custom = evaluate_repo_trust(
            "my-team/Internal-Model-GGUF",
            5,
            false,
            &["My-Team".to_string()],
            true,
        );
        assert_eq!(r_custom.trust_tier, TrustTier::Verified);
    }

    #[test]
    fn catches_homoglyph_and_phishing_suffix_typosquats() {
        for spoof in [
            "uns1oth/Qwen3-8B-GGUF",
            "Qwen-Official/Qwen3-8B-GGUF",
            "bartowsk1/Llama-3-GGUF",
            "g00gle/Gemma-4-GGUF",
        ] {
            let r = evaluate_repo_trust(spoof, 100, false, &[], true);
            assert_eq!(r.trust_tier, TrustTier::HighRisk, "missed spoof {spoof}");
            assert!(r.blocked_by_default);
            assert!(r.findings.iter().any(|f| f.code == "TYPOSQUAT_SUSPECT"));
        }
    }

    #[test]
    fn blocks_unverified_repos_with_suspicious_files_or_fake_official_claim() {
        let r1 = evaluate_repo_trust("random-user/cool-llm", 500, true, &[], true);
        assert_eq!(r1.trust_tier, TrustTier::HighRisk);
        assert!(r1.blocked_by_default);

        let r2 = evaluate_repo_trust("some-official-mirror/llama-gguf", 3, false, &[], true);
        assert_eq!(r2.trust_tier, TrustTier::HighRisk);
        assert!(r2.findings.iter().any(|f| f.code == "LOW_REP_OFFICIAL_CLAIM"));

        // With Option A disabled by advanced user, still HighRisk but not blocked_by_default.
        let r3 = evaluate_repo_trust("random-user/cool-llm", 500, true, &[], false);
        assert_eq!(r3.trust_tier, TrustTier::HighRisk);
        assert!(!r3.blocked_by_default);
    }
}
