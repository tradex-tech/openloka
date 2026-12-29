mod benchmark;
mod execution;
pub(crate) mod payload;
pub(crate) mod stream;
#[cfg(test)]
mod tests;
mod tool_round;

pub use stream::ThinkStreamParser;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use openloka_core::profiles::{
    match_model_profile, resolve_thinking_directive, strip_history_thinking,
};
use openloka_core::{
    AppError, ChatImageAttachment, MessageRole, SamplingOverrides, ThinkingBudget,
};
use serde_json::{json, Value};
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::fabric::{compute_prefix_hash, get_perf_profile, make_profile_key};
use crate::mcp::McpManager;
use crate::rag::agentic_tools::builtin_kb_openai_tools;
use crate::rag::{RagService, RagTurnPlan};
use crate::store::Store;

use execution::{cached_hardware_fingerprint, run_chat_stream_task, ChatExecutionContext};
use tool_round::emit_strict_abstention_turn;
use payload::{
    apply_sampling_overrides, build_openai_message_content, build_openai_tools_payload,
    make_auto_title, validate_chat_images,
};

pub(super) const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub struct ChatService {
    aborts: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    prewarm_abort: Arc<Mutex<Option<watch::Sender<bool>>>>,
    last_kv_conv: Arc<Mutex<Option<(String, String)>>>,
    http_client: reqwest::Client,
}

impl Default for ChatService {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatService {
    pub fn new() -> Self {
        let http_client = reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            aborts: Arc::new(Mutex::new(HashMap::new())),
            prewarm_abort: Arc::new(Mutex::new(None)),
            last_kv_conv: Arc::new(Mutex::new(None)),
            http_client,
        }
    }

    pub async fn cancel_prewarm(&self) {
        if let Some(tx) = self.prewarm_abort.lock().await.take() {
            let _ = tx.send(true);
        }
    }

    /// Best-effort background VLM image-prefix warmup while the user is still typing.
    pub async fn prewarm_images(
        &self,
        runtime: RuntimeController,
        images: Vec<ChatImageAttachment>,
    ) -> Result<bool, AppError> {
        if images.is_empty() || !runtime.is_running().await || runtime.in_flight_count() > 0 {
            return Ok(false);
        }
        let status = runtime.get_status().await;
        if !status.supports_vision {
            return Ok(false);
        }
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Ok(false);
        };
        validate_chat_images(&images)?;

        self.cancel_prewarm().await;
        let (abort_tx, mut abort_rx) = watch::channel(false);
        *self.prewarm_abort.lock().await = Some(abort_tx);

