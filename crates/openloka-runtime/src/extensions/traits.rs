use std::sync::{Arc, RwLock};

use openloka_core::{
    AppError, AuditEvent, Entitlements, KnowledgeSourceDescriptor, PolicyOverrides, RagCitation,
    RagDocumentRecord, RerankedChildCandidate,
};

pub const LOCAL_KNOWLEDGE_SOURCE_ID: &str = "local";

/// Pluggable license verification seam (`CommunityLicenseProvider` in OSS;
/// offline `Ed25519LicenseProvider` in `openloka-enterprise`).
pub trait LicenseProvider: Send + Sync {
    fn current_entitlements(&self) -> Entitlements;

    fn reload_or_activate(&self, _license_payload: Option<&str>) -> Result<Entitlements, AppError> {
        Ok(self.current_entitlements())
    }
}

/// Pluggable organization policy loader (`EmptyPolicySource` in OSS;
/// Windows `HKLM` GPO + signed `ProgramData` JSON loader in `openloka-enterprise`).
pub trait PolicySource: Send + Sync {
    fn load_os_group_policy(&self) -> Option<PolicyOverrides>;
    fn load_enterprise_file_policy(&self) -> Option<PolicyOverrides>;
}

/// Pluggable compliance audit event sink (`NoopAuditSink` in OSS;
/// hash-chained `SignedAuditSink` in `openloka-enterprise`).
pub trait AuditSink: Send + Sync {
    fn record(&self, event: AuditEvent);

    /// Exports all compliance audit logs + chain verification summary into `dest_zip` when active.
    fn export_compliance_bundle(
        &self,
        _dest_zip: &std::path::Path,
    ) -> Result<Option<String>, AppError> {
        Ok(None)
    }
}

/// Pluggable knowledge base source (`LocalStoreKnowledgeSource` for personal `openloka.db`;
/// immutable local-SSD-staged `.loka-kb` mounts for Enterprise & OEM).
pub trait KnowledgeSource: Send + Sync {
    fn source_id(&self) -> &str;

    fn source_label(&self) -> &str;

    fn is_shared(&self) -> bool;

    fn supports_vector_search(&self) -> bool {
        true
    }

    fn descriptor(
        &self,
        project_id: Option<&str>,
    ) -> Result<Option<KnowledgeSourceDescriptor>, AppError>;

    fn list_documents(&self, project_id: Option<&str>) -> Result<Vec<RagDocumentRecord>, AppError>;

    fn load_child_vectors_f16(
        &self,
        project_id: Option<&str>,
        only_tables: bool,
        file_filter: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, AppError>;

    fn query_fts_top(
        &self,
        project_id: Option<&str>,
        match_expr: &str,
        limit: usize,
    ) -> Result<Vec<String>, AppError>;

    fn load_child_candidates_with_parents(
        &self,
        child_ids: &[String],
    ) -> Result<Vec<RerankedChildCandidate>, AppError>;

    fn load_all_parents(&self, project_id: Option<&str>) -> Result<Vec<RagCitation>, AppError>;
}

/// Registry combining the user's writable project KB with zero or more read-only shared `.loka-kb` packs.
pub struct KnowledgeSourceRegistry {
    local_source: Arc<dyn KnowledgeSource>,
    shared_sources: RwLock<Vec<Arc<dyn KnowledgeSource>>>,
}

impl KnowledgeSourceRegistry {
    pub fn new(
        local_source: Arc<dyn KnowledgeSource>,
        initial_shared: Vec<Arc<dyn KnowledgeSource>>,
    ) -> Self {
        Self {
            local_source,
            shared_sources: RwLock::new(initial_shared),
        }
    }

    pub fn register_shared_source(&self, source: Arc<dyn KnowledgeSource>) {
        if let Ok(mut guard) = self.shared_sources.write() {
            guard.retain(|s| s.source_id() != source.source_id());
            guard.push(source);
        }
    }

    pub fn clear_shared_sources(&self) {
        if let Ok(mut guard) = self.shared_sources.write() {
            guard.clear();
        }
    }

    pub fn active_sources(&self, include_shared: bool) -> Vec<Arc<dyn KnowledgeSource>> {
        let mut out = vec![Arc::clone(&self.local_source)];
        if include_shared {
            if let Ok(guard) = self.shared_sources.read() {
                out.extend(guard.iter().cloned());
            }
        }
        out
    }

    pub fn find_source(
        &self,
        source_id: &str,
        include_shared: bool,
    ) -> Option<Arc<dyn KnowledgeSource>> {
        self.active_sources(include_shared)
            .into_iter()
            .find(|s| s.source_id() == source_id)
    }

    pub fn descriptors(
        &self,
        project_id: Option<&str>,
        include_shared: bool,
    ) -> Vec<KnowledgeSourceDescriptor> {
        let mut list = Vec::new();
        for src in self.active_sources(include_shared) {
            if let Ok(Some(desc)) = src.descriptor(project_id) {
                list.push(desc);
            }
        }
        list
    }
}
