use openloka_core::{
    McpToolCallRecord, RagCitation, RagDocumentStatus, RagSelectionOutcome,
};
use serde_json::{json, Value};

use crate::rag::service::{HybridSearchParams, RagService};
use crate::store::Store;

pub const KB_TOOL_LIST_DOCUMENTS: &str = "kb_list_documents";
pub const KB_TOOL_SEARCH: &str = "kb_search";
pub const KB_TOOL_READ_SECTION: &str = "kb_read_section";
pub const KB_TOOL_QUERY_TABLE: &str = "kb_query_table";

pub fn is_builtin_kb_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        KB_TOOL_LIST_DOCUMENTS | KB_TOOL_SEARCH | KB_TOOL_READ_SECTION | KB_TOOL_QUERY_TABLE
    )
}

/// Returns OpenAI function-calling tool schemas for Tier-3 Agentic multi-hop KB verification
/// (zero external process overhead; capped at `AGENTIC_RAG_MAX_STEPS = 4` by `ChatService`).
pub fn builtin_kb_openai_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": KB_TOOL_LIST_DOCUMENTS,
                "description": "List all indexed documents in the current project's offline knowledge base, including document names, types, token counts, and section/sheet outlines.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": KB_TOOL_SEARCH,
                "description": "Run hybrid BM25 + semantic vector + cross-encoder reranked search over the project knowledge base, optionally scoped to a specific document filename substring.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Targeted sub-query or clause/identifier to search for."
                        },
                        "file_filter": {
                            "type": "string",
                            "description": "Optional filename or sheet substring to scope search to a single document (e.g. '2025' or '2026')."
                        }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": KB_TOOL_READ_SECTION,
                "description": "Read full parent blocks from a specific project document by filename and optional section heading, page number (e.g. 'p.14'), or block index.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "file_name": {
                            "type": "string",
                            "description": "Exact or partial document filename."
                        },
                        "locator": {
                            "type": "string",
                            "description": "Optional section heading, sheet name, page ('p.14'), or line range substring."
                        }
                    },
                    "required": ["file_name"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": KB_TOOL_QUERY_TABLE,
                "description": "Search specifically across header-preserving structured tables (Excel worksheets, PDF tables, Word/Markdown tables) in the project knowledge base.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Row/column metric query (e.g. 'East China 2026-Q3 gross margin')."
                        },
                        "sheet_or_file": {
                            "type": "string",
                            "description": "Optional worksheet or filename filter."
                        }
                    },
                    "required": ["query"]
                }
            }
        }),
    ]
}

