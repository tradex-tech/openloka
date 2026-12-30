use std::collections::HashMap;
use std::sync::Arc;

use openloka_core::{
    AppError, AuditDetailLevel, AuditEvent, AuditEventKind, BrandManifest, EditionKind,
    Entitlements, GatewayPolicyMode, KnowledgeSourceCompatibility, KnowledgeSourceDescriptor,
    KnowledgeSourceKind, LicenseState, McpPolicyMode, McpServerConfig, MirrorId, PolicyOverrides,
    RagCitation, RagDocumentKind, RagDocumentRecord, RagDocumentStatus, RagRouteTier,
    RerankedChildCandidate, ThinkingBudget,
};
use openloka_runtime::extensions::{
    set_outbound_network_allowed, KnowledgeSource, KnowledgeSourceRegistry, LicenseProvider,
    LocalStoreKnowledgeSource, PolicyEngine, PolicySource, RecordingAuditSink,
};
use openloka_runtime::fabric::download_stream::download_stream_to_file;
use openloka_runtime::hub::rankings::load_evaluated_rankings;
use openloka_runtime::rag::agentic_tools::{
    execute_builtin_kb_tool, KB_TOOL_LIST_DOCUMENTS, KB_TOOL_READ_SECTION,
};
use openloka_runtime::{
    ActiveProcessSlot, GatewayServer, McpManager, NoopEventSink, RagService, RagTurnPlan,
    ResourceGovernor, RuntimeController, Store,
};

struct MockEnterpriseLicense;
impl LicenseProvider for MockEnterpriseLicense {
    fn current_entitlements(&self) -> Entitlements {
        Entitlements {
            edition: EditionKind::Enterprise,
            license_state: LicenseState::Valid,
            licensed_to: Some("Tradex Legal Dept".to_string()),
            max_seats: Some(100),
            expires_at_ms: Some(2_000_000_000_000),
            enterprise_policy_enabled: true,
            shared_kb_enabled: true,
            compliance_audit_enabled: true,
            white_label_enabled: false,
        }
    }
}

struct MockEnterprisePolicySource;
impl PolicySource for MockEnterprisePolicySource {
    fn load_os_group_policy(&self) -> Option<PolicyOverrides> {
        Some(PolicyOverrides {
            allow_remote_downloads: Some(false),
            allow_unverified_local_models: Some(false),
            force_rag_strict_grounding: Some(true),
            mcp_policy: Some(McpPolicyMode::Disabled),
            gateway_policy: Some(GatewayPolicyMode::LoopbackRequireKey),
            audit_detail_level: Some(AuditDetailLevel::MetadataOnly),
            ..Default::default()
        })
    }

    fn load_enterprise_file_policy(&self) -> Option<PolicyOverrides> {
        None
    }
}

struct MockSharedKnowledgeSource {
    id: String,
    label: String,
    doc_count: u32,
    total_tokens: u32,
}

impl KnowledgeSource for MockSharedKnowledgeSource {
    fn source_id(&self) -> &str {
        &self.id
    }

    fn source_label(&self) -> &str {
        &self.label
    }

    fn is_shared(&self) -> bool {
        true
    }

    fn supports_vector_search(&self) -> bool {
        false
    }

    fn descriptor(
        &self,
        _project_id: Option<&str>,
    ) -> Result<Option<KnowledgeSourceDescriptor>, AppError> {
        Ok(Some(KnowledgeSourceDescriptor {
            source_id: self.id.clone(),
            label: self.label.clone(),
            kind: KnowledgeSourceKind::SharedReadOnly,
            doc_count: self.doc_count,
            total_estimated_tokens: self.total_tokens,
            embedding_model_id: "legacy-768".to_string(),
            embedding_dim: 768,
            compatibility: KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch,
            version: Some("2026.4".to_string()),
            read_only: true,
            origin_path: Some(r"\\nas\legal\policy.loka-kb".to_string()),
        }))
    }

