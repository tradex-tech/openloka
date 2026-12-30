use std::sync::Mutex;

use openloka_core::{
    AppError, AuditEvent, Entitlements, KnowledgeSourceCompatibility, KnowledgeSourceDescriptor,
    KnowledgeSourceKind, PolicyOverrides, RagCitation, RagDocumentRecord, RagDocumentStatus,
    RerankedChildCandidate, RAG_EMBEDDING_DIM,
};

use crate::extensions::traits::{
    AuditSink, KnowledgeSource, LicenseProvider, PolicySource, LOCAL_KNOWLEDGE_SOURCE_ID,
};
use crate::rag::engine_installer::is_rag_engine_installed;
use crate::store::Store;

pub const DEFAULT_EMBEDDING_MODEL_ID: &str = "granite-embedding-97m-r2-int8";

#[derive(Debug, Default)]
pub struct CommunityLicenseProvider;

impl LicenseProvider for CommunityLicenseProvider {
    fn current_entitlements(&self) -> Entitlements {
        Entitlements::community()
    }
}

#[derive(Debug, Default)]
pub struct EmptyPolicySource;

impl PolicySource for EmptyPolicySource {
    fn load_os_group_policy(&self) -> Option<PolicyOverrides> {
        None
    }

    fn load_enterprise_file_policy(&self) -> Option<PolicyOverrides> {
        None
    }
}

#[derive(Debug, Default)]
pub struct NoopAuditSink;

impl AuditSink for NoopAuditSink {
    #[inline]
    fn record(&self, _event: AuditEvent) {}
}

/// In-memory audit recorder used by integration tests and diagnostics.
#[derive(Debug, Default)]
pub struct RecordingAuditSink {
    events: Mutex<Vec<AuditEvent>>,
}

impl RecordingAuditSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<AuditEvent> {
        self.events.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl AuditSink for RecordingAuditSink {
    fn record(&self, event: AuditEvent) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(event);
        }
    }
}

/// Wraps the user's writable SQLite `Store` (`openloka.db`) as the primary `local` knowledge source.
pub struct LocalStoreKnowledgeSource {
    store: Store,
}

impl LocalStoreKnowledgeSource {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

impl KnowledgeSource for LocalStoreKnowledgeSource {
    fn source_id(&self) -> &str {
        LOCAL_KNOWLEDGE_SOURCE_ID
    }

    fn source_label(&self) -> &str {
        "Project Knowledge Base"
    }

    fn is_shared(&self) -> bool {
        false
    }

    fn descriptor(
        &self,
        project_id: Option<&str>,
    ) -> Result<Option<KnowledgeSourceDescriptor>, AppError> {
        let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let summary = self
            .store
            .get_rag_project_summary(pid, is_rag_engine_installed())?;
        Ok(Some(KnowledgeSourceDescriptor {
            source_id: LOCAL_KNOWLEDGE_SOURCE_ID.to_string(),
            label: self.source_label().to_string(),
            kind: KnowledgeSourceKind::LocalProject,
            doc_count: summary.ready_document_count,
            total_estimated_tokens: summary.total_estimated_tokens,
            embedding_model_id: DEFAULT_EMBEDDING_MODEL_ID.to_string(),
            embedding_dim: RAG_EMBEDDING_DIM as u32,
            compatibility: KnowledgeSourceCompatibility::Compatible,
            version: None,
            read_only: false,
            origin_path: None,
        }))
    }

    fn list_documents(&self, project_id: Option<&str>) -> Result<Vec<RagDocumentRecord>, AppError> {
        let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Vec::new());
        };
        let docs = self.store.list_rag_documents(pid)?;
        Ok(docs
            .into_iter()
            .filter(|d| d.status == RagDocumentStatus::Ready)
            .collect())
    }

    fn load_child_vectors_f16(
        &self,
        project_id: Option<&str>,
        only_tables: bool,
        file_filter: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, AppError> {
        let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Vec::new());
        };
        self.store
            .load_project_child_vectors_f16(pid, only_tables, file_filter)
    }

    fn query_fts_top(
        &self,
        project_id: Option<&str>,
        match_expr: &str,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Vec::new());
        };
        self.store.query_project_fts_top(pid, match_expr, limit)
    }

    fn load_child_candidates_with_parents(
        &self,
        child_ids: &[String],
    ) -> Result<Vec<RerankedChildCandidate>, AppError> {
        self.store.load_child_candidates_with_parents(child_ids)
    }

    fn load_all_parents(&self, project_id: Option<&str>) -> Result<Vec<RagCitation>, AppError> {
        let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Vec::new());
        };
        self.store.load_all_project_parents(pid)
    }
}
