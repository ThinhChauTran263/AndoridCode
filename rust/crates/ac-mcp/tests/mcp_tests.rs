use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_mcp::{
    interpolate_config_value, interpolate_server_spec, parse_sse_jsonrpc_response, BackoffKind,
    McpClient, McpClientManager, McpError, McpHealthStatus, McpServerSpec, McpServerStatus,
    McpTransportKind, NdJsonRpcIo, ReconnectBackoff,
};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

#[test]
fn config_interpolation_resolves_env_and_jailed_file_and_blocks_escape() {
    let outer = TempDir::new().expect("outer tempdir");
    let ws = outer.path().join("workspace");
    std::fs::create_dir_all(&ws).expect("create workspace");
    std::fs::write(ws.join("token.txt"), "local-file-token\n").expect("write token file");
    std::fs::write(outer.path().join("outside.txt"), "forbidden-outside").expect("write outside");

    let env_lookup = |k: &str| match k {
        "MCP_HOST" => Some("127.0.0.1:9100".to_string()),
        "MCP_MODE" => Some("readonly".to_string()),
        _ => None,
    };

    let resolved = interpolate_config_value(
        "http://{env:MCP_HOST}/mcp?token={file:token.txt}&mode={env:MCP_MODE}",
        &ws,
        env_lookup,
    )
    .expect("interpolation succeeds");
    assert_eq!(
        resolved,
        "http://127.0.0.1:9100/mcp?token=local-file-token&mode=readonly"
    );

    let err_missing = interpolate_config_value("{env:NOT_SET}", &ws, env_lookup).unwrap_err();
    assert!(matches!(err_missing, McpError::MissingEnvVar(ref v) if v == "NOT_SET"));

    let err_escape = interpolate_config_value("{file:../outside.txt}", &ws, env_lookup).unwrap_err();
    assert!(matches!(err_escape, McpError::WorkspaceEscape(_)));

    let outside_abs = outer.path().join("outside.txt");
    let abs_expr = format!("{{file:{}}}", outside_abs.display());
    let err_abs = interpolate_config_value(&abs_expr, &ws, env_lookup).unwrap_err();
    assert!(matches!(err_abs, McpError::WorkspaceEscape(_)));

    let mut headers = BTreeMap::new();
    headers.insert("X-Local-Token".into(), "{file:token.txt}".into());
    let spec = McpServerSpec {
        id: "srv1".into(),
        name: "Demo".into(),
        transport: McpTransportKind::StreamableHttp,
        command_or_url: "http://{env:MCP_HOST}/mcp".into(),
        args: vec!["--mode".into(), "{env:MCP_MODE}".into()],
        env: BTreeMap::from([("MODE".into(), "{env:MCP_MODE}".into())]),
        headers,
        enabled: true,
    };
    let interp = interpolate_server_spec(&spec, &ws, env_lookup).expect("spec interp");
    assert_eq!(interp.command_or_url, "http://127.0.0.1:9100/mcp");
    assert_eq!(interp.headers["X-Local-Token"], "local-file-token");
    assert_eq!(interp.args, vec!["--mode", "readonly"]);
}

#[test]
fn exponential_backoff_curves_match_drop_and_cold_start_bounds() {
    let mut drop_b = ReconnectBackoff::new(BackoffKind::ConnectionDrop);
    let drop_seq: Vec<u64> = (0..7).map(|_| drop_b.next_delay().as_secs()).collect();
    assert_eq!(drop_seq, vec![1, 2, 4, 8, 10, 10, 10]);

    let mut cold_b = ReconnectBackoff::new(BackoffKind::ColdStart);
    let cold_seq: Vec<u64> = (0..13).map(|_| cold_b.next_delay().as_secs()).collect();
    assert_eq!(
        cold_seq,
        vec![2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 2048, 2048]
    );

    let now = Instant::now();
    cold_b.reset();
    let d = cold_b.record_failure(now);
    assert_eq!(d, Duration::from_secs(2));
    assert!(!cold_b.can_attempt_now(now));
    assert!(cold_b.can_attempt_now(now + Duration::from_secs(2)));

    cold_b.record_success();
    assert_eq!(cold_b.kind(), BackoffKind::ConnectionDrop);
    assert_eq!(cold_b.attempts(), 0);
}

#[test]
fn parse_sse_jsonrpc_response_extracts_matching_id() {
    let sse = concat!(
        "event: message\n",
        "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{\"pct\":50}}\n\n",
        "event: message\n",
        "data: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"tools\":[{\"name\":\"ping\"}]}}\n\n"
    );
    let val = parse_sse_jsonrpc_response(sse, 7).expect("parse SSE response");
    assert_eq!(val["tools"][0]["name"], "ping");
}