        let model_name = status
            .active_model_name
            .unwrap_or_else(|| "openloka-local".to_string());
        let content = build_openai_message_content("", &images, true);
        let payload = json!({
            "model": model_name,
            "messages": [{ "role": "user", "content": content }],
            "max_tokens": 1,
            "temperature": 0.0,
            "stream": false,
        });
        let client = self.http_client.clone();
        tokio::spawn(async move {
            let req = client
                .post(format!("{base_url}/v1/chat/completions"))
                .json(&payload)
                .send();
            tokio::select! {
                _ = abort_rx.changed() => {}
                res = req => {
                    if let Err(err) = res {
                        tracing::debug!(error = %err, "VLM paste-time prewarm skipped");
                    }
                }
            }
        });
        Ok(true)
    }

    pub async fn abort_generation(&self, request_id: &str) -> Result<(), AppError> {
        if let Some(tx) = self.aborts.lock().await.get(request_id) {
            let _ = tx.send(true);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_chat_message(
        &self,
        store: Store,
        runtime: RuntimeController,
        conversation_id: String,
        user_content: String,
        sampling_overrides: Option<SamplingOverrides>,
        images: Option<Vec<ChatImageAttachment>>,
        mcp: Option<Arc<McpManager>>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        self.send_chat_message_with_rag(
            store,
            runtime,
            conversation_id,
            user_content,
            sampling_overrides,
            images,
            mcp,
            None,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_chat_message_with_rag(
        &self,
        store: Store,
        runtime: RuntimeController,
        conversation_id: String,
        user_content: String,
        sampling_overrides: Option<SamplingOverrides>,
        images: Option<Vec<ChatImageAttachment>>,
        mcp: Option<Arc<McpManager>>,
        rag: Option<RagService>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        let conv = store.get_conversation(&conversation_id)?;
        self.cancel_prewarm().await;
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Err(AppError::ModelNotLoaded(
                "Start a model before sending chat messages".to_string(),
            ));
        };

        let clean_images = images.unwrap_or_default();
        if !clean_images.is_empty() {
            validate_chat_images(&clean_images)?;
        }

        let status = runtime.get_status().await;
        let supports_vision = status.supports_vision;
        let active_model_id = status.active_model_id.clone();
        let active_model_name = status
            .active_model_name
            .clone()
            .unwrap_or_else(|| "openloka-local".to_string());
        let base_profile = status
            .active_profile
            .unwrap_or_else(|| match_model_profile("", &active_model_name));
        let profile = apply_sampling_overrides(&base_profile, sampling_overrides.as_ref());

        if conv.title == "New Chat" && !user_content.trim().is_empty() {
            let auto_title = make_auto_title(&user_content);
            if !auto_title.is_empty() {
                let _ = store.update_conversation(&conversation_id, Some(&auto_title), None);
            }
        }

        store.insert_message_with_attachments(
            &conversation_id,
            MessageRole::User,
            &user_content,
            None,
            active_model_id.as_deref(),
            None,
            &clean_images,
        )?;

        let thinking_budget = sampling_overrides
            .as_ref()
            .and_then(|o| o.thinking_budget)
            .unwrap_or(ThinkingBudget::Auto);
        let context_length = status
            .plan
            .as_ref()
            .map(|p| p.context_length)
            .unwrap_or(8192);
        let plan_backend_str = status
            .plan
            .as_ref()
            .map(|p| p.backend.as_str().to_string())
            .unwrap_or_else(|| "unknown".to_string());

        let avg_prefill_tps = if let Some(ref mid) = active_model_id {
            let hw_fp = cached_hardware_fingerprint().await;
            let (arch, quant) = store
                .get_model(mid)
                .ok()
                .and_then(|m| m.metadata)
                .map(|m| (m.architecture, m.quant_label))
                .unwrap_or_else(|| ("unknown".to_string(), "UNKNOWN".to_string()));
            let pkey = make_profile_key(&hw_fp, &plan_backend_str, &arch, &quant);
            get_perf_profile(&store, &pkey)
                .ok()
                .flatten()
                .map(|p| p.avg_prefill_tps)
                .filter(|&tps| tps > 1.0)
        } else {
            None
        };

        // 3-Tier Commercial Project Knowledge Base resolution (`AuxCpuPcore`, 0 GPU eviction).
        let rag_plan = if let Some(ref rag_svc) = rag {
            rag_svc
                .prepare_chat_turn_with_sink(
                    &store,
                    conv.project_id.as_deref(),
                    &user_content,
                    thinking_budget,
                    context_length,
                    avg_prefill_tps,
                    Some(Arc::clone(&sink)),
                )
                .await
                .unwrap_or(RagTurnPlan::NoKnowledgeBase)
        } else {
            RagTurnPlan::NoKnowledgeBase
        };

        let request_id = Uuid::new_v4().to_string();

        // Commercial Strict Grounding Abstention Gate: refuse to hallucinate when reranker confidence
        // falls below `STRICT_ABSTENTION_THRESHOLD (0.35)`.
        if matches!(rag_plan, RagTurnPlan::StrictAbstain) {
            emit_strict_abstention_turn(
                &store,
                &conversation_id,
                &user_content,
                active_model_id.as_deref(),
                &request_id,
                sink,
            );
            return Ok(request_id);
        }

        let (augmented_last_user, initial_citations, untrusted_rag_active, agentic_kb_enabled) =
            match rag_plan {
                RagTurnPlan::Injected {
                    augmented_user_content,
                    citations,
                    enable_agentic_kb_tools,
                    ..
                } => (
                    Some(augmented_user_content),
                    citations,
                    true,
                    enable_agentic_kb_tools,
                ),
                _ => (None, Vec::new(), false, false),
            };

        let history = store.get_messages(&conversation_id)?;
        let mut messages = Vec::new();
        let effective_system_prompt: Option<String> = conv
            .system_prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                conv.project_id
                    .as_deref()
                    .and_then(|pid| store.get_project(pid).ok())
                    .and_then(|p| p.system_prompt)
                    .filter(|s| !s.trim().is_empty())
            });
        if let Some(sys) = effective_system_prompt.as_deref() {
            messages.push(json!({ "role": "system", "content": sys }));
        }
        let last_idx = history.len().saturating_sub(1);
        for (idx, msg) in history.iter().enumerate() {
            let content = if idx == last_idx && msg.role == MessageRole::User {
                augmented_last_user
                    .clone()
                    .unwrap_or_else(|| msg.content.clone())
            } else if msg.role == MessageRole::Assistant && profile.strip_history_thinking {
                strip_history_thinking(&msg.content)
            } else {
                msg.content.clone()
            };
            let formatted = if msg.role == MessageRole::User {
                build_openai_message_content(&content, &msg.attachments, supports_vision)
            } else {
                json!(content)
            };
            messages.push(json!({
                "role": msg.role.as_str(),
                "content": formatted,
            }));
        }

        let mut all_openai_tools: Vec<Value> = Vec::new();
        if agentic_kb_enabled {
            all_openai_tools.extend(builtin_kb_openai_tools());
        }
        if let Some(ref mgr) = mcp {
            let mcp_tools = mgr.list_all_tools().await;
            if !mcp_tools.is_empty() {
                all_openai_tools.extend(build_openai_tools_payload(&mcp_tools));
            }
        }
        let openai_tools = (!all_openai_tools.is_empty()).then_some(all_openai_tools);

        let has_slot_save_path = status
            .plan
            .as_ref()
            .and_then(|p| p.slot_save_path.as_deref())
            .is_some_and(|s| !s.trim().is_empty());
        let thinking_directive = resolve_thinking_directive(
            thinking_budget,
            &user_content,
            history.len(),
            openai_tools.is_some(),
        );
        let tools_canonical_json = openai_tools
            .as_ref()
            .and_then(|t| serde_json::to_string(t).ok());
        let prefix_hash = compute_prefix_hash(
            effective_system_prompt.as_deref(),
            tools_canonical_json.as_deref(),
        );
        let max_tokens_opt = sampling_overrides
            .as_ref()
            .and_then(|o| o.max_tokens)
            .filter(|&n| n > 0);

        let (abort_tx, abort_rx) = watch::channel(false);
        self.aborts
            .lock()
            .await
            .insert(request_id.clone(), abort_tx);

        let exec_ctx = ChatExecutionContext {
            store,
            runtime,
            client: self.http_client.clone(),
            base_url,
            conversation_id,
            project_id: conv.project_id,
            req_id_task: request_id.clone(),
            active_model_id,
            active_model_name,
            profile,
            messages,
            openai_tools,
            max_tokens_opt,
            thinking_directive,
            has_slot_save_path,
            prefix_hash,
            plan_backend_str,
            mcp,
            rag,
            initial_citations,
            untrusted_rag_active,
            agentic_kb_enabled,
            aborts_map: Arc::clone(&self.aborts),
            last_kv_conv: Arc::clone(&self.last_kv_conv),
            abort_rx,
            sink,
        };
        tokio::spawn(run_chat_stream_task(exec_ctx));

        Ok(request_id)
    }
}
