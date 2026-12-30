pub mod arena;
pub mod chat;
pub mod engine;
pub mod events;
pub mod extensions;
pub mod fabric;
pub mod gateway;
pub mod hardware;
pub mod hub;
pub mod logging;
pub mod mcp;
pub mod paths;
pub mod rag;
pub mod store;
pub mod studio;

pub use arena::ArenaService;
pub use chat::ChatService;
pub use engine::controller::RuntimeController;
pub use engine::{
    ActiveProcessSlot, EngineRegistry, ExecutionBackend, FailureKind, InferenceEngine,
};
pub use events::{EventSink, NoopEventSink};
pub use extensions::{
    provision_preloaded_seed_assets, provision_preloaded_seed_assets_at, AuditSink,
    KnowledgeSource, KnowledgeSourceRegistry, LicenseProvider, LocalStoreKnowledgeSource,
    PolicyEngine, PolicySource, RecordingAuditSink, RuntimeExtensions, SeedProvisionSummary,
};
pub use fabric::{
    compute_prefix_hash, slot_filename_for, source_fingerprint, ComputeLane, DerivedArtifactCache,
    GpuLeaseGuard, JobContext, KvCachePool, ResourceGovernor, ScopedTempDir, WorkloadKind,
    DEFAULT_KV_POOL_MAX_BYTES,
};
pub use gateway::GatewayServer;
pub use hardware::{create_hardware_probe, get_top_memory_processes, HardwareProbe};
pub use logging::{init_logging, resolve_logs_dir};
pub use mcp::McpManager;
pub use paths::AppPaths;
pub use rag::{FolderWatchService, HybridSearchParams, RagService, RagTurnPlan};
pub use store::Store;
pub use studio::StudioService;
