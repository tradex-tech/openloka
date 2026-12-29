use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use openloom_core::{
    ChatMetrics, McpToolCallRecord, McpToolInfo, MessageRole, RagCitation, AGENTIC_RAG_MAX_STEPS,
};
use serde_json::{json, Value};

use crate::chat::execution::{cached_hardware_fingerprint, ChatExecutionContext};
use crate::chat::stream::{round1, PendingToolCall};
use crate::events::EventSink;
use crate::fabric::{
    evaluate_swap_guard, get_perf_profile, make_profile_key, record_perf_sample,
    sample_process_page_faults, PerfRunSample, SwapGuardVerdict,
};
use crate::rag::agentic_tools::{execute_builtin_kb_tool, is_builtin_kb_tool};
use crate::store::Store;

pub(super) fn resolve_localized_abstention_reply(query: &str) -> &'static str {
    let has_cjk = query
        .chars()
        .any(|c| (0x4E00..=0x9FFF).contains(&(c as u32)));
    if has_cjk {
        "【嚴謹知識庫模式】所附專案知識庫文件中未找到與此問題直接相關的依據。為確保企業資料準確性、避免臆測或編造數據，系統已拒絕無依據回答；請補充相關文件，或於知識庫抽屜關閉「嚴謹依據模式」以使用通用模型知識。"
    } else {
        "[Strict Grounding Mode] No supporting evidence for this question was found in the attached project knowledge base documents. To prevent hallucinated figures or clauses, answering without source evidence is disabled. Add relevant documents or turn off Strict Grounding in the Knowledge Base drawer."
    }
}

pub(super) fn emit_strict_abstention_turn(
    store: &Store,
    conversation_id: &str,
    user_content: &str,
    active_model_id: Option<&str>,
    request_id: &str,
    sink: Arc<dyn EventSink>,
) {
    let abstain_text = resolve_localized_abstention_reply(user_content);
    let metrics = ChatMetrics {
        ttft_ms: 1,
        duration_ms: 1,
        prompt_tokens: 0,
        completion_tokens: 0,
        prompt_tokens_per_sec: None,
        tokens_per_sec: 0.0,
        peak_vram_mb: None,
        peak_ram_mb: None,
    };
    let msg_id = store
        .insert_message_full(
            conversation_id,
            MessageRole::Assistant,
            abstain_text,
            None,
            active_model_id,
            Some(&metrics),
            &[],
            &[],
        )
        .map(|m| m.id)
        .unwrap_or_default();
    let req_emit = request_id.to_string();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        sink.emit_json(
            "chat://token",
            json!({
                "requestId": req_emit,
                "deltaContent": abstain_text,
                "deltaThinking": "",
            }),
        );
        sink.emit_json(
            "chat://done",
            json!({
                "requestId": req_emit,
                "messageId": msg_id,
                "metrics": metrics,
                "citations": [],
            }),
        );
    });
}

