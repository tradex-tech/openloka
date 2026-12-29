/// Fast deterministic token estimator handling CJK characters (`~0.75–1.0 tok/char`)
/// alongside Latin words, numbers, and code punctuation.
pub fn estimate_text_tokens(text: &str) -> u32 {
    let mut cjk_chars = 0u32;
    let mut ascii_chars = 0u32;
    for ch in text.chars() {
        let code = ch as u32;
        if (0x4E00..=0x9FFF).contains(&code)
            || (0x3400..=0x4DBF).contains(&code)
            || (0x3040..=0x30FF).contains(&code)
            || (0xAC00..=0xD7AF).contains(&code)
        {
            cjk_chars += 1;
        } else if !ch.is_whitespace() {
            ascii_chars += 1;
        }
    }
    let ascii_toks = ascii_chars.div_ceil(4);
    let cjk_toks = (cjk_chars * 4).div_ceil(5);
    (ascii_toks + cjk_toks).max(u32::from(!text.trim().is_empty()))
}

/// Builds a deterministic zero-LLM-cost contextual breadcrumb prefix for every Child Chunk.
pub fn build_contextual_prefix(doc_name: &str, section_path: &str, locator_label: &str) -> String {
    let mut parts = Vec::with_capacity(3);
    let clean_doc = doc_name.trim();
    if !clean_doc.is_empty() {
        parts.push(format!("File: {clean_doc}"));
    }
    let clean_sec = section_path.trim();
    if !clean_sec.is_empty() {
        parts.push(format!("Section: {clean_sec}"));
    }
    let clean_loc = locator_label.trim();
    if !clean_loc.is_empty() {
        parts.push(clean_loc.to_string());
    }
    format!("[{}]", parts.join(" | "))
}

/// Mixed CJK (unigram + bigram) + ASCII identifier tokenizer for SQLite `FTS5`.
/// Benchmarked in `V5-301` at `< 2 ms` over 10,000 enterprise chunks.
pub fn tokenize_for_fts5(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut ascii_buf = String::new();
    let mut prev_cjk: Option<char> = None;

    let flush_ascii = |buf: &mut String, out: &mut String| {
        if !buf.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&buf.to_ascii_lowercase());
            buf.clear();
        }
    };

    for ch in text.chars() {
        let code = ch as u32;
        let is_cjk = (0x4E00..=0x9FFF).contains(&code)
            || (0x3400..=0x4DBF).contains(&code)
            || (0xF900..=0xFAFF).contains(&code);
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
            prev_cjk = None;
            ascii_buf.push(ch);
        } else if is_cjk {
            flush_ascii(&mut ascii_buf, &mut out);
            if !out.is_empty() {
                out.push(' ');
            }
            out.push(ch);
            if let Some(p) = prev_cjk {
                out.push(' ');
                out.push(p);
                out.push(ch);
            }
            prev_cjk = Some(ch);
        } else {
            flush_ascii(&mut ascii_buf, &mut out);
            prev_cjk = None;
        }
    }
    flush_ascii(&mut ascii_buf, &mut out);
    out
}

/// Builds a sanitized SQLite `FTS5 MATCH` OR-expression from a natural-language query.
pub fn build_fts5_match_expr(query: &str) -> Option<String> {
    let tokenized = tokenize_for_fts5(query);
    let mut uniq: Vec<&str> = Vec::new();
    for t in tokenized.split_whitespace() {
        if t.chars().count() >= 2
            && !t.chars().all(|c| c == '-' || c == '.')
            && !uniq.contains(&t)
        {
            uniq.push(t);
        }
        if uniq.len() >= 24 {
            break;
        }
    }
    if uniq.is_empty() {
        for t in tokenized.split_whitespace() {
            if !t.is_empty() && !uniq.contains(&t) {
                uniq.push(t);
            }
            if uniq.len() >= 8 {
                break;
            }
        }
    }
    if uniq.is_empty() {
        return None;
    }
    Some(
        uniq.into_iter()
            .map(|t| format!("\"{}\"", t.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" OR "),
    )
}
