use super::{AuditFinding, AuditSeverity};

/// Category of model artifact controlling the strict extension allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelArtifactKind {
    Llm,
    StudioDiffusion,
    StudioOnnx,
    StudioLora,
}

const FORBIDDEN_EXTENSIONS: &[&str] = &[
    "pkl", "pickle", "pt", "pth", "ckpt", "bin", "py", "pyc", "pyo", "exe", "dll", "so", "dylib",
    "ps1", "bat", "cmd", "sh", "vbs", "js", "mjs", "hta", "scr", "msi",
];

/// Returns `true` if a repository filename belongs to a dangerous executable or pickle class.
pub fn is_forbidden_repo_filename(filename: &str) -> bool {
    let lower = filename.trim().to_ascii_lowercase();
    let base = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    let Some(ext) = base.rsplit('.').next().filter(|_| base.contains('.')) else {
        return false;
    };
    FORBIDDEN_EXTENSIONS.contains(&ext)
}

/// Validates a model artifact path/filename against traversal rules, forbidden extensions,
/// and the strict allowlist for `kind`.
pub fn validate_artifact_filename(filename: &str, kind: ModelArtifactKind) -> Result<(), AuditFinding> {
    let trimmed = filename.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(AuditFinding {
            code: "INVALID_FILENAME".to_string(),
            severity: AuditSeverity::Critical,
            detail: "Artifact filename is empty or contains NUL byte".to_string(),
        });
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains(':')
        || trimmed.split(['/', '\\']).any(|seg| seg == "..")
    {
        return Err(AuditFinding {
            code: "PATH_TRAVERSAL_BLOCKED".to_string(),
            severity: AuditSeverity::Critical,
            detail: format!("Unsafe path components rejected in '{trimmed}'"),
        });
    }

    let lower = trimmed.to_ascii_lowercase();
    let base = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    let ext = base
        .rsplit('.')
        .next()
        .filter(|_| base.contains('.'))
        .unwrap_or("");

    if FORBIDDEN_EXTENSIONS.contains(&ext) {
        return Err(AuditFinding {
            code: "FORBIDDEN_FILE_EXTENSION".to_string(),
            severity: AuditSeverity::Critical,
            detail: format!("Forbidden executable or pickle extension '.{ext}' blocked"),
        });
    }

    let allowed = match kind {
        ModelArtifactKind::Llm => matches!(ext, "gguf"),
        ModelArtifactKind::StudioDiffusion => matches!(ext, "gguf" | "safetensors"),
        ModelArtifactKind::StudioOnnx => matches!(ext, "onnx"),
        ModelArtifactKind::StudioLora => matches!(ext, "safetensors"),
    };
    if !allowed {
        return Err(AuditFinding {
            code: "EXTENSION_NOT_ALLOWLISTED".to_string(),
            severity: AuditSeverity::Critical,
            detail: format!("Extension '.{ext}' is not allowed for {kind:?}"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_allowlist_and_blocks_pickle_scripts_and_traversal() {
        assert!(validate_artifact_filename("Q4_K_M/Qwen3-8B-Q4_K_M.gguf", ModelArtifactKind::Llm).is_ok());
        assert!(validate_artifact_filename("rife422lite_fp32.onnx", ModelArtifactKind::StudioOnnx).is_ok());
        assert!(validate_artifact_filename("wan22_lightx2v.safetensors", ModelArtifactKind::StudioLora).is_ok());

        for bad in [
            "model.pkl",
            "pytorch_model.bin",
            "weights.pt",
            "evil.py",
            "payload.exe",
            "../escape.gguf",
            "/abs/model.gguf",
            "C:\\Windows\\model.gguf",
            "model.gguf:stream",
            "model.safetensors",
        ] {
            assert!(
                validate_artifact_filename(bad, ModelArtifactKind::Llm).is_err(),
                "expected reject for {bad}"
            );
        }
        assert!(is_forbidden_repo_filename("trust_remote_code/modeling_evil.py"));
        assert!(is_forbidden_repo_filename("pytorch_model.bin"));
        assert!(!is_forbidden_repo_filename("Qwen3-8B-Q4_K_M.gguf"));
    }
}
