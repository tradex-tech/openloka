use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use openloka_core::{
    build_fts5_match_expr, compose_kv_safe_rag_user_turn, compose_tier1_full_context_turn,
    compute_rag_token_budget, fuse_rrf_candidates, route_rag_tier, select_grounded_parent_blocks,
    AppError, MirrorId, RagCitation, RagEngineStatus, RagProjectSummary, RagRouteTier,
    RagSelectionOutcome, ThinkingBudget, DEFAULT_MAX_PARENT_CITATIONS, DEFAULT_RERANK_TOP_K,
    DEFAULT_STAGE1_LIMIT,
};

use crate::events::EventSink;
use crate::fabric::{ResourceGovernor, WorkloadKind};
use crate::rag::engine_installer::{
    ensure_rag_engine_installed, get_rag_engine_status, is_rag_engine_installed,
};
use crate::rag::onnx_models::{
    dot_f16_le_bytes, embed_texts_cpu_pcore, is_rag_engine_warm, rerank_pairs_cpu_pcore,
    warm_rag_engine_cpu_pcore,
};
use crate::store::Store;

pub struct HybridSearchParams<'a> {
    pub project_id: &'a str,
    pub query: &'a str,
    pub only_tables: bool,
    pub file_filter: Option<&'a str>,
    pub token_budget: u32,
    pub max_parents: usize,
    pub strict_grounding: bool,
    pub sink: Option<Arc<dyn EventSink>>,
}

#[derive(Debug, Clone)]
pub enum RagTurnPlan {
    NoKnowledgeBase,
    ZeroTokenBypass,
    StrictAbstain,
    Injected {
        tier: RagRouteTier,
        augmented_user_content: String,
        citations: Vec<RagCitation>,
        enable_agentic_kb_tools: bool,
    },
}

/// Zero-VRAM-Contention Commercial RAG Service (`AuxCpuPcore` 6 P-Cores).
#[derive(Clone)]
pub struct RagService {
    pub(super) governor: ResourceGovernor,
}

impl RagService {
    pub fn new(governor: ResourceGovernor) -> Self {
        Self { governor }
    }

    pub fn engine_status(&self) -> RagEngineStatus {
        get_rag_engine_status()
    }

