use openloka_core::{
    route_rag_tier, AppError, RagDocumentKind, RagDocumentRecord, RagDocumentStatus,
    RagProjectSummary, ThinkingBudget,
};
use rusqlite::{params, OptionalExtension};

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

pub struct PersistedRagChildInput {
    pub id: String,
    pub child_index: u32,
    pub display_excerpt: String,
    pub fts_tokens: String,
    pub embedding_f16: Vec<u8>,
    pub estimated_tokens: u32,
    pub chunk_sha256: Option<String>,
}

pub struct PersistedRagParentInput {
    pub id: String,
    pub block_index: u32,
    pub section_path: String,
    pub locator_label: String,
    pub is_table: bool,
    pub content: String,
    pub estimated_tokens: u32,
    pub page_number: Option<u32>,
    pub sheet_name: Option<String>,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub children: Vec<PersistedRagChildInput>,
}

impl Store {
    pub fn get_project_strict_grounding(&self, project_id: &str) -> Result<bool, AppError> {
        self.with_conn(|conn| {
            let val: Option<i64> = conn
                .query_row(
                    "SELECT strict_grounding FROM projects WHERE id = ?1",
                    [project_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(val.unwrap_or(0) != 0)
        })
    }

    pub fn set_project_strict_grounding(
        &self,
        project_id: &str,
        strict: bool,
    ) -> Result<(), AppError> {
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE projects SET strict_grounding = ?1, updated_at = ?2 WHERE id = ?3",
                params![i64::from(strict), now, project_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn list_rag_documents(&self, project_id: &str) -> Result<Vec<RagDocumentRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, project_id, file_name, source_path, doc_kind, file_size_bytes,
                            mtime_ms, sha256, status, error_message, parent_count, child_count,
                            estimated_tokens, ocr_pages, created_at, updated_at
                     FROM rag_documents
                     WHERE project_id = ?1
                     ORDER BY updated_at DESC, file_name ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([project_id], map_rag_doc_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn find_rag_doc_by_source_path(
        &self,
        project_id: &str,
        source_path: &str,
    ) -> Result<Option<RagDocumentRecord>, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, project_id, file_name, source_path, doc_kind, file_size_bytes,
                        mtime_ms, sha256, status, error_message, parent_count, child_count,
                        estimated_tokens, ocr_pages, created_at, updated_at
                 FROM rag_documents
                 WHERE project_id = ?1 AND source_path = ?2 COLLATE NOCASE
                 LIMIT 1",
                params![project_id, source_path],
                map_rag_doc_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn get_rag_project_summary(
        &self,
        project_id: &str,
        engine_installed: bool,
    ) -> Result<RagProjectSummary, AppError> {
        let strict_grounding = self.get_project_strict_grounding(project_id)?;
        self.with_conn(|conn| {
            let (doc_count, ready_count, parents, children, tokens): (i64, i64, i64, i64, i64) =
                conn.query_row(
                    "SELECT
                        COUNT(1),
                        COALESCE(SUM(CASE WHEN status = 'ready' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status = 'ready' THEN parent_count ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status = 'ready' THEN child_count ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status = 'ready' THEN estimated_tokens ELSE 0 END), 0)
                     FROM rag_documents
                     WHERE project_id = ?1",
                    [project_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .map_err(|e| AppError::Database(e.to_string()))?;

            let total_estimated_tokens = tokens.max(0) as u32;
            let ready_document_count = ready_count.max(0) as u32;
            let recommended_tier = route_rag_tier(
                total_estimated_tokens,
                ready_document_count,
                "",
                ThinkingBudget::Auto,
            );

            Ok(RagProjectSummary {
                project_id: project_id.to_string(),
                document_count: doc_count.max(0) as u32,
                ready_document_count,
                parent_block_count: parents.max(0) as u32,
                child_chunk_count: children.max(0) as u32,
                total_estimated_tokens,
                strict_grounding,
                recommended_tier,
                engine_installed,
            })
        })
    }

    pub fn upsert_rag_document_with_chunks(
        &self,
        doc: &RagDocumentRecord,
        parents: &[PersistedRagParentInput],
    ) -> Result<(), AppError> {
        self.upsert_rag_document_with_chunks_for_folder(doc, parents, None)
    }

    pub fn upsert_rag_document_with_chunks_for_folder(
        &self,
        doc: &RagDocumentRecord,
        parents: &[PersistedRagParentInput],
        watched_folder_id: Option<&str>,
    ) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;

            tx.execute(
                "DELETE FROM rag_child_chunks_fts
                 WHERE child_id IN (SELECT id FROM rag_child_chunks WHERE document_id = ?1)",
                [&doc.id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;

            tx.execute("DELETE FROM rag_documents WHERE id = ?1", [&doc.id])
                .map_err(|e| AppError::Database(e.to_string()))?;

            tx.execute(
                "INSERT INTO rag_documents (
                    id, project_id, file_name, source_path, doc_kind, file_size_bytes,
                    mtime_ms, sha256, status, error_message, parent_count, child_count,
                    estimated_tokens, ocr_pages, created_at, updated_at, watched_folder_id
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    doc.id,
                    doc.project_id,
                    doc.file_name,
                    doc.source_path,
                    doc.doc_kind.as_str(),
                    doc.file_size_bytes as i64,
                    doc.mtime_ms,
                    doc.sha256,
                    doc.status.as_str(),
                    doc.error_message,
                    doc.parent_count as i64,
                    doc.child_count as i64,
                    doc.estimated_tokens as i64,
                    doc.ocr_pages as i64,
                    doc.created_at,
                    doc.updated_at,
                    watched_folder_id,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;

            if !parents.is_empty() {
                let mut p_stmt = tx
                    .prepare(
                        "INSERT INTO rag_parent_blocks (
                            id, document_id, project_id, block_index, section_path, locator_label,
                            is_table, content, estimated_tokens, page_number, sheet_name, line_start, line_end
                        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;

                let mut c_stmt = tx
                    .prepare(
                        "INSERT INTO rag_child_chunks (
                            id, parent_block_id, document_id, project_id, child_index,
                            display_excerpt, fts_tokens, embedding_f16, estimated_tokens, chunk_sha256
                        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;

                let mut fts_stmt = tx
                    .prepare(
                        "INSERT INTO rag_child_chunks_fts (child_id, project_id, fts_tokens)
                         VALUES (?1, ?2, ?3)",
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;

                for p in parents {
                    p_stmt
                        .execute(params![
                            p.id,
                            doc.id,
                            doc.project_id,
                            p.block_index as i64,
                            p.section_path,
                            p.locator_label,
                            i64::from(p.is_table),
                            p.content,
                            p.estimated_tokens as i64,
                            p.page_number.map(|v| v as i64),
                            p.sheet_name,
                            p.line_start.map(|v| v as i64),
                            p.line_end.map(|v| v as i64),
                        ])
                        .map_err(|e| AppError::Database(e.to_string()))?;

                    for c in &p.children {
                        c_stmt
                            .execute(params![
                                c.id,
                                p.id,
                                doc.id,
                                doc.project_id,
                                c.child_index as i64,
                                c.display_excerpt,
                                c.fts_tokens,
                                c.embedding_f16,
                                c.estimated_tokens as i64,
                                c.chunk_sha256,
                            ])
                            .map_err(|e| AppError::Database(e.to_string()))?;

                        fts_stmt
                            .execute(params![c.id, doc.project_id, c.fts_tokens])
                            .map_err(|e| AppError::Database(e.to_string()))?;
                    }
                }
            }

            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn delete_rag_document(&self, document_id: &str) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "DELETE FROM rag_child_chunks_fts
                 WHERE child_id IN (SELECT id FROM rag_child_chunks WHERE document_id = ?1)",
                [document_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute("DELETE FROM rag_documents WHERE id = ?1", [document_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn clear_project_rag(&self, project_id: &str) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "DELETE FROM rag_child_chunks_fts WHERE project_id = ?1",
                [project_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "DELETE FROM rag_documents WHERE project_id = ?1",
                [project_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }
}

fn map_rag_doc_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RagDocumentRecord> {
    let kind_str: String = row.get(4)?;
    let status_str: String = row.get(8)?;
    Ok(RagDocumentRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        file_name: row.get(2)?,
        source_path: row.get(3)?,
        doc_kind: RagDocumentKind::from_str_lossy(&kind_str),
        file_size_bytes: row.get::<_, i64>(5)?.max(0) as u64,
        mtime_ms: row.get(6)?,
        sha256: row.get(7)?,
        status: RagDocumentStatus::from_str_lossy(&status_str),
        error_message: row.get(9)?,
        parent_count: row.get::<_, i64>(10)?.max(0) as u32,
        child_count: row.get::<_, i64>(11)?.max(0) as u32,
        estimated_tokens: row.get::<_, i64>(12)?.max(0) as u32,
        ocr_pages: row.get::<_, i64>(13)?.max(0) as u32,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}
