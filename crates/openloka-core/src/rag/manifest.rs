use serde::{Deserialize, Serialize};

use crate::commercial::KnowledgeSourceCompatibility;
use crate::rag::types::RAG_EMBEDDING_DIM;

pub const CURRENT_KB_SCHEMA_VERSION: u32 = 1;
pub const LOCKED_EMBEDDING_MODEL_ID: &str = "granite-embedding-97m-r2-int8";

/// Immutable metadata header stored inside every packaged `.loka-kb` read-only knowledge base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct KbManifest {
    pub schema_version: u32,
    pub kb_id: String,
    pub title: String,
    pub version: String,
    pub embedding_model_id: String,
    pub embedding_dim: u32,
    pub chunker_version: u32,
    pub doc_count: u32,
    pub total_estimated_tokens: u32,
    pub content_sha256: String,
    pub ed25519_signature: Option<String>,
}

/// Validates whether a mounted `.loka-kb` package can safely participate in `f16` vector inner-product
/// search alongside the host's active embedding model (`IBM Granite 97M R2 INT8`, `dim = 384`).
///
/// Never allows cross-vector-space dot products: incompatible dimensions or embedding models
/// gracefully degrade to `FtsOnlyDimensionMismatch` (BM25 keyword retrieval only).
pub fn validate_kb_manifest_compatibility(manifest: &KbManifest) -> KnowledgeSourceCompatibility {
    if manifest.schema_version == 0 || manifest.schema_version > CURRENT_KB_SCHEMA_VERSION {
        return KnowledgeSourceCompatibility::UnsupportedSchema;
    }
    if manifest.embedding_dim as usize != RAG_EMBEDDING_DIM
        || !manifest
            .embedding_model_id
            .trim()
            .eq_ignore_ascii_case(LOCKED_EMBEDDING_MODEL_ID)
    {
        return KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch;
    }
    KnowledgeSourceCompatibility::Compatible
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> KbManifest {
        KbManifest {
            schema_version: 1,
            kb_id: "legal-2026".to_string(),
            title: "Tradex Legal Handbook".to_string(),
            version: "2026.4".to_string(),
            embedding_model_id: LOCKED_EMBEDDING_MODEL_ID.to_string(),
            embedding_dim: 384,
            chunker_version: 1,
            doc_count: 42,
            total_estimated_tokens: 85_000,
            content_sha256: "a".repeat(64),
            ed25519_signature: None,
        }
    }

    #[test]
    fn validates_matching_and_mismatched_kb_manifests() {
        let ok = sample_manifest();
        assert_eq!(
            validate_kb_manifest_compatibility(&ok),
            KnowledgeSourceCompatibility::Compatible
        );

        let mut wrong_dim = sample_manifest();
        wrong_dim.embedding_dim = 768;
        assert_eq!(
            validate_kb_manifest_compatibility(&wrong_dim),
            KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch
        );

        let mut wrong_model = sample_manifest();
        wrong_model.embedding_model_id = "bge-m3".to_string();
        assert_eq!(
            validate_kb_manifest_compatibility(&wrong_model),
            KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch
        );

        let mut future_schema = sample_manifest();
        future_schema.schema_version = 99;
        assert_eq!(
            validate_kb_manifest_compatibility(&future_schema),
            KnowledgeSourceCompatibility::UnsupportedSchema
        );
    }
}