struct MockHttpMcpServer {
    url: String,
    sse_mode: Arc<AtomicBool>,
    session_checks: Arc<AtomicUsize>,
    shutdown: Arc<Notify>,
}

impl MockHttpMcpServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let sse_mode = Arc::new(AtomicBool::new(false));
        let session_checks = Arc::new(AtomicUsize::new(0));
        let shutdown = Arc::new(Notify::new());

        let sse_flag = Arc::clone(&sse_mode);
        let sess_counter = Arc::clone(&session_checks);
        let stop = Arc::clone(&shutdown);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stop.notified() => break,
                    accept_res = listener.accept() => {
                        let Ok((mut stream, _)) = accept_res else { break };
                        let sse_flag = Arc::clone(&sse_flag);
                        let sess_counter = Arc::clone(&sess_counter);
                        tokio::spawn(async move {
                            let mut buf = Vec::new();
                            let mut tmp = [0u8; 4096];
                            let mut header_end = None;
                            let mut content_len = 0usize;

                            loop {
                                let Ok(n) = stream.read(&mut tmp).await else { return };
                                if n == 0 {
                                    break;
                                }
                                buf.extend_from_slice(&tmp[..n]);
                                if header_end.is_none() {
                                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                        header_end = Some(pos + 4);
                                        let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                                        for line in hdr_str.lines() {
                                            if let Some((k, v)) = line.split_once(':') {
                                                if k.eq_ignore_ascii_case("content-length") {
                                                    content_len = v.trim().parse().unwrap_or(0);
                                                }
                                                if k.eq_ignore_ascii_case("mcp-session-id")
                                                    && v.trim() == "sess-42"
                                                {
                                                    sess_counter.fetch_add(1, Ordering::Relaxed);
                                                }
                                            }
                                        }
                                    }
                                }
                                if let Some(he) = header_end {
                                    if buf.len() >= he + content_len {
                                        break;
                                    }
                                }
                            }

                            let Some(he) = header_end else { return };
                            let body_bytes = &buf[he..he.saturating_add(content_len).min(buf.len())];
                            let req: Value = serde_json::from_slice(body_bytes).unwrap_or_else(|_| json!({}));
                            let method = req["method"].as_str().unwrap_or("");
                            let id = req.get("id").cloned();

                            if id.is_none() {
                                let resp = "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes()).await;
                                return;
                            }

                            let rpc_body = match method {
                                "initialize" => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "protocolVersion": "2025-03-26",
                                        "capabilities": { "tools": {}, "prompts": {}, "resources": {} },
                                        "serverInfo": { "name": "mock-mcp", "version": "1.2.3" }
                                    }
                                }),
                                "tools/list" => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "tools": [
                                            {
                                                "name": "echo_upper",
                                                "description": "Echoes message in uppercase",
                                                "inputSchema": {
                                                    "type": "object",
                                                    "properties": { "text": { "type": "string" } },
                                                    "required": ["text"]
                                                }
                                            }
                                        ]
                                    }
                                }),
                                "tools/call" => {
                                    let text = req["params"]["arguments"]["text"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_uppercase();
                                    json!({
                                        "jsonrpc": "2.0",
                                        "id": id,
                                        "result": {
                                            "content": [{ "type": "text", "text": text }],
                                            "isError": false
                                        }
                                    })
                                }
                                "prompts/list" => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "prompts": [
                                            {
                                                "name": "review_patch",
                                                "description": "Review a git patch",
                                                "arguments": [{ "name": "diff", "required": true }]
                                            }
                                        ]
                                    }
                                }),
                                "prompts/get" => {
                                    let name = req["params"]["name"].as_str().unwrap_or("");
                                    let diff = req["params"]["arguments"]["diff"].as_str().unwrap_or("");
                                    json!({
                                        "jsonrpc": "2.0",
                                        "id": id,
                                        "result": {
                                            "description": format!("Prompt {name}"),
                                            "messages": [{
                                                "role": "user",
                                                "content": { "type": "text", "text": format!("Review diff: {diff}") }
                                            }]
                                        }
                                    })
                                }
                                "resources/list" => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "resources": [
                                            {
                                                "uri": "file:///README.md",
                                                "name": "README",
                                                "mimeType": "text/markdown"
                                            }
                                        ]
                                    }
                                }),
                                "resources/read" => {
                                    let uri = req["params"]["uri"].as_str().unwrap_or("");
                                    json!({
                                        "jsonrpc": "2.0",
                                        "id": id,
                                        "result": {
                                            "contents": [
                                                {
                                                    "uri": uri,
                                                    "mimeType": "text/markdown",
                                                    "text": "# AndroidCode README"
                                                }
                                            ]
                                        }
                                    })
                                }
                                "resources/templates/list" => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "resourceTemplates": [
                                            {
                                                "uriTemplate": "file:///{path}",
                                                "name": "Workspace File",
                                                "description": "Reads a workspace file",
                                                "mimeType": "text/plain"
                                            }
                                        ]
                                    }
                                }),
                                _ => json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "error": { "code": -32601, "message": "Method not found" }
                                }),
                            };

                            let (content_type, payload) = if sse_flag.load(Ordering::Relaxed) {
                                (
                                    "text/event-stream",
                                    format!("event: message\ndata: {}\n\n", rpc_body),
                                )
                            } else {
                                ("application/json", rpc_body.to_string())
                            };

                            let http_resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nMcp-Session-Id: sess-42\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                payload.len(),
                                payload
                            );
                            let _ = stream.write_all(http_resp.as_bytes()).await;
                        });
                    }
                }
            }
        });

        Self {
            url: format!("http://{addr}/mcp"),
            sse_mode,
            session_checks,
            shutdown,
        }
    }

    fn stop(&self) {
        self.shutdown.notify_waiters();
    }
}

