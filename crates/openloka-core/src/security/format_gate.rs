use serde::{Deserialize, Serialize};

use super::{AuditFinding, AuditSeverity};

/// Category of model artifact controlling the strict extension allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelArtifactKind {
    Llm,
    StudioDiffusion,
    StudioOnnx,
    StudioLora,
}

/// Risk classification of sibling files present inside a remote repository tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepoFileRisk {
    #[default]
    Clean,
    /// Repository contains scripts or legacy ML weights (.py/.sh/.bin/.pt/.pkl)
    /// that OpenLoka never downloads or executes when pulling a `.gguf`.
    IgnoredMlArtifacts,
    /// Repository contains OS executable or dropper payloads (.exe/.dll/.bat/.ps1/...).
    ExecutablePayload,
}

impl RepoFileRisk {
    /// Combines two repository file risks, keeping the stricter classification.
    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (RepoFileRisk::ExecutablePayload, _) | (_, RepoFileRisk::ExecutablePayload) => {
                RepoFileRisk::ExecutablePayload
            }
            (RepoFileRisk::IgnoredMlArtifacts, _) | (_, RepoFileRisk::IgnoredMlArtifacts) => {
                RepoFileRisk::IgnoredMlArtifacts
            }
            (RepoFileRisk::Clean, RepoFileRisk::Clean) => RepoFileRisk::Clean,
        }
    }
}

/// Native OS executables, shared libraries, and dropper scripts — high risk in unverified repos.
const OS_EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe", "dll", "so", "dylib", "msi", "scr", "vbs", "hta", "ps1", "bat", "cmd",
];

/// Standard ML companion scripts and legacy weights — still blocked as download targets,
/// but ignored when OpenLoka downloads a safe `.gguf` artifact.
const IGNORED_ML_ARTIFACT_EXTENSIONS: &[&str] = &[
    "pkl", "pickle", "pt", "pth", "ckpt", "bin", "py", "pyc", "pyo", "sh", "js", "mjs",
];

fn extract_extension(lower_path: &str) -> &str {
    let base = lower_path.rsplit(['/', '\\']).next().unwrap_or(lower_path);
    base.rsplit('.')
        .next()
        .filter(|_| base.contains('.'))
        .unwrap_or("")
}

/// Classifies a repository tree filename by whether it poses an OS executable risk
/// or is merely an ignored ML companion artifact.
pub fn classify_repo_filename(filename: &str) -> RepoFileRisk {
    let lower = filename.trim().to_ascii_lowercase();
    let ext = extract_extension(&lower);
    if OS_EXECUTABLE_EXTENSIONS.contains(&ext) {
        RepoFileRisk::ExecutablePayload
    } else if IGNORED_ML_ARTIFACT_EXTENSIONS.contains(&ext) {
        RepoFileRisk::IgnoredMlArtifacts
    } else {
        RepoFileRisk::Clean
    }
}

/// Returns `true` if a repository filename belongs to a dangerous executable or pickle class.
pub fn is_forbidden_repo_filename(filename: &str) -> bool {
    classify_repo_filename(filename) != RepoFileRisk::Clean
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
    let ext = extract_extension(&lower);

    if OS_EXECUTABLE_EXTENSIONS.contains(&ext) || IGNORED_ML_ARTIFACT_EXTENSIONS.contains(&ext) {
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
            "quantize.sh",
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

        assert_eq!(
            classify_repo_filename("payload.exe"),
            RepoFileRisk::ExecutablePayload
        );
        assert_eq!(
            classify_repo_filename("scripts/install.ps1"),
            RepoFileRisk::ExecutablePayload
        );
        assert_eq!(
            classify_repo_filename("run.bat"),
            RepoFileRisk::ExecutablePayload
        );
        assert_eq!(
            classify_repo_filename("trust_remote_code/modeling_evil.py"),
            RepoFileRisk::IgnoredMlArtifacts
        );
        assert_eq!(
            classify_repo_filename("pytorch_model.bin"),
            RepoFileRisk::IgnoredMlArtifacts
        );
        assert_eq!(
            classify_repo_filename("weights.pkl"),
            RepoFileRisk::IgnoredMlArtifacts
        );
        assert_eq!(
            classify_repo_filename("quantize.sh"),
            RepoFileRisk::IgnoredMlArtifacts
        );
        assert_eq!(
            classify_repo_filename("Qwen3-8B-Q4_K_M.gguf"),
            RepoFileRisk::Clean
        );
        assert_eq!(classify_repo_filename("config.json"), RepoFileRisk::Clean);
        assert_eq!(classify_repo_filename("README.md"), RepoFileRisk::Clean);

        assert!(is_forbidden_repo_filename("trust_remote_code/modeling_evil.py"));
        assert!(is_forbidden_repo_filename("pytorch_model.bin"));
        assert!(!is_forbidden_repo_filename("Qwen3-8B-Q4_K_M.gguf"));

        assert_eq!(
            RepoFileRisk::Clean
                .merge(RepoFileRisk::IgnoredMlArtifacts)
                .merge(RepoFileRisk::Clean),
            RepoFileRisk::IgnoredMlArtifacts
        );
        assert_eq!(
            RepoFileRisk::IgnoredMlArtifacts.merge(RepoFileRisk::ExecutablePayload),
            RepoFileRisk::ExecutablePayload
        );
    }
}
