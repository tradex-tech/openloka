use openloka_core::{
    MessageRole, RagCitation, RagDocumentKind, RagDocumentRecord, RagDocumentStatus, RagRouteTier,
    ThinkingBudget,
};

use crate::fabric::ResourceGovernor;
use crate::rag::agentic_tools::{
    builtin_kb_openai_tools, execute_builtin_kb_tool, is_builtin_kb_tool, KB_TOOL_LIST_DOCUMENTS,
    KB_TOOL_READ_SECTION,
};
use crate::rag::onnx_models::{dot_f16_le_bytes, encode_f16_le_bytes};
use crate::rag::service::{RagService, RagTurnPlan};
use crate::store::rag::{PersistedRagChildInput, PersistedRagParentInput};
use crate::store::Store;

#[tokio::test]
async fn sqlite_rag_store_fts5_f16_tier1_and_agentic_tools_roundtrip() {
    let store = Store::open_in_memory().unwrap();
    let project = store
        .create_project("Enterprise Contract 2026", Some("You are a legal auditor."))
        .unwrap();

    // Verify strict_grounding toggle
    assert!(!store.get_project_strict_grounding(&project.id).unwrap());
    store.set_project_strict_grounding(&project.id, true).unwrap();
    assert!(store.get_project_strict_grounding(&project.id).unwrap());

    // Verify f16 LE encoding & 4-way unrolled dot product accuracy
    let sample_vec: Vec<f32> = (0..384)
        .map(|i| ((i as f32) * 0.01).sin())
        .collect();
    let norm = sample_vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    let unit_vec: Vec<f32> = sample_vec.into_iter().map(|x| x / norm).collect();
    let f16_blob = encode_f16_le_bytes(&unit_vec);
    assert_eq!(f16_blob.len(), 768);
    let self_dot = dot_f16_le_bytes(&unit_vec, &f16_blob);
    assert!((self_dot - 1.0).abs() < 0.005, "self_dot={self_dot}");

    let doc = RagDocumentRecord {
        id: "doc-1".to_string(),
        project_id: project.id.clone(),
        file_name: "2026主服務合約.pdf".to_string(),
        source_path: Some("C:/contracts/2026主服務合約.pdf".to_string()),
        doc_kind: RagDocumentKind::Pdf,
        file_size_bytes: 245_000,
        mtime_ms: 1_700_000_000_000,
        sha256: "a".repeat(64),
        status: RagDocumentStatus::Ready,
        error_message: None,
        parent_count: 1,
        child_count: 1,
        estimated_tokens: 120,
        ocr_pages: 1,
        created_at: 100,
        updated_at: 100,
    };
    let parent = PersistedRagParentInput {
        id: "parent-1".to_string(),
        block_index: 0,
        section_path: "第7章 違約責任 > 7.3 資安例外".to_string(),
        locator_label: "p.15 (OCR)".to_string(),
        is_table: false,
        content: "7.3 若因乙方重大過失導致客戶機密資料外洩，賠償上限提高至合約年度總價款之 300%。"
            .to_string(),
        estimated_tokens: 120,
        page_number: Some(15),
        sheet_name: None,
        line_start: None,
        line_end: None,
        children: vec![PersistedRagChildInput {
            id: "child-1".to_string(),
            child_index: 0,
            display_excerpt: "重大過失賠償上限 300%".to_string(),
            fts_tokens: "重 大 重大 過 失 過失 賠 償 賠償 300 err-703".to_string(),
            embedding_f16: f16_blob,
            estimated_tokens: 45,
            chunk_sha256: None,
        }],
    };
    store
        .upsert_rag_document_with_chunks(&doc, &[parent])
        .unwrap();

    // FTS5 match + cascade delete safety
    let fts_hits = store
        .query_project_fts_top(&project.id, "\"賠償\" OR \"err-703\"", 10)
        .unwrap();
    assert_eq!(fts_hits, vec!["child-1".to_string()]);

    // Tier-1 (< 6,000 tokens) prepare_chat_turn works immediately with 100% lossless full context
    let rag = RagService::new(ResourceGovernor::new());
    let plan = rag
        .prepare_chat_turn(
            &store,
            Some(&project.id),
            "重大過失賠償上限是多少？",
            ThinkingBudget::Auto,
            16_384,
            Some(266.0),
        )
        .await
        .unwrap();
    let RagTurnPlan::Injected {
        tier,
        augmented_user_content,
        citations,
        ..
    } = plan
    else {
        panic!("expected Tier-1 Injected");
    };
    assert_eq!(tier, RagRouteTier::FullContextKv);
    assert_eq!(citations.len(), 1);
    assert!(augmented_user_content.contains("300%"));

    // Built-in Tier-3 Agentic KB tools
    assert_eq!(builtin_kb_openai_tools().len(), 4);
    assert!(is_builtin_kb_tool(KB_TOOL_LIST_DOCUMENTS));
    let mut acc_cits: Vec<RagCitation> = Vec::new();
    let list_rec = execute_builtin_kb_tool(
        &rag,
        &store,
        &project.id,
        KB_TOOL_LIST_DOCUMENTS,
        "{}",
        &mut acc_cits,
    )
    .await;
    assert!(!list_rec.is_error);
    assert!(list_rec.result_text.contains("2026主服務合約.pdf"));

    let sec_rec = execute_builtin_kb_tool(
        &rag,
        &store,
        &project.id,
        KB_TOOL_READ_SECTION,
        r#"{"file_name":"2026主服務合約","locator":"p.15"}"#,
        &mut acc_cits,
    )
    .await;
    assert!(!sec_rec.is_error);
    assert!(sec_rec.result_text.contains("id=\"S1\""));
    assert_eq!(acc_cits.len(), 1);

    // Verify MessageRecord citations_json persistence roundtrip
    let conv = store
        .create_conversation(Some("Audit"), None, None, Some(&project.id))
        .unwrap();
    store
        .insert_message_full(
            &conv.id,
            MessageRole::Assistant,
            "賠償上限為年度總價 300% [S1]。",
            None,
            None,
            None,
            &[],
            &acc_cits,
        )
        .unwrap();
    let loaded_msgs = store.get_messages(&conv.id).unwrap();
    assert_eq!(loaded_msgs.len(), 1);
    assert_eq!(loaded_msgs[0].citations.len(), 1);
    assert_eq!(loaded_msgs[0].citations[0].locator_label, "p.15 (OCR)");

    // Deleting document also removes FTS5 rows cleanly
    store.delete_rag_document(&doc.id).unwrap();
    let after_del = store
        .query_project_fts_top(&project.id, "\"賠償\"", 10)
        .unwrap();
    assert!(after_del.is_empty());
}

