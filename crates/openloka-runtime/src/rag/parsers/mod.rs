pub mod docx;
pub mod pdf;
pub mod spreadsheet;
pub mod text_code;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use openloka_core::{AppError, MirrorId, RagDocumentKind, StructuredSectionInput};

use crate::events::EventSink;

/// Maximum single document size accepted for local RAG indexing (`128 MiB`).
pub const MAX_RAG_DOCUMENT_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ParsedDocumentOutput {
    pub doc_kind: RagDocumentKind,
    pub sections: Vec<StructuredSectionInput>,
    pub ocr_pages: u32,
}

/// Parses an enterprise file (`.pdf`, `.xlsx/.xls/.ods/.csv/.tsv`, `.docx`, `.md`, source code, `.txt`)
/// using 100% permissive commercial (`MIT / Apache-2.0`) pure-Rust parsers and automatically
/// relays scanned textless PDF pages to OpenLoka's built-in offline `PP-OCRv4 ONNX` engine.
pub async fn parse_enterprise_document(
    path: &Path,
    mirror: MirrorId,
    hf_token: Option<&str>,
    sink: &Arc<dyn EventSink>,
) -> Result<ParsedDocumentOutput, AppError> {
    let meta = fs::metadata(path).map_err(|e| {
        AppError::Io(format!(
            "Failed reading document metadata {}: {e}",
            path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(AppError::InvalidArgument(format!(
            "Not a regular file: {}",
            path.display()
        )));
    }
    if meta.len() > MAX_RAG_DOCUMENT_BYTES {
        return Err(AppError::InvalidArgument(format!(
            "Document exceeds 128 MiB limit ({} bytes): {}",
            meta.len(),
            path.display()
        )));
    }

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let doc_kind = RagDocumentKind::from_extension(ext).ok_or_else(|| {
        AppError::InvalidArgument(format!(
            "Unsupported knowledge base file extension '.{ext}'"
        ))
    })?;

    match doc_kind {
        RagDocumentKind::Pdf => pdf::parse_pdf_document(path, mirror, hf_token, sink).await,
        RagDocumentKind::Excel => {
            let sections = spreadsheet::parse_spreadsheet_document(path)?;
            Ok(ParsedDocumentOutput {
                doc_kind,
                sections,
                ocr_pages: 0,
            })
        }
        RagDocumentKind::Word => {
            let sections = docx::parse_docx_document(path)?;
            Ok(ParsedDocumentOutput {
                doc_kind,
                sections,
                ocr_pages: 0,
            })
        }
        RagDocumentKind::Markdown => {
            let sections = text_code::parse_markdown_document(path)?;
            Ok(ParsedDocumentOutput {
                doc_kind,
                sections,
                ocr_pages: 0,
            })
        }
        RagDocumentKind::Code | RagDocumentKind::Text => {
            let sections = text_code::parse_code_or_text_document(path, doc_kind)?;
            Ok(ParsedDocumentOutput {
                doc_kind,
                sections,
                ocr_pages: 0,
            })
        }
    }
}

pub(super) fn sanitize_table_cell(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ")
        .replace('|', "\\|")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn format_markdown_table(rows: &[Vec<String>]) -> Option<(Vec<String>, String)> {
    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if col_count == 0 || rows.is_empty() {
        return None;
    }

    let format_row = |r: &[String]| -> String {
        let mut cells = Vec::with_capacity(col_count);
        for ci in 0..col_count {
            let v = r.get(ci).map(|s| sanitize_table_cell(s)).unwrap_or_default();
            cells.push(v);
        }
        format!("| {} |", cells.join(" | "))
    };

    let header_line = format_row(&rows[0]);
    let sep_line = format!("| {} |", vec!["---"; col_count].join(" | "));
    let mut all_lines = Vec::with_capacity(rows.len() + 1);
    all_lines.push(header_line.clone());
    all_lines.push(sep_line.clone());
    for r in rows.iter().skip(1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        all_lines.push(format_row(r));
    }
    Some((vec![header_line, sep_line], all_lines.join("\n")))
}
