use std::sync::Arc;

use openloka_core::{
    compose_kv_safe_rag_user_turn, compose_tier1_full_context_turn, compute_rag_token_budget,
    route_rag_tier, AppError, AuditEvent, AuditEventKind, KnowledgeSourceCompatibility,
    RagCitation, RagRouteTier, RagSelectionOutcome, ThinkingBudget, DEFAULT_MAX_PARENT_CITATIONS,
};

use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;
use crate::rag::engine_installer::is_rag_engine_installed;
use crate::rag::service::{HybridSearchParams, RagService, RagTurnPlan};
use crate::store::Store;

impl RagService {
    /// Prepares a Chat user turn across Tier 1 (`FullContextKv`), Tier 2 (`HybridRerank`),
    /// and Tier 3 (`AgenticTools`), aggregating document/token totals across ALL active knowledge sources.
    pub async fn prepare_chat_turn(
        &self,
        store: &Store,
        project_id: Option<&str>,
        user_query: &str,
        thinking_budget: ThinkingBudget,
        context_length: u32,
        avg_prefill_tps: Option<f64>,
    ) -> Result<RagTurnPlan, AppError> {
        self.prepare_chat_turn_with_sink(
            store,
            project_id,
            user_query,
            thinking_budget,
            context_length,
            avg_prefill_tps,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_chat_turn_with_sink(
        &self,
        store: &Store,
        project_id: Option<&str>,
        user_query: &str,
        thinking_budget: ThinkingBudget,
        context_length: u32,
        avg_prefill_tps: Option<f64>,
        sink: Option<Arc<dyn EventSink>>,
    ) -> Result<RagTurnPlan, AppError> {
        let sources = self.active_sources(store);
        let has_shared = sources.iter().any(|s| s.is_shared());
        let pid_opt = project_id.map(str::trim).filter(|s| !s.is_empty());
        if pid_opt.is_none() && !has_shared {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        }

        let mut total_docs: u32 = 0;
        let mut total_tokens: u32 = 0;
        for src in &sources {
            if let Some(desc) = src.descriptor(pid_opt)? {
                if desc.compatibility != KnowledgeSourceCompatibility::UnsupportedSchema {
                    total_docs = total_docs.saturating_add(desc.doc_count);
                    total_tokens = total_tokens.saturating_add(desc.total_estimated_tokens);
                }
            }
        }
        if total_docs == 0 {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        }

        let local_strict = match pid_opt {
            Some(pid) => self.project_summary(store, pid)?.strict_grounding,
            None => false,
        };
        let (eff_policy, _) = self.policy().resolve(Some(store));
        let strict_grounding = local_strict || eff_policy.force_rag_strict_grounding;

        let tier = route_rag_tier(total_tokens, total_docs, user_query, thinking_budget);
        let token_budget = compute_rag_token_budget(tier, context_length, avg_prefill_tps);

        if tier == RagRouteTier::FullContextKv {
            let mut citations = Vec::new();
            for src in &sources {
                let sid = src.source_id().to_string();
                let label = src.is_shared().then(|| src.source_label().to_string());
                for mut c in src.load_all_parents(pid_opt)? {
                    c.source_id = sid.clone();
                    c.source_label = label.clone();
                    citations.push(c);
                }
            }
            for (idx, item) in citations.iter_mut().enumerate() {
                item.citation_index = (idx + 1) as u32;
            }
            self.record_rag_audit(store, &citations);
            let augmented =
                compose_tier1_full_context_turn(user_query, &citations, strict_grounding);
            return Ok(RagTurnPlan::Injected {
                tier,
                augmented_user_content: augmented,
                citations,
                enable_agentic_kb_tools: false,
            });
        }

        let any_fts_only = sources.iter().any(|s| {
            s.descriptor(pid_opt).ok().flatten().is_some_and(|d| {
                d.compatibility == KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch
            })
        });
        if !is_rag_engine_installed() && !any_fts_only {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        }

        let enable_tools = tier == RagRouteTier::AgenticTools;
        let outcome = self
            .hybrid_search(
                store,
                HybridSearchParams {
                    project_id: pid_opt.unwrap_or(""),
                    query: user_query,
                    only_tables: false,
                    file_filter: None,
                    token_budget,
                    max_parents: DEFAULT_MAX_PARENT_CITATIONS,
                    strict_grounding: strict_grounding && !enable_tools,
                    sink,
                },
            )
            .await?;

        match outcome {
            RagSelectionOutcome::Injected { citations, .. } => {
                self.record_rag_audit(store, &citations);
                let augmented =
                    compose_kv_safe_rag_user_turn(user_query, &citations, strict_grounding);
                Ok(RagTurnPlan::Injected {
                    tier,
                    augmented_user_content: augmented,
                    citations,
                    enable_agentic_kb_tools: enable_tools,
                })
            }
            RagSelectionOutcome::ZeroTokenBypass { .. } if enable_tools => {
                Ok(RagTurnPlan::Injected {
                    tier,
                    augmented_user_content: user_query.to_string(),
                    citations: Vec::new(),
                    enable_agentic_kb_tools: true,
                })
            }
            RagSelectionOutcome::ZeroTokenBypass { .. } => Ok(RagTurnPlan::ZeroTokenBypass),
            RagSelectionOutcome::StrictAbstain { .. } => Ok(RagTurnPlan::StrictAbstain),
        }
    }

    fn record_rag_audit(&self, store: &Store, citations: &[RagCitation]) {
        if citations.is_empty() {
            return;
        }
        let mut src_ids: Vec<String> = Vec::new();
        let mut doc_names: Vec<String> = Vec::new();
        for c in citations {
            if !src_ids.contains(&c.source_id) {
                src_ids.push(c.source_id.clone());
            }
            if !doc_names.contains(&c.file_name) {
                doc_names.push(c.file_name.clone());
            }
        }
        self.policy().record_audit(
            Some(store),
            AuditEvent {
                timestamp_ms: current_timestamp_ms(),
                kind: AuditEventKind::RagRetrieved,
                actor_hash: None,
                model_id: None,
                model_sha256: None,
                knowledge_sources: src_ids,
                document_names: doc_names,
                prompt_tokens: None,
                completion_tokens: None,
                duration_ms: None,
                policy_key: None,
                detail: Some(format!("citations={}", citations.len())),
                prompt_content: None,
                response_content: None,
            },
        );
    }
}
