use std::fs::File;
use std::io::Read;
use std::path::Path;

use openloka_core::{AppError, StructuredSectionInput};
use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use super::format_markdown_table;

/// Pure-Rust Word `.docx` parser (`zip + quick-xml`, `MIT`) preserving Heading hierarchy
/// (`Heading1..Heading6`) and converting `<w:tbl>` tables into header-preserving Markdown tables.
pub fn parse_docx_document(path: &Path) -> Result<Vec<StructuredSectionInput>, AppError> {
    let file = File::open(path)
        .map_err(|e| AppError::Io(format!("Failed opening docx {}: {e}", path.display())))?;
    let mut zip = ZipArchive::new(file).map_err(|e| {
        AppError::InvalidArgument(format!("Invalid .docx archive {}: {e}", path.display()))
    })?;

    let mut xml_bytes = Vec::new();
    {
        let mut doc_entry = zip.by_name("word/document.xml").map_err(|e| {
            AppError::InvalidArgument(format!("Missing word/document.xml in docx: {e}"))
        })?;
        doc_entry
            .read_to_end(&mut xml_bytes)
            .map_err(|e| AppError::Io(format!("Failed reading word/document.xml: {e}")))?;
    }

    parse_docx_document_xml(&xml_bytes)
}

pub(super) fn parse_docx_document_xml(
    xml_bytes: &[u8],
) -> Result<Vec<StructuredSectionInput>, AppError> {
    let xml_str = String::from_utf8_lossy(xml_bytes);
    let mut reader = Reader::from_str(&xml_str);
    reader.config_mut().trim_text(false);

    let mut headings: Vec<String> = Vec::new();
    let mut prose_accum: Vec<String> = Vec::new();
    let mut sections: Vec<StructuredSectionInput> = Vec::new();

    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_paragraphs: Vec<String> = Vec::new();

    let mut in_para = false;
    let mut para_text = String::new();
    let mut para_heading_level: Option<usize> = None;
    let mut in_w_t = false;

    let flush_prose = |prose_accum: &mut Vec<String>,
                       headings: &[String],
                       sections: &mut Vec<StructuredSectionInput>| {
        if prose_accum.is_empty() {
            return;
        }
        let body = prose_accum.join("\n\n");
        prose_accum.clear();
        let sec_path = headings.join(" > ");
        sections.push(StructuredSectionInput {
            locator_label: sec_path.clone(),
            section_path: sec_path,
            is_table: false,
            table_headers: Vec::new(),
            content: body,
            page_number: None,
            sheet_name: None,
            line_start: None,
            line_end: None,
        });
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = local_tag_name(e.name().into_inner());
                match local {
                    "tbl" => {
                        flush_prose(&mut prose_accum, &headings, &mut sections);
                        in_table = true;
                        table_rows.clear();
                    }
                    "tr" if in_table => {
                        cur_row.clear();
                    }
                    "tc" if in_table => {
                        in_cell = true;
                        cell_paragraphs.clear();
                    }
                    "p" => {
                        in_para = true;
                        para_text.clear();
                        para_heading_level = None;
                    }
                    "pStyle" if in_para => {
                        for attr in e.attributes().flatten() {
                            if local_tag_name(attr.key.as_ref()) == "val" {
                                para_heading_level = parse_docx_heading_level(&attr.value);
                            }
                        }
                    }
                    "t" if in_para => {
                        in_w_t = true;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = local_tag_name(e.name().into_inner());
                match local {
                    "pStyle" if in_para => {
                        for attr in e.attributes().flatten() {
                            if local_tag_name(attr.key.as_ref()) == "val" {
                                para_heading_level = parse_docx_heading_level(&attr.value);
                            }
                        }
                    }
                    "tab" if in_para => para_text.push('\t'),
                    "br" | "cr" if in_para => para_text.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Text(ref t)) if in_w_t => {
                para_text.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(ref r)) if in_w_t => {
                if let Ok(Some(ch)) = r.resolve_char_ref() {
                    para_text.push(ch);
                } else {
                    match r.as_ref() {
                        "amp" => para_text.push('&'),
                        "lt" => para_text.push('<'),
                        "gt" => para_text.push('>'),
                        "quot" => para_text.push('"'),
                        "apos" => para_text.push('\''),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let local = local_tag_name(e.name().into_inner());
                match local {
                    "t" => in_w_t = false,
                    "p" => {
                        in_para = false;
                        let trimmed = para_text.trim().to_string();
                        if in_table && in_cell {
                            if !trimmed.is_empty() {
                                cell_paragraphs.push(trimmed);
                            }
                        } else if !trimmed.is_empty() {
                            if let Some(level) = para_heading_level {
                                flush_prose(&mut prose_accum, &headings, &mut sections);
                                while headings.len() >= level {
                                    headings.pop();
                                }
                                headings.push(trimmed);
                            } else {
                                prose_accum.push(trimmed);
                            }
                        }
                    }
                    "tc" if in_table => {
                        in_cell = false;
                        cur_row.push(cell_paragraphs.join(" "));
                        cell_paragraphs.clear();
                    }
                    "tr" if in_table => {
                        if cur_row.iter().any(|c| !c.trim().is_empty()) {
                            table_rows.push(std::mem::take(&mut cur_row));
                        } else {
                            cur_row.clear();
                        }
                    }
                    "tbl" if in_table => {
                        in_table = false;
                        if let Some((table_headers, content)) = format_markdown_table(&table_rows) {
                            let sec_path = headings.join(" > ");
                            sections.push(StructuredSectionInput {
                                locator_label: if sec_path.is_empty() {
                                    "Table".to_string()
                                } else {
                                    format!("{sec_path} (Table)")
                                },
                                section_path: sec_path,
                                is_table: true,
                                table_headers,
                                content,
                                page_number: None,
                                sheet_name: None,
                                line_start: None,
                                line_end: None,
                            });
                        }
                        table_rows.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(AppError::InvalidArgument(format!(
                    "Malformed word/document.xml: {e}"
                )));
            }
            _ => {}
        }
    }

    flush_prose(&mut prose_accum, &headings, &mut sections);
    Ok(sections)
}

fn local_tag_name(raw: &str) -> &str {
    match raw.rfind(':') {
        Some(pos) => &raw[pos + 1..],
        None => raw,
    }
}

fn parse_docx_heading_level(style_val: &str) -> Option<usize> {
    let lower = style_val.trim().to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("heading") {
        let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
        return digits.parse::<usize>().ok().filter(|&l| (1..=6).contains(&l));
    }
    if lower == "title" {
        return Some(1);
    }
    None
}