/// Executes one round of tool calls (built-in `kb_*` Agentic verification tools + external MCP tools).
/// Returns `true` if generation was aborted during tool approval/execution.
pub(super) async fn execute_tool_calls_round(
    ctx: &mut ChatExecutionContext,
    round: usize,
    round_content: &str,
    tool_calls_acc: HashMap<usize, PendingToolCall>,
    kb_tool_rounds_used: &mut usize,
    accumulated_citations: &mut Vec<RagCitation>,
) -> bool {
    let mut ordered: Vec<(usize, PendingToolCall)> = tool_calls_acc.into_iter().collect();
    ordered.sort_by_key(|(idx, _)| *idx);
    let assistant_tool_calls: Vec<Value> = ordered
        .iter()
        .map(|(idx, tc)| {
            let call_id = if tc.id.is_empty() {
                format!("call_{round}_{idx}")
            } else {
                tc.id.clone()
            };
            json!({
                "id": call_id,
                "type": "function",
                "function": {
                    "name": tc.name,
                    "arguments": if tc.arguments.is_empty() { "{}" } else { &tc.arguments },
                }
            })
        })
        .collect();
    ctx.messages.push(json!({
        "role": "assistant",
        "content": if round_content.is_empty() { Value::Null } else { json!(round_content) },
        "tool_calls": assistant_tool_calls,
    }));

    enum PreparedToolCall {
        McpReady {
            call_id: String,
            client: Arc<crate::mcp::client::McpStdioClient>,
            tool: McpToolInfo,
            args_str: String,
            approved: bool,
        },
        Immediate {
            call_id: String,
            record: McpToolCallRecord,
        },
    }

    let mut prepared = Vec::with_capacity(ordered.len());
    let mut used_kb_tool_this_round = false;
    let mut aborted = false;

    for (idx, tc) in ordered {
        if *ctx.abort_rx.borrow() {
            aborted = true;
            break;
        }
        let call_id = if tc.id.is_empty() {
            format!("call_{round}_{idx}")
        } else {
            tc.id
        };
        let args_str = if tc.arguments.trim().is_empty() {
            "{}".to_string()
        } else {
            tc.arguments
        };

        if is_builtin_kb_tool(&tc.name) {
            if *kb_tool_rounds_used >= AGENTIC_RAG_MAX_STEPS {
                prepared.push(PreparedToolCall::Immediate {
                    call_id,
                    record: McpToolCallRecord {
                        server_name: "project-kb".to_string(),
                        tool_name: tc.name,
                        arguments_json: args_str,
                        result_text: "Maximum Agentic KB verification step limit (4) reached; synthesize your final answer from gathered evidence.".to_string(),
                        is_error: false,
                        approved: true,
                    },
                });
                continue;
            }
            if let (Some(ref rag_svc), Some(ref pid)) = (&ctx.rag, &ctx.project_id) {
                used_kb_tool_this_round = true;
                ctx.untrusted_rag_active = true;
                let rec = execute_builtin_kb_tool(
                    rag_svc,
                    &ctx.store,
                    pid,
                    &tc.name,
                    &args_str,
                    accumulated_citations,
                )
                .await;
                prepared.push(PreparedToolCall::Immediate {
                    call_id,
                    record: rec,
                });
                continue;
            }
        }

        let Some(ref mcp_mgr) = ctx.mcp else {
            prepared.push(PreparedToolCall::Immediate {
                call_id,
                record: McpToolCallRecord {
                    server_name: "mcp".to_string(),
                    tool_name: tc.name,
                    arguments_json: args_str,
                    result_text: "Tool unavailable".to_string(),
                    is_error: true,
                    approved: false,
                },
            });
            continue;
        };

        // Security integration (`v0.4.1` + `v0.5`): untrusted RAG documents in context
        // force explicit human approval on external MCP tools to prevent indirect prompt injection.
        let model_forces_approval = ctx
            .active_model_id
            .as_deref()
            .and_then(|mid| ctx.store.get_model(mid).ok())
            .is_some_and(|m| {
                crate::hub::security::SecurityGate::should_force_explicit_mcp_approval(
                    m.trust_tier,
                    m.template_audit_status.as_deref(),
                )
            });
        let force_explicit_mcp = model_forces_approval || ctx.untrusted_rag_active;

        match mcp_mgr
            .request_approval_with_policy(
                &ctx.req_id_task,
                &tc.name,
                &args_str,
                force_explicit_mcp,
                &ctx.sink,
            )
            .await
        {
            Ok((client, tool, approved)) => {
                prepared.push(PreparedToolCall::McpReady {
                    call_id,
                    client,
                    tool,
                    args_str,
                    approved,
                });
            }
            Err(record) => {
                prepared.push(PreparedToolCall::Immediate { call_id, record });
            }
        }
    }

    if used_kb_tool_this_round {
        *kb_tool_rounds_used += 1;
    }
    if aborted {
        return true;
    }

    let mcp_clone = ctx.mcp.clone();
    let results = futures_util::future::join_all(prepared.into_iter().map(|item| {
        let mgr_opt = mcp_clone.clone();
        async move {
            match item {
                PreparedToolCall::McpReady {
                    call_id,
                    client,
                    tool,
                    args_str,
                    approved,
                } => {
                    let mgr = mgr_opt.expect("mcp manager present for McpReady");
                    let record = mgr
                        .execute_approved_call(client, tool, &args_str, approved)
                        .await;
                    (call_id, record)
                }
                PreparedToolCall::Immediate { call_id, record } => (call_id, record),
            }
        }
    }))
    .await;

    for (call_id, record) in results {
        ctx.sink.emit_json(
            "chat://tool-event",
            json!({
                "requestId": ctx.req_id_task,
                "record": record,
            }),
        );
        ctx.messages.push(json!({
            "role": "tool",
            "tool_call_id": call_id,
            "content": record.result_text,
        }));
    }
    false
}

pub(super) async fn record_post_turn_telemetry(
    ctx: &ChatExecutionContext,
    active_pid: Option<u32>,
    start_faults: Option<u64>,
    metrics: &ChatMetrics,
) {
    if metrics.completion_tokens < 8 || metrics.tokens_per_sec <= 0.0 {
        return;
    }
    let Some(ref mid) = ctx.active_model_id else {
        return;
    };
    let end_faults = active_pid.and_then(sample_process_page_faults);
    let hw_fp = cached_hardware_fingerprint().await;
    let (model_arch, quant_label) = ctx
        .store
        .get_model(mid)
        .ok()
        .and_then(|m| m.metadata)
        .map(|meta| (meta.architecture, meta.quant_label))
        .unwrap_or_else(|| ("unknown".to_string(), "UNKNOWN".to_string()));
    let profile_key = make_profile_key(&hw_fp, &ctx.plan_backend_str, &model_arch, &quant_label);
    let baseline_decode = get_perf_profile(&ctx.store, &profile_key)
        .ok()
        .flatten()
        .filter(|p| p.sample_count >= 2)
        .map(|p| p.avg_decode_tps);
    let verdict = evaluate_swap_guard(
        start_faults,
        end_faults,
        metrics.duration_ms,
        metrics.tokens_per_sec,
        baseline_decode,
    );
    let swap_detected = matches!(verdict, SwapGuardVerdict::SwapPressure { .. });
    let sample = PerfRunSample {
        hardware_fp: hw_fp,
        backend_kind: ctx.plan_backend_str.clone(),
        model_arch,
        quant_label,
        ttft_ms: metrics.ttft_ms as f64,
        prefill_tps: metrics.prompt_tokens_per_sec.unwrap_or(0.0),
        decode_tps: metrics.tokens_per_sec,
        swap_fault_detected: swap_detected,
    };
    let _ = record_perf_sample(&ctx.store, &sample);
    if let SwapGuardVerdict::SwapPressure {
        fault_delta,
        faults_per_sec,
        decode_tps,
        baseline_decode_tps,
        advice_code,
    } = verdict
    {
        ctx.sink.emit_json(
            "runtime://perf-warning",
            json!({
                "kind": "swap_pressure",
                "faultDelta": fault_delta,
                "faultsPerSec": round1(faults_per_sec),
                "decodeTps": decode_tps,
                "baselineDecodeTps": baseline_decode_tps,
                "adviceCode": advice_code,
            }),
        );
    }
}
