pub mod stream_sse;
pub mod translate;
#[cfg(test)]
#[path = "tests.rs"]
mod translate_tests;

use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::gateway::{
    check_api_key, extract_openai_routing_hint, resolve_upstream_base_url_routed,
    unauthorized_response, GatewayAppState,
};

pub use translate::{
    translate_anthropic_request_to_openai, translate_openai_response_to_anthropic,
};

use stream_sse::spawn_openai_to_anthropic_sse_bridge;

pub(crate) async fn messages_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    state.request_count.fetch_add(1, Ordering::Relaxed);
    let requested_model = body
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("openloom-local")
        .to_string();

    let (openai_req, is_stream) = match translate_anthropic_request_to_openai(&body) {
        Ok(res) => res,
        Err(err) => {
            return (StatusCode::BAD_REQUEST, Json(err.to_payload())).into_response();
        }
    };

    let (prompt_hint, history_len, has_tools) = extract_openai_routing_hint(&openai_req);
    let base_url = match resolve_upstream_base_url_routed(
        &state,
        Some(&requested_model),
        &prompt_hint,
        history_len,
        has_tools,
    )
    .await
    {
        Ok(url) => url,
        Err(resp) => return resp,
    };

    let guard = state.runtime.acquire_in_flight().await;
    let upstream_url = format!("{base_url}/v1/chat/completions");
    let resp = match state
        .http_client
        .post(&upstream_url)
        .json(&openai_req)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "type": "api_error", "message": err.to_string() } })),
            )
                .into_response();
        }
    };

    if !is_stream {
        let json_body: Value = match resp.json().await {
            Ok(v) => v,
            Err(err) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": { "type": "api_error", "message": err.to_string() } })),
                )
                    .into_response();
            }
        };
        return Json(translate_openai_response_to_anthropic(
            &json_body,
            &requested_model,
        ))
        .into_response();
    }

    let rx = spawn_openai_to_anthropic_sse_bridge(resp, requested_model, guard);
    let body_stream = tokio_stream::wrappers::ReceiverStream::new(rx);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(body_stream))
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
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn anthropic_messages_sse_tool_calls_and_keep_alive_done_work() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Checking\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_7\",\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"a.rs\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}],\"usage\":{\"completion_tokens\":14}}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.flush().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("Qwen3-8B", format!("http://{addr}"))
            .await;
        let gw = GatewayServer::new(store, runtime);
        let status = gw.start(0, None, 10, Arc::new(NoopEventSink)).await.unwrap();

        let started = Instant::now();
        let sse = reqwest::Client::new()
            .post(format!("{}/v1/messages", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "max_tokens": 64,
                "stream": true,
                "messages": [{ "role": "user", "content": "hi" }]
            }))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();

        assert!(started.elapsed() < Duration::from_millis(1200));
        assert!(sse.contains("event: message_start"));
        assert!(sse.contains("\"type\":\"text_delta\""));
        assert!(sse.contains("\"text\":\"Checking\""));
        assert!(sse.contains("\"type\":\"tool_use\""));
        assert!(sse.contains("\"type\":\"input_json_delta\""));
        assert!(sse.contains("\"stop_reason\":\"tool_use\""));
        assert!(sse.contains("\"output_tokens\":14"));
        assert!(sse.contains("event: message_stop"));

        gw.stop().await;
        upstream.abort();
    }
}
