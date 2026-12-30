use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use openloka_core::{
    resolve_effective_policy, AppError, AuditDetailLevel, AuditEvent, AuditEventKind,
    BrandManifest, EffectivePolicy, Entitlements, PolicyAction, PolicyLockEntry,
    RuntimeContextSnapshot, UserPolicySettings,
};

use crate::extensions::community::{CommunityLicenseProvider, EmptyPolicySource, NoopAuditSink};
use crate::extensions::traits::{
    AuditSink, KnowledgeSourceRegistry, LicenseProvider, PolicySource,
};
use crate::hardware::current_timestamp_ms;
use crate::store::Store;

/// Lowest-level process-wide outbound network gate.
/// Checked before ANY outbound HTTP download/probe (`download_stream`, `chunked`, `onnx_installer`,
/// `hub/{rankings,search,preflight}`) so air-gapped Enterprise machines emit zero surprise packets.
static OUTBOUND_NETWORK_ALLOWED: AtomicBool = AtomicBool::new(true);

pub fn is_outbound_network_allowed() -> bool {
    OUTBOUND_NETWORK_ALLOWED.load(Ordering::SeqCst)
}

pub fn set_outbound_network_allowed(allowed: bool) {
    OUTBOUND_NETWORK_ALLOWED.store(allowed, Ordering::SeqCst);
}

pub fn ensure_outbound_network_allowed(component_hint: &str) -> Result<(), AppError> {
    if is_outbound_network_allowed() {
        Ok(())
    } else {
        Err(AppError::PolicyBlocked(format!(
            "Outbound network access is disabled by organization policy (missing preloaded component or remote request: {component_hint})."
        )))
    }
}

/// Backend-authoritative policy evaluation and audit dispatch engine.
#[derive(Clone)]
pub struct PolicyEngine {
    brand: BrandManifest,
    license: Arc<dyn LicenseProvider>,
    policy_source: Arc<dyn PolicySource>,
    audit: Arc<dyn AuditSink>,
}

impl Default for PolicyEngine {
    fn default() -> Self {
        Self::community()
    }
}

impl PolicyEngine {
    pub fn new(
        brand: BrandManifest,
        license: Arc<dyn LicenseProvider>,
        policy_source: Arc<dyn PolicySource>,
        audit: Arc<dyn AuditSink>,
    ) -> Self {
        Self {
            brand: brand.normalized(),
            license,
            policy_source,
            audit,
        }
    }

    pub fn community() -> Self {
        Self::new(
            BrandManifest::openloka_default(),
            Arc::new(CommunityLicenseProvider),
            Arc::new(EmptyPolicySource),
            Arc::new(NoopAuditSink),
        )
    }

    pub fn brand(&self) -> &BrandManifest {
        &self.brand
    }

    pub fn entitlements(&self) -> Entitlements {
        self.license.current_entitlements()
    }

    pub fn reload_or_activate_license(
        &self,
        payload: Option<&str>,
    ) -> Result<Entitlements, AppError> {
        let ent = self.license.reload_or_activate(payload)?;
        self.audit.record(AuditEvent {
            timestamp_ms: current_timestamp_ms(),
            kind: AuditEventKind::LicenseStateChanged,
            actor_hash: None,
            model_id: None,
            model_sha256: None,
            knowledge_sources: Vec::new(),
            document_names: Vec::new(),
            prompt_tokens: None,
            completion_tokens: None,
            duration_ms: None,
            policy_key: None,
            detail: Some(format!("edition={:?}", ent.edition)),
            prompt_content: None,
            response_content: None,
        });
        Ok(ent)
    }

    pub fn resolve(&self, store: Option<&Store>) -> (EffectivePolicy, Vec<PolicyLockEntry>) {
        let user = read_user_policy_settings(store);
        let gpo = self.policy_source.load_os_group_policy();
        let file_pol = self.policy_source.load_enterprise_file_policy();
        resolve_effective_policy(
            gpo.as_ref(),
            file_pol.as_ref(),
            &user,
            self.brand.show_community_links,
        )
    }

