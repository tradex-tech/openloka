pub mod agentic_tools;
pub mod engine_installer;
pub mod folder_watch;
mod folder_watch_worker;
pub mod ingest;
mod ingest_scan;
pub mod kb_pack;
pub mod onnx_models;
pub mod parsers;
pub mod service;
#[cfg(test)]
mod tests;
mod turn_planner;

pub use folder_watch::FolderWatchService;
pub use ingest_scan::{compute_chunk_sha256, IngestChunkStats};
pub use kb_pack::{
    export_project_to_loka_kb, read_loka_kb_manifest, stage_loka_kb_to_local_ssd,
    ReadOnlyLokaKbSource,
};
pub use service::{CustomRagEmbedder, HybridSearchParams, RagService, RagTurnPlan};
