use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use openloka_core::{
    build_fts5_match_expr, fuse_rrf_candidates, select_grounded_parent_blocks, AppError,
    KnowledgeSourceCompatibility, MirrorId, RagCitation, RagEngineStatus, RagProjectSummary,
    RagRouteTier, RagSelectionOutcome, RerankedChildCandidate, DEFAULT_RERANK_TOP_K,
    DEFAULT_STAGE1_LIMIT,
};

use crate::events::EventSink;
use crate::extensions::{
    KnowledgeSource, KnowledgeSourceRegistry, LocalStoreKnowledgeSource, PolicyEngine,
    LOCAL_KNOWLEDGE_SOURCE_ID,
};
use crate::fabric::{ResourceGovernor, WorkloadKind};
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

pub type CustomRagEmbedder =
    Arc<dyn Fn(&[String]) -> Result<Vec<Vec<f32>>, AppError> + Send + Sync>;

/// Zero-VRAM-Contention Commercial Multi-Source RAG Service (`AuxCpuPcore` 6 P-Cores / `IntelNpuOpenVino`).
#[derive(Clone)]
pub struct RagService {
    pub(super) governor: ResourceGovernor,
    policy: PolicyEngine,
    kb_registry: Option<Arc<KnowledgeSourceRegistry>>,
    pub(super) custom_embedder: Option<CustomRagEmbedder>,
}

impl RagService {
    pub fn new(governor: ResourceGovernor) -> Self {
        Self {
            governor,
            policy: PolicyEngine::community(),
            kb_registry: None,
            custom_embedder: None,
        }
    }

    pub fn with_custom_embedder(mut self, embedder: CustomRagEmbedder) -> Self {
        self.custom_embedder = Some(embedder);
        self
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
                && desc_opt
                    .as_ref()
                    .is_none_or(|d| d.compatibility == KnowledgeSourceCompatibility::Compatible);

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
}
