use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use openloka_core::{
    build_fts5_match_expr, compose_kv_safe_rag_user_turn, compose_tier1_full_context_turn,
    compute_rag_token_budget, fuse_rrf_candidates, route_rag_tier, select_grounded_parent_blocks,
    AppError, AuditEvent, AuditEventKind, KnowledgeSourceCompatibility, MirrorId, RagCitation,
    RagEngineStatus, RagProjectSummary, RagRouteTier, RagSelectionOutcome, RerankedChildCandidate,
    ThinkingBudget, DEFAULT_MAX_PARENT_CITATIONS, DEFAULT_RERANK_TOP_K, DEFAULT_STAGE1_LIMIT,
};

use crate::events::EventSink;
use crate::extensions::{
    KnowledgeSource, KnowledgeSourceRegistry, LocalStoreKnowledgeSource, PolicyEngine,
    LOCAL_KNOWLEDGE_SOURCE_ID,
};
use crate::fabric::{ResourceGovernor, WorkloadKind};
use crate::hardware::current_timestamp_ms;
use crate::rag::engine_installer::{
    ensure_rag_engine_installed, get_rag_engine_status, is_rag_engine_installed,
};
use crate::rag::onnx_models::{
    dot_f16_le_bytes, embed_texts_cpu_pcore, is_rag_engine_warm, rerank_pairs_cpu_pcore,
    warm_rag_engine_cpu_pcore,
};
use crate::store::Store;

const COMPOSITE_KEY_SEP: &str = "::";

fn encode_composite_child_key(source_id: &str, child_id: &str) -> String {
    format!("{source_id}{COMPOSITE_KEY_SEP}{child_id}")
}

fn decode_composite_child_key(composite: &str) -> (&str, &str) {
    composite
        .split_once(COMPOSITE_KEY_SEP)
        .unwrap_or((LOCAL_KNOWLEDGE_SOURCE_ID, composite))
}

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

/// Zero-VRAM-Contention Commercial Multi-Source RAG Service (`AuxCpuPcore` 6 P-Cores).
#[derive(Clone)]
pub struct RagService {
    pub(super) governor: ResourceGovernor,
    policy: PolicyEngine,
    kb_registry: Option<Arc<KnowledgeSourceRegistry>>,
}

impl RagService {
    pub fn new(governor: ResourceGovernor) -> Self {
        Self {
            governor,
            policy: PolicyEngine::community(),
            kb_registry: None,
        }
    }

    pub fn with_extensions(
        mut self,
        policy: PolicyEngine,
        kb_registry: Arc<KnowledgeSourceRegistry>,
    ) -> Self {
        self.policy = policy;
        self.kb_registry = Some(kb_registry);
        self
    }

    pub fn policy(&self) -> &PolicyEngine {
        &self.policy
    }

