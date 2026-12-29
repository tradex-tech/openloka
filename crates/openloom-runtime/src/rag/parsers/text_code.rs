use std::fs;
use std::path::Path;

use openloom_core::{AppError, RagDocumentKind, StructuredSectionInput};

/// Parses Markdown (`.md`, `.mdx`, `.rst`) preserving `#..######` heading breadcrumbs
/// and splitting embedded Markdown tables into dedicated header-preserving table sections.
pub fn parse_markdown_document(path: &Path) -> Result<Vec<StructuredSectionInput>, AppError> {
    let bytes = fs::read(path)
        .map_err(|e| AppError::Io(format!("Failed reading {}: {e}", path.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(parse_markdown_str(&text))
}

pub(super) fn parse_markdown_str(text: &str) -> Vec<StructuredSectionInput> {
    let lines: Vec<&str> = text.lines().collect();
    let mut headings: Vec<String> = Vec::new();
    let mut sections: Vec<StructuredSectionInput> = Vec::new();
    let mut prose_buf: Vec<&str> = Vec::new();
    let mut prose_start_line = 1u32;
    let mut in_code_fence = false;
    let mut idx = 0usize;

    let flush_prose = |prose_buf: &mut Vec<&str>,
                       start_line: u32,
                       end_line: u32,
                       headings: &[String],
                       sections: &mut Vec<StructuredSectionInput>| {
        if prose_buf.is_empty() {
            return;
        }
        let body = prose_buf.join("\n").trim().to_string();
        prose_buf.clear();
        if !body.is_empty() {
            let sec_path = headings.join(" > ");
            sections.push(StructuredSectionInput {
                section_path: sec_path,
                locator_label: format!("L{start_line}-L{}", end_line.max(start_line)),
                is_table: false,
                table_headers: Vec::new(),
                content: body,
                page_number: None,
                sheet_name: None,
                line_start: Some(start_line),
                line_end: Some(end_line.max(start_line)),
            });
        }
    };

    while idx < lines.len() {
        let line_no = (idx + 1) as u32;
        let line = lines[idx];
        let trimmed = line.trim();

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_fence = !in_code_fence;
            if prose_buf.is_empty() {
                prose_start_line = line_no;
            }
            prose_buf.push(line);
            idx += 1;
            continue;
        }

        if !in_code_fence {
            if let Some((level, title)) = parse_markdown_heading(trimmed) {
                flush_prose(
                    &mut prose_buf,
                    prose_start_line,
                    line_no.saturating_sub(1),
                    &headings,
                    &mut sections,
                );
                while headings.len() >= level {
                    headings.pop();
                }
                headings.push(title.to_string());
                idx += 1;
                prose_start_line = idx as u32 + 1;
                continue;
            }

            // Detect Markdown pipe table (`| h1 | h2 |` followed by `| --- | --- |`)
            if idx + 1 < lines.len()
                && is_pipe_row(trimmed)
                && is_pipe_separator(lines[idx + 1].trim())
            {
                flush_prose(
                    &mut prose_buf,
                    prose_start_line,
                    line_no.saturating_sub(1),
                    &headings,
                    &mut sections,
                );
                let tbl_start = line_no;
                let header_line = trimmed.to_string();
                let sep_line = lines[idx + 1].trim().to_string();
                let mut tbl_lines = vec![header_line.clone(), sep_line.clone()];
                idx += 2;
                while idx < lines.len() && is_pipe_row(lines[idx].trim()) {
                    tbl_lines.push(lines[idx].trim().to_string());
                    idx += 1;
                }
                let tbl_end = idx as u32;
                let sec_path = headings.join(" > ");
                sections.push(StructuredSectionInput {
                    section_path: sec_path,
                    locator_label: format!("L{tbl_start}-L{}", tbl_end.max(tbl_start)),
                    is_table: true,
                    table_headers: vec![header_line, sep_line],
                    content: tbl_lines.join("\n"),
                    page_number: None,
                    sheet_name: None,
                    line_start: Some(tbl_start),
                    line_end: Some(tbl_end.max(tbl_start)),
                });
                prose_start_line = idx as u32 + 1;
                continue;
            }
        }

        if prose_buf.is_empty() && !trimmed.is_empty() {
            prose_start_line = line_no;
        }
        if !prose_buf.is_empty() || !trimmed.is_empty() {
            prose_buf.push(line);
        }
        idx += 1;
    }

    flush_prose(
        &mut prose_buf,
        prose_start_line,
        lines.len() as u32,
        &headings,
        &mut sections,
    );
    sections
}

/// Parses source code or plain text files, splitting code along top-level symbol boundaries
/// and preserving exact 1-based `L{start}-L{end}` line numbers.
pub fn parse_code_or_text_document(
    path: &Path,
    kind: RagDocumentKind,
) -> Result<Vec<StructuredSectionInput>, AppError> {
    let bytes = fs::read(path)
        .map_err(|e| AppError::Io(format!("Failed reading {}: {e}", path.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    if kind == RagDocumentKind::Text {
        let total_lines = text.lines().count().max(1) as u32;
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        return Ok(vec![StructuredSectionInput {
            section_path: String::new(),
            locator_label: format!("L1-L{total_lines}"),
            is_table: false,
            table_headers: Vec::new(),
            content: text.into_owned(),
            page_number: None,
            sheet_name: None,
            line_start: Some(1),
            line_end: Some(total_lines),
        }]);
    }
    Ok(parse_code_str(&text))
}

pub(super) fn parse_code_str(text: &str) -> Vec<StructuredSectionInput> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let mut sections = Vec::new();
    let mut cur_symbol = String::new();
    let mut cur_lines: Vec<&str> = Vec::new();
    let mut start_line = 1u32;

    for (idx, &line) in lines.iter().enumerate() {
        let line_no = (idx + 1) as u32;
        if let Some(sym) = detect_top_level_code_symbol(line) {
            if cur_lines.iter().any(|l| !l.trim().is_empty()) && cur_lines.len() >= 12 {
                let end_line = line_no.saturating_sub(1).max(start_line);
                sections.push(StructuredSectionInput {
                    section_path: cur_symbol.clone(),
                    locator_label: format!("L{start_line}-L{end_line}"),
                    is_table: false,
                    table_headers: Vec::new(),
                    content: cur_lines.join("\n"),
                    page_number: None,
                    sheet_name: None,
                    line_start: Some(start_line),
                    line_end: Some(end_line),
                });
                cur_lines.clear();
                start_line = line_no;
            }
            cur_symbol = sym;
        }
        cur_lines.push(line);
    }

    if cur_lines.iter().any(|l| !l.trim().is_empty()) {
        let end_line = (lines.len() as u32).max(start_line);
        sections.push(StructuredSectionInput {
            section_path: cur_symbol,
            locator_label: format!("L{start_line}-L{end_line}"),
            is_table: false,
            table_headers: Vec::new(),
            content: cur_lines.join("\n"),
            page_number: None,
            sheet_name: None,
            line_start: Some(start_line),
            line_end: Some(end_line),
        });
    }
    sections
}

fn parse_markdown_heading(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed[hashes..].trim();
    (!rest.is_empty()).then_some((hashes, rest))
}

fn is_pipe_row(trimmed: &str) -> bool {
    trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 3
}

fn is_pipe_separator(trimmed: &str) -> bool {
    is_pipe_row(trimmed) && trimmed.contains("---")
}

fn detect_top_level_code_symbol(line: &str) -> Option<String> {
    if line.starts_with(' ') || line.starts_with('\t') {
        return None;
    }
    let trimmed = line.trim();
    let prefixes = [
        "pub async fn ",
        "pub fn ",
        "async fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "impl ",
        "impl<",
        "export async function ",
        "export function ",
        "function ",
        "export class ",
        "class ",
        "export interface ",
        "interface ",
        "def ",
        "async def ",
        "func ",
    ];
    if prefixes.iter().any(|p| trimmed.starts_with(p)) {
        let sig = trimmed
            .split('{')
            .next()
            .unwrap_or(trimmed)
            .trim()
            .chars()
            .take(80)
            .collect::<String>();
        Some(sig)
    } else {
        None
    }
}