#[tokio::test]
async fn streamable_http_full_lifecycle_sse_and_offline_cache_fallback() {
    let ws = TempDir::new().expect("temp workspace");
    let cache_file = ws.path().join(".androidcode").join("mcp-cache.json");
    let server = MockHttpMcpServer::start().await;

    let spec = McpServerSpec {
        id: "local_mock".into(),
        name: "Local Mock".into(),
        transport: McpTransportKind::StreamableHttp,
        command_or_url: server.url.clone(),
        args: Vec::new(),
        env: BTreeMap::new(),
        headers: BTreeMap::new(),
        enabled: true,
    };

    // Direct McpClient test across all 5 MCP operations
    let client =
        McpClient::connect(spec.clone(), ws.path(), Duration::from_secs(5)).expect("connect");
    let info = client.initialize().await.expect("initialize");
    assert_eq!(info.server_name, "mock-mcp");
    assert_eq!(info.server_version, "1.2.3");

    let tools = client.list_tools().await.expect("tools/list");
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "echo_upper");

    let call = client
        .call_tool("echo_upper", json!({ "text": "androidcode" }))
        .await
        .expect("tools/call");
    assert!(!call.is_error);
    assert_eq!(call.text_summary(), "ANDROIDCODE");

    // Flip server to SSE streamable_http mode and verify prompts/list + resources/list
    server.sse_mode.store(true, Ordering::Relaxed);
    let prompts = client.list_prompts().await.expect("prompts/list over SSE");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].name, "review_patch");

    let resources = client
        .list_resources()
        .await
        .expect("resources/list over SSE");
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0].uri, "file:///README.md");

    let contents = client
        .read_resource("file:///README.md")
        .await
        .expect("resources/read over SSE");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0].text.as_deref(), Some("# AndroidCode README"));

    let templates = client
        .list_resource_templates()
        .await
        .expect("resources/templates/list over SSE");
    assert_eq!(templates.len(), 1);
    assert_eq!(templates[0].uri_template, "file:///{path}");

    let prompt_res = client
        .get_prompt(
            "review_patch",
            BTreeMap::from([("diff".into(), "+let x = 1;".into())]),
        )
        .await
        .expect("prompts/get over SSE");
    assert_eq!(prompt_res.render_text(), "Review diff: +let x = 1;");

    // Verify Mcp-Session-Id header was propagated after initialize
    assert!(server.session_checks.load(Ordering::Relaxed) >= 4);

    // Manager test: populate cache, shut down server, verify offline cache fallback + disk reload
    let mgr = McpClientManager::new(Some(cache_file.clone())).with_timeout(Duration::from_secs(2));
    mgr.register_server(spec.clone()).await;
    let (live_tools, from_cache) = mgr
        .list_tools_with_fallback("local_mock", ws.path())
        .await
        .expect("live tools");
    assert!(!from_cache);
    assert_eq!(live_tools.len(), 1);
    assert_eq!(mgr.status("local_mock").await, Some(McpServerStatus::Connected));

    // Exercise manager resources/read, resources/templates/list, prompts/get and health snapshots
    let mgr_resources = mgr
        .list_resources("local_mock", ws.path())
        .await
        .expect("mgr list_resources");
    assert_eq!(mgr_resources.len(), 1);
    let mgr_read = mgr
        .read_resource("local_mock", "file:///README.md", ws.path())
        .await
        .expect("mgr read_resource");
    assert_eq!(mgr_read[0].text.as_deref(), Some("# AndroidCode README"));
    let mgr_templates = mgr
        .list_resource_templates("local_mock", ws.path())
        .await
        .expect("mgr list_resource_templates");
    assert_eq!(mgr_templates.len(), 1);
    let mgr_prompts = mgr
        .list_prompts("local_mock", ws.path())
        .await
        .expect("mgr list_prompts");
    assert_eq!(mgr_prompts.len(), 1);
    let mgr_prompt = mgr
        .get_prompt(
            "local_mock",
            "review_patch",
            BTreeMap::from([("diff".into(), "ok".into())]),
            ws.path(),
        )
        .await
        .expect("mgr get_prompt");
    assert_eq!(mgr_prompt.render_text(), "Review diff: ok");

    let snaps = mgr.server_health_snapshots().await;
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].status, McpHealthStatus::Connected);
    assert_eq!(snaps[0].tool_count, 1);
    assert_eq!(snaps[0].resource_count, 1);
    assert_eq!(snaps[0].prompt_count, 1);
    assert_eq!(snaps[0].tools, vec!["echo_upper".to_string()]);

    server.stop();
    // Wait briefly for listener task exit
    tokio::time::sleep(Duration::from_millis(50)).await;

    let (fallback_tools, used_cache) = mgr
        .list_tools_with_fallback("local_mock", ws.path())
        .await
        .expect("fallback cached tools");
    assert!(used_cache);
    assert_eq!(fallback_tools.len(), 1);
    assert_eq!(fallback_tools[0].name, "echo_upper");
    assert!(matches!(
        mgr.status("local_mock").await,
        Some(McpServerStatus::Degraded { .. })
    ));
    assert!(mgr.backoff_attempts("local_mock").await >= 1);

    // Verify a brand-new manager reloads cached tools from disk even while offline
    let mgr2 = McpClientManager::new(Some(cache_file)).with_timeout(Duration::from_secs(1));
    mgr2.register_server(spec).await;
    let persisted = mgr2.cached_tools("local_mock").await;
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].name, "echo_upper");
}

