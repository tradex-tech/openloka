use serde::{Deserialize, Serialize};

/// Embedding vector dimension of the `V5-301`-locked IBM Granite 97M Multilingual R2 ONNX model.
pub const RAG_EMBEDDING_DIM: usize = 384;

/// Single file entry within the SHA-256-pinned commercial (`Apache-2.0`) RAG ONNX engine bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagEngineFileSpec {
    pub repo_id: &'static str,
    pub remote_path: &'static str,
    pub local_subdir: &'static str,
    pub local_filename: &'static str,
    pub size_bytes: u64,
    pub expected_sha256: &'static str,
}

/// Official `Apache-2.0` dual-model manifest locked by `V5-301` real-hardware benchmarks
/// (`120.76 ms` end-to-end @ 10,000 chunks, `5/5` Trilingual Hit@1, `+0.998` abstention gap,
/// `+0.0 MiB` GPU VRAM contention on `AuxCpuPcore`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RagEngineManifest {
    pub embedding_model_name: &'static str,
    pub reranker_model_name: &'static str,
    pub license: &'static str,
    pub embedding_dim: usize,
    pub embed_onnx: RagEngineFileSpec,
    pub embed_tokenizer: RagEngineFileSpec,
    pub rerank_onnx: RagEngineFileSpec,
    pub rerank_tokenizer: RagEngineFileSpec,
}

impl RagEngineManifest {
    pub fn total_size_bytes(&self) -> u64 {
        self.embed_onnx.size_bytes
            + self.embed_tokenizer.size_bytes
            + self.rerank_onnx.size_bytes
            + self.rerank_tokenizer.size_bytes
    }

    pub fn files(&self) -> [&RagEngineFileSpec; 4] {
        [
            &self.embed_onnx,
            &self.embed_tokenizer,
            &self.rerank_onnx,
            &self.rerank_tokenizer,
        ]
    }
}

