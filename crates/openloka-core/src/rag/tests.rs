use super::*;
use crate::types::ThinkingBudget;

#[test]
fn builtin_manifest_pins_64char_sha256_and_apache2_license() {
    for is_arm64 in [false, true] {
        let m = builtin_rag_engine_manifest(is_arm64);
        assert_eq!(m.license, "Apache-2.0");
        assert_eq!(m.embedding_dim, 384);
        for f in m.files() {
            assert_eq!(f.expected_sha256.len(), 64);
            assert!(f.expected_sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(f.size_bytes > 1_000_000);
        }
    }
}

#[test]
fn header_preserving_table_chunker_keeps_headers_on_every_parent_and_child() {
    let mut rows = vec![
        "| 區域 | 季度 | 產品線 | 營收(萬元) | 毛利率 |".to_string(),
        "| --- | --- | --- | --- | --- |".to_string(),
    ];
    for i in 1..=65 {
        rows.push(format!(
            "| 華東第{i}分部 | 2026-Q3 | AI 工作站旗艦系列型號-{i} | {} | 46.8% |",
            1000 + i * 17
        ));
    }
    let sec = StructuredSectionInput {
        section_path: "區域損益表".to_string(),
        locator_label: "Sheet: 區域損益表".to_string(),
        is_table: true,
        table_headers: vec![rows[0].clone(), rows[1].clone()],
        content: rows.join("\n"),
        page_number: None,
        sheet_name: Some("區域損益表".to_string()),
        line_start: None,
        line_end: None,
    };

    let parents = chunk_document_sections("2026財務季報.xlsx", &[sec]);
    assert!(
        parents.len() >= 2,
        "65 table rows should split into >=2 parent blocks"
    );
    for p in &parents {
        assert!(p.is_table);
        assert!(p.content.starts_with("| 區域 | 季度 | 產品線 | 營收(萬元) | 毛利率 |"));
        assert!(!p.children.is_empty());
        for c in &p.children {
            assert!(
                c.display_excerpt
                    .starts_with("| 區域 | 季度 | 產品線 | 營收(萬元) | 毛利率 |"),
                "every table child chunk must carry frozen header row"
            );
            assert!(
                c.contextual_embedding_text
                    .starts_with("[File: 2026財務季報.xlsx | Section: 區域損益表 | Sheet: 區域損益表]"),
                "every child chunk must carry deterministic contextual prefix"
            );
            assert!(c.fts_tokens.contains("毛利"));
        }
    }
}

#[test]
fn prose_parent_child_chunker_tracks_line_ranges_and_breadcrumbs() {
    let mut lines = Vec::new();
    for i in 1..=90 {
        lines.push(format!(
            "pub fn rule_check_{i}(budget_bytes: u64) -> bool {{ budget_bytes >= {} }}",
            i * 1024
        ));
    }
    let sec = StructuredSectionInput {
        section_path: "planner::moe_tier".to_string(),
        locator_label: "L10-L99".to_string(),
        is_table: false,
        table_headers: Vec::new(),
        content: lines.join("\n"),
        page_number: None,
        sheet_name: None,
        line_start: Some(10),
        line_end: Some(99),
    };
    let parents = chunk_document_sections("moe_tier.rs", &[sec]);
    assert!(!parents.is_empty());
    assert_eq!(parents[0].line_start, Some(10));
    assert!(parents[0].locator_label.starts_with("L10-L"));
    assert!(parents[0].children.len() >= 2);
}

#[test]
fn three_tier_router_selects_full_kv_hybrid_and_agentic_modes() {
    assert_eq!(
        route_rag_tier(4_200, 2, "賠償上限是多少？", ThinkingBudget::Auto),
        RagRouteTier::FullContextKv
    );
    assert_eq!(
        route_rag_tier(25_000, 3, "第 7.3 條賠償上限是多少？", ThinkingBudget::Auto),
        RagRouteTier::HybridRerank
    );
    assert_eq!(
        route_rag_tier(
            25_000,
            3,
            "請比較 2025 與 2026 兩份主合約在違約責任條款的差異",
            ThinkingBudget::Auto
        ),
        RagRouteTier::AgenticTools
    );
    assert_eq!(
        route_rag_tier(25_000, 1, "分析潛在風險", ThinkingBudget::Deep),
        RagRouteTier::AgenticTools
    );
}

#[test]
fn rrf_parent_dedup_abstention_gate_and_kv_safe_composer_work() {
    let vec_hits = vec![
        ("c1".to_string(), 0.88),
        ("c2".to_string(), 0.84),
        ("c3".to_string(), 0.79),
    ];
    let fts_hits = vec!["c2".to_string(), "c4".to_string()];
    let fused = fuse_rrf_candidates(&vec_hits, &fts_hits, 3);
    assert_eq!(fused[0].0, "c2");

    // Two winning children pointing to the SAME parent `p1` must deduplicate to 1 citation.
    let cands = vec![
        RerankedChildCandidate {
            source_id: "local".to_string(),
            source_label: None,
            child_id: "c1".to_string(),
            parent_block_id: "p1".to_string(),
            document_id: "d1".to_string(),
            file_name: "2026主合約.pdf".to_string(),
            doc_kind: RagDocumentKind::Pdf,
            section_path: "第7章 違約責任".to_string(),
            locator_label: "p.15".to_string(),
            rerank_score: 0.994,
            child_excerpt: "重大過失賠償上限 300%".to_string(),
            parent_content: "7.3 若因乙方重大過失導致客戶機密外洩，賠償上限提高至 300%。".to_string(),
            parent_tokens: 60,
        },
        RerankedChildCandidate {
            source_id: "local".to_string(),
            source_label: None,
            child_id: "c2".to_string(),
            parent_block_id: "p1".to_string(),
            document_id: "d1".to_string(),
            file_name: "2026主合約.pdf".to_string(),
            doc_kind: RagDocumentKind::Pdf,
            section_path: "第7章 違約責任".to_string(),
            locator_label: "p.15".to_string(),
            rerank_score: 0.910,
            child_excerpt: "不受間接損害免責限制".to_string(),
            parent_content: "7.3 若因乙方重大過失導致客戶機密外洩，賠償上限提高至 300%。".to_string(),
            parent_tokens: 60,
        },
    ];

    let sel = select_grounded_parent_blocks(&cands, true, 3_000, 5);
    let RagSelectionOutcome::Injected { citations, .. } = sel else {
        panic!("expected Injected");
    };
    assert_eq!(citations.len(), 1);
    assert_eq!(citations[0].citation_index, 1);
    assert_eq!(citations[0].source_id, "local");

    let prompt = compose_kv_safe_rag_user_turn("賠償上限是多少？", &citations, true);
    assert!(prompt.contains("<project_knowledge untrusted=\"true\">"));
    assert!(prompt.contains("id=\"S1\""));
    assert!(prompt.ends_with("User Question:\n賠償上限是多少？"));

    // Unanswerable low-confidence candidate triggers StrictAbstain under strict_grounding=true
    // and ZeroTokenBypass under strict_grounding=false.
    let noise = vec![RerankedChildCandidate {
        rerank_score: 0.012,
        ..cands[0].clone()
    }];
    assert!(matches!(
        select_grounded_parent_blocks(&noise, true, 3_000, 5),
        RagSelectionOutcome::StrictAbstain { .. }
    ));
    assert!(matches!(
        select_grounded_parent_blocks(&noise, false, 3_000, 5),
        RagSelectionOutcome::ZeroTokenBypass { .. }
    ));
}

#[test]
fn context_budgeter_scales_with_measured_prefill_speed() {
    let slow = compute_rag_token_budget(RagRouteTier::HybridRerank, 16_384, Some(24.0));
    let mid = compute_rag_token_budget(RagRouteTier::HybridRerank, 16_384, Some(95.0));
    let fast = compute_rag_token_budget(RagRouteTier::HybridRerank, 16_384, Some(266.0));
    assert_eq!(slow, 1_800);
    assert_eq!(mid, 3_200);
    assert_eq!(fast, 4_800);
}