    pub async fn install_engine(
        &self,
        mirror: MirrorId,
        hf_token: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<RagEngineStatus, AppError> {
        let _lease = self
            .governor
            .acquire_aux_cpu(WorkloadKind::OnnxAuxCpu)
            .await;
        ensure_rag_engine_installed(mirror, hf_token, &sink).await?;
        let _ = tokio::task::spawn_blocking(warm_rag_engine_cpu_pcore).await;
        Ok(get_rag_engine_status())
    }

    pub fn project_summary(
        &self,
        store: &Store,
        project_id: &str,
    ) -> Result<RagProjectSummary, AppError> {
        let summary = store.get_rag_project_summary(project_id, is_rag_engine_installed())?;
        if summary.ready_document_count > 0 && summary.engine_installed && !is_rag_engine_warm() {
            let gov = self.governor.clone();
            tokio::spawn(async move {
                let _lease = gov.acquire_aux_cpu(WorkloadKind::OnnxAuxCpu).await;
                let _ = tokio::task::spawn_blocking(warm_rag_engine_cpu_pcore).await;
            });
        }
        Ok(summary)
    }

    /// Computes embeddings on `AuxCpuPcore` without evicting any resident GPU LLM or `sd-server`.
    pub async fn embed_texts(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, AppError> {
        let _lease = self
            .governor
            .acquire_aux_cpu(WorkloadKind::OnnxAuxCpu)
            .await;
        tokio::task::spawn_blocking(move || embed_texts_cpu_pcore(&texts))
            .await
            .map_err(|e| AppError::Internal(format!("RAG embed worker join error: {e}")))?
    }

    /// Executes two-stage Hybrid (`FTS5 BM25 + SIMD f16 RRF`) -> `Cross-Encoder Reranker` search.
    pub async fn hybrid_search(
        &self,
        store: &Store,
        params: HybridSearchParams<'_>,
    ) -> Result<RagSelectionOutcome, AppError> {
        let _lease = self
            .governor
            .acquire_aux_cpu_named(WorkloadKind::OnnxAuxCpu, "rag_query", params.sink.clone())
            .await;
        let q_owned = params.query.to_string();
        let mut q_vecs = tokio::task::spawn_blocking(move || embed_texts_cpu_pcore(&[q_owned]))
            .await
            .map_err(|e| AppError::Internal(format!("Query embed join error: {e}")))??;
        let Some(qv) = q_vecs.pop() else {
            return Ok(RagSelectionOutcome::ZeroTokenBypass {
                max_rerank_score: 0.0,
            });
        };

        let child_blobs = store.load_project_child_vectors_f16(
            params.project_id,
            params.only_tables,
            params.file_filter,
        )?;
        if child_blobs.is_empty() {
            return Ok(if params.strict_grounding {
                RagSelectionOutcome::StrictAbstain {
                    max_rerank_score: 0.0,
                }
            } else {
                RagSelectionOutcome::ZeroTokenBypass {
                    max_rerank_score: 0.0,
                }
            });
        }

        let mut vec_hits: Vec<(String, f32)> = child_blobs
            .iter()
            .map(|(cid, blob)| (cid.clone(), dot_f16_le_bytes(&qv, blob)))
            .collect();
        vec_hits.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        vec_hits.truncate(DEFAULT_STAGE1_LIMIT);

        let fts_hits = if !params.only_tables && params.file_filter.is_none() {
            match build_fts5_match_expr(params.query) {
                Some(expr) => store
                    .query_project_fts_top(params.project_id, &expr, DEFAULT_STAGE1_LIMIT)
                    .unwrap_or_default(),
                None => Vec::new(),
            }
        } else {
            let allowed: HashSet<&str> = child_blobs.iter().map(|(id, _)| id.as_str()).collect();
            match build_fts5_match_expr(params.query) {
                Some(expr) => store
                    .query_project_fts_top(params.project_id, &expr, DEFAULT_STAGE1_LIMIT * 2)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|id| allowed.contains(id.as_str()))
                    .take(DEFAULT_STAGE1_LIMIT)
                    .collect(),
                None => Vec::new(),
            }
        };

        let fused = fuse_rrf_candidates(&vec_hits, &fts_hits, DEFAULT_RERANK_TOP_K);
        let candidate_ids: Vec<String> = fused.into_iter().map(|(id, _)| id).collect();
        let mut cands = store.load_child_candidates_with_parents(&candidate_ids)?;
        if cands.is_empty() {
            return Ok(RagSelectionOutcome::ZeroTokenBypass {
                max_rerank_score: 0.0,
            });
        }

        let docs_for_rerank: Vec<String> = cands
            .iter()
            .map(|c| {
                format!(
                    "[File: {} | {} | {}]\n{}",
                    c.file_name, c.section_path, c.locator_label, c.child_excerpt
                )
            })
            .collect();
        let q_for_rerank = params.query.to_string();
        let probs = tokio::task::spawn_blocking(move || {
            rerank_pairs_cpu_pcore(&q_for_rerank, &docs_for_rerank)
        })
        .await
        .map_err(|e| AppError::Internal(format!("Rerank join error: {e}")))??;

        for (cand, prob) in cands.iter_mut().zip(probs) {
            cand.rerank_score = prob;
        }

        Ok(select_grounded_parent_blocks(
            &cands,
            params.strict_grounding,
            params.token_budget,
            params.max_parents,
        ))
    }

    /// Prepares a Chat user turn across Tier 1 (`FullContextKv`), Tier 2 (`HybridRerank`),
    /// and Tier 3 (`AgenticTools`), preserving `messages[0]` (`system`) and history 100% intact.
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

    /// Variant of `prepare_chat_turn` emitting `runtime://lanes-changed` telemetry via `sink`.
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
        let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) else {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        };
        let summary = self.project_summary(store, pid)?;
        if summary.ready_document_count == 0 {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        }

        let tier = route_rag_tier(
            summary.total_estimated_tokens,
            summary.ready_document_count,
            user_query,
            thinking_budget,
        );
        let token_budget = compute_rag_token_budget(tier, context_length, avg_prefill_tps);

        if tier == RagRouteTier::FullContextKv {
            let citations = store.load_all_project_parents(pid)?;
            let augmented =
                compose_tier1_full_context_turn(user_query, &citations, summary.strict_grounding);
            return Ok(RagTurnPlan::Injected {
                tier,
                augmented_user_content: augmented,
                citations,
                enable_agentic_kb_tools: false,
            });
        }

        if !summary.engine_installed {
            return Ok(RagTurnPlan::NoKnowledgeBase);
        }

        let enable_tools = tier == RagRouteTier::AgenticTools;
        let outcome = self
            .hybrid_search(
                store,
                HybridSearchParams {
                    project_id: pid,
                    query: user_query,
                    only_tables: false,
                    file_filter: None,
                    token_budget,
                    max_parents: DEFAULT_MAX_PARENT_CITATIONS,
                    strict_grounding: summary.strict_grounding && !enable_tools,
                    sink,
                },
            )
            .await?;

        match outcome {
            RagSelectionOutcome::Injected { citations, .. } => {
                let augmented =
                    compose_kv_safe_rag_user_turn(user_query, &citations, summary.strict_grounding);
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
}