/// Executes a built-in Tier-3 Agentic KB tool call in-process (`AuxCpuPcore`) and appends any
/// newly retrieved Parent Blocks into `accumulated_citations` for clickable UI citation chips.
pub async fn execute_builtin_kb_tool(
    rag: &RagService,
    store: &Store,
    project_id: &str,
    tool_name: &str,
    args_json: &str,
    accumulated_citations: &mut Vec<RagCitation>,
) -> McpToolCallRecord {
    let parsed: Value = serde_json::from_str(args_json).unwrap_or_else(|_| json!({}));

    let res: Result<String, String> = match tool_name {
        KB_TOOL_LIST_DOCUMENTS => exec_list_documents(rag, store, project_id),
        KB_TOOL_SEARCH => {
            let q = parsed
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let flt = parsed
                .get("file_filter")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if q.is_empty() {
                Err("Missing required string parameter 'query'".to_string())
            } else {
                match rag
                    .hybrid_search(
                        store,
                        HybridSearchParams {
                            project_id,
                            query: q,
                            only_tables: false,
                            file_filter: flt,
                            token_budget: 2_800,
                            max_parents: 4,
                            strict_grounding: false,
                            sink: None,
                        },
                    )
                    .await
                {
                    Ok(outcome) => Ok(format_search_outcome(outcome, accumulated_citations)),
                    Err(e) => Err(e.to_string()),
                }
            }
        }
        KB_TOOL_QUERY_TABLE => {
            let q = parsed
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let flt = parsed
                .get("sheet_or_file")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if q.is_empty() {
                Err("Missing required string parameter 'query'".to_string())
            } else {
                match rag
                    .hybrid_search(
                        store,
                        HybridSearchParams {
                            project_id,
                            query: q,
                            only_tables: true,
                            file_filter: flt,
                            token_budget: 2_800,
                            max_parents: 4,
                            strict_grounding: false,
                            sink: None,
                        },
                    )
                    .await
                {
                    Ok(outcome) => Ok(format_search_outcome(outcome, accumulated_citations)),
                    Err(e) => Err(e.to_string()),
                }
            }
        }
        KB_TOOL_READ_SECTION => {
            let fname = parsed
                .get("file_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let loc = parsed
                .get("locator")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            exec_read_section(rag, store, project_id, fname, loc, accumulated_citations)
        }
        other => Err(format!("Unknown knowledge base tool '{other}'")),
    };

    match res {
        Ok(text) => McpToolCallRecord {
            server_name: "project-kb".to_string(),
            tool_name: tool_name.to_string(),
            arguments_json: args_json.to_string(),
            result_text: text,
            is_error: false,
            approved: true,
        },
        Err(err_msg) => McpToolCallRecord {
            server_name: "project-kb".to_string(),
            tool_name: tool_name.to_string(),
            arguments_json: args_json.to_string(),
            result_text: err_msg,
            is_error: true,
            approved: true,
        },
    }
}

fn exec_list_documents(
    rag: &RagService,
    store: &Store,
    project_id: &str,
) -> Result<String, String> {
    let sources = rag.active_sources(store);
    let pid_opt = (!project_id.trim().is_empty()).then_some(project_id);
    let mut entries = Vec::new();
    for src in sources {
        let label = src.source_label().to_string();
        let sid = src.source_id().to_string();
        let docs = src
            .list_documents(pid_opt)
            .map_err(|e| e.to_string())?;
        for d in docs
            .into_iter()
            .filter(|d| d.status == RagDocumentStatus::Ready)
        {
            entries.push(format!(
                "- {} [source={} ({}), kind={}, blocks={}, est_tokens={}]",
                d.file_name,
                sid,
                label,
                d.doc_kind.as_str(),
                d.parent_count,
                d.estimated_tokens
            ));
        }
    }
    if entries.is_empty() {
        return Ok("No indexed documents in this project.".to_string());
    }
    let mut lines = Vec::with_capacity(entries.len() + 1);
    lines.push(format!("Indexed Knowledge Base Documents ({}):", entries.len()));
    lines.extend(entries);
    Ok(lines.join("\n"))
}

fn exec_read_section(
    rag: &RagService,
    store: &Store,
    project_id: &str,
    file_name: &str,
    locator: Option<&str>,
    accumulated: &mut Vec<RagCitation>,
) -> Result<String, String> {
    if file_name.is_empty() {
        return Err("Missing required parameter 'file_name'".to_string());
    }
    let pid_opt = (!project_id.trim().is_empty()).then_some(project_id);
    let mut all = Vec::new();
    for src in rag.active_sources(store) {
        let sid = src.source_id().to_string();
        let label = src.is_shared().then(|| src.source_label().to_string());
        for mut c in src.load_all_parents(pid_opt).map_err(|e| e.to_string())? {
            c.source_id = sid.clone();
            c.source_label = label.clone();
            all.push(c);
        }
    }
    let fname_lower = file_name.to_ascii_lowercase();
    let loc_lower = locator.map(|s| s.to_ascii_lowercase());

    let matched: Vec<RagCitation> = all
        .into_iter()
        .filter(|c| c.file_name.to_ascii_lowercase().contains(&fname_lower))
        .filter(|c| match loc_lower {
            Some(ref l) => {
                c.section_path.to_ascii_lowercase().contains(l)
                    || c.locator_label.to_ascii_lowercase().contains(l)
            }
            None => true,
        })
        .take(3)
        .collect();

    if matched.is_empty() {
        return Ok(format!(
            "No matching section found for file_name='{file_name}' locator='{:?}'.",
            locator
        ));
    }

    Ok(merge_and_format_citations(matched, accumulated))
}

fn format_search_outcome(
    outcome: RagSelectionOutcome,
    accumulated: &mut Vec<RagCitation>,
) -> String {
    match outcome {
        RagSelectionOutcome::Injected { citations, .. } => {
            merge_and_format_citations(citations, accumulated)
        }
        _ => "No relevant supporting passages found for this sub-query.".to_string(),
    }
}

fn merge_and_format_citations(
    fresh: Vec<RagCitation>,
    accumulated: &mut Vec<RagCitation>,
) -> String {
    let mut out = String::from("<kb_results untrusted=\"true\">\n");
    for mut c in fresh {
        let idx = if let Some(existing) = accumulated
            .iter()
            .find(|e| e.source_id == c.source_id && e.parent_block_id == c.parent_block_id)
        {
            existing.citation_index
        } else {
            let next_idx = (accumulated.len() + 1) as u32;
            c.citation_index = next_idx;
            accumulated.push(c.clone());
            next_idx
        };
        out.push_str(&format!(
            "<source id=\"S{idx}\" file=\"{}\" location=\"{} · {}\">\n{}\n</source>\n",
            c.file_name,
            c.section_path,
            c.locator_label,
            c.parent_content.trim()
        ));
    }
    out.push_str("</kb_results>");
    out
}
