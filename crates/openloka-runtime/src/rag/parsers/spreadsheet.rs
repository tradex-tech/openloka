use std::fs;
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use openloka_core::{AppError, StructuredSectionInput};

use super::format_markdown_table;

/// Parses `.xlsx`, `.xls`, `.ods`, `.csv`, and `.tsv` into header-preserving Markdown table sections
/// (`is_table = true`, `table_headers` frozen on every chunk).
pub fn parse_spreadsheet_document(path: &Path) -> Result<Vec<StructuredSectionInput>, AppError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ext == "csv" || ext == "tsv" {
        let delim = if ext == "tsv" { '\t' } else { ',' };
        return parse_delimited_file(path, delim);
    }

    let mut workbook = open_workbook_auto(path).map_err(|e| {
        AppError::InvalidArgument(format!(
            "Failed opening spreadsheet {}: {e}",
            path.display()
        ))
    })?;
    let sheet_names = workbook.sheet_names().to_vec();
    let mut sections = Vec::new();

    for sheet_name in sheet_names {
        let Ok(range) = workbook.worksheet_range(&sheet_name) else {
            continue;
        };
        let mut raw_rows: Vec<Vec<String>> = Vec::new();
        for row in range.rows() {
            let cells: Vec<String> = row.iter().map(format_calamine_cell).collect();
            if cells.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            raw_rows.push(cells);
        }
        if raw_rows.is_empty() {
            continue;
        }
        trim_empty_trailing_columns(&mut raw_rows);
        if let Some((table_headers, content)) = format_markdown_table(&raw_rows) {
            sections.push(StructuredSectionInput {
                section_path: sheet_name.clone(),
                locator_label: format!("Sheet: {sheet_name}"),
                is_table: true,
                table_headers,
                content,
                page_number: None,
                sheet_name: Some(sheet_name),
                line_start: None,
                line_end: None,
            });
        }
    }

    Ok(sections)
}

fn format_calamine_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(e) => format!("#ERR:{e:?}"),
    }
}

fn trim_empty_trailing_columns(rows: &mut [Vec<String>]) {
    let max_used = rows
        .iter()
        .map(|r| {
            r.iter()
                .rposition(|c| !c.trim().is_empty())
                .map(|idx| idx + 1)
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);
    for r in rows.iter_mut() {
        if r.len() > max_used {
            r.truncate(max_used);
        }
    }
}

fn parse_delimited_file(path: &Path, delim: char) -> Result<Vec<StructuredSectionInput>, AppError> {
    let bytes = fs::read(path)
        .map_err(|e| AppError::Io(format!("Failed reading {}: {e}", path.display())))?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let rows = parse_delimited_rows(text, delim);
    let sheet_label = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("CSV")
        .to_string();
    let Some((table_headers, content)) = format_markdown_table(&rows) else {
        return Ok(Vec::new());
    };
    Ok(vec![StructuredSectionInput {
        section_path: sheet_label.clone(),
        locator_label: format!("Sheet: {sheet_label}"),
        is_table: true,
        table_headers,
        content,
        page_number: None,
        sheet_name: Some(sheet_label),
        line_start: None,
        line_end: None,
    }])
}

fn parse_delimited_rows(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                    cur_cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur_cell.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == delim {
            cur_row.push(cur_cell.trim().to_string());
            cur_cell.clear();
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            cur_row.push(cur_cell.trim().to_string());
            cur_cell.clear();
            if cur_row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else {
            cur_cell.push(ch);
        }
    }
    if !cur_cell.is_empty() || !cur_row.is_empty() {
        cur_row.push(cur_cell.trim().to_string());
        if cur_row.iter().any(|c| !c.is_empty()) {
            rows.push(cur_row);
        }
    }
    trim_empty_trailing_columns(&mut rows);
    rows
}
