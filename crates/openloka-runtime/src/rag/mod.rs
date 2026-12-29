pub mod agentic_tools;
pub mod engine_installer;
pub mod ingest;
pub mod onnx_models;
pub mod parsers;
pub mod service;
#[cfg(test)]
mod tests;

pub use service::{HybridSearchParams, RagService, RagTurnPlan};