fn write_minimal_docx(path: &std::path::Path, paragraphs: &[&str]) {
    use std::io::Write;
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("[Content_Types].xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="xml" ContentType="application/xml"/>
</Types>"#,
    )
    .unwrap();
    zip.start_file("word/document.xml", opts).unwrap();
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for p in paragraphs {
        xml.push_str("<w:p><w:r><w:t>");
        xml.push_str(p);
        xml.push_str("</w:t></w:r></w:p>");
    }
    xml.push_str("</w:body></w:document>");
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[tokio::test]
#[ignore = "Real-hardware V5-308 RAG E2E verification: downloads Apache-2.0 Granite-97M-R2 + mMARCO-mMiniLMv2 ONNX and verifies multiformat Tier-2 hybrid rerank + strict abstention"]
async fn real_hardware_rag_e2e_verify() {
    use std::sync::Arc;
    use std::time::Instant;
    use openloka_core::MirrorId;
    use crate::events::RecordingEventSink;
    use crate::fabric::ScopedTempDir;

    let store = Store::open_in_memory().unwrap();
    let project = store
        .create_project("V5-308 Real Hardware Enterprise KB", None)
        .unwrap();
    let sink: Arc<dyn crate::events::EventSink> = Arc::new(RecordingEventSink::new());
    let rag = RagService::new(ResourceGovernor::new());

    let status = rag
        .install_engine(MirrorId::HuggingFace, None, Arc::clone(&sink))
        .await
        .expect("Apache-2.0 RAG ONNX engine install + SHA-256 verify must succeed");
    assert!(status.installed);
    assert_eq!(status.embedding_dim, 384);
    assert_eq!(status.license, "Apache-2.0");

    let tmp = ScopedTempDir::create(&std::env::temp_dir(), "v5_308_rag_e2e").unwrap();
    write_minimal_docx(
        &tmp.path().join("MSA_2026_Liability.docx"),
        &[
            "第 7 章 違約責任與賠償上限",
            "7.2 一般違約責任：任一方於本合約下之一般賠償責任總額，以年度合約總價金之 20% 為上限。",
            "7.3 重大過失與機密外洩例外：若乙方因重大過失或違反資安義務導致客戶機密資料外洩，賠償責任上限提高為年度合約總價金之 300%。",
        ],
    );

    let mut csv = String::from("Region,ACV_USD,Gross_Margin,YoY_Growth\n");
    csv.push_str("North America,6150000,64.2%,+18.5%\n");
    csv.push_str("APAC Enterprise,4820000,68.4%,+24.1%\n");
    csv.push_str("EMEA Enterprise,3490000,62.9%,+15.0%\n");
    for i in 1..=60 {
        csv.push_str(&format!("Branch-{i:02},125000,59.1%,+8.2%\n"));
    }
    std::fs::write(tmp.path().join("Q4_2026_APAC_Financials.csv"), csv).unwrap();

    std::fs::write(
        tmp.path().join("uma_planner.rs"),
        r#"pub fn recover_kv_slot_mismatch(slot_id: u32) -> Result<(), &'static str> {
    // Handles ERR-409-KV-SLOT-MISMATCH by invalidating stale prefix hash and rebinding slot.
    if slot_id > 16 {
        return Err("ERR-409-KV-SLOT-MISMATCH");
    }
    Ok(())
}
"#,
    )
    .unwrap();

    // Add background handbook sections so corpus > 6,000 tokens and exercises Tier-2 Hybrid+Rerank!
    let mut handbook = String::new();
    for sec in 1..=140 {
        handbook.push_str(&format!(
            "## Section {sec}: Standard IT Operations Procedure\n\nRoutine maintenance window {sec} covers workstation patching, badge renewal, VPN certificate rotation, and printer queue diagnostics across regional offices. All routine tickets must be logged within 48 business hours under SOP-{sec:03}.\n\n"
        ));
    }
    std::fs::write(tmp.path().join("IT_Operations_Handbook.md"), handbook).unwrap();

    let t_ing = Instant::now();
    let docs = rag
        .ingest_paths(
            &store,
            &project.id,
            vec![tmp.path().to_path_buf()],
            Arc::clone(&sink),
        )
        .await
        .expect("multiformat ingest must succeed");
    let ingest_ms = t_ing.elapsed().as_millis();
    assert_eq!(docs.len(), 4);

    let summary = rag.project_summary(&store, &project.id).unwrap();
    println!(
        "[V5-308 E2E] Ingested {} docs ({} parents / {} children / {} tokens) in {} ms -> Tier {:?}",
        summary.ready_document_count,
        summary.parent_block_count,
        summary.child_chunk_count,
        summary.total_estimated_tokens,
        ingest_ms,
        summary.recommended_tier
    );
    assert_eq!(summary.recommended_tier, RagRouteTier::HybridRerank);

    // 1. Contract Clause 7.3 (300%) vs 7.2 (20%) disambiguation
    let t_q1 = Instant::now();
    let p1 = rag
        .prepare_chat_turn(
            &store,
            Some(&project.id),
            "請問重大過失或機密資料外洩時的賠償責任上限是多少？",
            ThinkingBudget::Auto,
            16_384,
            Some(270.0),
        )
        .await
        .unwrap();
    let q1_ms = t_q1.elapsed().as_secs_f64() * 1000.0;
    let RagTurnPlan::Injected { citations: c1, .. } = p1 else {
        panic!("expected Injected for contract query");
    };
    println!(
        "[V5-308 E2E] Q1 Contract Hit@1={} score={:.4} latency={:.2}ms",
        c1[0].file_name, c1[0].rerank_score, q1_ms
    );
    assert_eq!(c1[0].file_name, "MSA_2026_Liability.docx");
    assert!(c1[0].parent_content.contains("300%"));
    assert!(q1_ms <= 180.0, "Q1 exceeded 180ms kill gate: {q1_ms:.2}ms");

    // 2. Financial Table header-preserving retrieval
    let t_q2 = Instant::now();
    let p2 = rag
        .prepare_chat_turn(
            &store,
            Some(&project.id),
            "What is the Gross_Margin and ACV_USD of APAC Enterprise?",
            ThinkingBudget::Auto,
            16_384,
            Some(270.0),
        )
        .await
        .unwrap();
    let q2_ms = t_q2.elapsed().as_secs_f64() * 1000.0;
    let RagTurnPlan::Injected { citations: c2, .. } = p2 else {
        panic!("expected Injected for spreadsheet query");
    };
    println!(
        "[V5-308 E2E] Q2 Table Hit@1={} score={:.4} latency={:.2}ms",
        c2[0].file_name, c2[0].rerank_score, q2_ms
    );
    assert_eq!(c2[0].file_name, "Q4_2026_APAC_Financials.csv");
    assert!(c2[0].parent_content.contains("Gross_Margin"));
    assert!(c2[0].parent_content.contains("68.4%"));
    assert!(q2_ms <= 180.0, "Q2 exceeded 180ms kill gate: {q2_ms:.2}ms");

    // 3. Exact code symbol / error code lookup via FTS5 + Rerank
    let t_q3 = Instant::now();
    let p3 = rag
        .prepare_chat_turn(
            &store,
            Some(&project.id),
            "哪一個 Rust 函數負責處理 ERR-409-KV-SLOT-MISMATCH？",
            ThinkingBudget::Auto,
            16_384,
            Some(270.0),
        )
        .await
        .unwrap();
    let q3_ms = t_q3.elapsed().as_secs_f64() * 1000.0;
    let RagTurnPlan::Injected { citations: c3, .. } = p3 else {
        panic!("expected Injected for code query");
    };
    println!(
        "[V5-308 E2E] Q3 Code Hit@1={} ({}) score={:.4} latency={:.2}ms",
        c3[0].file_name, c3[0].locator_label, c3[0].rerank_score, q3_ms
    );
    assert_eq!(c3[0].file_name, "uma_planner.rs");
    assert!(c3[0].parent_content.contains("recover_kv_slot_mismatch"));

    // 4. Strict Grounding Abstention Gate on unanswerable question
    store.set_project_strict_grounding(&project.id, true).unwrap();
    let p4 = rag
        .prepare_chat_turn(
            &store,
            Some(&project.id),
            "請問 2026 年公司北海道滑雪員工旅遊的機票補助金額是多少日圓？",
            ThinkingBudget::Auto,
            16_384,
            Some(270.0),
        )
        .await
        .unwrap();
    println!("[V5-308 E2E] Q4 Unanswerable ->StrictAbstain={}", matches!(p4, RagTurnPlan::StrictAbstain));
    assert!(matches!(p4, RagTurnPlan::StrictAbstain));

    // 5. Gateway AuxCpuPcore Embeddings (`384`-dim L2-normalized)
    let vecs = rag
        .embed_texts(vec!["OpenLoka commercial local RAG".to_string()])
        .await
        .unwrap();
    assert_eq!(vecs.len(), 1);
    assert_eq!(vecs[0].len(), 384);
    let norm: f32 = vecs[0].iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-3, "embedding norm={norm}");
}
