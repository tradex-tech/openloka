use std::collections::HashMap;
use std::path::{Path, PathBuf};

use openloka_core::{
    validate_kb_manifest_compatibility, AppError, KbManifest, KnowledgeSourceCompatibility,
    KnowledgeSourceDescriptor, KnowledgeSourceKind, RagCitation, RagDocumentKind,
    RagDocumentRecord, RagDocumentStatus, RerankedChildCandidate,
};
use rusqlite::{params, OptionalExtension};

use crate::extensions::KnowledgeSource;

use super::{open_readonly_sqlite, stage_loka_kb_to_local_ssd};

/// Read-only `KnowledgeSource` backed by a local-SSD `.loka-kb` immutable SQLite package.
pub struct ReadOnlyLokaKbSource {
    source_id: String,
    local_sqlite_path: PathBuf,
    origin_path: String,
    kind: KnowledgeSourceKind,
    manifest: KbManifest,
    compatibility: KnowledgeSourceCompatibility,
}

impl ReadOnlyLokaKbSource {
    pub fn open_mounted(
        origin_path: &Path,
        cache_dir: &Path,
        kind: KnowledgeSourceKind,
        force_stage: bool,
    ) -> Result<Self, AppError> {
        let (local_sqlite_path, manifest) =
            stage_loka_kb_to_local_ssd(origin_path, cache_dir, force_stage)?;
        let compatibility = validate_kb_manifest_compatibility(&manifest);
        let prefix = match kind {
            KnowledgeSourceKind::OemPreloaded => "oem",
            _ => "shared",
        };
        Ok(Self {
            source_id: format!("{prefix}:{}", manifest.kb_id),
            local_sqlite_path,
            origin_path: origin_path.to_string_lossy().into_owned(),
            kind,
            manifest,
            compatibility,
        })
    }

    pub fn manifest(&self) -> &KbManifest {
        &self.manifest
    }
}