    /// Returns active knowledge sources (personal project store + any entitled shared `.loka-kb` packs).
    pub fn active_sources(&self, store: &Store) -> Vec<Arc<dyn KnowledgeSource>> {
        match &self.kb_registry {
            Some(reg) => reg.active_sources(self.policy.shared_kb_allowed()),
            None => vec![Arc::new(LocalStoreKnowledgeSource::new(store.clone()))],
        }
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
        let mut summary = store.get_rag_project_summary(project_id, is_rag_engine_installed())?;
        let (eff_policy, _) = self.policy.resolve(Some(store));
        if eff_policy.force_rag_strict_grounding {
            summary.strict_grounding = true;
        }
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

    /// Executes two-stage Hybrid (`FTS5 BM25 + SIMD f16 RRF`) -> `Cross-Encoder Reranker` search
    /// across ALL active `KnowledgeSource`s using composite `"<source_id>::<child_id>"` keys.
    pub async fn hybrid_search(
        &self,
        store: &Store,
        params: HybridSearchParams<'_>,
    ) -> Result<RagSelectionOutcome, AppError> {
        let sources = self.active_sources(store);
        let _lease = self
            .governor
            .acquire_aux_cpu_named(WorkloadKind::OnnxAuxCpu, "rag_query", params.sink.clone())
            .await;

        let any_vector_capable = sources.iter().any(|s| s.supports_vector_search());
        let qv_opt = if any_vector_capable && is_rag_engine_installed() {
            let q_owned = params.query.to_string();
            let mut q_vecs =
                tokio::task::spawn_blocking(move || embed_texts_cpu_pcore(&[q_owned]))
                    .await
                    .map_err(|e| AppError::Internal(format!("Query embed join error: {e}")))??;
            q_vecs.pop()
        } else {
            None
        };

        let fts_expr = build_fts5_match_expr(params.query);
        let mut all_vec_hits: Vec<(String, f32)> = Vec::new();
        let mut all_fts_hits: Vec<String> = Vec::new();
        let mut any_candidates_exist = false;

        for src in &sources {
            let sid = src.source_id();
            let desc_opt = src.descriptor(Some(params.project_id))?;
            if let Some(ref desc) = desc_opt {
                if desc.compatibility == KnowledgeSourceCompatibility::UnsupportedSchema
                    || desc.doc_count == 0
                {
                    continue;
                }
            }

            let vector_compatible = src.supports_vector_search()
                && desc_opt.as_ref().is_none_or(|d| {
                    d.compatibility == KnowledgeSourceCompatibility::Compatible
                });

            let mut allowed_for_source: Option<HashSet<String>> = None;
            if vector_compatible {
                let child_blobs = src.load_child_vectors_f16(
                    Some(params.project_id),
                    params.only_tables,
                    params.file_filter,
                )?;
                if !child_blobs.is_empty() {
                    any_candidates_exist = true;
                }
                if params.only_tables || params.file_filter.is_some() {
                    allowed_for_source =
                        Some(child_blobs.iter().map(|(cid, _)| cid.clone()).collect());
                }
                if let Some(ref qv) = qv_opt {
                    let mut src_vec: Vec<(String, f32)> = child_blobs
                        .iter()
                        .map(|(cid, blob)| {
                            (
                                encode_composite_child_key(sid, cid),
                                dot_f16_le_bytes(qv, blob),
                            )
                        })
                        .collect();
                    src_vec.sort_unstable_by(|a, b| {
                        b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal)
                    });
                    src_vec.truncate(DEFAULT_STAGE1_LIMIT);
                    all_vec_hits.extend(src_vec);
                }
            } else {
                // FTS-only fallback mode (e.g. dimension-mismatched shared `.loka-kb`).
                any_candidates_exist = true;
            }

            if let Some(ref expr) = fts_expr {
                let raw_fts = src
                    .query_fts_top(
                        Some(params.project_id),
                        expr,
                        if allowed_for_source.is_some() {
                            DEFAULT_STAGE1_LIMIT * 2
                        } else {
                            DEFAULT_STAGE1_LIMIT
                        },
                    )
                    .unwrap_or_default();
                let filtered = raw_fts
                    .into_iter()
                    .filter(|cid| {
                        allowed_for_source
                            .as_ref()
                            .is_none_or(|set| set.contains(cid))
                    })
                    .take(DEFAULT_STAGE1_LIMIT)
                    .map(|cid| encode_composite_child_key(sid, &cid));
                all_fts_hits.extend(filtered);
            }
        }

        if !any_candidates_exist && all_fts_hits.is_empty() {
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

        all_vec_hits.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
        all_vec_hits.truncate(DEFAULT_STAGE1_LIMIT);

        let fused = fuse_rrf_candidates(&all_vec_hits, &all_fts_hits, DEFAULT_RERANK_TOP_K);
        let ordered_keys: Vec<String> = fused.into_iter().map(|(k, _)| k).collect();

        // Group composite keys by `source_id`, batch-load parent blocks per source, and restore RRF order.
        let mut per_source_ids: HashMap<&str, Vec<String>> = HashMap::new();
        for comp in &ordered_keys {
            let (sid, cid) = decode_composite_child_key(comp);
            per_source_ids
                .entry(sid)
                .or_default()
                .push(cid.to_string());
        }

        let mut loaded_by_composite: HashMap<String, RerankedChildCandidate> =
            HashMap::with_capacity(ordered_keys.len());
        for src in &sources {
            let sid = src.source_id();
            let Some(cids) = per_source_ids.get(sid) else {
                continue;
            };
            let label = src.is_shared().then(|| src.source_label().to_string());
            for mut cand in src.load_child_candidates_with_parents(cids)? {
                let comp = encode_composite_child_key(sid, &cand.child_id);
                cand.source_id = sid.to_string();
                cand.source_label = label.clone();
                loaded_by_composite.insert(comp, cand);
            }
        }

        let mut cands: Vec<RerankedChildCandidate> = ordered_keys
            .iter()
            .filter_map(|k| loaded_by_composite.remove(k))
            .collect();

        if cands.is_empty() {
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

        if is_rag_engine_installed() {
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
        } else {
            // Pure FTS5 fallback ranking when ONNX engine is absent in air-gapped FTS-only mode.
            let total = cands.len().max(1) as f32;
            for (idx, cand) in cands.iter_mut().enumerate() {
                cand.rerank_score = 0.85 - (idx as f32 / total) * 0.35;
            }
        }

        Ok(select_grounded_parent_blocks(
            &cands,
            params.strict_grounding,
            params.token_budget,
            params.max_parents,
        ))
    }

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
        let (eff_policy, _) = self.policy.resolve(Some(store));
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
            s.descriptor(pid_opt)
                .ok()
                .flatten()
                .is_some_and(|d| d.compatibility == KnowledgeSourceCompatibility::FtsOnlyDimensionMismatch)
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
        self.policy.record_audit(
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