    fn list_documents(&self, _project_id: Option<&str>) -> Result<Vec<RagDocumentRecord>, AppError> {
        Ok(vec![RagDocumentRecord {
            id: "shared-doc-1".to_string(),
            project_id: "shared".to_string(),
            file_name: "Corporate_NDA_Policy_2026.pdf".to_string(),
            source_path: None,
            doc_kind: RagDocumentKind::Pdf,
            file_size_bytes: 120_000,
            mtime_ms: 0,
            sha256: "0".repeat(64),
            status: RagDocumentStatus::Ready,
            error_message: None,
            parent_count: 12,
            child_count: 36,
            estimated_tokens: self.total_tokens,
            ocr_pages: 0,
            created_at: 0,
            updated_at: 0,
        }])
    }

    fn load_child_vectors_f16(
        &self,
        _project_id: Option<&str>,
        _only_tables: bool,
        _file_filter: Option<&str>,
    ) -> Result<Vec<(String, Vec<u8>)>, AppError> {
        Ok(Vec::new())
    }

    fn query_fts_top(
        &self,
        _project_id: Option<&str>,
        _match_expr: &str,
        _limit: usize,
    ) -> Result<Vec<String>, AppError> {
        Ok(vec!["shared-c1".to_string()])
    }

    fn load_child_candidates_with_parents(
        &self,
        child_ids: &[String],
    ) -> Result<Vec<RerankedChildCandidate>, AppError> {
        if !child_ids.iter().any(|c| c == "shared-c1") {
            return Ok(Vec::new());
        }
        Ok(vec![RerankedChildCandidate {
            source_id: self.id.clone(),
            source_label: Some(self.label.clone()),
            child_id: "shared-c1".to_string(),
            parent_block_id: "shared-p1".to_string(),
            document_id: "shared-doc-1".to_string(),
            file_name: "Corporate_NDA_Policy_2026.pdf".to_string(),
            doc_kind: RagDocumentKind::Pdf,
            section_path: "Section 4.2 Indemnification".to_string(),
            locator_label: "p.9".to_string(),
            rerank_score: 0.92,
            child_excerpt: "Maximum NDA liability cap is USD 5,000,000.".to_string(),
            parent_content: "4.2 Under corporate policy, maximum NDA liability cap is USD 5,000,000 unless waived by General Counsel.".to_string(),
            parent_tokens: 48,
        }])
    }

    fn load_all_parents(&self, _project_id: Option<&str>) -> Result<Vec<RagCitation>, AppError> {
        Ok(vec![RagCitation {
            citation_index: 1,
            source_id: self.id.clone(),
            source_label: Some(self.label.clone()),
            parent_block_id: "shared-p1".to_string(),
            document_id: "shared-doc-1".to_string(),
            file_name: "Corporate_NDA_Policy_2026.pdf".to_string(),
            doc_kind: RagDocumentKind::Pdf,
            section_path: "Section 4.2 Indemnification".to_string(),
            locator_label: "p.9".to_string(),
            rerank_score: 1.0,
            excerpt: "Maximum NDA liability cap is USD 5,000,000.".to_string(),
            parent_content: "4.2 Under corporate policy, maximum NDA liability cap is USD 5,000,000 unless waived by General Counsel.".to_string(),
        }])
    }
}

