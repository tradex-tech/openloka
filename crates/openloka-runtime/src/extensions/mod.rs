pub mod community;
pub mod policy_engine;
pub mod seed_provisioner;
pub mod traits;

use std::sync::Arc;

use openloka_core::BrandManifest;

pub use community::{
    CommunityLicenseProvider, EmptyPolicySource, LocalStoreKnowledgeSource, NoopAuditSink,
    RecordingAuditSink, DEFAULT_EMBEDDING_MODEL_ID,
};
pub use policy_engine::{
    ensure_outbound_network_allowed, is_outbound_network_allowed, set_outbound_network_allowed,
    PolicyEngine,
};
pub use seed_provisioner::{
    provision_preloaded_seed_assets, provision_preloaded_seed_assets_at, SeedProvisionSummary,
};
pub use traits::{
    AuditSink, KnowledgeSource, KnowledgeSourceRegistry, LicenseProvider, PolicySource,
    LOCAL_KNOWLEDGE_SOURCE_ID,
};

/// Dependency-injection bundle passed into `openloka_lib::run_with_context_and_extensions`.
/// Keeps the public open-source `Cargo.toml` 100% free of private dependencies or `#[cfg]` sprawl.
pub struct RuntimeExtensions {
    pub brand: BrandManifest,
    pub license_provider: Arc<dyn LicenseProvider>,
    pub policy_source: Arc<dyn PolicySource>,
    pub audit_sink: Arc<dyn AuditSink>,
    pub extra_knowledge_sources: Vec<Arc<dyn KnowledgeSource>>,
}

impl Default for RuntimeExtensions {
    fn default() -> Self {
        Self::community()
    }
}

impl RuntimeExtensions {
    pub fn community() -> Self {
        Self {
            brand: BrandManifest::openloka_default(),
            license_provider: Arc::new(CommunityLicenseProvider),
            policy_source: Arc::new(EmptyPolicySource),
            audit_sink: Arc::new(NoopAuditSink),
            extra_knowledge_sources: Vec::new(),
        }
    }

    /// Loads an OEM `BrandManifest` ONLY when baked at compile time (`OPENLOKA_EMBEDDED_BRAND_JSON`),
    /// falling back to `RuntimeExtensions::community()`. Never reads runtime env vars so official
    /// prebuilt Community binaries cannot be white-labeled at runtime without a commercial OEM build.
    pub fn from_env_or_community() -> Self {
        let mut ext = Self::community();
        if let Some(inline_json) = option_env!("OPENLOKA_EMBEDDED_BRAND_JSON") {
            if let Ok(parsed) = serde_json::from_str::<BrandManifest>(inline_json) {
                ext.brand = parsed.normalized();
            }
        }
        ext
    }
}
