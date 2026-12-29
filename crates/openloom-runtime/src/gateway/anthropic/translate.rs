use openloom_core::AppError;
use serde_json::{json, Value};

/// Translates an Anthropic `/v1/messages` request JSON (including tools, `tool_use`,
/// and `tool_result` blocks) into an OpenAI `/v1/chat/completions` JSON.
pub fn translate_anthropic_request_to_openai(req: &Value) -> Result<(Value, bool), AppError> {
    let model = req
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("openloom-local")
        .to_string();
    let stream = req.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);

    let mut messages = Vec::new();
    if let Some(sys) = req.get("system") {
        let sys_text = extract_content_text(sys);
        if !sys_text.is_empty() {
            messages.push(json!({ "role": "system", "content": sys_text }));
        }
    }

    if let Some(arr) = req.get("messages").and_then(|v| v.as_array()) {
        for m in arr {
            let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            match m.get("content") {
                Some(Value::Array(blocks)) if role == "assistant" => {
                    let mut texts = Vec::new();
                    let mut tool_calls = Vec::new();
                    for b in blocks {
                        let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                        match btype {
                            "text" => {
                                if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                                    if !t.is_empty() {
                                        texts.push(t);
                                    }
                                }
                            }
                            "tool_use" => {
                                let id = b
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("call_openloom");
                                let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                let input = b.get("input").cloned().unwrap_or_else(|| json!({}));
                                let args_str = serde_json::to_string(&input)
                                    .unwrap_or_else(|_| "{}".to_string());
                                tool_calls.push(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "arguments": args_str,
                                    }
                                }));
                            }
                            _ => {}
                        }
                    }
                    let mut msg = json!({ "role": "assistant" });
                    if texts.is_empty() && !tool_calls.is_empty() {
                        msg["content"] = Value::Null;
                    } else {
                        msg["content"] = json!(texts.join("\n"));
                    }
                    if !tool_calls.is_empty() {
                        msg["tool_calls"] = json!(tool_calls);
                    }
                    messages.push(msg);
                }
                Some(Value::Array(blocks)) if role == "user" => {
                    let mut texts = Vec::new();
                    for b in blocks {
                        let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                        match btype {
                            "tool_result" => {
                                let call_id = b
                                    .get("tool_use_id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let result_text =
                                    b.get("content").map(extract_content_text).unwrap_or_default();
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": result_text,
                                }));
                            }
                            "text" => {
                                if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                                    if !t.is_empty() {
                                        texts.push(t);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if !texts.is_empty() {
                        messages.push(json!({ "role": "user", "content": texts.join("\n") }));
                    }
                }
                Some(content_val) => {
                    let text = extract_content_text(content_val);
                    messages.push(json!({ "role": role, "content": text }));
                }
                None => {
                    messages.push(json!({ "role": role, "content": "" }));
                }
            }
        }
    }

    let mut out = json!({
        "model": model,
        "messages": messages,
        "stream": stream,
    });
    if stream {
        out["stream_options"] = json!({ "include_usage": true });
    }
    if let Some(max_tokens) = req.get("max_tokens").and_then(|v| v.as_u64()) {
        out["max_tokens"] = json!(max_tokens);
    }
    if let Some(temp) = req.get("temperature").and_then(|v| v.as_f64()) {
        out["temperature"] = json!(temp);
    }
    if let Some(top_p) = req.get("top_p").and_then(|v| v.as_f64()) {
        out["top_p"] = json!(top_p);
    }
    if let Some(stop) = req.get("stop_sequences") {
        out["stop"] = stop.clone();
    }

    if let Some(tools) = req.get("tools").and_then(|v| v.as_array()) {
        let translated_tools: Vec<Value> = tools
            .iter()
            .filter_map(|t| {
                let name = t.get("name")?.as_str()?;
                let description = t
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let params = t
                    .get("input_schema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
                Some(json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": description,
                        "parameters": params,
                    }
                }))
            })
            .collect();
        if !translated_tools.is_empty() {
            out["tools"] = json!(translated_tools);
        }
    }

    if let Some(choice) = req.get("tool_choice") {
        let translated_choice = match choice.get("type").and_then(|v| v.as_str()) {
            Some("auto") => Some(json!("auto")),
            Some("any") => Some(json!("required")),
            Some("tool") => choice.get("name").and_then(|n| n.as_str()).map(|n| {
                json!({
                    "type": "function",
                    "function": { "name": n }
                })
            }),
            _ => None,
        };
        if let Some(tc) = translated_choice {
            out["tool_choice"] = tc;
        }
    }

    Ok((out, stream))
}

/// Translates a non-streaming OpenAI chat completion response into Anthropic Messages format.
pub fn translate_openai_response_to_anthropic(resp: &Value, requested_model: &str) -> Value {
    let id = resp
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("msg_openloom");
    let msg = resp.pointer("/choices/0/message");
    let mut content_blocks = Vec::new();

    if let Some(reasoning) = msg
        .and_then(|m| m.get("reasoning_content"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        content_blocks.push(json!({ "type": "thinking", "thinking": reasoning }));
    }

    if let Some(text) = msg
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        content_blocks.push(json!({ "type": "text", "text": text }));
    }

    if let Some(tool_calls) = msg
        .and_then(|m| m.get("tool_calls"))
        .and_then(|v| v.as_array())
    {
        for tc in tool_calls {
            let tc_id = tc
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("call_openloom");
            let name = tc
                .pointer("/function/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args_raw = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");
            let input: Value = serde_json::from_str(args_raw).unwrap_or_else(|_| json!({}));
            content_blocks.push(json!({
                "type": "tool_use",
                "id": tc_id,
                "name": name,
                "input": input,
            }));
        }
    }

    if content_blocks.is_empty() {
        content_blocks.push(json!({ "type": "text", "text": "" }));
    }

    let finish = resp
        .pointer("/choices/0/finish_reason")
        .and_then(|v| v.as_str())
        .unwrap_or("stop");
    let stop_reason = map_finish_reason(finish);

    let input_tokens = resp
        .pointer("/usage/prompt_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let output_tokens = resp
        .pointer("/usage/completion_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    json!({
        "id": id,
        "type": "message",
        "role": "assistant",
        "model": requested_model,
        "content": content_blocks,
        "stop_reason": stop_reason,
        "stop_sequence": null,
        "usage": {
            "input_tokens": input_tokens,
            "output_tokens": output_tokens,
        }
    })
}

pub(crate) fn map_finish_reason(finish: &str) -> &'static str {
    match finish {
        "length" => "max_tokens",
        "tool_calls" | "function_call" => "tool_use",
        "stop" => "end_turn",
        _ => "end_turn",
    }
}

fn extract_content_text(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    if let Some(blocks) = val.as_array() {
        return blocks
            .iter()
            .filter_map(|b| {
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    b.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}