#[tokio::test]
async fn enterprise_policy_enforces_offline_gateway_csrf_mcp_and_metadata_only_audit() {
    let store = Store::open_in_memory().unwrap();
    let audit = Arc::new(RecordingAuditSink::new());
    let policy = PolicyEngine::new(
        BrandManifest::openloka_default(),
        Arc::new(MockEnterpriseLicense),
        Arc::new(MockEnterprisePolicySource),
        audit.clone(),
    );
    policy.sync_process_network_gate(Some(&store));

    // 1. Lowest-level download choke-point blocks outbound network with zero packets.
    let sink: Arc<dyn openloka_runtime::EventSink> = Arc::new(NoopEventSink);
    let tmp_dest = std::env::temp_dir().join("blocked_offline_test.bin");
    let dl_err = download_stream_to_file(
        "https://example.invalid/model.onnx",
        &tmp_dest,
        None,
        "j1",
        "test",
        &sink,
    )
    .await
    .expect_err("offline gate must block download_stream_to_file");
    assert_eq!(dl_err.code(), "ERR_POLICY_BLOCKED");

    // Rankings immediately fall back to embedded dataset offline without waiting on network.
    let hw = openloka_runtime::create_hardware_probe()
        .snapshot()
        .await
        .unwrap();
    let rankings = load_evaluated_rankings(&hw, MirrorId::HuggingFace, true, &[], &[])
        .await
        .unwrap();
    assert!(!rankings.llm.is_empty());

    // Restore global flag so other tests aren't affected.
    set_outbound_network_allowed(true);

    // 2. McpManager blocks connecting any pre-existing MCP server config when Disabled.
    let mcp = McpManager::new().with_policy(policy.clone());
    let mcp_err = mcp
        .connect_server(&McpServerConfig {
            id: "s1".to_string(),
            name: "LocalShell".to_string(),
            command: "cmd.exe".to_string(),
            args: Vec::new(),
            env: HashMap::new(),
            enabled: true,
            auto_approve: true,
        })
        .await
        .expect_err("MCP must be blocked under Disabled policy");
    assert_eq!(mcp_err.code(), "ERR_POLICY_BLOCKED");

    // 3. GatewayServer rejects keyless startup, accepts keyed startup, and blocks browser Origin CSRF.
    let runtime = RuntimeController::new(ActiveProcessSlot::new()).with_policy(policy.clone());
    let gw = GatewayServer::new(store.clone(), runtime).with_policy(policy.clone());
    let keyless_err = gw
        .start_with_options(0, None, 10, false, Arc::clone(&sink))
        .await
        .expect_err("LoopbackRequireKey must reject empty API key");
    assert_eq!(keyless_err.code(), "ERR_POLICY_BLOCKED");

    let st = gw
        .start_with_options(
            0,
            Some("corp-key-999".to_string()),
            10,
            false,
            Arc::clone(&sink),
        )
        .await
        .expect("keyed loopback gateway should start");
    let client = reqwest::Client::new();
    let csrf_resp = client
        .get(format!("{}/v1/models", st.base_url))
        .header("Origin", "https://malicious.example")
        .header("Authorization", "Bearer corp-key-999")
        .send()
        .await
        .unwrap();
    assert_eq!(csrf_resp.status(), reqwest::StatusCode::FORBIDDEN);
    assert!(csrf_resp
        .headers()
        .get("access-control-allow-origin")
        .is_none());

    let cli_resp = client
        .get(format!("{}/v1/models", st.base_url))
        .header("Authorization", "Bearer corp-key-999")
        .send()
        .await
        .unwrap();
    assert_eq!(cli_resp.status(), reqwest::StatusCode::OK);
    gw.stop().await;

    // 4. MetadataOnly audit strictly scrubs prompt/response plaintext.
    policy.record_audit(
        Some(&store),
        AuditEvent {
            timestamp_ms: 123,
            kind: AuditEventKind::ChatTurnCompleted,
            actor_hash: None,
            model_id: Some("qwen3".to_string()),
            model_sha256: None,
            knowledge_sources: Vec::new(),
            document_names: Vec::new(),
            prompt_tokens: Some(10),
            completion_tokens: Some(20),
            duration_ms: Some(100),
            policy_key: None,
            detail: None,
            prompt_content: Some("TOP SECRET PROMPT".to_string()),
            response_content: Some("TOP SECRET REPLY".to_string()),
        },
    );
    let recorded = audit.events();
    assert!(recorded
        .iter()
        .any(|e| e.kind == AuditEventKind::PolicyBlocked));
    let chat_ev = recorded
        .iter()
        .find(|e| e.kind == AuditEventKind::ChatTurnCompleted)
        .unwrap();
    assert!(chat_ev.prompt_content.is_none());
    assert!(chat_ev.response_content.is_none());
}

