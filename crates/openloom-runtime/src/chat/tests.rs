use super::*;
use super::payload::{build_openai_message_content, build_openai_tools_payload};
use super::stream::TokenCoalescer;

    use crate::engine::ActiveProcessSlot;
    use crate::events::RecordingEventSink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn think_stream_parser_handles_split_tags_across_chunks() {
        let mut p = ThinkStreamParser::new();
        let mut content = String::new();
        let mut thinking = String::new();

        for chunk in ["<thi", "nk>step 1 ", "step 2</th", "ink>Hello ", "world!"] {
            let (c, t) = p.push(chunk);
            content.push_str(&c);
            thinking.push_str(&t);
        }
        let (fc, ft) = p.finish();
        content.push_str(&fc);
        thinking.push_str(&ft);

        assert_eq!(thinking, "step 1 step 2");
        assert_eq!(content, "Hello world!");
    }

    #[tokio::test]
    async fn done_sentinel_breaks_outer_stream_immediately_on_keep_alive_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Fast\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\" reply\"}}],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":2},\"timings\":{\"prompt_n\":12,\"predicted_n\":24,\"prompt_per_second\":1450.25,\"predicted_per_second\":118.64}}\n\n",
                "data: [DONE]\n\n"
            );
            // Intentionally send chunked/no Connection: close and hold socket open 5 seconds!
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n",
                body.len()
            );
            let _ = sock.write_all(header.as_bytes()).await;
            let _ = sock.flush().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let store = Store::open_in_memory().unwrap();
        let conv = store.create_conversation(None, None, None, None).unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("Qwen-Test", format!("http://{addr}"))
            .await;
        let sink = Arc::new(RecordingEventSink::new());
        let chat = ChatService::new();

        let started = Instant::now();
        let _req_id = chat
            .send_chat_message(
                store.clone(),
                runtime,
                conv.id.clone(),
                "Hello keep alive test".to_string(),
                None,
                None,
                None,
                sink.clone(),
            )
            .await
            .unwrap();

        let mut done_event = None;
        for _ in 0..40 {
            let events = sink.events_named("chat://done");
            if let Some(ev) = events.first() {
                done_event = Some(ev.clone());
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let elapsed = started.elapsed();
        let done = done_event.expect("chat://done should fire immediately on [DONE]");
        assert!(
            elapsed < Duration::from_millis(1200),
            "expected immediate close on [DONE], took {elapsed:?}"
        );
        assert_eq!(done["metrics"]["tokensPerSec"], 118.6);
        assert_eq!(done["metrics"]["promptTokensPerSec"], 1450.3);
        assert_eq!(done["metrics"]["promptTokens"], 12);
        assert_eq!(done["metrics"]["completionTokens"], 24);
        assert_eq!(
            store.get_conversation(&conv.id).unwrap().title,
            "Hello keep alive test"
        );

        srv.abort();
    }

    #[test]
    fn image_url_precedes_text_for_kv_prefix_cache() {
        let img = ChatImageAttachment {
            data_url: "data:image/png;base64,AAAA".to_string(),
            mime_type: "image/png".to_string(),
            name: Some("test.png".to_string()),
        };
        let parts = build_openai_message_content("describe this", &[img.clone()], true);
        let arr = parts.as_array().expect("multipart array expected");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["type"], "image_url");
        assert_eq!(arr[1]["type"], "text");
        assert_eq!(arr[1]["text"], "describe this");

        // Prewarm mode omits empty text part.
        let prewarm = build_openai_message_content("", &[img], true);
        let prewarm_arr = prewarm.as_array().expect("multipart array expected");
        assert_eq!(prewarm_arr.len(), 1);
        assert_eq!(prewarm_arr[0]["type"], "image_url");
    }

    #[test]
    fn mcp_tools_payload_is_sorted_deterministically() {
        let make_tool = |qname: &str| openloom_core::McpToolInfo {
            server_id: "s1".to_string(),
            server_name: "srv".to_string(),
            name: qname.to_string(),
            qualified_name: qname.to_string(),
            description: "desc".to_string(),
            input_schema_json: "{}".to_string(),
        };
        let payload = build_openai_tools_payload(&[
            make_tool("mcp__z__last"),
            make_tool("mcp__a__first"),
            make_tool("mcp__m__mid"),
        ]);
        let names: Vec<&str> = payload
            .iter()
            .filter_map(|v| v.pointer("/function/name").and_then(|s| s.as_str()))
            .collect();
        assert_eq!(names, vec!["mcp__a__first", "mcp__m__mid", "mcp__z__last"]);
    }

    #[test]
    fn token_coalescer_emits_first_immediately_then_batches() {
        let sink = Arc::new(RecordingEventSink::new());
        let sink_dyn: Arc<dyn EventSink> = sink.clone();
        let mut c = TokenCoalescer::new(Duration::from_secs(10), 256);

        c.push("Hello", "", &sink_dyn, "r1");
        assert_eq!(sink.events_named("chat://token").len(), 1);
        assert_eq!(sink.events_named("chat://token")[0]["deltaContent"], "Hello");

        c.push(" ", "", &sink_dyn, "r1");
        c.push("world", "t", &sink_dyn, "r1");
        // Still buffered because interval hasn't elapsed and size < 256.
        assert_eq!(sink.events_named("chat://token").len(), 1);

        c.flush(&sink_dyn, "r1");
        let events = sink.events_named("chat://token");
        assert_eq!(events.len(), 2);
        assert_eq!(events[1]["deltaContent"], " world");
        assert_eq!(events[1]["deltaThinking"], "t");
    }
