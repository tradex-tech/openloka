pub mod chunker;
pub mod fts;
pub mod manifest;
pub mod retrieval;
pub mod types;

pub use chunker::{
    chunk_document_sections, ChunkedChild, ChunkedParentBlock, StructuredSectionInput,
};
pub use fts::{
    build_contextual_prefix, build_fts5_match_expr, estimate_text_tokens, tokenize_for_fts5,
};
pub use manifest::{
    validate_kb_manifest_compatibility, KbManifest, CURRENT_KB_SCHEMA_VERSION,
    LOCKED_EMBEDDING_MODEL_ID,
};
pub use retrieval::{
    compose_kv_safe_rag_user_turn, compose_tier1_full_context_turn, compute_rag_token_budget,
    fuse_rrf_candidates, is_multi_hop_comparative_query, route_rag_tier,
    select_grounded_parent_blocks, RagSelectionOutcome, RerankedChildCandidate,
    AGENTIC_RAG_MAX_STEPS, BALANCED_MIN_INJECT_THRESHOLD, DEFAULT_MAX_PARENT_CITATIONS,
    DEFAULT_RERANK_TOP_K, DEFAULT_STAGE1_LIMIT, RRF_K, STRICT_ABSTENTION_THRESHOLD,
    TIER1_FULL_CONTEXT_MAX_TOKENS,
};
pub use types::{
    builtin_rag_engine_manifest, default_local_rag_source_id, RagCitation, RagDocumentKind,
    RagDocumentRecord, RagDocumentStatus, RagEngineFileSpec, RagEngineManifest, RagEngineStatus,
    RagProjectSummary, RagRouteTier, RagWatchedFolderRecord, RagWatchedFolderStatus,
    RAG_EMBEDDING_DIM,
};

#[cfg(test)]
mod tests;