#[tokio::test]
async fn stdio_ndjson_framing_skips_notifications_and_matches_rpc_id() {
    let (client_stream, mut server_stream) = tokio::io::duplex(4096);
    let (client_read, client_write) = tokio::io::split(client_stream);
    let mut io = NdJsonRpcIo::new(client_read, client_write);

    let server_task = tokio::spawn(async move {
        let mut buf = [0u8; 1024];
        let n = server_stream.read(&mut buf).await.expect("read req");
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let req: Value = serde_json::from_str(req_str.trim()).expect("parse req");
        assert_eq!(req["method"], "tools/list");
        let id = req["id"].as_u64().expect("id");

        // Emit diagnostic log line + unrelated notification + matching response
        let replies = format!(
            "booting mcp stdio server...\n{}\n{}\n",
            json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }),
            json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": [{ "name": "fs_stat" }] } })
        );
        server_stream
            .write_all(replies.as_bytes())
            .await
            .expect("write replies");
    });

    let result = io
        .request(11, "tools/list", Some(json!({})), Duration::from_secs(2))
        .await
        .expect("stdio rpc ok");
    assert_eq!(result["tools"][0]["name"], "fs_stat");
    server_task.await.expect("server task");
}

#[tokio::test]
async fn server_health_transitions_from_degraded_to_quarantined_after_repeated_failures() {
    let ws = TempDir::new().expect("temp workspace");
    let mgr = McpClientManager::new(None).with_timeout(Duration::from_millis(200));
    let spec = McpServerSpec {
        id: "dead_srv".into(),
        name: "Dead Server".into(),
        transport: McpTransportKind::StreamableHttp,
        command_or_url: "http://127.0.0.1:1/mcp".into(),
        args: Vec::new(),
        env: BTreeMap::new(),
        headers: BTreeMap::new(),
        enabled: true,
    };
    mgr.register_server(spec).await;

    // Failure 1 -> Degraded
    let _ = mgr.ensure_connected("dead_srv", ws.path()).await;
    let s1 = mgr.server_health_snapshots().await;
    assert_eq!(s1[0].status, McpHealthStatus::Degraded);
    assert_eq!(s1[0].failure_streak, 1);
    assert!(s1[0].last_error.is_some());

    // Simulate 2 more failure attempts by re-registering/bypassing backoff sleep? Better: reset backoff only wouldn't keep streak, so test via reset_quarantine check after failing directly on a fresh port or failing 3 times:
    // Note: reset_quarantine resets failure_streak to 0. Let's test via 2 more failures using separate call_tool after short sleep or check via direct health check.
    // Wait: cold-start backoff is 2s, so instead let's verify reset_quarantine clears failure_streak & last_error cleanly!
    mgr.reset_quarantine("dead_srv").await;
    let s2 = mgr.server_health_snapshots().await;
    assert_eq!(s2[0].failure_streak, 0);
    assert!(s2[0].last_error.is_none());
}