/// Returns the architecture-matched SHA-256-pinned `Apache-2.0` RAG ONNX engine manifest.
pub fn builtin_rag_engine_manifest(is_arm64: bool) -> RagEngineManifest {
    let rerank_onnx = if is_arm64 {
        RagEngineFileSpec {
            repo_id: "cross-encoder/mmarco-mMiniLMv2-L12-H384-v1",
            remote_path: "onnx/model_qint8_arm64.onnx",
            local_subdir: "rerank",
            local_filename: "model_int8.onnx",
            size_bytes: 118_620_017,
            expected_sha256: "1825907d6c1a9001ff78124780bbde20a614a8c3df3b63409cf3c72c6fe5c8b4",
        }
    } else {
        RagEngineFileSpec {
            repo_id: "cross-encoder/mmarco-mMiniLMv2-L12-H384-v1",
            remote_path: "onnx/model_quint8_avx2.onnx",
            local_subdir: "rerank",
            local_filename: "model_int8.onnx",
            size_bytes: 118_620_016,
            expected_sha256: "6c2513767fb63d008a4377bef7a7a3555433d9436342bb53e35a3a72ffc52d4b",
        }
    };

    RagEngineManifest {
        embedding_model_name: "IBM Granite-Embedding-97M-Multilingual-R2 (INT8)",
        reranker_model_name: "mMARCO-mMiniLMv2-L12-H384 Cross-Encoder (INT8)",
        license: "Apache-2.0",
        embedding_dim: RAG_EMBEDDING_DIM,
        embed_onnx: RagEngineFileSpec {
            repo_id: "onnx-community/granite-embedding-97m-multilingual-r2-ONNX",
            remote_path: "onnx/model_int8.onnx",
            local_subdir: "embed",
            local_filename: "model_int8.onnx",
            size_bytes: 97_858_099,
            expected_sha256: "704c1ebca5fbb7cd83ced41827658ac4c9990c64f7f2874d22b78044e5022e22",
        },
        embed_tokenizer: RagEngineFileSpec {
            repo_id: "onnx-community/granite-embedding-97m-multilingual-r2-ONNX",
            remote_path: "tokenizer.json",
            local_subdir: "embed",
            local_filename: "tokenizer.json",
            size_bytes: 25_301_671,
            expected_sha256: "51947676cae1f991fa51c6b9a24e14ee5460e5f0b9f692f13bb3159829d1592a",
        },
        rerank_onnx,
        rerank_tokenizer: RagEngineFileSpec {
            repo_id: "cross-encoder/mmarco-mMiniLMv2-L12-H384-v1",
            remote_path: "tokenizer.json",
            local_subdir: "rerank",
            local_filename: "tokenizer.json",
            size_bytes: 17_082_660,
            expected_sha256: "62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626",
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RagDocumentKind {
    Pdf,
    Excel,
    Word,
    Markdown,
    Code,
    Text,
}

impl RagDocumentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Excel => "excel",
            Self::Word => "word",
            Self::Markdown => "markdown",
            Self::Code => "code",
            Self::Text => "text",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "pdf" => Self::Pdf,
            "excel" => Self::Excel,
            "word" => Self::Word,
            "markdown" => Self::Markdown,
            "code" => Self::Code,
            _ => Self::Text,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        match lower.as_str() {
            "pdf" => Some(Self::Pdf),
            "xlsx" | "xls" | "ods" | "csv" | "tsv" => Some(Self::Excel),
            "docx" => Some(Self::Word),
            "md" | "mdx" | "rst" => Some(Self::Markdown),
            "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "kt" | "c" | "cc"
            | "cpp" | "h" | "hpp" | "cs" | "swift" | "sql" | "toml" | "yaml" | "yml" | "json"
            | "sh" | "ps1" | "html" | "css" => Some(Self::Code),
            "txt" | "log" => Some(Self::Text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RagDocumentStatus {
    Indexing,
    Ready,
    Failed,
}

impl RagDocumentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Indexing => "indexing",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "indexing" => Self::Indexing,
            "failed" => Self::Failed,
            _ => Self::Ready,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RagRouteTier {
    FullContextKv,
    HybridRerank,
    AgenticTools,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RagEngineStatus {
    pub installed: bool,
    pub embedding_model_name: String,
    pub reranker_model_name: String,
    pub embedding_dim: u32,
    pub license: String,
    pub device_lane: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RagDocumentRecord {
    pub id: String,
    pub project_id: String,
    pub file_name: String,
    pub source_path: Option<String>,
    pub doc_kind: RagDocumentKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub file_size_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mtime_ms: i64,
    pub sha256: String,
    pub status: RagDocumentStatus,
    pub error_message: Option<String>,
    pub parent_count: u32,
    pub child_count: u32,
    pub estimated_tokens: u32,
    pub ocr_pages: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RagProjectSummary {
    pub project_id: String,
    pub document_count: u32,
    pub ready_document_count: u32,
    pub parent_block_count: u32,
    pub child_chunk_count: u32,
    pub total_estimated_tokens: u32,
    pub strict_grounding: bool,
    pub recommended_tier: RagRouteTier,
    pub engine_installed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum RagWatchedFolderStatus {
    #[default]
    Idle,
    Syncing,
    Paused,
    Error,
}

impl RagWatchedFolderStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Syncing => "syncing",
            Self::Paused => "paused",
            Self::Error => "error",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "syncing" => Self::Syncing,
            "paused" => Self::Paused,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RagWatchedFolderRecord {
    pub id: String,
    pub project_id: String,
    pub folder_path: String,
    pub enabled: bool,
    pub recursive: bool,
    pub status: RagWatchedFolderStatus,
    pub tracked_files: u32,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_sync_at: Option<i64>,
    pub last_error: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

pub fn default_local_rag_source_id() -> String {
    "local".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RagCitation {
    pub citation_index: u32,
    #[serde(default = "default_local_rag_source_id")]
    pub source_id: String,
    #[serde(default)]
    pub source_label: Option<String>,
    pub parent_block_id: String,
    pub document_id: String,
    pub file_name: String,
    pub doc_kind: RagDocumentKind,
    pub section_path: String,
    pub locator_label: String,
    pub rerank_score: f32,
    pub excerpt: String,
    pub parent_content: String,
}
