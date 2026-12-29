use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use image::{DynamicImage, ImageBuffer, Luma, Rgb, RgbaImage};
use lopdf::{Document, Object, ObjectId};
use openloom_core::{AppError, MirrorId, RagDocumentKind, StructuredSectionInput};

use crate::events::EventSink;
use crate::fabric::resolve_onnx_dir;
use crate::studio::ocr::run_ocr;

use super::{format_markdown_table, ParsedDocumentOutput};

/// Minimum visible characters on a PDF page before we treat it as a textless scanned page
/// and automatically relay its embedded page image(s) to offline `PP-OCRv4 ONNX`.
const MIN_NATIVE_PDF_PAGE_CHARS: usize = 16;

pub async fn parse_pdf_document(
    path: &Path,
    mirror: MirrorId,
    hf_token: Option<&str>,
    sink: &Arc<dyn EventSink>,
) -> Result<ParsedDocumentOutput, AppError> {
    let doc = Document::load(path).ok();
    let extracted_pages = pdf_extract::extract_text_by_pages(path).unwrap_or_else(|_| {
        extract_fallback_pages_via_lopdf(doc.as_ref())
    });

    let page_map: BTreeMap<u32, ObjectId> = doc
        .as_ref()
        .map(|d| d.get_pages())
        .unwrap_or_default();
    let total_pages = extracted_pages.len().max(page_map.len());

    let mut sections = Vec::new();
    let mut ocr_pages = 0u32;
    let onnx_dir = resolve_onnx_dir();

    for idx in 0..total_pages {
        let page_num = (idx + 1) as u32;
        let native_text = extracted_pages
            .get(idx)
            .map(|s| s.trim())
            .unwrap_or_default();

        if native_text.chars().filter(|c| !c.is_whitespace()).count() >= MIN_NATIVE_PDF_PAGE_CHARS {
            append_pdf_page_sections(page_num, native_text, false, &mut sections);
            continue;
        }

        // Scanned / textless page detected -> automatically extract embedded raster image(s)
        // and relay to OpenLoom's built-in offline `PP-OCRv4 ONNX` engine!
        let mut ocr_lines = Vec::new();
        if let (Some(d), Some(&page_id)) = (doc.as_ref(), page_map.get(&page_num)) {
            let images = extract_page_images(d, page_id);
            for img in images {
                if let Ok(res) = run_ocr(
                    &onnx_dir,
                    &img,
                    mirror,
                    hf_token,
                    "rag-pdf-ocr",
                    sink,
                )
                .await
                {
                    let t = res.full_text.trim().to_string();
                    if !t.is_empty() {
                        ocr_lines.push(t);
                    }
                }
            }
        }

        if !ocr_lines.is_empty() {
            ocr_pages += 1;
            let combined = ocr_lines.join("\n");
            append_pdf_page_sections(page_num, &combined, true, &mut sections);
        } else if !native_text.is_empty() {
            append_pdf_page_sections(page_num, native_text, false, &mut sections);
        }
    }

    Ok(ParsedDocumentOutput {
        doc_kind: RagDocumentKind::Pdf,
        sections,
        ocr_pages,
    })
}

fn extract_fallback_pages_via_lopdf(doc: Option<&Document>) -> Vec<String> {
    let Some(d) = doc else {
        return Vec::new();
    };
    let pages = d.get_pages();
    pages
        .keys()
        .map(|&p| d.extract_text(&[p]).unwrap_or_default())
        .collect()
}