    /// Synchronizes the process-wide `OUTBOUND_NETWORK_ALLOWED` atomic flag with the resolved policy.
    pub fn sync_process_network_gate(&self, store: Option<&Store>) -> EffectivePolicy {
        let (eff, _) = self.resolve(store);
        set_outbound_network_allowed(eff.allow_remote_downloads);
        eff
    }

    /// Evaluates `action` in Rust service code. On violation, emits a `PolicyBlocked` audit event
    /// and returns `Err(AppError::PolicyBlocked(...))`.
    pub fn enforce(
        &self,
        store: Option<&Store>,
        action: &PolicyAction,
        policy_key: &str,
    ) -> Result<EffectivePolicy, AppError> {
        let (eff, _) = self.resolve(store);
        if let Err(reason) = eff.evaluate(action) {
            self.record_audit(
                store,
                AuditEvent {
                    timestamp_ms: current_timestamp_ms(),
                    kind: AuditEventKind::PolicyBlocked,
                    actor_hash: None,
                    model_id: None,
                    model_sha256: None,
                    knowledge_sources: Vec::new(),
                    document_names: Vec::new(),
                    prompt_tokens: None,
                    completion_tokens: None,
                    duration_ms: None,
                    policy_key: Some(policy_key.to_string()),
                    detail: Some(reason.clone()),
                    prompt_content: None,
                    response_content: None,
                },
            );
            return Err(AppError::PolicyBlocked(reason));
        }
        Ok(eff)
    }

    /// Dispatches an audit event while strictly scrubbing `prompt_content` / `response_content`
    /// unless `AuditDetailLevel::FullContent` is explicitly enabled by organization policy.
    pub fn record_audit(&self, store: Option<&Store>, mut event: AuditEvent) {
        let (eff, _) = self.resolve(store);
        let ent = self.entitlements();
        let audit_active =
            eff.audit_detail_level != AuditDetailLevel::Off || ent.can_use_compliance_audit();
        if !audit_active && event.kind != AuditEventKind::PolicyBlocked {
            return;
        }
        if eff.audit_detail_level != AuditDetailLevel::FullContent {
            event.prompt_content = None;
            event.response_content = None;
        }
        self.audit.record(event);
    }

    /// Returns `true` when shared `.loka-kb` sources are permitted by license entitlements
    /// (or when running an OEM build with preloaded knowledge packs).
    pub fn shared_kb_allowed(&self) -> bool {
        let ent = self.entitlements();
        ent.can_use_shared_kb() || ent.white_label_enabled || !self.brand.is_official_openloka()
    }

    pub fn export_compliance_bundle(
        &self,
        dest_zip: &std::path::Path,
    ) -> Result<Option<String>, AppError> {
        self.audit.export_compliance_bundle(dest_zip)
    }

    pub fn snapshot(
        &self,
        store: &Store,
        kb_registry: &KnowledgeSourceRegistry,
        project_id: Option<&str>,
    ) -> RuntimeContextSnapshot {
        let entitlements = self.entitlements();
        let (effective_policy, locked_keys) = self.resolve(Some(store));
        let include_shared = self.shared_kb_allowed();
        let knowledge_sources = kb_registry.descriptors(project_id, include_shared);
        RuntimeContextSnapshot {
            brand: self.brand.clone(),
            entitlements,
            effective_policy,
            locked_keys,
            knowledge_sources,
        }
    }
}

fn read_user_policy_settings(store: Option<&Store>) -> UserPolicySettings {
    let Some(s) = store else {
        return UserPolicySettings::default();
    };
    let allow_remote = s
        .get_setting("allow_remote_downloads")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool());
    let strict_sha256 = s
        .get_setting("require_sha256")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool());
    UserPolicySettings {
        strict_sha256,
        allow_remote_downloads: allow_remote,
    }
}
