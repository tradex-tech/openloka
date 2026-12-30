use std::collections::HashMap;

use openloka_core::{
    AppError, RagCitation, RagDocumentKind, RerankedChildCandidate,
};
use rusqlite::{params, OptionalExtension};

use crate::store::Store;

impl Store {
    pub fn query_project_fts_top(
        &self,
        project_id: &str,
        match_expr: &str,
        limit: usize,
    ) -> Result<Vec<String>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT child_id
                     FROM rag_child_chunks_fts
                     WHERE rag_child_chunks_fts MATCH ?1 AND project_id = ?2
                     ORDER BY bm25(rag_child_chunks_fts)
                     LIMIT ?3",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![match_expr, project_id, limit as i64], |r| {
                    r.get::<_, String>(0)
                })
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(rows.filter_map(Result::ok).collect())
        })
    }

    pub fn load_project_child_vectors_f16(
        &self,
        project_id: &str,
        only_tables: bool,
        file_filter: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, c.embedding_f16, d.file_name, p.is_table, p.sheet_name
                     FROM rag_child_chunks c
                     JOIN rag_documents d ON d.id = c.document_id
                     JOIN rag_parent_blocks p ON p.id = c.parent_block_id
                     WHERE c.project_id = ?1 AND d.status = 'ready'",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let filter_lower = file_filter
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_ascii_lowercase());
            let rows = stmt
                .query_map([project_id], |r| {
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
            for item in rows {
                let (cid, blob, fname, is_tbl, sheet) =
                    item.map_err(|e| AppError::Database(e.to_string()))?;
                if only_tables && !is_tbl {
                    continue;
                }
                if let Some(ref flt) = filter_lower {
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
        })
    }

    pub fn load_child_candidates_with_parents(
        &self,
        child_ids: &[String],
    ) -> Result<Vec<RerankedChildCandidate>, AppError> {
        if child_ids.is_empty() {
            return Ok(Vec::new());
        }
        self.with_conn(|conn| {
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
                            source_id: crate::extensions::LOCAL_KNOWLEDGE_SOURCE_ID.to_string(),
                            source_label: None,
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
            Ok(child_ids
                .iter()
                .filter_map(|id| by_id.remove(id))
                .collect())
        })
    }

    pub fn load_all_project_parents(&self, project_id: &str) -> Result<Vec<RagCitation>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT p.id, p.document_id, d.file_name, d.doc_kind, p.section_path,
                            p.locator_label, p.content
                     FROM rag_parent_blocks p
                     JOIN rag_documents d ON d.id = p.document_id
                     WHERE p.project_id = ?1 AND d.status = 'ready'
                     ORDER BY d.file_name ASC, p.block_index ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([project_id], |r| {
                    let kind_str: String = r.get(3)?;
                    let content: String = r.get(6)?;
                    let excerpt: String = content.chars().take(180).collect();
                    Ok(RagCitation {
                        citation_index: 0,
                        source_id: crate::extensions::LOCAL_KNOWLEDGE_SOURCE_ID.to_string(),
                        source_label: None,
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
            let mut list: Vec<RagCitation> = rows
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))?;
            for (idx, item) in list.iter_mut().enumerate() {
                item.citation_index = (idx + 1) as u32;
            }
            Ok(list)
        })
    }
}
