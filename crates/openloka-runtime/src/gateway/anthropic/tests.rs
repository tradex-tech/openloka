use serde_json::json;

use crate::gateway::anthropic::{
    translate_anthropic_request_to_openai, translate_openai_response_to_anthropic,
};

#[test]
fn translates_request_and_non_streaming_response() {
    let req = json!({
        "model": "qwen3-8b",
        "system": "Be concise.",
        "max_tokens": 256,
        "temperature": 0.6,
        "stream": false,
        "messages": [
            { "role": "user", "content": [{ "type": "text", "text": "Hello" }] }
        ]
    });
    let (openai_req, is_stream) = translate_anthropic_request_to_openai(&req).unwrap();
    assert!(!is_stream);
    assert_eq!(openai_req["messages"][0]["role"], "system");
    assert_eq!(openai_req["messages"][0]["content"], "Be concise.");
    assert_eq!(openai_req["messages"][1]["content"], "Hello");
    assert_eq!(openai_req["max_tokens"], 256);

    let openai_resp = json!({
        "id": "chatcmpl-1",
        "choices": [{ "message": { "content": "Hi!" }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 4 }
    });
    let anth = translate_openai_response_to_anthropic(&openai_resp, "qwen3-8b");
    assert_eq!(anth["type"], "message");
    assert_eq!(anth["content"][0]["text"], "Hi!");
    assert_eq!(anth["stop_reason"], "end_turn");
    assert_eq!(anth["usage"]["input_tokens"], 10);
    assert_eq!(anth["usage"]["output_tokens"], 4);
}

#[test]
fn translates_tools_tool_use_and_tool_result_roundtrip() {
    let req = json!({
        "model": "qwen3-coder",
        "max_tokens": 512,
        "tools": [
            {
                "name": "read_file",
                "description": "Read a file from disk",
                "input_schema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        ],
        "tool_choice": { "type": "tool", "name": "read_file" },
        "messages": [
            { "role": "user", "content": "Read main.rs" },
            {
                "role": "assistant",
                "content": [
                    { "type": "text", "text": "Reading it." },
                    { "type": "tool_use", "id": "call_1", "name": "read_file", "input": { "path": "src/main.rs" } }
                ]
            },
            {
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "call_1", "content": "fn main() {}" },
                    { "type": "text", "text": "Summarize it." }
                ]
            }
        ]
    });

    let (openai_req, _) = translate_anthropic_request_to_openai(&req).unwrap();
    assert_eq!(openai_req["tools"][0]["type"], "function");
    assert_eq!(openai_req["tools"][0]["function"]["name"], "read_file");
    assert_eq!(openai_req["tool_choice"]["function"]["name"], "read_file");
    assert_eq!(openai_req["messages"][1]["tool_calls"][0]["id"], "call_1");
    assert_eq!(openai_req["messages"][2]["role"], "tool");
    assert_eq!(openai_req["messages"][2]["tool_call_id"], "call_1");
    assert_eq!(openai_req["messages"][2]["content"], "fn main() {}");
    assert_eq!(openai_req["messages"][3]["role"], "user");
    assert_eq!(openai_req["messages"][3]["content"], "Summarize it.");

    let openai_resp = json!({
        "id": "chatcmpl-tool",
        "choices": [{
            "message": {
                "reasoning_content": "Need to read file",
                "content": null,
                "tool_calls": [{
                    "id": "call_99",
                    "type": "function",
                    "function": {
                        "name": "read_file",
                        "arguments": "{\"path\":\"Cargo.toml\"}"
                    }
                }]
            },
            "finish_reason": "tool_calls"
        }],
        "usage": { "prompt_tokens": 20, "completion_tokens": 12 }
    });
    let anth = translate_openai_response_to_anthropic(&openai_resp, "qwen3-coder");
    assert_eq!(anth["stop_reason"], "tool_use");
    assert_eq!(anth["content"][0]["type"], "thinking");
    assert_eq!(anth["content"][1]["type"], "tool_use");
    assert_eq!(anth["content"][1]["id"], "call_99");
    assert_eq!(anth["content"][1]["input"]["path"], "Cargo.toml");
}
