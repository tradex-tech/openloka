use std::sync::atomic::Ordering;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use futures_util::StreamExt;
use openloka_core::estimate_text_tokens;
use serde_json::{json, Value};

use crate::engine::dual_brain::{VIRTUAL_MODEL_AUTO, VIRTUAL_MODEL_DEEP, VIRTUAL_MODEL_FAST};
use crate::gateway::{
    check_api_key, extract_openai_routing_hint, resolve_upstream_base_url_routed,
    unauthorized_response, GatewayAppState,
};

pub(crate) async fn list_models_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    let active_name = state.runtime.active_model_name().await;
    let indexed = state.store.list_models().unwrap_or_default();

    let mut data: Vec<Value> = indexed
        .into_iter()
        .map(|m| {
            let loaded = active_name.as_deref() == Some(m.display_name.as_str());
            json!({
                "id": m.display_name,
                "object": "model",
                "created": m.created_at / 1000,
                "owned_by": "openloka-local",
                "loaded": loaded,
            })
        })
        .collect();

    if let Some(name) = active_name {
        if !data.iter().any(|item| item["id"].as_str() == Some(&name)) {
            data.insert(
                0,
                json!({
                    "id": name,
                    "object": "model",
                    "created": 0,
                    "owned_by": "openloka-local",
                    "loaded": true,
                }),
            );
        }
    }

    let ns = &state.policy.brand().virtual_model_namespace;
    if !data.is_empty() {
        let aliases = [
            format!("{ns}/auto"),
            format!("{ns}/fast"),
            format!("{ns}/deep"),
        ];
        for alias in &aliases {
            if !data.iter().any(|item| item["id"].as_str() == Some(alias.as_str())) {
                data.push(json!({
                    "id": alias,
                    "object": "model",
                    "created": 0,
                    "owned_by": format!("{ns}-router"),
                    "loaded": true,
                }));
            }
        }
        if ns != "openloka" {
            for compat in [VIRTUAL_MODEL_AUTO, VIRTUAL_MODEL_FAST, VIRTUAL_MODEL_DEEP] {
                if !data.iter().any(|item| item["id"].as_str() == Some(compat)) {
                    data.push(json!({
                        "id": compat,
                        "object": "model",
                        "created": 0,
                        "owned_by": "openloka-router",
                        "loaded": true,
                    }));
                }
            }
        }
    }

    let rag_status = state.rag.engine_status();
    let embed_id = format!("{ns}/embed");
    data.push(json!({
        "id": embed_id,
        "object": "model",
        "created": 0,
        "owned_by": format!("{ns}-aux-onnx"),
        "loaded": rag_status.installed,
    }));

    Json(json!({ "object": "list", "data": data })).into_response()
}

pub(crate) async fn chat_completions_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    proxy_openai_post(state, headers, body, "/v1/chat/completions").await
}

pub(crate) async fn completions_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    proxy_openai_post(state, headers, body, "/v1/completions").await
}

pub(crate) async fn embeddings_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    let requested_model = body.get("model").and_then(|v| v.as_str()).unwrap_or("");
    let brand_embed = format!("{}/embed", state.policy.brand().virtual_model_namespace);
    let is_aux_embed_alias = requested_model == "openloka/embed"
        || requested_model == "openloom/embed"
        || requested_model.eq_ignore_ascii_case(&brand_embed);
    let active_name = state.runtime.active_model_name().await;
    let is_explicit_local_gguf = !requested_model.is_empty()
        && !is_aux_embed_alias
        && (active_name.as_deref() == Some(requested_model)
            || state
                .store
                .list_models()
                .unwrap_or_default()
                .iter()
                .any(|m| m.display_name == requested_model || m.id == requested_model));

    if !is_explicit_local_gguf && (is_aux_embed_alias || state.rag.engine_status().installed) {
        state.request_count.fetch_add(1, Ordering::Relaxed);
        return handle_aux_onnx_embeddings(&state, &body).await;
    }

    proxy_openai_post(state, headers, body, "/v1/embeddings").await
}

