use std::io::{Cursor, Write};

use openloka_core::chunk_document_sections;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::docx::parse_docx_document_xml;
use super::pdf::append_pdf_page_sections;
use super::spreadsheet::parse_spreadsheet_document;
use super::text_code::{parse_code_str, parse_markdown_str};
use crate::fabric::ScopedTempDir;

#[test]
fn parses_csv_spreadsheet_and_preserves_frozen_headers_across_chunks() {
    let dir = ScopedTempDir::create(&std::env::temp_dir(), "rag_csv_test").unwrap();
    let csv_path = dir.path().join("2026財務季報.csv");
    let mut csv_lines = vec!["區域,季度,產品線,營收(萬元),毛利率".to_string()];
    for i in 1..=95 {
        csv_lines.push(format!(
            "\"華東,第{i}區\",2026-Q3,AI 工作站-{i},{},46.8%",
            2000 + i * 15
        ));
    }
    std::fs::write(&csv_path, csv_lines.join("\n")).unwrap();

    let sections = parse_spreadsheet_document(&csv_path).unwrap();
    assert_eq!(sections.len(), 1);
    assert!(sections[0].is_table);
    assert_eq!(sections[0].table_headers.len(), 2);

    let parents = chunk_document_sections("2026財務季報.csv", &sections);
    assert!(parents.len() >= 2);
    for p in &parents {
        for c in &p.children {
            assert!(c
                .display_excerpt
                .starts_with("| 區域 | 季度 | 產品線 | 營收(萬元) | 毛利率 |"));
        }
    }
}

#[test]
fn parses_docx_headings_and_tables_into_structured_markdown() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
      <w:body>
        <w:p>
          <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
          <w:r><w:t>第7章 違約責任</w:t></w:r>
        </w:p>
        <w:p>
          <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
          <w:r><w:t>7.3 資安賠償等級表</w:t></w:r>
        </w:p>
        <w:p>
          <w:r><w:t>以下為各等級賠償上限：</w:t></w:r>
        </w:p>
        <w:tbl>
          <w:tr>
            <w:tc><w:p><w:r><w:t>違約類型</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>賠償上限</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:p><w:r><w:t>一般過失</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>年度總價 20%</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:p><w:r><w:t>重大過失資安外洩</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>年度總價 300%</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
      </w:body>
    </w:document>"#
        .as_bytes();

    let sections = parse_docx_document_xml(xml).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].section_path, "第7章 違約責任 > 7.3 資安賠償等級表");
    assert!(!sections[0].is_table);
    assert!(sections[1].is_table);
    assert!(sections[1].content.contains("| 重大過失資安外洩 | 年度總價 300% |"));

    let dir = ScopedTempDir::create(&std::env::temp_dir(), "rag_docx_test").unwrap();
    let docx_path = dir.path().join("contract.docx");
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut buf);
        zw.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(xml).unwrap();
        zw.finish().unwrap();
    }
    std::fs::write(&docx_path, buf.into_inner()).unwrap();
    let zipped_sections = super::docx::parse_docx_document(&docx_path).unwrap();
    assert_eq!(zipped_sections.len(), 2);
}

#[test]
fn reconstructs_pdf_multi_column_tables_and_markdown_code_line_ranges() {
    let pdf_page = "7.2 區域財務摘要如下：\n區域     季度       毛利率     退貨率\n華東區   2026-Q3    46.8%      0.7%\n華南區   2026-Q3    41.2%      1.1%";
    let mut pdf_secs = Vec::new();
    append_pdf_page_sections(14, pdf_page, false, &mut pdf_secs);
    assert_eq!(pdf_secs.len(), 2);
    assert!(!pdf_secs[0].is_table);
    assert!(pdf_secs[1].is_table);
    assert_eq!(pdf_secs[1].locator_label, "p.14");
    assert!(pdf_secs[1].content.contains("| 華東區 | 2026-Q3 | 46.8% | 0.7% |"));

    let md = "# 架構總覽\n## 記憶體預算\n說明段落。\n\n| 模式 | 速度 |\n| --- | --- |\n| Direct | 280 t/s |\n";
    let md_secs = parse_markdown_str(md);
    assert_eq!(md_secs.len(), 2);
    assert_eq!(md_secs[0].section_path, "架構總覽 > 記憶體預算");
    assert!(md_secs[1].is_table);

    let mut code = String::new();
    for i in 1..=20 {
        code.push_str(&format!("// header line {i}\n"));
    }
    code.push_str("pub fn plan_uma_direct(ram: u64) -> bool {\n    ram > 0\n}\n");
    let code_secs = parse_code_str(&code);
    assert_eq!(code_secs.len(), 2);
    assert!(code_secs[1].section_path.starts_with("pub fn plan_uma_direct"));
    assert_eq!(code_secs[1].line_start, Some(21));
}