#[tokio::test]
async fn multi_source_rag_queries_shared_kb_when_local_project_is_empty_and_via_agentic_tools() {
    let store = Store::open_in_memory().unwrap();
    let proj = store.create_project("Empty Legal Workspace", None).unwrap();
    let audit = Arc::new(RecordingAuditSink::new());
    let policy = PolicyEngine::new(
        BrandManifest::openloka_default(),
        Arc::new(MockEnterpriseLicense),
        Arc::new(MockEnterprisePolicySource),
        audit.clone(),
    );

    let shared_src = Arc::new(MockSharedKnowledgeSource {
        id: "shared:legal-2026".to_string(),
        label: "Tradex Legal Handbook".to_string(),
        doc_count: 25,
        total_tokens: 32_000,
    });
    let registry = Arc::new(KnowledgeSourceRegistry::new(
        Arc::new(LocalStoreKnowledgeSource::new(store.clone())),
        vec![shared_src],
    ));
    let rag = RagService::new(ResourceGovernor::new()).with_extensions(policy, registry);

    // Even with 0 local project documents, mounted 32k-token shared `.loka-kb` routes to Hybrid/Agentic
    // instead of returning `NoKnowledgeBase` or Tier-1 local-only!
    let plan = rag
        .prepare_chat_turn(
            &store,
            Some(&proj.id),
            "What is the corporate NDA liability cap?",
            ThinkingBudget::Auto,
            16_384,
            Some(180.0),
        )
        .await
        .unwrap();

    match plan {
        RagTurnPlan::Injected {
            tier, citations, ..
        } => {
            assert_ne!(tier, RagRouteTier::FullContextKv);
            assert_eq!(citations.len(), 1);
            assert_eq!(citations[0].source_id, "shared:legal-2026");
            assert_eq!(
                citations[0].source_label.as_deref(),
                Some("Tradex Legal Handbook")
            );
            assert!(citations[0].parent_content.contains("5,000,000"));
        }
        other => panic!("expected Injected from shared KB, got {other:?}"),
    }

    // Tier-3 Agentic KB tools (`kb_list_documents` & `kb_read_section`) also see the mounted shared KB!
    let mut acc = Vec::new();
    let list_rec = execute_builtin_kb_tool(
        &rag,
        &store,
        &proj.id,
        KB_TOOL_LIST_DOCUMENTS,
        "{}",
        &mut acc,
    )
    .await;
    assert!(!list_rec.is_error);
    assert!(list_rec.result_text.contains("Corporate_NDA_Policy_2026.pdf"));
    assert!(list_rec.result_text.contains("shared:legal-2026"));

    let read_rec = execute_builtin_kb_tool(
        &rag,
        &store,
        &proj.id,
        KB_TOOL_READ_SECTION,
        r#"{"file_name":"Corporate_NDA"}"#,
        &mut acc,
    )
    .await;
    assert!(!read_rec.is_error);
    assert_eq!(acc.len(), 1);
    assert_eq!(acc[0].source_id, "shared:legal-2026");

    // Legacy stored RagCitation JSON without `sourceId` must deserialize cleanly as `"local"`.
    let legacy_json = r#"{
        "citationIndex": 1,
        "parentBlockId": "p1",
        "documentId": "d1",
        "fileName": "legacy.pdf",
        "docKind": "pdf",
        "sectionPath": "Intro",
        "locatorLabel": "p.1",
        "rerankScore": 0.9,
        "excerpt": "hi",
        "parentContent": "hello world"
    }"#;
    let parsed_legacy: RagCitation =
        serde_json::from_str(legacy_json).expect("legacy RagCitation must parse");
    assert_eq!(parsed_legacy.source_id, "local");
    assert!(parsed_legacy.source_label.is_none());
}