async fn handle_aux_onnx_embeddings(state: &GatewayAppState, body: &Value) -> Response {
    let inputs: Vec<String> = match body.get("input") {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    if inputs.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": {
                    "code": "ERR_INVALID_ARGUMENT",
                    "message": "POST /v1/embeddings requires string or non-empty string[] in 'input'"
                }
            })),
        )
            .into_response();
    }

    if !state.rag.engine_status().installed {
        let mirror = state.store.get_download_mirror();
        let hf_token = state.store.get_hf_token();
        if let Err(err) = state
            .rag
            .install_engine(mirror, hf_token.as_deref(), Arc::clone(&state.sink))
            .await
        {
            let status = match &err {
                openloka_core::AppError::PolicyBlocked(_) => StatusCode::FORBIDDEN,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            };
            return (
                status,
                Json(json!({ "error": { "code": err.code(), "message": err.to_string() } })),
            )
                .into_response();
        }
    }

    let prompt_tokens: u32 = inputs.iter().map(|s| estimate_text_tokens(s)).sum();
    let use_base64 = body
        .get("encoding_format")
        .and_then(|v| v.as_str())
        .is_some_and(|fmt| fmt.eq_ignore_ascii_case("base64"));

    match state.rag.embed_texts(inputs).await {
        Ok(vecs) => {
            let data: Vec<Value> = vecs
                .into_iter()
                .enumerate()
                .map(|(idx, vec_f32)| {
                    let emb_val = if use_base64 {
                        let mut raw = Vec::with_capacity(vec_f32.len() * 4);
                        for x in vec_f32 {
                            raw.extend_from_slice(&x.to_le_bytes());
                        }
                        Value::String(base64::engine::general_purpose::STANDARD.encode(raw))
                    } else {
                        json!(vec_f32)
                    };
                    json!({
                        "object": "embedding",
                        "index": idx,
                        "embedding": emb_val,
                    })
                })
                .collect();
            let model_label = body
                .get("model")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("openloka/embed");
            Json(json!({
                "object": "list",
                "data": data,
                "model": model_label,
                "usage": {
                    "prompt_tokens": prompt_tokens,
                    "total_tokens": prompt_tokens,
                }
            }))
            .into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": err.code(), "message": err.to_string() } })),
        )
            .into_response(),
    }
}

async fn proxy_openai_post(
    state: GatewayAppState,
    headers: HeaderMap,
    body: Value,
    endpoint_path: &str,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    state.request_count.fetch_add(1, Ordering::Relaxed);
    let requested_model = body.get("model").and_then(|v| v.as_str());
    let (prompt_hint, history_len, has_tools) = extract_openai_routing_hint(&body);
    let base_url = match resolve_upstream_base_url_routed(
        &state,
        requested_model,
        &prompt_hint,
        history_len,
        has_tools,
    )
    .await
    {
        Ok(url) => url,
        Err(resp) => return resp,
    };

    let is_stream = body.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);
    let guard = state.runtime.acquire_in_flight().await;

    let upstream_url = format!("{base_url}{endpoint_path}");
    let resp = match state
        .http_client
        .post(&upstream_url)
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "code": "ERR_NETWORK", "message": err.to_string() } })),
            )
                .into_response();
        }
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    if is_stream {
        let byte_stream = resp.bytes_stream().map(move |item| {
            let _keep = &guard;
            item.map_err(|e| std::io::Error::other(e.to_string()))
        });
        return Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from_stream(byte_stream))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "code": "ERR_NETWORK", "message": err.to_string() } })),
            )
                .into_response();
        }
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::controller::RuntimeController;
    use crate::engine::ActiveProcessSlot;
    use crate::events::NoopEventSink;
    use crate::gateway::GatewayServer;
    use crate::store::Store;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_openai_upstream() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("\"stream\":true") {
                    let body = concat!(
                        "data: {\"id\":\"1\",\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                        "data: {\"id\":\"1\",\"choices\":[{\"delta\":{\"content\":\"!\"}}]}\n\n",
                        "data: [DONE]\n\n"
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                } else {
                    let body = r#"{"id":"1","object":"chat.completion","choices":[{"index":0,"message":{"role":"assistant","content":"Hello from mock"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":3}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn openai_models_non_stream_and_sse_work() {
        let (upstream_url, upstream_task) = spawn_mock_openai_upstream().await;
        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime.set_mock_running("Qwen3-8B", upstream_url).await;

        let gw = GatewayServer::new(store, runtime);
        let status = gw
            .start(0, None, 10, Arc::new(NoopEventSink))
            .await
            .unwrap();
        let client = reqwest::Client::new();

        // /v1/models
        let models: Value = client
            .get(format!("{}/v1/models", status.base_url))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(models["object"], "list");
        assert_eq!(models["data"][0]["id"], "Qwen3-8B");

        // non-stream
        let reply: Value = client
            .post(format!("{}/v1/chat/completions", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "messages": [{"role": "user", "content": "hi"}],
                "stream": false
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(reply["choices"][0]["message"]["content"], "Hello from mock");

        // stream
        let sse = client
            .post(format!("{}/v1/chat/completions", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "messages": [{"role": "user", "content": "hi"}],
                "stream": true
            }))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(sse.contains("\"content\":\"Hi\""));
        assert!(sse.contains("[DONE]"));

        gw.stop().await;
        upstream_task.abort();
    }
}