impl KnowledgeSource for ReadOnlyLokaKbSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn source_label(&self) -> &str {
        &self.manifest.title
    }

    fn is_shared(&self) -> bool {
        true
    }

    fn supports_vector_search(&self) -> bool {
        self.compatibility == KnowledgeSourceCompatibility::Compatible
    }

    fn descriptor(
        &self,
        _project_id: Option<&str>,
    ) -> Result<Option<KnowledgeSourceDescriptor>, AppError> {
        Ok(Some(KnowledgeSourceDescriptor {
            source_id: self.source_id.clone(),
            label: self.manifest.title.clone(),
            kind: self.kind,
            doc_count: self.manifest.doc_count,
            total_estimated_tokens: self.manifest.total_estimated_tokens,
            embedding_model_id: self.manifest.embedding_model_id.clone(),
            embedding_dim: self.manifest.embedding_dim,
            compatibility: self.compatibility,
            version: Some(self.manifest.version.clone()),
            read_only: true,
            origin_path: Some(self.origin_path.clone()),
        }))
    }

    fn list_documents(&self, _project_id: Option<&str>) -> Result<Vec<RagDocumentRecord>, AppError> {
        let conn = open_readonly_sqlite(&self.local_sqlite_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, file_name, doc_kind, file_size_bytes, sha256, parent_count,
                        child_count, estimated_tokens, created_at
                 FROM rag_documents
                 ORDER BY file_name ASC",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                let kind_str: String = r.get(2)?;
                let created: i64 = r.get(8)?;
                Ok(RagDocumentRecord {
                    id: r.get(0)?,
                    project_id: self.source_id.clone(),
                    file_name: r.get(1)?,
                    source_path: None,
                    doc_kind: RagDocumentKind::from_str_lossy(&kind_str),
                    file_size_bytes: r.get::<_, i64>(3)?.max(0) as u64,
                    mtime_ms: created,
                    sha256: r.get(4)?,
                    status: RagDocumentStatus::Ready,
                    error_message: None,
                    parent_count: r.get::<_, i64>(5)?.max(0) as u32,
                    child_count: r.get::<_, i64>(6)?.max(0) as u32,
                    estimated_tokens: r.get::<_, i64>(7)?.max(0) as u32,
                    ocr_pages: 0,
                    created_at: created,
                    updated_at: created,
                })
            })
            .map_err(|e| AppError::Database(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Database(e.to_string()))
    }

    fn load_child_vectors_f16(
        &self,
        _project_id: Option<&str>,
        only_tables: bool,
        file_filter: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, AppError> {
        let conn = open_readonly_sqlite(&self.local_sqlite_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.embedding_f16, d.file_name, p.is_table, p.sheet_name
                 FROM rag_child_chunks c
                 JOIN rag_documents d ON d.id = c.document_id
                 JOIN rag_parent_blocks p ON p.id = c.parent_block_id",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let flt_low = file_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let (cid, blob, fname, is_tbl, sheet) =
                row.map_err(|e| AppError::Database(e.to_string()))?;
            if only_tables && !is_tbl {
                continue;
            }
            if let Some(ref flt) = flt_low {
                let hay = format!(
                    "{} {}",
                    fname.to_ascii_lowercase(),
                    sheet.unwrap_or_default().to_ascii_lowercase()
                );
                if !hay.contains(flt) {
                    continue;
                }
            }
            out.push((cid, blob));
        }
        Ok(out)
    }

    fn query_fts_top(
        &self,
        _project_id: Option<&str>,
        match_expr: &str,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        let conn = open_readonly_sqlite(&self.local_sqlite_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT child_id
                 FROM rag_child_chunks_fts
                 WHERE rag_child_chunks_fts MATCH ?1
                 ORDER BY bm25(rag_child_chunks_fts)
                 LIMIT ?2",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![match_expr, limit as i64], |r| r.get::<_, String>(0))
            .map_err(|e| AppError::Database(e.to_string()))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    fn load_child_candidates_with_parents(
        &self,
        child_ids: &[String],
    ) -> Result<Vec<RerankedChildCandidate>, AppError> {
        if child_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = open_readonly_sqlite(&self.local_sqlite_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.parent_block_id, c.document_id, d.file_name, d.doc_kind,
                        p.section_path, p.locator_label, c.display_excerpt, p.content, p.estimated_tokens
                 FROM rag_child_chunks c
                 JOIN rag_parent_blocks p ON p.id = c.parent_block_id
                 JOIN rag_documents d ON d.id = c.document_id
                 WHERE c.id = ?1",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut by_id: HashMap<String, RerankedChildCandidate> =
            HashMap::with_capacity(child_ids.len());
        for cid in child_ids {
            if let Some(cand) = stmt
                .query_row([cid], |r| {
                    let kind_str: String = r.get(4)?;
                    Ok(RerankedChildCandidate {
                        source_id: self.source_id.clone(),
                        source_label: Some(self.manifest.title.clone()),
                        child_id: r.get(0)?,
                        parent_block_id: r.get(1)?,
                        document_id: r.get(2)?,
                        file_name: r.get(3)?,
                        doc_kind: RagDocumentKind::from_str_lossy(&kind_str),
                        section_path: r.get(5)?,
                        locator_label: r.get(6)?,
                        rerank_score: 0.0,
                        child_excerpt: r.get(7)?,
                        parent_content: r.get(8)?,
                        parent_tokens: r.get::<_, i64>(9)?.max(1) as u32,
                    })
                })
                .optional()
                .map_err(|e| AppError::Database(e.to_string()))?
            {
                by_id.insert(cid.clone(), cand);
            }
        }
        Ok(child_ids.iter().filter_map(|id| by_id.remove(id)).collect())
    }

    fn load_all_parents(&self, _project_id: Option<&str>) -> Result<Vec<RagCitation>, AppError> {
        let conn = open_readonly_sqlite(&self.local_sqlite_path)?;
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.document_id, d.file_name, d.doc_kind, p.section_path,
                        p.locator_label, p.content
                 FROM rag_parent_blocks p
                 JOIN rag_documents d ON d.id = p.document_id
                 ORDER BY d.file_name ASC, p.block_index ASC",
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                let kind_str: String = r.get(3)?;
                let content: String = r.get(6)?;
                let excerpt: String = content.chars().take(180).collect();
                Ok(RagCitation {
                    citation_index: 0,
                    source_id: self.source_id.clone(),
                    source_label: Some(self.manifest.title.clone()),
                    parent_block_id: r.get(0)?,
                    document_id: r.get(1)?,
                    file_name: r.get(2)?,
                    doc_kind: RagDocumentKind::from_str_lossy(&kind_str),
                    section_path: r.get(4)?,
                    locator_label: r.get(5)?,
                    rerank_score: 1.0,
                    excerpt,
                    parent_content: content,
                })
            })
            .map_err(|e| AppError::Database(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Database(e.to_string()))
    }
}