/// Splits a PDF page's text into prose blocks and reconstructed multi-column Markdown tables
/// so contract / financial tables preserve column headers across chunks.
pub(super) fn append_pdf_page_sections(
    page_num: u32,
    page_text: &str,
    from_ocr: bool,
    out: &mut Vec<StructuredSectionInput>,
) {
    let locator = if from_ocr {
        format!("p.{page_num} (OCR)")
    } else {
        format!("p.{page_num}")
    };
    let mut prose_lines: Vec<&str> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();

    let flush_prose = |prose_lines: &mut Vec<&str>, out: &mut Vec<StructuredSectionInput>| {
        if prose_lines.is_empty() {
            return;
        }
        let body = prose_lines.join("\n").trim().to_string();
        prose_lines.clear();
        if !body.is_empty() {
            out.push(StructuredSectionInput {
                section_path: format!("Page {page_num}"),
                locator_label: locator.clone(),
                is_table: false,
                table_headers: Vec::new(),
                content: body,
                page_number: Some(page_num),
                sheet_name: None,
                line_start: None,
                line_end: None,
            });
        }
    };

    let flush_table = |table_rows: &mut Vec<Vec<String>>,
                       prose_lines_out: &mut Vec<String>,
                       out: &mut Vec<StructuredSectionInput>| {
        if table_rows.len() >= 2 {
            let first_cols = table_rows[0].len();
            let consistent = table_rows
                .iter()
                .filter(|r| r.len() == first_cols)
                .count()
                * 2
                >= table_rows.len();
            if first_cols >= 2 && consistent {
                if let Some((table_headers, content)) = format_markdown_table(table_rows) {
                    out.push(StructuredSectionInput {
                        section_path: format!("Page {page_num} Table"),
                        locator_label: locator.clone(),
                        is_table: true,
                        table_headers,
                        content,
                        page_number: Some(page_num),
                        sheet_name: None,
                        line_start: None,
                        line_end: None,
                    });
                    table_rows.clear();
                    return;
                }
            }
        }
        for r in table_rows.drain(..) {
            prose_lines_out.push(r.join("  "));
        }
    };

    let mut fallback_prose_owned: Vec<String> = Vec::new();
    for raw_line in page_text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(cols) = try_split_pdf_tabular_row(trimmed) {
            flush_prose(&mut prose_lines, out);
            table_rows.push(cols);
        } else {
            if !table_rows.is_empty() {
                flush_table(&mut table_rows, &mut fallback_prose_owned, out);
                if !fallback_prose_owned.is_empty() {
                    let body = fallback_prose_owned.join("\n");
                    fallback_prose_owned.clear();
                    out.push(StructuredSectionInput {
                        section_path: format!("Page {page_num}"),
                        locator_label: locator.clone(),
                        is_table: false,
                        table_headers: Vec::new(),
                        content: body,
                        page_number: Some(page_num),
                        sheet_name: None,
                        line_start: None,
                        line_end: None,
                    });
                }
            }
            prose_lines.push(trimmed);
        }
    }

    if !table_rows.is_empty() {
        flush_table(&mut table_rows, &mut fallback_prose_owned, out);
        if !fallback_prose_owned.is_empty() {
            out.push(StructuredSectionInput {
                section_path: format!("Page {page_num}"),
                locator_label: locator.clone(),
                is_table: false,
                table_headers: Vec::new(),
                content: fallback_prose_owned.join("\n"),
                page_number: Some(page_num),
                sheet_name: None,
                line_start: None,
                line_end: None,
            });
        }
    }
    flush_prose(&mut prose_lines, out);
}

fn try_split_pdf_tabular_row(line: &str) -> Option<Vec<String>> {
    if line.contains('\t') {
        let cols: Vec<String> = line.split('\t').map(|s| s.trim().to_string()).collect();
        if cols.len() >= 2 && cols.iter().filter(|c| !c.is_empty()).count() >= 2 {
            return Some(cols);
        }
    }
    // Split on >= 3 consecutive spaces (geometric column separator emitted by PDF layout extractors).
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut space_run = 0usize;
    for ch in line.chars() {
        if ch == ' ' {
            space_run += 1;
        } else {
            if space_run >= 3 {
                if !cur.trim().is_empty() {
                    cols.push(cur.trim().to_string());
                }
                cur.clear();
            } else if space_run > 0 {
                for _ in 0..space_run {
                    cur.push(' ');
                }
            }
            space_run = 0;
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        cols.push(cur.trim().to_string());
    }
    if cols.len() >= 3 && line.chars().count() <= 180 {
        Some(cols)
    } else {
        None
    }
}

/// Extracts raster images (`/Subtype /Image`) embedded on a scanned PDF page in pure Rust.
fn extract_page_images(doc: &Document, page_id: ObjectId) -> Vec<RgbaImage> {
    let mut out = Vec::new();
    let Ok((res_opt, _)) = doc.get_page_resources(page_id) else {
        return out;
    };
    let Some(resources) = res_opt else {
        return out;
    };
    let Ok(xobj_entry) = resources.get(b"XObject") else {
        return out;
    };
    let xobj_dict = match xobj_entry {
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        Object::Dictionary(d) => Some(d),
        _ => None,
    };
    let Some(dict) = xobj_dict else {
        return out;
    };

    for (_, obj_ref) in dict.iter() {
        let Object::Reference(id) = obj_ref else {
            continue;
        };
        let Ok(Object::Stream(stream)) = doc.get_object(*id) else {
            continue;
        };
        let is_img = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .is_some_and(|n| n == b"Image");
        if !is_img {
            continue;
        }
        let width = stream
            .dict
            .get(b"Width")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0) as u32;
        let height = stream
            .dict
            .get(b"Height")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0) as u32;
        if width < 64 || height < 64 {
            continue;
        }

        // Case 1: JPEG / PNG compressed stream (`/DCTDecode`)
        if let Ok(dyn_img) = image::load_from_memory(&stream.content) {
            out.push(dyn_img.to_rgba8());
            continue;
        }
        // Case 2: Flate-compressed raw RGB or Grayscale pixel buffer
        if let Ok(decompressed) = stream.decompressed_content() {
            if let Ok(dyn_img) = image::load_from_memory(&decompressed) {
                out.push(dyn_img.to_rgba8());
                continue;
            }
            let expected_rgb = (width as usize) * (height as usize) * 3;
            let expected_gray = (width as usize) * (height as usize);
            if decompressed.len() == expected_rgb {
                if let Some(rgb) = ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, decompressed) {
                    out.push(DynamicImage::ImageRgb8(rgb).to_rgba8());
                }
            } else if decompressed.len() == expected_gray {
                if let Some(gray) =
                    ImageBuffer::<Luma<u8>, _>::from_raw(width, height, decompressed)
                {
                    out.push(DynamicImage::ImageLuma8(gray).to_rgba8());
                }
            }
        }
    }
    out
}
