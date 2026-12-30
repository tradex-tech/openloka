pub mod audit;
pub mod brand;
pub mod license;
pub mod policy;

pub use audit::*;
pub use brand::*;
pub use license::*;
pub use policy::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_precedence_gpo_beats_file_beats_user() {
        let user = UserPolicySettings {
            strict_sha256: Some(false),
            allow_remote_downloads: Some(true),
        };
        let file_policy = PolicyOverrides {
            allow_remote_downloads: Some(false),
            require_sha256: Some(true),
            mcp_policy: Some(McpPolicyMode::ForceManualApproval),
            ..Default::default()
        };
        let gpo = PolicyOverrides {
            mcp_policy: Some(McpPolicyMode::Disabled),
            force_rag_strict_grounding: Some(true),
            ..Default::default()
        };

        let (eff, locks) = resolve_effective_policy(Some(&gpo), Some(&file_policy), &user, true);
        assert!(!eff.allow_remote_downloads);
        assert!(eff.require_sha256);
        assert!(eff.force_rag_strict_grounding);
        assert_eq!(eff.mcp_policy, McpPolicyMode::Disabled);

        let mcp_lock = locks.iter().find(|l| l.key == "mcpPolicy").unwrap();
        assert_eq!(mcp_lock.source, PolicySourceTier::OsGroupPolicy);
        let dl_lock = locks
            .iter()
            .find(|l| l.key == "allowRemoteDownloads")
            .unwrap();
        assert_eq!(dl_lock.source, PolicySourceTier::EnterprisePolicyFile);
    }

    #[test]
    fn policy_action_enforcement_matrix() {
        let mut eff = EffectivePolicy::community_default();
        eff.allow_remote_downloads = false;
        assert!(eff
            .evaluate(&PolicyAction::RemoteDownload {
                repo_id: Some("Qwen/Qwen3-8B-GGUF".to_string()),
                has_sha256: true,
            })
            .is_err());

        eff.allow_remote_downloads = true;
        eff.allowed_publishers = vec!["Qwen".to_string(), "bartowski".to_string()];
        eff.require_sha256 = true;
        assert!(eff
            .evaluate(&PolicyAction::RemoteDownload {
                repo_id: Some("untrusted/model-gguf".to_string()),
                has_sha256: true,
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::RemoteDownload {
                repo_id: Some("qwen/Qwen3-8B-GGUF".to_string()),
                has_sha256: false,
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::RemoteDownload {
                repo_id: Some("Qwen/Qwen3-8B-GGUF".to_string()),
                has_sha256: true,
            })
            .is_ok());

        eff.allow_unverified_local_models = false;
        assert!(eff
            .evaluate(&PolicyAction::LoadLocalModel {
                is_trusted_dir: false,
                sha256_verified: false,
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::LoadLocalModel {
                is_trusted_dir: true,
                sha256_verified: false,
            })
            .is_ok());

        eff.force_rag_strict_grounding = true;
        assert!(eff
            .evaluate(&PolicyAction::DisableRagStrictGrounding)
            .is_err());

        eff.mcp_policy = McpPolicyMode::AllowlistOnly;
        eff.mcp_allowed_commands = vec!["npx".to_string()];
        assert!(eff
            .evaluate(&PolicyAction::ConnectMcpServer {
                command: "C:\\Program Files\\nodejs\\npx.cmd".to_string()
            })
            .is_ok());
        assert!(eff
            .evaluate(&PolicyAction::ConnectMcpServer {
                command: "powershell.exe".to_string()
            })
            .is_err());

        eff.gateway_policy = GatewayPolicyMode::LoopbackRequireKey;
        assert!(eff
            .evaluate(&PolicyAction::StartGateway {
                bind_host: "0.0.0.0".to_string(),
                has_api_key: true,
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::StartGateway {
                bind_host: "127.0.0.1".to_string(),
                has_api_key: false,
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::StartGateway {
                bind_host: "127.0.0.1".to_string(),
                has_api_key: true,
            })
            .is_ok());

        eff.hidden_nav_tabs = vec!["studio".to_string(), "benchmark".to_string()];
        assert!(eff
            .evaluate(&PolicyAction::AccessTab {
                nav_id: "Studio".to_string()
            })
            .is_err());
        assert!(eff
            .evaluate(&PolicyAction::AccessTab {
                nav_id: "chat".to_string()
            })
            .is_ok());
    }

    #[test]
    fn oem_brand_manifest_disables_legacy_migration_and_sanitizes_dirs() {
        let mut oem = BrandManifest::openloka_default();
        oem.brand_id = "Partner-AIPC".to_string();
        oem.product_name = "Partner AI Workstation".to_string();
        oem.data_dir_name = "..\\PartnerAI/Evil".to_string();
        oem.show_community_links = false;
        oem.enable_legacy_openloom_migration = true; // must be forced false!

        let norm = oem.normalized();
        assert_eq!(norm.brand_id, "partner-aipc");
        assert!(!norm.enable_legacy_openloom_migration);
        assert!(norm.repository_url.is_none());
        assert!(!norm.data_dir_name.contains(".."));
        assert!(!norm.data_dir_name.contains('\\'));
        assert!(!norm.data_dir_name.contains('/'));
        assert_eq!(norm.http_user_agent("1.0.0"), "PartnerAIWorkstation/1.0.0");
    }

    #[test]
    fn entitlements_soft_degrade_keeps_grace_active_and_suspends_on_expired() {
        let mut ent = Entitlements {
            edition: EditionKind::Enterprise,
            license_state: LicenseState::GracePeriod { days_remaining: 7 },
            licensed_to: Some("Tradex Legal".to_string()),
            max_seats: Some(50),
            expires_at_ms: Some(1_900_000_000_000),
            enterprise_policy_enabled: true,
            shared_kb_enabled: true,
            compliance_audit_enabled: true,
            white_label_enabled: false,
        };
        assert!(ent.can_use_shared_kb());
        assert!(ent.can_use_compliance_audit());

        ent.license_state = LicenseState::Expired;
        assert!(!ent.can_use_shared_kb());
        assert!(!ent.can_use_compliance_audit());
    }
}
