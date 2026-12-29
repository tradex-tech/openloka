use crate::rag::fts::{build_contextual_prefix, estimate_text_tokens, tokenize_for_fts5};

const PARENT_TARGET_TOKENS: u32 = 900;
const CHILD_TARGET_TOKENS: u32 = 220;
const CHILD_OVERLAP_TOKENS: u32 = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredSectionInput {
    pub section_path: String,
    pub locator_label: String,
    pub is_table: bool,
    pub table_headers: Vec<String>,
    pub content: String,
    pub page_number: Option<u32>,
    pub sheet_name: Option<String>,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkedChild {
    pub child_index: u32,
    pub display_excerpt: String,
    pub contextual_embedding_text: String,
    pub fts_tokens: String,
    pub estimated_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkedParentBlock {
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
    pub children: Vec<ChunkedChild>,
}

/// Splits structured document sections into hierarchical Parent Blocks (`~900 tok`)
/// and contextualized Child Chunks (`~220 tok`), strictly preserving frozen table headers.
pub fn chunk_document_sections(
    doc_name: &str,
    sections: &[StructuredSectionInput],
) -> Vec<ChunkedParentBlock> {
    let mut parents = Vec::new();
    let mut next_parent_idx = 0u32;
    let mut next_child_idx = 0u32;

    for sec in sections {
        let trimmed = sec.content.trim();
        if trimmed.is_empty() {
            continue;
        }
        if sec.is_table || looks_like_markdown_table(trimmed) {
            chunk_table_section(
                doc_name,
                sec,
                trimmed,
                &mut next_parent_idx,
                &mut next_child_idx,
                &mut parents,
            );
        } else {
            chunk_prose_or_code_section(
                doc_name,
                sec,
                trimmed,
                &mut next_parent_idx,
                &mut next_child_idx,
                &mut parents,
            );
        }
    }

    parents
}

fn looks_like_markdown_table(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    let Some(second) = lines.next() else {
        return false;
    };
    first.starts_with('|')
        && first.ends_with('|')
        && second.starts_with('|')
        && second.contains("---")
}

fn extract_header_and_data_rows<'a>(
    sec: &'a StructuredSectionInput,
    trimmed: &'a str,
) -> (String, Vec<&'a str>) {
    let all_lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if !sec.table_headers.is_empty() {
        let header_block = sec.table_headers.join("\n");
        let skip = sec.table_headers.len().min(all_lines.len());
        let rows = if all_lines
            .first()
            .is_some_and(|first| sec.table_headers.first().is_some_and(|h| h.trim() == *first))
        {
            all_lines[skip..].to_vec()
        } else {
            all_lines
        };
        return (header_block, rows);
    }
    if all_lines.len() >= 2 && all_lines[1].contains("---") {
        let header_block = format!("{}\n{}", all_lines[0], all_lines[1]);
        return (header_block, all_lines[2..].to_vec());
    }
    let header_block = all_lines.first().copied().unwrap_or("").to_string();
    let rest = if all_lines.len() > 1 {
        all_lines[1..].to_vec()
    } else {
        Vec::new()
    };
    (header_block, rest)
}

fn chunk_table_section(
    doc_name: &str,
    sec: &StructuredSectionInput,
    trimmed: &str,
    next_parent_idx: &mut u32,
    next_child_idx: &mut u32,
    out: &mut Vec<ChunkedParentBlock>,
) {
    let (header_block, data_rows) = extract_header_and_data_rows(sec, trimmed);
    let header_tokens = estimate_text_tokens(&header_block);
    let prefix = build_contextual_prefix(doc_name, &sec.section_path, &sec.locator_label);

    if data_rows.is_empty() {
        let est = header_tokens.max(1);
        let emb_text = format!("{prefix}\n{header_block}");
        let child = ChunkedChild {
            child_index: *next_child_idx,
            display_excerpt: header_block.clone(),
            fts_tokens: tokenize_for_fts5(&emb_text),
            contextual_embedding_text: emb_text,
            estimated_tokens: est,
        };
        *next_child_idx += 1;
        out.push(ChunkedParentBlock {
            block_index: *next_parent_idx,
            section_path: sec.section_path.clone(),
            locator_label: sec.locator_label.clone(),
            is_table: true,
            content: header_block,
            estimated_tokens: est,
            page_number: sec.page_number,
            sheet_name: sec.sheet_name.clone(),
            line_start: sec.line_start,
            line_end: sec.line_end,
            children: vec![child],
        });
        *next_parent_idx += 1;
        return;
    }

    let parent_row_budget = PARENT_TARGET_TOKENS.saturating_sub(header_tokens).max(120);
    let child_row_budget = CHILD_TARGET_TOKENS.saturating_sub(header_tokens).max(60);

    let mut row_cursor = 0usize;
    while row_cursor < data_rows.len() {
        let mut parent_rows = Vec::new();
        let mut parent_tok = 0u32;
        while row_cursor < data_rows.len() {
            let r = data_rows[row_cursor];
            let rt = estimate_text_tokens(r);
            if !parent_rows.is_empty() && parent_tok + rt > parent_row_budget {
                break;
            }
            parent_rows.push(r);
            parent_tok += rt;
            row_cursor += 1;
        }

        let parent_content = format!("{header_block}\n{}", parent_rows.join("\n"));
        let mut children = Vec::new();
        let mut c_cursor = 0usize;
        while c_cursor < parent_rows.len() {
            let mut c_rows = Vec::new();
            let mut c_tok = 0u32;
            while c_cursor < parent_rows.len() {
                let r = parent_rows[c_cursor];
                let rt = estimate_text_tokens(r);
                if !c_rows.is_empty() && c_tok + rt > child_row_budget {
                    break;
                }
                c_rows.push(r);
                c_tok += rt;
                c_cursor += 1;
            }
            let child_table = format!("{header_block}\n{}", c_rows.join("\n"));
            let emb_text = format!("{prefix}\n{child_table}");
            children.push(ChunkedChild {
                child_index: *next_child_idx,
                display_excerpt: child_table.clone(),
                fts_tokens: tokenize_for_fts5(&emb_text),
                contextual_embedding_text: emb_text,
                estimated_tokens: header_tokens + c_tok,
            });
            *next_child_idx += 1;
        }

        out.push(ChunkedParentBlock {
            block_index: *next_parent_idx,
            section_path: sec.section_path.clone(),
            locator_label: sec.locator_label.clone(),
            is_table: true,
            estimated_tokens: estimate_text_tokens(&parent_content),
            content: parent_content,
            page_number: sec.page_number,
            sheet_name: sec.sheet_name.clone(),
            line_start: sec.line_start,
            line_end: sec.line_end,
            children,
        });
        *next_parent_idx += 1;
    }
}

fn chunk_prose_or_code_section(
    doc_name: &str,
    sec: &StructuredSectionInput,
    trimmed: &str,
    next_parent_idx: &mut u32,
    next_child_idx: &mut u32,
    out: &mut Vec<ChunkedParentBlock>,
) {
    let units = split_semantic_units(trimmed);
    let mut u_cursor = 0usize;
    let base_line = sec.line_start;
    let mut consumed_lines = 0u32;

    while u_cursor < units.len() {
        let mut p_units = Vec::new();
        let mut p_tok = 0u32;
        let start_line_offset = consumed_lines;
        let mut p_lines = 0u32;

        while u_cursor < units.len() {
            let u = &units[u_cursor];
            let ut = estimate_text_tokens(u);
            if !p_units.is_empty() && p_tok + ut > PARENT_TARGET_TOKENS {
                break;
            }
            p_lines += u.lines().count().max(1) as u32;
            p_units.push(u.as_str());
            p_tok += ut;
            u_cursor += 1;
        }
        consumed_lines += p_lines;

        let (p_line_start, p_line_end, locator) = match base_line {
            Some(b) => {
                let ls = b + start_line_offset;
                let le = (ls + p_lines.saturating_sub(1)).min(sec.line_end.unwrap_or(u32::MAX));
                (Some(ls), Some(le), format!("L{ls}-L{le}"))
            }
            None => (sec.line_start, sec.line_end, sec.locator_label.clone()),
        };
        let prefix = build_contextual_prefix(doc_name, &sec.section_path, &locator);
        let parent_content = p_units.join("\n\n");

        let mut children = Vec::new();
        let mut c_start = 0usize;
        while c_start < p_units.len() {
            let mut c_end = c_start;
            let mut c_tok = 0u32;
            while c_end < p_units.len() {
                let ut = estimate_text_tokens(p_units[c_end]);
                if c_end > c_start && c_tok + ut > CHILD_TARGET_TOKENS {
                    break;
                }
                c_tok += ut;
                c_end += 1;
            }
            let excerpt = p_units[c_start..c_end].join("\n\n");
            let emb_text = format!("{prefix}\n{excerpt}");
            children.push(ChunkedChild {
                child_index: *next_child_idx,
                display_excerpt: excerpt,
                fts_tokens: tokenize_for_fts5(&emb_text),
                contextual_embedding_text: emb_text,
                estimated_tokens: c_tok.max(1),
            });
            *next_child_idx += 1;

            if c_end >= p_units.len() {
                break;
            }
            let mut overlap = 0u32;
            let mut next_start = c_end;
            while next_start > c_start + 1 {
                let prev_tok = estimate_text_tokens(p_units[next_start - 1]);
                if overlap + prev_tok > CHILD_OVERLAP_TOKENS {
                    break;
                }
                overlap += prev_tok;
                next_start -= 1;
            }
            c_start = next_start.max(c_start + 1);
        }

        out.push(ChunkedParentBlock {
            block_index: *next_parent_idx,
            section_path: sec.section_path.clone(),
            locator_label: locator,
            is_table: false,
            estimated_tokens: estimate_text_tokens(&parent_content),
            content: parent_content,
            page_number: sec.page_number,
            sheet_name: sec.sheet_name.clone(),
            line_start: p_line_start,
            line_end: p_line_end,
            children,
        });
        *next_parent_idx += 1;
    }
}

fn split_semantic_units(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if estimate_text_tokens(p) <= CHILD_TARGET_TOKENS {
            out.push(p.to_string());
        } else {
            let mut line_buf = String::new();
            for line in p.lines() {
                let l = line.trim_end();
                if l.is_empty() {
                    continue;
                }
                let cand = if line_buf.is_empty() {
                    l.to_string()
                } else {
                    format!("{line_buf}\n{l}")
                };
                if !line_buf.is_empty() && estimate_text_tokens(&cand) > CHILD_TARGET_TOKENS {
                    out.push(line_buf);
                    line_buf = l.to_string();
                } else {
                    line_buf = cand;
                }
            }
            if !line_buf.is_empty() {
                out.push(line_buf);
            }
        }
    }
    if out.is_empty() && !text.trim().is_empty() {
        out.push(text.trim().to_string());
    }
    out
}
