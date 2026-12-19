#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ac_agent::InboxMode;
use ac_backend::AndroidRuntimePaths;
use ac_daemon::handlers::{
    parse_mcp_env_and_headers, parse_prompt_delivery_and_mode, serialize_mcp_env_and_headers,
};
use ac_daemon::CoreDaemon;
use ac_mcp::McpTransportKind;
use ac_protocol::v1::{
    client_envelope, server_envelope, session_event, ClientEnvelope, McpServerConfig,
    McpServerUpsertRequest, ServerEnvelope, SessionEvent, UserPromptRecorded,
};
use ac_storage::{EconomizerLedgerRecord, UsageEventRecord, WorkspaceRecord};
use ac_zcode_bridge::{
    channel_names, current_unix_ms, decode_rpc_response, encode_rpc_request, ClientCapabilities,
    ClientHello, ClientKind, ConversationDelta, ConversationRow, ConversationTopicFrame,
    FrameDecoder, HelloMessage, ProtocolMessage, ProtocolMessageType, RpcRequest, RpcResponse,
    RpcValue, TopicFramePayload, TopicWireFrame, V4ConversationRowsRangeResult,
    V4ConversationSubscribeResult, V4_WIRE_PROTOCOL_VERSION,
};
use anyhow::{anyhow, bail, Result};
use futures::{SinkExt, StreamExt};
use prost::Message as ProstMessage;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::error::Error as WsError;
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;

fn test_daemon(tmp: &TempDir) -> Result<Arc<CoreDaemon>> {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.test".to_string(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    CoreDaemon::new(paths)
}

fn starter_workspace(daemon: &CoreDaemon) -> Result<WorkspaceRecord> {
    let _ = daemon.ensure_starter_workspace()?;
    daemon
        .storage
        .list_workspaces()?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("starter workspace missing"))
}

async fn ws_connect(
    port: u16,
    url: &str,
) -> std::result::Result<
    (
        tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    WsError,
> {
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(WsError::Io)?;
    tokio_tungstenite::client_async(url, tcp).await
}

struct TestRpcClient {
    ws_tx: futures::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
        Message,
    >,
    ws_rx: futures::stream::SplitStream<tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>>,
    decoder: FrameDecoder,
    next_msg_id: u32,
    next_req_id: u64,
    buffered_events: Vec<(u64, RpcValue)>,
}

impl TestRpcClient {
    async fn connect(port: u16, ws_url: &str) -> Result<Self> {
        let (ws_stream, resp) = ws_connect(port, ws_url).await?;
        assert_eq!(resp.status(), StatusCode::SWITCHING_PROTOCOLS);
        let (ws_tx, ws_rx) = ws_stream.split();
        let mut client = Self {
            ws_tx,
            ws_rx,
            decoder: FrameDecoder::new(),
            next_msg_id: 1,
            next_req_id: 1,
            buffered_events: Vec::new(),
        };
        // Server must immediately emit RpcResponse::Initialize (200)
        let init_resp = client.recv_rpc_response().await?;
        assert_eq!(init_resp, RpcResponse::Initialize);
        Ok(client)
    }

    async fn send_request(&mut self, req: &RpcRequest) -> Result<()> {
        let msg_id = self.next_msg_id;
        self.next_msg_id += 1;
        let payload = encode_rpc_request(req)?;
        let encoded = ProtocolMessage::regular(msg_id, 0, payload).encode()?;
        self.ws_tx.send(Message::Binary(encoded)).await?;
        Ok(())
    }

    async fn recv_protocol_frame(&mut self) -> Result<ProtocolMessage> {
        loop {
            if let Some(frame) = self.decoder.next_frame()? {
                return Ok(frame);
            }
            let next = timeout(Duration::from_secs(10), self.ws_rx.next())
                .await
                .map_err(|_| anyhow!("timed out waiting for WS frame"))?;
            match next {
                Some(Ok(Message::Binary(data))) => self.decoder.accept_chunk(&data),
                Some(Ok(Message::Ping(p))) => {
                    let _ = self.ws_tx.send(Message::Pong(p)).await;
                }
                Some(Ok(other)) => bail!("unexpected non-binary WS message: {other:?}"),
                Some(Err(err)) => bail!("WS receive error: {err}"),
                None => bail!("WS stream closed unexpectedly"),
            }
        }
    }

    async fn recv_rpc_response(&mut self) -> Result<RpcResponse> {
        loop {
            let frame = self.recv_protocol_frame().await?;
            if frame.msg_type != ProtocolMessageType::Regular {
                continue;
            }
            if let Some(resp) = decode_rpc_response(&frame.data)? {
                return Ok(resp);
            }
        }
    }

    async fn call(&mut self, channel: &str, method: &str, args: Vec<Value>) -> Result<Value> {
        let id = self.next_req_id;
        self.next_req_id += 1;
        let rpc_args = RpcValue::Array(args.into_iter().map(RpcValue::from_json).collect());
        self.send_request(&RpcRequest::Promise {
            id,
            channel_name: channel.to_string(),
            name: method.to_string(),
            arg: rpc_args,
        })
        .await?;

        loop {
            match self.recv_rpc_response().await? {
                RpcResponse::PromiseSuccess { id: rid, data } if rid == id => {
                    return Ok(data.into_json());
                }
                RpcResponse::PromiseError { id: rid, error } if rid == id => {
                    bail!(
                        "RPC error on {channel}.{method}: {} ({:?}): {}",
                        error.name,
                        error.code,
                        error.message
                    );
                }
                RpcResponse::PromiseErrorObj { id: rid, data } if rid == id => {
                    bail!("RPC error obj on {channel}.{method}: {data:?}");
                }
                RpcResponse::EventFire { id: eid, data } => {
                    self.buffered_events.push((eid, data));
                }
                _ => {}
            }
        }
    }

    async fn call_expect_err(&mut self, channel: &str, method: &str, args: Vec<Value>) -> Result<()> {
        let id = self.next_req_id;
        self.next_req_id += 1;
        let rpc_args = RpcValue::Array(args.into_iter().map(RpcValue::from_json).collect());
        self.send_request(&RpcRequest::Promise {
            id,
            channel_name: channel.to_string(),
            name: method.to_string(),
            arg: rpc_args,
        })
        .await?;

        loop {
            match self.recv_rpc_response().await? {
                RpcResponse::PromiseError { id: rid, .. }
                | RpcResponse::PromiseErrorObj { id: rid, .. }
                    if rid == id =>
                {
                    return Ok(());
                }
                RpcResponse::PromiseSuccess { id: rid, data } if rid == id => {
                    bail!("expected error on {channel}.{method}, got success: {data:?}");
                }
                RpcResponse::EventFire { id: eid, data } => {
                    self.buffered_events.push((eid, data));
                }
                _ => {}
            }
        }
    }

    async fn listen(&mut self, channel: &str, event: &str, arg: Value) -> Result<u64> {
        let id = self.next_req_id;
        self.next_req_id += 1;
        self.send_request(&RpcRequest::EventListen {
            id,
            channel_name: channel.to_string(),
            name: event.to_string(),
            arg: RpcValue::from_json(arg),
        })
        .await?;
        Ok(id)
    }

    async fn next_event(&mut self, event_id: u64) -> Result<Value> {
        if let Some(pos) = self.buffered_events.iter().position(|(id, _)| *id == event_id) {
            let (_, data) = self.buffered_events.remove(pos);
            return Ok(data.into_json());
        }
        loop {
            match self.recv_rpc_response().await? {
                RpcResponse::EventFire { id, data } if id == event_id => {
                    return Ok(data.into_json());
                }
                RpcResponse::EventFire { id, data } => {
                    self.buffered_events.push((id, data));
                }
                _ => {}
            }
        }
    }
}

#[tokio::test]
async fn ws_bridge_auth_provider_templates_and_secret_redaction() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let bridge = daemon.start_zcode_bridge().await?;

    assert!(bridge.port > 0);
    assert_eq!(bridge.token.len(), 64);

    // 1. Missing token -> 401
    let no_tok_url = format!("ws://127.0.0.1:{}/", bridge.port);
    match ws_connect(bridge.port, &no_tok_url).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), StatusCode::UNAUTHORIZED),
        other => bail!("expected 401 for missing token, got {other:?}"),
    }

    // 2. Wrong token -> 401
    let bad_tok_url = format!("ws://127.0.0.1:{}/?token=deadbeef", bridge.port);
    match ws_connect(bridge.port, &bad_tok_url).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), StatusCode::UNAUTHORIZED),
        other => bail!("expected 401 for wrong token, got {other:?}"),
    }

    // 3. Valid token connects and passes Initialize handshake
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 4. `provider-settings.listTemplates` lists all 37 BYOK templates
    let templates = client
        .call(channel_names::PROVIDER_SETTINGS, "listTemplates", Vec::new())
        .await?;
    let templates_arr = templates
        .as_array()
        .ok_or_else(|| anyhow!("listTemplates did not return array"))?;
    assert_eq!(
        templates_arr.len(),
        37,
        "expected all 37 BYOK templates from ac_ported_zcode"
    );

    // `provider-settings.getView` also exposes all 37 templates
    let view = client
        .call(channel_names::PROVIDER_SETTINGS, "getView", Vec::new())
        .await?;
    assert_eq!(
        view["providerTemplates"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0),
        37
    );

    // 5. Create personal provider with secret -> stored in SQLite + SecretStore, NEVER echoed back
    let secret_val = "test-byok-secret-do-not-leak-98765";
    let created = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "openai",
                "providerName": "My OpenAI",
                "apiKey": secret_val,
                "defaultModel": "gpt-4o",
            })],
        )
        .await?;
    let provider_id = created["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();

    // Provider settings returns the stored key for the local password input & eye-reveal toggle,
    // while chat modelSelection and credential RPC endpoints keep raw secrets masked.
    let model_sel = client
        .call(channel_names::MODEL_SELECTION, "getView", Vec::new())
        .await?;
    let model_sel_str = serde_json::to_string(&model_sel)?;
    assert!(!model_sel_str.contains(secret_val));

    let profiles = daemon.storage.list_provider_profiles()?;
    let stored = profiles
        .iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| anyhow!("created provider not found in SQLite"))?;
    assert_eq!(stored.display_name, "My OpenAI");
    assert!(daemon.has_secret(&stored.credential_ref));

    let cred_has = client
        .call(
            channel_names::CREDENTIAL,
            "has",
            vec![json!({ "credentialRef": stored.credential_ref })],
        )
        .await?;
    assert_eq!(cred_has, json!(true));

    // SECURITY INVARIANT: `credential.get` MUST NEVER echo raw secret values over WebSocket RPC!
    let cred_get = client
        .call(
            channel_names::CREDENTIAL,
            "get",
            vec![json!({ "credentialRef": stored.credential_ref })],
        )
        .await?;
    assert_eq!(cred_get, Value::Null);
    assert!(!serde_json::to_string(&cred_get)?.contains(secret_val));

    let cred_keys = client
        .call(channel_names::CREDENTIAL, "list", Vec::new())
        .await?;
    assert!(cred_keys
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|k| k == &json!(stored.credential_ref)));
    assert!(!serde_json::to_string(&cred_keys)?.contains(secret_val));

    // Delete personal provider and verify removal
    client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "deletePersonalProvider",
            vec![json!({ "providerId": provider_id })],
        )
        .await?;
    assert!(daemon
        .storage
        .list_provider_profiles()?
        .iter()
        .all(|p| p.id != provider_id));

    // 6. Onboarding gate is always bypassed
    let should_onboard = client
        .call(channel_names::ONBOARDING_RECORD, "shouldOnboard", Vec::new())
        .await?;
    assert_eq!(should_onboard, json!(false));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_project_session_crud_fork_and_fts5_search() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Create & list project backed by SQLite
    let ws_root = tmp.path().join("files").join("projects").join("demo-app");
    let proj = client
        .call(
            channel_names::PROJECT,
            "create",
            vec![json!({
                "name": "Demo App",
                "rootPath": ws_root.to_string_lossy().to_string(),
            })],
        )
        .await?;
    let proj_id = proj["id"]
        .as_str()
        .ok_or_else(|| anyhow!("missing project id"))?
        .to_string();
    assert_eq!(proj["name"], json!("Demo App"));

    let projects = client
        .call(channel_names::PROJECT, "list", Vec::new())
        .await?;
    assert!(projects
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|p| p["id"] == json!(proj_id)));

    // 2. Create session in SQLite via `zcode-session`
    let sess = client
        .call(
            channel_names::ZCODE_SESSION,
            "createSession",
            vec![json!({
                "workspaceId": proj_id,
                "title": "Initial Session",
            })],
        )
        .await?;
    let sess_id = sess["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();
    assert_eq!(sess["title"], json!("Initial Session"));

    // 3. Rename session
    let renamed = client
        .call(
            channel_names::ZCODE_SESSION,
            "renameSession",
            vec![json!({
                "sessionId": sess_id,
                "title": "Renamed Kernel Session",
            })],
        )
        .await?;
    assert_eq!(renamed["title"], json!("Renamed Kernel Session"));
    assert_eq!(
        daemon
            .storage
            .get_session(&sess_id)?
            .ok_or_else(|| anyhow!("missing session"))?
            .title,
        "Renamed Kernel Session"
    );

    // 4. Pin session
    let pinned = client
        .call(
            channel_names::ZCODE_SESSION,
            "pinSession",
            vec![json!({ "sessionId": sess_id, "pinned": true })],
        )
        .await?;
    assert_eq!(pinned["pinned"], json!(true));

    // 5. Archive & unarchive session
    let archived = client
        .call(
            channel_names::ZCODE_SESSION,
            "archiveSession",
            vec![json!({ "sessionId": sess_id, "archived": true })],
        )
        .await?;
    assert_eq!(archived["archived"], json!(true));

    let active_only = client
        .call(
            channel_names::ZCODE_SESSION,
            "listSessions",
            vec![json!({ "workspaceId": proj_id, "includeArchived": false })],
        )
        .await?;
    assert!(active_only
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .all(|s| s["sessionId"] != json!(sess_id)));

    let unarchived = client
        .call(
            channel_names::ZCODE_SESSION,
            "unarchiveSession",
            vec![json!({ "sessionId": sess_id })],
        )
        .await?;
    assert_eq!(unarchived["archived"], json!(false));

    // 6. FTS5 search over indexed session event
    let ev = SessionEvent {
        session_id: sess_id.clone(),
        seq_id: 1,
        turn_id: "turn-fts-1".to_string(),
        timestamp_ms: current_unix_ms(),
        detail: Some(session_event::Detail::UserPrompt(UserPromptRecorded {
            text: "Investigate quantum-telemetry-matrix anomaly in kernel".to_string(),
            agent_mode: "build".to_string(),
            attachment_refs_json: Vec::new(),
        })),
    };
    daemon.storage.append_event(
        &sess_id,
        "turn-fts-1",
        "user_prompt",
        &ev.encode_to_vec(),
    )?;

    let hits = client
        .call(
            channel_names::ZCODE_SESSION,
            "searchSessions",
            vec![json!({ "query": "quantum", "limit": 10 })],
        )
        .await?;
    let hits_arr = hits
        .as_array()
        .ok_or_else(|| anyhow!("searchSessions did not return array"))?;
    assert!(
        hits_arr.iter().any(|h| h["sessionId"] == json!(sess_id)),
        "FTS5 search must find session by indexed event text, got: {hits}"
    );

    // 7. Fork session
    let forked = client
        .call(
            channel_names::ZCODE_SESSION,
            "forkSession",
            vec![json!({
                "sessionId": sess_id,
                "title": "Forked Session",
            })],
        )
        .await?;
    let forked_id = forked["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing forked sessionId"))?
        .to_string();
    assert_ne!(forked_id, sess_id);
    assert!(daemon.storage.get_session(&forked_id)?.is_some());

    // 8. Task groups CRUD
    let group = client
        .call(
            channel_names::TASK_GROUPS,
            "create",
            vec![json!({
                "workspaceId": proj_id,
                "name": "Sprint Alpha",
            })],
        )
        .await?;
    let group_id = group["id"]
        .as_str()
        .ok_or_else(|| anyhow!("missing task group id"))?
        .to_string();
    let groups = client
        .call(
            channel_names::TASK_GROUPS,
            "list",
            vec![json!({ "workspaceId": proj_id })],
        )
        .await?;
    assert!(groups["groups"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|g| g["id"] == json!(group_id)));

    // 9. Delete forked session
    let del = client
        .call(
            channel_names::ZCODE_SESSION,
            "deleteSession",
            vec![json!({ "sessionId": forked_id })],
        )
        .await?;
    assert_eq!(del["deleted"], json!(true));
    assert!(daemon.storage.get_session(&forked_id)?.is_none());

    // 10. Project tree includes workspace & remaining session
    let tree = client
        .call(channel_names::PROJECT, "readTree", Vec::new())
        .await?;
    assert!(tree["projects"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|p| p["id"] == json!(proj_id)));
    assert!(tree["tasks"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|t| t["sessionId"] == json!(sess_id)));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_v4_conversation_streaming_help_and_economizer_status() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. V4 Hello + Initialize handshake
    let hello_val = client
        .call(
            channel_names::ZCODE_AGENT,
            "helloConversationV4",
            Vec::new(),
        )
        .await?;
    let hello: HelloMessage = serde_json::from_value(hello_val)?;
    assert_eq!(hello.protocol_version, V4_WIRE_PROTOCOL_VERSION);

    let client_hello = ClientHello {
        kind: "clientHello".to_string(),
        protocol_version: V4_WIRE_PROTOCOL_VERSION,
        client_id: "android-webview-e2e".to_string(),
        client_kind: Some(ClientKind::MobileApp),
        app_version: "1.0.0".to_string(),
        capabilities: Some(ClientCapabilities {
            workspace_hook_review_ui: Some(true),
            workflow_run_deltas: Some(true),
            plugin_discovery_ui: Some(true),
            history_first: Some(true),
        }),
    };
    client
        .call(
            channel_names::ZCODE_AGENT,
            "initializeConversationV4",
            vec![serde_json::to_value(&client_hello)?],
        )
        .await?;

    // 2. Create session & listen to `onDynamicConversationFrame`
    let sess = client
        .call(
            channel_names::ZCODE_SESSION,
            "createSession",
            vec![json!({
                "workspacePath": ws.root_path,
                "title": "Slash Stream Session",
            })],
        )
        .await?;
    let sess_id = sess["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();

    let stream_eid = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;

    // 3. Subscribe to V4 conversation -> must deliver initial Snapshot wire frame
    let sub_val = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({
                "sessionId": sess_id,
                "workspacePath": ws.root_path,
            })],
        )
        .await?;
    let sub_res: V4ConversationSubscribeResult = serde_json::from_value(sub_val)?;
    assert!(!sub_res.ack.subscription_id.is_empty());

    let first_ev = client.next_event(stream_eid).await?;
    let first_wire: TopicWireFrame<ConversationTopicFrame> = serde_json::from_value(first_ev)?;
    match first_wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Snapshot { snapshot } => {
                assert_eq!(snapshot.session_id, sess_id);
            }
            other => bail!("expected initial Snapshot payload, got {other:?}"),
        },
        other => bail!("expected Complete wire frame, got {other:?}"),
    }

    // 4. Send `/help` via `zcode-agent.sendMessage` and stream live V4 Deltas
    let ack_help = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendMessage",
            vec![json!({
                "sessionId": sess_id,
                "workspacePath": ws.root_path,
                "text": "/help",
            })],
        )
        .await?;
    assert_eq!(ack_help["status"], json!("accepted"));

    let mut help_assistant_text = String::new();
    let mut saw_user_row = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < deadline {
        let ev_res = timeout(Duration::from_secs(2), client.next_event(stream_eid)).await;
        let Ok(Ok(ev_val)) = ev_res else {
            break;
        };
        let wire: TopicWireFrame<ConversationTopicFrame> = serde_json::from_value(ev_val)?;
        if let TopicWireFrame::Complete { frame, .. } = wire {
            if let TopicFramePayload::Deltas { deltas, .. } = frame.payload {
                for delta in deltas {
                    match delta {
                        ConversationDelta::RowAppended { row } => match *row {
                            ConversationRow::UserInput { text, .. } if text == "/help" => {
                                saw_user_row = true;
                            }
                            ConversationRow::AssistantText { text, .. } => {
                                help_assistant_text.push_str(&text);
                            }
                            _ => {}
                        },
                        ConversationDelta::RowDelta { append, .. } => {
                            help_assistant_text.push_str(&append);
                        }
                        ConversationDelta::RowUpserted { row } => {
                            if let ConversationRow::AssistantText { text, .. } = *row {
                                if text.len() > help_assistant_text.len() {
                                    help_assistant_text = text;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if saw_user_row && help_assistant_text.contains("/compact") {
            break;
        }
    }
    assert!(saw_user_row, "expected V4 UserInput row delta for /help");
    assert!(
        help_assistant_text.contains("/compact"),
        "expected /help response containing /compact, got: {help_assistant_text:?}"
    );

    // 5. Send `/economizer status` via V4 `sendConversationCommandV4`
    let ack_econ = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-econ-status-1",
                    "clientId": "android-webview-e2e",
                    "sessionId": sess_id,
                    "type": "sendMessage",
                    "payload": {
                        "text": "/economizer status",
                        "mode": "build",
                        "requestedDelivery": "startNow",
                    },
                    "issuedAt": current_unix_ms(),
                }
            })],
        )
        .await?;
    assert_eq!(ack_econ["status"], json!("accepted"));

    let mut econ_assistant_text = String::new();
    let deadline2 = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < deadline2 {
        let ev_res = timeout(Duration::from_secs(2), client.next_event(stream_eid)).await;
        let Ok(Ok(ev_val)) = ev_res else {
            break;
        };
        let wire: TopicWireFrame<ConversationTopicFrame> = serde_json::from_value(ev_val)?;
        if let TopicWireFrame::Complete { frame, .. } = wire {
            if let TopicFramePayload::Deltas { deltas, .. } = frame.payload {
                for delta in deltas {
                    match delta {
                        ConversationDelta::RowAppended { row } => {
                            if let ConversationRow::AssistantText { text, .. } = *row {
                                econ_assistant_text.push_str(&text);
                            }
                        }
                        ConversationDelta::RowDelta { append, .. } => {
                            econ_assistant_text.push_str(&append);
                        }
                        ConversationDelta::RowUpserted { row } => {
                            if let ConversationRow::AssistantText { text, .. } = *row {
                                if text.contains("Economizer") || text.contains("economizer") {
                                    econ_assistant_text = text;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if econ_assistant_text.contains("Economizer") || econ_assistant_text.contains("economizer") {
            break;
        }
    }
    assert!(
        econ_assistant_text.contains("Economizer") || econ_assistant_text.contains("economizer"),
        "expected /economizer status response over V4 stream, got: {econ_assistant_text:?}"
    );

    // 6. Verify `conversationRowsRangeV4` projects persisted SQLite history rows
    let range_val = client
        .call(
            channel_names::ZCODE_AGENT,
            "conversationRowsRangeV4",
            vec![json!({
                "sessionId": sess_id,
                "limit": 50,
            })],
        )
        .await?;
    let range_res: V4ConversationRowsRangeResult = serde_json::from_value(range_val)?;
    assert!(
        !range_res.rows.is_empty(),
        "expected persisted V4 conversation rows in SQLite"
    );

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_usage_stats_extensions_sel_plugins_and_jailed_files() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Seed real SQLite usage + economizer ledger + SEL entry
    let sess = client
        .call(
            channel_names::ZCODE_SESSION,
            "createSession",
            vec![json!({ "workspaceId": ws.id, "title": "Stats Session" })],
        )
        .await?;
    let sess_id = sess["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();

    let now_ms = current_unix_ms();
    daemon.storage.insert_usage_event(&UsageEventRecord {
        id: "ue-1".to_string(),
        session_id: sess_id.clone(),
        workspace_id: ws.id.clone(),
        provider_profile_id: "default-byok".to_string(),
        model_id: "gpt-4o".to_string(),
        fresh_input_tokens: 1_200,
        output_tokens: 450,
        cache_read_tokens: 2_800,
        cache_write_tokens: 200,
        cache_write_1h_tokens: 0,
        effective_tokens: 1_850.0,
        saved_tokens: 2_200,
        estimated_cost_usd: 0.012,
        created_at_ms: now_ms,
    })?;
    daemon
        .storage
        .insert_economizer_ledger(&EconomizerLedgerRecord {
            id: "el-1".to_string(),
            session_id: sess_id.clone(),
            workspace_id: ws.id.clone(),
            kind: "session".to_string(),
            model_id: "gpt-4o".to_string(),
            requests: 2,
            turns: 1,
            raw_input_tokens: 1_200,
            output_tokens: 450,
            cache_read_tokens: 2_800,
            cache_write_tokens: 200,
            effective_tokens: 1_850.0,
            saved_tokens: 2_200,
            nudges: 1,
            injected_chars: 120,
            priced_by: "table".to_string(),
            imported: false,
            payload_json: "{}".to_string(),
            created_at_ms: now_ms,
        })?;
    daemon
        .sel
        .lock()
        .map_err(|_| anyhow!("sel lock poisoned"))?
        .append(
            "policy_evaluated",
            &sess_id,
            "read_file",
            "Evaluated jailed file read policy",
            "allow",
        )?;

    // 2. Verify `usage-stats.getAppUsageSnapshot` returns real KPIs + heatmap + daily model trend
    let usage = client
        .call(
            channel_names::USAGE_STATS,
            "getAppUsageSnapshot",
            vec![json!({ "range": "7d" })],
        )
        .await?;
    assert_eq!(usage["range"], json!("7d"));
    assert_eq!(usage["summary"]["totalTokens"], json!(4_650));
    assert_eq!(usage["summary"]["savedTokens"], json!(2_200));
    assert!(usage["summary"]["cacheHitRate"].as_f64().unwrap_or(0.0) > 0.5);
    assert!(
        !usage["heatmap"]["weeks"]
            .as_array()
            .unwrap_or(&Vec::new())
            .is_empty(),
        "expected populated heatmap weeks"
    );
    assert_eq!(
        usage["models"]
            .as_array()
            .and_then(|m| m.first())
            .and_then(|m| m["modelId"].as_str()),
        Some("gpt-4o")
    );
    assert!(
        !usage["dailyModelUsage"]
            .as_array()
            .unwrap_or(&Vec::new())
            .is_empty()
    );

    // 3. Verify `androidcode-extensions` snapshot + actions + SEL chain verification
    let ext = client
        .call(
            channel_names::ANDROIDCODE_EXTENSIONS,
            "getSnapshot",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    assert_eq!(ext["economizer"]["enabled"], json!(true));
    assert_eq!(ext["economizer"]["tokensSaved"], json!(2_200));
    assert_eq!(ext["economizer"]["shadowMode"], json!(false));
    assert_eq!(ext["modsSecurity"]["selChainValid"], json!(true));
    assert!(
        ext["modsSecurity"]["selTotalEntries"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );

    let ext_shadow = client
        .call(
            channel_names::ANDROIDCODE_EXTENSIONS,
            "economizer.setShadowMode",
            vec![json!({ "workspaceId": ws.id, "shadowMode": true })],
        )
        .await?;
    assert_eq!(ext_shadow["economizer"]["shadowMode"], json!(true));

    let ext_paused = client
        .call(
            channel_names::ANDROIDCODE_EXTENSIONS,
            "crew.pauseAll",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    assert_eq!(ext_paused["crew"]["pausedAll"], json!(true));

    let ext_resumed = client
        .call(
            channel_names::ANDROIDCODE_EXTENSIONS,
            "crew.resumeAll",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    assert_eq!(ext_resumed["crew"]["pausedAll"], json!(false));

    let ext_sel = client
        .call(
            channel_names::ANDROIDCODE_EXTENSIONS,
            "security.verifySelChain",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    assert_eq!(ext_sel["modsSecurity"]["selChainValid"], json!(true));
    assert_eq!(
        ext_sel["modsSecurity"]["selVerification"]["valid"],
        json!(true)
    );

    // 4. Verify 12 built-in plugins + enable/disable persistence
    let plugins_ov = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "getPluginsOverview",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    let plugin_items = plugins_ov["plugins"]
        .as_array()
        .ok_or_else(|| anyhow!("missing plugins array"))?;
    assert!(
        plugin_items.len() >= 12,
        "expected >= 12 built-in plugins, got {}",
        plugin_items.len()
    );
    assert_eq!(plugins_ov["capability"]["supported"], json!(true));
    let toggle_plugin_id = plugin_items
        .iter()
        .find_map(|p| {
            let id = p["id"].as_str()?;
            (!id.contains("safety-core")).then(|| id.to_string())
        })
        .ok_or_else(|| anyhow!("no toggleable plugin found"))?;
    let toggle_res = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "setPluginEnabled",
            vec![json!({
                "workspaceId": ws.id,
                "pluginId": toggle_plugin_id,
                "enabled": false,
            })],
        )
        .await?;
    assert_eq!(toggle_res["ok"], json!(true));
    assert_eq!(toggle_res["enabled"], json!(false));
    assert_eq!(toggle_res["plugin"]["enabled"], json!(false));

    let refreshed_ov = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "getPluginsOverview",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    let refreshed_plugins = refreshed_ov["plugins"]
        .as_array()
        .ok_or_else(|| anyhow!("missing refreshed plugins array"))?;
    let toggled = refreshed_plugins
        .iter()
        .find(|p| p["id"] == json!(toggle_plugin_id))
        .ok_or_else(|| anyhow!("toggled plugin missing"))?;
    assert_eq!(toggled["enabled"], json!(false));

    // Safety-core invariant: cannot be disabled
    let safety_res = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "setPluginEnabled",
            vec![json!({
                "workspaceId": ws.id,
                "pluginId": "builtin:safety-core",
                "enabled": false,
            })],
        )
        .await?;
    assert_eq!(safety_res["enabled"], json!(true));

    // 5. Verify jailed `file` write/read + path traversal rejection
    client
        .call(
            channel_names::FILE,
            "writeFile",
            vec![json!({
                "workspaceId": ws.id,
                "path": "hello.txt",
                "content": "hello from zcode bridge",
            })],
        )
        .await?;
    let read_res = client
        .call(
            channel_names::FILE,
            "readTextFile",
            vec![json!({
                "workspaceId": ws.id,
                "path": "hello.txt",
            })],
        )
        .await?;
    assert_eq!(read_res["content"], json!("hello from zcode bridge"));

    // Escape attempt must be rejected by WorkspaceJail
    client
        .call_expect_err(
            channel_names::FILE,
            "readTextFile",
            vec![json!({
                "workspaceId": ws.id,
                "path": "../../../../etc/passwd",
            })],
        )
        .await?;

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn wave_a_handlers_steer_delivery_and_mcp_env_headers_preservation() -> Result<()> {
    // 1. Verify `parse_prompt_delivery_and_mode` supports real InboxMode::Steer
    assert_eq!(
        parse_prompt_delivery_and_mode("fix bug".to_string(), "steer".to_string()),
        ("fix bug".to_string(), "build".to_string(), InboxMode::Steer)
    );
    assert_eq!(
        parse_prompt_delivery_and_mode("fix bug".to_string(), "plan:steer".to_string()),
        ("fix bug".to_string(), "plan".to_string(), InboxMode::Steer)
    );
    assert_eq!(
        parse_prompt_delivery_and_mode("/steer pivot to unit tests".to_string(), "build".to_string()),
        (
            "pivot to unit tests".to_string(),
            "build".to_string(),
            InboxMode::Steer
        )
    );
    assert_eq!(
        parse_prompt_delivery_and_mode("[steer] check imports".to_string(), "plan".to_string()),
        (
            "check imports".to_string(),
            "plan".to_string(),
            InboxMode::Steer
        )
    );
    assert_eq!(
        parse_prompt_delivery_and_mode("normal prompt".to_string(), "build".to_string()),
        (
            "normal prompt".to_string(),
            "build".to_string(),
            InboxMode::Queue
        )
    );

    // 2. Verify MCP env & headers persist and are NEVER wiped by subsequent Protobuf McpServerUpsert
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;

    let mut env_map = BTreeMap::new();
    env_map.insert("MCP_TOKEN_KEY".to_string(), "alpha-123".to_string());
    let mut headers_map = BTreeMap::new();
    headers_map.insert("X-Custom-Tenant".to_string(), "tenant-42".to_string());

    let mcp_id = daemon
        .upsert_mcp_server_with_env_headers(
            &ws.id,
            Some("mcp-preserve-1"),
            "Custom MCP".to_string(),
            McpTransportKind::StreamableHttp,
            "http://127.0.0.1:9999/mcp".to_string(),
            Vec::new(),
            true,
            Some(env_map.clone()),
            Some(headers_map.clone()),
        )
        .await
        .map_err(|e| anyhow!(e))?;
    assert_eq!(mcp_id, "mcp-preserve-1");

    // Verify stored JSON round-trips both env and headers
    let rec1 = daemon
        .storage
        .list_mcp_servers(&ws.id)?
        .into_iter()
        .find(|m| m.id == mcp_id)
        .ok_or_else(|| anyhow!("missing MCP record"))?;
    let (parsed_env1, parsed_hdr1) = parse_mcp_env_and_headers(&rec1.env_json);
    assert_eq!(parsed_env1, env_map);
    assert_eq!(parsed_hdr1, headers_map);

    // Now invoke Protobuf McpServerUpsert (which carries no env/headers fields) on the same server ID
    let resp: ServerEnvelope = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 77,
            payload: Some(client_envelope::Payload::McpServerUpsert(
                McpServerUpsertRequest {
                    workspace_id: ws.id.clone(),
                    server: Some(McpServerConfig {
                        id: mcp_id.clone(),
                        name: "Custom MCP Updated".to_string(),
                        transport: "streamable_http".to_string(),
                        command_or_url: "http://127.0.0.1:9999/mcp-v2".to_string(),
                        args: Vec::new(),
                        enabled: true,
                        status: String::new(),
                    }),
                },
            )),
        })
        .await;
    match resp.payload {
        Some(server_envelope::Payload::Ack(ack)) => assert!(ack.ok, "expected ok ack"),
        other => bail!("expected Ack response for McpServerUpsert, got {other:?}"),
    }

    // Existing env & headers MUST still be preserved in SQLite!
    let rec2 = daemon
        .storage
        .list_mcp_servers(&ws.id)?
        .into_iter()
        .find(|m| m.id == mcp_id)
        .ok_or_else(|| anyhow!("missing updated MCP record"))?;
    assert_eq!(rec2.name, "Custom MCP Updated");
    let (parsed_env2, parsed_hdr2) = parse_mcp_env_and_headers(&rec2.env_json);
    assert_eq!(parsed_env2, env_map);
    assert_eq!(parsed_hdr2, headers_map);

    // Sanity check legacy flat-map serialization helper
    let raw = serialize_mcp_env_and_headers(&env_map, &headers_map);
    assert_eq!(parse_mcp_env_and_headers(&raw), (env_map, headers_map));

    Ok(())
}

#[tokio::test]
async fn ws_bridge_provider_overlay_and_reference_catalogs() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Verify providerTemplates schema: strict zh-CN / en-US templateNameMap & builtin logo
    let initial_view = client
        .call(channel_names::PROVIDER_SETTINGS, "getView", Vec::new())
        .await?;
    let templates = initial_view["providerTemplates"]
        .as_array()
        .ok_or_else(|| anyhow!("missing providerTemplates array"))?;
    assert_eq!(templates.len(), 37);
    for tpl in templates {
        let name_map = tpl["templateNameMap"]
            .as_object()
            .ok_or_else(|| anyhow!("missing templateNameMap"))?;
        assert!(name_map.contains_key("en-US"));
        assert!(name_map.contains_key("zh-CN"));
        assert!(
            !name_map.contains_key("en") && !name_map.contains_key("zh"),
            "templateNameMap must only contain strict zh-CN / en-US keys"
        );
        assert_eq!(tpl["config"]["logo"]["type"], json!("builtin"));
        assert!(tpl["config"]["logo"]["key"].as_str().is_some_and(|k| !k.is_empty()));
    }

    // 2. Create personal provider -> save overlay API key -> readback (NEVER echoing raw secret!)
    let created = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "deepseek",
                "providerName": "DeepSeek Local",
                "locale": "en-US",
            })],
        )
        .await?;
    let provider_id = created["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();

    let api_key_secret = "sk-deepseek-overlay-secret-do-not-echo-42";
    let overlay_view = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "savePersonalProviderOverlay",
            vec![
                json!(provider_id),
                json!({
                    "access": { "type": "api-key", "apiKey": api_key_secret },
                    "api": { "type": "openai-chat-completions", "baseUrl": "https://api.deepseek.com/v1" },
                }),
                json!({ "providerName": "DeepSeek Updated", "enabled": true }),
            ],
        )
        .await?;
    // Local authenticated providerSettings view preserves the stored API key so the Settings
    // password input keeps its real length and the eye toggle can reveal it.
    let overlay_provider = overlay_view["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(provider_id)))
        .ok_or_else(|| anyhow!("updated provider not found in overlay view"))?;
    assert_eq!(
        overlay_provider["effectiveConfig"]["access"]["apiKey"],
        json!(api_key_secret)
    );

    let readback_view = client
        .call(channel_names::PROVIDER_SETTINGS, "getView", Vec::new())
        .await?;
    let provider = readback_view["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(provider_id)))
        .ok_or_else(|| anyhow!("created provider not found on readback"))?;
    assert_eq!(provider["providerName"], json!("DeepSeek Updated"));
    assert_eq!(provider["hasSecret"], json!(true));
    assert_eq!(
        provider["effectiveConfig"]["group"],
        json!("standard-personal")
    );
    assert_eq!(
        provider["effectiveConfig"]["access"]["type"],
        json!("api-key")
    );
    assert_eq!(
        provider["effectiveConfig"]["access"]["apiKey"],
        json!(api_key_secret)
    );

    // Verify nested ModelConfigObject schema on provider models
    let first_model = provider["models"]
        .as_array()
        .and_then(|arr| arr.first())
        .ok_or_else(|| anyhow!("expected builtin models for deepseek template"))?;
    assert!(
        first_model["effectiveConfig"]["properties"]["contextWindow"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert!(
        first_model["effectiveConfig"]["optionSpecs"]["maxOutputTokens"]["max"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    assert!(
        !first_model["effectiveConfig"]["optionSpecs"]["reasoningLevel"]["values"]
            .as_array()
            .map(Vec::is_empty)
            .unwrap_or(true)
    );
    assert!(
        first_model["effectiveBuiltinConfig"]["properties"]["contextWindow"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );

    // Non-key overlay save sending back masked sentinel MUST preserve real secret
    let _ = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "savePersonalProviderOverlay",
            vec![
                json!(provider_id),
                json!({
                    "access": { "type": "api-key", "apiKey": "••••••••" },
                    "api": { "type": "openai-chat-completions", "baseUrl": "https://api.deepseek.com" },
                }),
                json!({ "providerName": "DeepSeek Preserved" }),
            ],
        )
        .await?;
    let stored_profile = daemon
        .storage
        .list_provider_profiles()?
        .into_iter()
        .find(|p| p.id == provider_id)
        .ok_or_else(|| anyhow!("stored profile missing"))?;
    let secret_after_preserve = daemon
        .secrets
        .get(&stored_profile.credential_ref)
        .map(|s| s.as_str().to_string());
    assert_eq!(secret_after_preserve.as_deref(), Some(api_key_secret));

    // Add personal model with nested config + verify modelSelection.getView({ selection })
    let after_add = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "addPersonalModel",
            vec![
                json!(provider_id),
                json!("deepseek-custom-v3"),
                json!({
                    "properties": {
                        "contextWindow": 131072,
                        "inputFormat": { "supportsImage": true },
                        "supportsToolCall": true,
                    },
                    "optionSpecs": {
                        "maxOutputTokens": { "max": 8192 },
                        "reasoningLevel": { "values": ["disabled", "high"] },
                    }
                }),
            ],
        )
        .await?;
    let added_model = after_add["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(provider_id)))
        .and_then(|p| p["models"].as_array())
        .and_then(|ms| ms.iter().find(|m| m["modelId"] == json!("deepseek-custom-v3")))
        .ok_or_else(|| anyhow!("added personal model missing"))?;
    assert_eq!(
        added_model["effectiveConfig"]["properties"]["contextWindow"],
        json!(131072)
    );
    assert_eq!(
        added_model["effectiveConfig"]["optionSpecs"]["maxOutputTokens"]["max"],
        json!(8192)
    );

    let sel_valid = client
        .call(
            channel_names::MODEL_SELECTION,
            "getView",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "deepseek-custom-v3",
                }
            })],
        )
        .await?;
    assert_eq!(
        sel_valid["effectiveSelection"]["modelId"],
        json!("deepseek-custom-v3")
    );
    assert!(sel_valid.get("selectionIssue").is_none());

    let sel_missing = client
        .call(
            channel_names::MODEL_SELECTION,
            "getView",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "nonexistent-model-xyz",
                }
            })],
        )
        .await?;
    assert_eq!(sel_missing["selectionIssue"], json!("model-not-found"));

    // 3. Verify `getPluginReferenceCatalog` `{ authority, plugins }`
    let plugin_ref_ws = client
        .call(
            channel_names::ZCODE_AGENT,
            "getPluginReferenceCatalog",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(plugin_ref_ws["authority"], json!("workspace"));
    let ref_plugins = plugin_ref_ws["plugins"]
        .as_array()
        .ok_or_else(|| anyhow!("missing plugins array in getPluginReferenceCatalog"))?;
    assert!(ref_plugins.len() >= 12);
    let sample_plugin = &ref_plugins[0];
    assert!(sample_plugin["pluginId"].as_str().is_some());
    assert!(sample_plugin["name"].as_str().is_some());
    assert!(sample_plugin["marketplace"].as_str().is_some());
    assert!(sample_plugin["conflictingPluginIds"].is_array());
    assert!(sample_plugin["skillQualifiedNames"].is_array());
    assert!(sample_plugin["mcpServerNames"].is_array());
    assert!(sample_plugin["subagentNames"].is_array());

    let plugin_ref_sess = client
        .call(
            channel_names::ZCODE_AGENT,
            "getPluginReferenceCatalog",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": "sess-ref-1" })],
        )
        .await?;
    assert_eq!(plugin_ref_sess["authority"], json!("session"));

    // 4. Verify `getSkillReferenceCatalog` `{ authority, skills }`
    let skill_ref = client
        .call(
            channel_names::ZCODE_AGENT,
            "getSkillReferenceCatalog",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(skill_ref["authority"], json!("workspace"));
    let ref_skills = skill_ref["skills"]
        .as_array()
        .ok_or_else(|| anyhow!("missing skills array in getSkillReferenceCatalog"))?;
    assert!(!ref_skills.is_empty());
    let sample_skill = &ref_skills[0];
    assert!(sample_skill["id"].as_str().is_some());
    assert!(sample_skill["name"].as_str().is_some());
    assert!(sample_skill["path"].as_str().is_some());
    assert_eq!(sample_skill["enabled"], json!(true));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_local_settings_sections_parity() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Subagents (`agents`, `userAgents`, `pluginAgents`, `capability`, CRUD)
    let subagents_list = client
        .call(
            channel_names::SUBAGENTS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(subagents_list["agents"].is_array());
    assert!(subagents_list["userAgents"].is_array());
    assert!(subagents_list["pluginAgents"].is_array());
    assert_eq!(
        subagents_list["capability"]["userScopeAvailable"],
        json!(true)
    );
    let created_agent = client
        .call(
            channel_names::SUBAGENTS,
            "createAgent",
            vec![json!({
                "workspacePath": ws.root_path,
                "scope": "user",
                "config": {
                    "name": "qa-reviewer",
                    "description": "Reviews diffs carefully",
                    "systemPrompt": "Check edge cases."
                }
            })],
        )
        .await?;
    let agent_path = created_agent["agent"]["path"]
        .as_str()
        .ok_or_else(|| anyhow!("missing created agent path"))?
        .to_string();
    let subagents_after = client
        .call(
            channel_names::SUBAGENTS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(subagents_after["userAgents"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|a| a["name"] == json!("qa-reviewer")));
    let _ = client
        .call(
            channel_names::SUBAGENTS,
            "deleteAgent",
            vec![json!({ "workspacePath": ws.root_path, "filePath": agent_path })],
        )
        .await?;

    // 2. Commands (`commands`, `userCommands`, `pluginCommands`, `capability`, CRUD)
    let cmds_list = client
        .call(
            channel_names::COMMANDS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(cmds_list["commands"].is_array());
    assert!(cmds_list["userCommands"].is_array());
    assert!(cmds_list["pluginCommands"].is_array());
    assert_eq!(cmds_list["capability"]["userScopeAvailable"], json!(true));
    let written_cmd = client
        .call(
            channel_names::COMMANDS,
            "writeCommandFile",
            vec![json!({
                "workspacePath": ws.root_path,
                "scope": "user",
                "name": "smoke-check",
                "description": "Run local smoke checks",
                "prompt": "Run cargo test"
            })],
        )
        .await?;
    assert!(written_cmd["filePath"].as_str().is_some());

    // 3. Skills (`skills` with `body`, `capability`, `diagnostics`)
    let skills_list = client
        .call(
            channel_names::SKILLS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(skills_list["skills"].is_array());
    assert!(skills_list["diagnostics"].is_array());
    assert_eq!(skills_list["capability"]["userScopeAvailable"], json!(true));
    if let Some(first_skill) = skills_list["skills"].as_array().and_then(|a| a.first()) {
        assert!(first_skill["body"].is_string());
    }

    // 4. Hooks (`loadHooks` + `saveHooks`)
    let save_hooks = client
        .call(
            channel_names::HOOKS,
            "saveHooks",
            vec![json!({
                "workspacePath": ws.root_path,
                "hooksEnabled": true,
                "hooks": [{
                    "id": "user-hook-1",
                    "event": "PreToolUse",
                    "type": "command",
                    "command": "echo ok",
                    "enabled": true,
                    "editable": true,
                    "location": { "source": "zcode", "scope": "user", "path": "hooks.json" }
                }]
            })],
        )
        .await?;
    assert_eq!(save_hooks["success"], json!(true));
    let hooks_loaded = client
        .call(
            channel_names::HOOKS,
            "loadHooks",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(hooks_loaded["hooks"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|h| h["id"] == json!("user-hook-1")));

    // 5. MCP Directory & Workspace Statuses (`servers` array + `statuses` map)
    let mcp_save = client
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({
                "workspacePath": ws.root_path,
                "name": "local-echo",
                "config": { "type": "http", "url": "http://127.0.0.1:8765/mcp" },
                "enabled": true,
            })],
        )
        .await?;
    assert_eq!(mcp_save["success"], json!(true));
    let mcp_loaded = client
        .call(
            channel_names::ZCODE_AGENT,
            "loadMcpFromUserDirectory",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(mcp_loaded["servers"].is_array());
    assert!(mcp_loaded["servers"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s["name"] == json!("local-echo")));
    let mcp_statuses = client
        .call(
            channel_names::ZCODE_AGENT,
            "listWorkspaceMcpServerStatuses",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(mcp_statuses["statuses"]["local-echo"]["transport"] == json!("http"));
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({ "action": "delete", "name": "local-echo" })],
        )
        .await?;
    let mcp_after_delete = client
        .call(
            channel_names::ZCODE_AGENT,
            "loadMcpFromUserDirectory",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(!mcp_after_delete["servers"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s["name"] == json!("local-echo")));

    // 6. Project Management (`deleteProject`, `restoreProject`, `measureProjectData`)
    let _ = client
        .call(channel_names::PROJECT, "deleteProject", vec![json!(ws.id)])
        .await?;
    let tree_active = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    assert!(!tree_active["projects"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|p| p["id"] == json!(ws.id)));
    let tree_all = client
        .call(
            channel_names::PROJECT,
            "readTree",
            vec![json!({ "includeDeleted": true })],
        )
        .await?;
    assert!(tree_all["projects"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|p| p["id"] == json!(ws.id) && p["deleted"] == json!(true)));
    let restored = client
        .call(channel_names::PROJECT, "restoreProject", vec![json!(ws.id)])
        .await?;
    assert_eq!(restored["deleted"], json!(false));
    let measured = client
        .call(
            channel_names::PROJECT,
            "measureProjectData",
            vec![json!([ws.id])],
        )
        .await?;
    assert_eq!(
        measured["projects"].as_array().map(Vec::len).unwrap_or(0),
        1
    );

    // 7. Worktrees, Archives, Automations, SavedWorkflows, WorkspaceFileSearch, UsageStats
    let start_refs = client
        .call(
            channel_names::MANAGED_WORKTREES,
            "listStartRefs",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(start_refs["localBranches"].is_array());
    assert!(start_refs["remoteBranches"].is_array());

    let wt_inv = client
        .call(
            channel_names::MANAGED_WORKTREE_INVENTORY,
            "listWorktrees",
            Vec::new(),
        )
        .await?;
    assert!(wt_inv.is_array());

    let auto_created = client
        .call(
            channel_names::ZCODE_AGENT,
            "createAutomation",
            vec![json!({
                "workspacePath": ws.root_path,
                "title": "Nightly Audit",
                "cronExpr": "0 3 * * *",
                "prompt": "Run checks",
            })],
        )
        .await?;
    let auto_id = auto_created["automationId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing automationId"))?
        .to_string();
    assert_eq!(auto_created["title"], json!("Nightly Audit"));
    assert_eq!(auto_created["lifecycleStatus"], json!("active"));
    let auto_paused = client
        .call(
            channel_names::ZCODE_AGENT,
            "setAutomationEnabled",
            vec![json!({ "automationId": auto_id, "enabled": false })],
        )
        .await?;
    assert_eq!(auto_paused["lifecycleStatus"], json!("paused"));

    let saved_wf = client
        .call(
            channel_names::ZCODE_AGENT,
            "listSavedWorkflows",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(saved_wf["workflows"].is_array());
    assert!(saved_wf["invalid"].is_array());
    assert!(saved_wf["dir"].as_str().is_some_and(|d| !d.is_empty()));

    let ignore_transform = client
        .call(
            channel_names::FILE,
            "applyWorkspaceFileSearchIgnoreTransform",
            vec![json!({ "rootPath": ws.root_path, "transform": "reset-defaults" })],
        )
        .await?;
    assert!(ignore_transform["content"].as_str().is_some());

    let del_preview = client
        .call(
            channel_names::ZCODE_TASK,
            "previewArchivedTaskDeletions",
            vec![json!({ "tasks": [{ "taskId": "missing-task-1", "workspacePath": ws.root_path }] })],
        )
        .await?;
    assert_eq!(
        del_preview["results"][0]["preview"]["blockedReason"],
        json!("not-found")
    );

    let app_usage = client
        .call(
            channel_names::USAGE_STATS,
            "getAppUsageSnapshot",
            vec![json!({ "range": "7d", "timeZone": "UTC" })],
        )
        .await?;
    assert_eq!(app_usage["source"], json!("agent-db"));
    assert!(app_usage["heatmap"]["weeks"].is_array());
    assert!(app_usage["dailyModelUsage"].is_array());
    assert!(app_usage["models"].is_array());
    assert!(app_usage["tools"].is_array());

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_model_selection_reasoning_level_and_switch_model_config() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Add Anthropic personal provider with secret; verify default model picks an enabled model
    //    (claude-sonnet-5-5), masked apiKey sentinel is present on config.access, and raw secret never leaks.
    let secret = "sk-ant-test-secret-never-echo-4242";
    let created = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "anthropic",
                "providerName": "Anthropic",
                "apiKey": secret,
            })],
        )
        .await?;
    let provider_id = created["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();

    // 2. model-selection.getView() with no selection returns preferredSelection & effectiveSelection
    //    with valid options.reasoningLevel and zero selectionIssue.
    let initial_view = client
        .call(channel_names::MODEL_SELECTION, "getView", Vec::new())
        .await?;
    assert!(!serde_json::to_string(&initial_view)?.contains(secret));
    let anth_provider = initial_view["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(provider_id)))
        .ok_or_else(|| anyhow!("Anthropic provider missing from model-selection.getView"))?;
    assert_eq!(anth_provider["config"]["access"]["type"], json!("api-key"));
    assert_eq!(anth_provider["config"]["access"]["apiKey"], json!("••••••••"));
    assert_eq!(
        initial_view["preferredSelection"]["providerId"],
        json!(provider_id)
    );
    assert_eq!(
        initial_view["preferredSelection"]["modelId"],
        json!("claude-sonnet-5-5")
    );
    assert_eq!(
        initial_view["preferredSelection"]["options"]["reasoningLevel"],
        json!("max")
    );
    assert_eq!(
        initial_view["effectiveSelection"]["options"]["reasoningLevel"],
        json!("max")
    );
    assert!(initial_view.get("selectionIssue").is_none());

    // 3. Passing selection WITHOUT options.reasoningLevel (e.g. stale draft or newly picked model)
    //    MUST auto-populate a valid options.reasoningLevel with ZERO selectionIssue (no blue (i) warning!).
    let sonnet_no_opts = client
        .call(
            channel_names::MODEL_SELECTION,
            "getView",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "claude-sonnet-5-5"
                }
            })],
        )
        .await?;
    assert_eq!(
        sonnet_no_opts["effectiveSelection"]["options"]["reasoningLevel"],
        json!("max")
    );
    assert!(sonnet_no_opts.get("selectionIssue").is_none());

    let haiku_no_opts = client
        .call(
            channel_names::MODEL_SELECTION,
            "getView",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "claude-haiku-5-5"
                }
            })],
        )
        .await?;
    let haiku_levels = haiku_no_opts["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(provider_id)))
        .and_then(|p| p["models"].as_array())
        .and_then(|ms| ms.iter().find(|m| m["modelId"] == json!("claude-haiku-5-5")))
        .and_then(|m| m["config"]["optionSpecs"]["reasoningLevel"]["values"].as_array())
        .ok_or_else(|| anyhow!("missing claude-haiku-5-5 optionSpecs.reasoningLevel.values"))?;
    let haiku_eff = haiku_no_opts["effectiveSelection"]["options"]["reasoningLevel"]
        .as_str()
        .ok_or_else(|| anyhow!("missing effectiveSelection.options.reasoningLevel for haiku"))?;
    assert!(
        haiku_levels.iter().any(|v| v.as_str() == Some(haiku_eff)),
        "haiku effective reasoningLevel '{haiku_eff}' not in {haiku_levels:?}"
    );
    assert_eq!(haiku_eff, "max");
    assert!(haiku_no_opts.get("selectionIssue").is_none());

    // 4. Passing explicit valid options.reasoningLevel preserves the exact requested effort.
    let sonnet_medium = client
        .call(
            channel_names::MODEL_SELECTION,
            "getView",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "claude-sonnet-5-5",
                    "options": { "reasoningLevel": "medium" }
                }
            })],
        )
        .await?;
    assert_eq!(
        sonnet_medium["effectiveSelection"]["options"]["reasoningLevel"],
        json!("medium")
    );
    assert!(sonnet_medium.get("selectionIssue").is_none());

    // 5. setSelection persists reasoningLevel onto preferredSelection.
    let set_view = client
        .call(
            channel_names::MODEL_SELECTION,
            "setSelection",
            vec![json!({
                "selection": {
                    "providerId": provider_id,
                    "modelId": "claude-sonnet-5-5",
                    "options": { "reasoningLevel": "high" }
                }
            })],
        )
        .await?;
    assert_eq!(
        set_view["preferredSelection"]["options"]["reasoningLevel"],
        json!("high")
    );

    // 6. zcode-session.readWorkspacePresentation returns strict schema-valid workspace presentation.
    let pres = client
        .call(
            channel_names::ZCODE_SESSION,
            "readWorkspacePresentation",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(pres["workspace"]["workspacePath"], json!(ws.root_path));
    assert_eq!(pres["workspace"]["workspaceKey"], json!(ws.root_path));
    assert_eq!(pres["mode"], json!("build"));
    assert!(pres["slashCommands"].is_array());

    // 7. subscribeWorkspaceConfigV4 emits real resolved thought_level (NEVER bogus "default").
    let cfg_event_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicWorkspaceConfigFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let _cfg_sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeWorkspaceConfigV4",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let cfg_wire = client.next_event(cfg_event_id).await?;
    let cfg_opts = cfg_wire["frame"]["payload"]["snapshot"]["config"]["configOptions"]
        .as_array()
        .ok_or_else(|| anyhow!("missing workspace configOptions"))?;
    let thought_opt = cfg_opts
        .iter()
        .find(|o| o["id"] == json!("thought_level"))
        .ok_or_else(|| anyhow!("thought_level missing from workspace configOptions"))?;
    let cur_thought = thought_opt["currentValue"]
        .as_str()
        .ok_or_else(|| anyhow!("thought_level.currentValue not a string"))?;
    assert_ne!(cur_thought, "default");
    assert!(!cur_thought.is_empty());

    // 8. V4 conversation snapshot + switchModelConfig emits StatePatch with updated reasoningLevel.
    let conv_event_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let create_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-effort-1",
                    "clientId": "test-client",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": {
                        "workspaceId": ws.root_path,
                        "config": {
                            "mode": "build",
                            "modelSelection": {
                                "providerId": provider_id,
                                "modelId": "claude-sonnet-5-5",
                                "options": { "reasoningLevel": "medium" }
                            }
                        }
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(create_ack["status"], json!("accepted"));
    let session_id = create_ack["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();

    let _sub_res: V4ConversationSubscribeResult = serde_json::from_value(
        client
            .call(
                channel_names::ZCODE_AGENT,
                "subscribeConversationV4",
                vec![json!({ "workspacePath": ws.root_path, "sessionId": session_id })],
            )
            .await?,
    )?;
    let init_wire: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(client.next_event(conv_event_id).await?)?;
    match init_wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Snapshot { snapshot } => {
                assert_eq!(snapshot.config.thought, "medium");
                assert_eq!(
                    snapshot
                        .config
                        .model_selection
                        .as_ref()
                        .and_then(|v| v["options"]["reasoningLevel"].as_str()),
                    Some("medium")
                );
                assert!(snapshot.runtime_initialization.is_some());
            }
            other => bail!("expected initial Snapshot, got {other:?}"),
        },
        other => bail!("expected Complete frame, got {other:?}"),
    }

    // Switch effort via switchModelConfig -> accepted + StateUpdated delta emitted.
    let switch_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-switch-effort-1",
                    "clientId": "test-client",
                    "sessionId": session_id,
                    "type": "switchModelConfig",
                    "payload": {
                        "provider": provider_id,
                        "model": "claude-sonnet-5-5",
                        "thought": "xhigh"
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(switch_ack["status"], json!("accepted"));

    let delta_wire: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(client.next_event(conv_event_id).await?)?;
    match delta_wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Deltas { deltas } => {
                let updated_cfg = deltas.iter().find_map(|d| match d {
                    ConversationDelta::StateUpdated { patch } => patch.config.as_ref(),
                    _ => None,
                });
                let cfg = updated_cfg
                    .ok_or_else(|| anyhow!("missing StateUpdated config patch after switchModelConfig"))?;
                assert_eq!(cfg.thought, "xhigh");
                assert_eq!(
                    cfg.model_selection
                        .as_ref()
                        .and_then(|v| v["options"]["reasoningLevel"].as_str()),
                    Some("xhigh")
                );
            }
            other => bail!("expected Deltas frame after switchModelConfig, got {other:?}"),
        },
        other => bail!("expected Complete frame, got {other:?}"),
    }

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_send_text_creates_user_turn_with_source_command_id() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // Configure provider pointing at closed local port so user turn persists & streams immediately
    // without touching external network.
    let created = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "anthropic",
                "providerName": "Local Anthropic",
                "apiKey": "sk-local-test-key",
                "baseUrl": "http://127.0.0.1:1/v1",
            })],
        )
        .await?;
    let provider_id = created["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();

    let conv_event_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let create_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-send-1",
                    "clientId": "test-client",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": {
                        "workspaceId": ws.root_path,
                        "config": {
                            "mode": "build",
                            "modelSelection": {
                                "providerId": provider_id,
                                "modelId": "claude-haiku-5-5",
                                "options": { "reasoningLevel": "high" }
                            }
                        }
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    let session_id = create_ack["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();

    let _sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": session_id })],
        )
        .await?;
    // Consume initial snapshot frame
    let _init_frame = client.next_event(conv_event_id).await?;

    // Send user prompt with configured model + effort
    let send_cmd_id = "cmd-send-text-42";
    let send_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": send_cmd_id,
                    "clientId": "test-client",
                    "sessionId": session_id,
                    "type": "sendText",
                    "payload": {
                        "text": "Hello from AndroidCode integration test",
                        "mode": "build",
                        "modelSelection": {
                            "providerId": provider_id,
                            "modelId": "claude-haiku-5-5",
                            "options": { "reasoningLevel": "high" }
                        }
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(send_ack["status"], json!("accepted"));
    assert_eq!(send_ack["result"]["type"], json!("inputAccepted"));

    // Verify live V4 delta projects the UserInput row with matching sourceCommandId
    let mut saw_user_row = false;
    for _ in 0..8 {
        let ev = client.next_event(conv_event_id).await?;
        let wire: TopicWireFrame<ConversationTopicFrame> = serde_json::from_value(ev)?;
        if let TopicWireFrame::Complete { frame, .. } = wire {
            if let TopicFramePayload::Deltas { deltas } = frame.payload {
                for delta in deltas {
                    if let ConversationDelta::RowAppended { row } = delta {
                        if let ConversationRow::UserInput {
                            text,
                            source_command_id,
                            ..
                        } = *row
                        {
                            assert_eq!(text, "Hello from AndroidCode integration test");
                            assert_eq!(source_command_id.as_deref(), Some(send_cmd_id));
                            saw_user_row = true;
                            break;
                        }
                    }
                }
            }
        }
        if saw_user_row {
            break;
        }
    }
    assert!(
        saw_user_row,
        "expected V4 RowAppended UserInput delta with matching sourceCommandId"
    );

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_terminal_spawn_write_data_and_close() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Create interactive terminal via `terminal.create` matching ITerminalService contract
    let created = client
        .call(
            channel_names::TERMINAL,
            "create",
            vec![json!({
                "cols": 80,
                "rows": 24,
                "cwd": ws.root_path,
            })],
        )
        .await?;
    let term_id = created["id"]
        .as_str()
        .ok_or_else(|| anyhow!("missing terminal id"))?
        .to_string();
    assert!(!term_id.is_empty());
    assert!(created["shell"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(created["fontFamily"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(created["fontFamilySource"], json!("default"));

    // 2. Verify list & listTerminalIdsUnderPath + resize
    let under_path = client
        .call(
            channel_names::TERMINAL,
            "listTerminalIdsUnderPath",
            vec![json!({ "path": ws.root_path })],
        )
        .await?;
    assert!(under_path
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|id| id == &json!(term_id)));

    let _ = client
        .call(
            channel_names::TERMINAL,
            "resize",
            vec![json!({ "id": term_id, "cols": 100, "rows": 32 })],
        )
        .await?;

    // 3. Subscribe to onDynamicData & onDynamicExit (string arg matching ProxyChannel.toService)
    let data_ev_id = client
        .listen(channel_names::TERMINAL, "onDynamicData", json!(term_id))
        .await?;
    let exit_ev_id = client
        .listen(channel_names::TERMINAL, "onDynamicExit", json!(term_id))
        .await?;

    // 4. Write echo marker + exit into the live shell and verify live stdout + exit code
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    let _ = client
        .call(
            channel_names::TERMINAL,
            "write",
            vec![json!({
                "id": term_id,
                "data": format!("echo ANDROIDCODE_PTY_LIVE_OK{newline}exit 0{newline}")
            })],
        )
        .await?;

    let mut collected = String::new();
    for _ in 0..20 {
        let chunk_val = client.next_event(data_ev_id).await?;
        if let Some(s) = chunk_val.as_str() {
            collected.push_str(s);
            if collected.contains("ANDROIDCODE_PTY_LIVE_OK") {
                break;
            }
        }
    }
    assert!(
        collected.contains("ANDROIDCODE_PTY_LIVE_OK"),
        "expected terminal onDynamicData output to contain marker, got: {collected:?}"
    );

    let exit_code = client.next_event(exit_ev_id).await?;
    assert_eq!(exit_code, json!(0));

    // 5. Verify dispose/close cleans up a second spawned PTY
    let second = client
        .call(
            channel_names::TERMINAL,
            "spawn",
            vec![json!({ "cols": 80, "rows": 24, "cwd": ws.root_path })],
        )
        .await?;
    let second_id = second["id"]
        .as_str()
        .ok_or_else(|| anyhow!("missing second terminal id"))?
        .to_string();
    let _ = client
        .call(
            channel_names::TERMINAL,
            "dispose",
            vec![json!({ "id": second_id })],
        )
        .await?;
    let after_dispose = client
        .call(channel_names::TERMINAL, "list", Vec::new())
        .await?;
    assert!(!after_dispose
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|t| t["id"] == json!(second_id)));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_session_meta_uses_glm_runtime_provider_and_preserves_config() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Create personal BYOK provider with API key
    let created_provider = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "anthropic",
                "providerName": "My Anthropic BYOK",
                "apiKey": "sk-ant-session-meta-test-0001",
                "enabled": true
            })],
        )
        .await?;
    let provider_id = created_provider["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();
    assert_ne!(provider_id, "glm");

    // 2. Create session via V4 createSession with top-level payload.modelSelection
    //    and runtime provider = "glm" (matching ZCode UI composer dispatch)
    let conv_event_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let create_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-meta-glm-1",
                    "clientId": "test-client",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": {
                        "workspaceId": ws.root_path,
                        "provider": "glm",
                        "mode": "build",
                        "modelSelection": {
                            "providerId": provider_id,
                            "modelId": "claude-haiku-5-5",
                            "options": { "reasoningLevel": "high" }
                        }
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(create_ack["status"], json!("accepted"));
    let session_id = create_ack["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing sessionId"))?
        .to_string();

    // 3. Verify prewarm draft session is hidden from default listSessions (no empty "New Session"
    //    leak!) while includeDrafts=true exposes build_session_meta_json with provider=="glm".
    let default_sessions = client
        .call(
            channel_names::ZCODE_SESSION,
            "listSessions",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(
        !default_sessions
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .any(|item| item["id"] == json!(session_id)),
        "prewarm draft session with thought hint must stay hidden from default listSessions"
    );
    let sessions = client
        .call(
            channel_names::ZCODE_SESSION,
            "listSessions",
            vec![json!({ "workspacePath": ws.root_path, "includeDrafts": true })],
        )
        .await?;
    let meta = sessions
        .as_array()
        .and_then(|arr| arr.iter().find(|item| item["id"] == json!(session_id)))
        .ok_or_else(|| anyhow!("created session missing from listSessions"))?;
    assert_eq!(meta["provider"], json!("glm"));
    assert_eq!(meta["providerProfileId"], json!(provider_id));
    assert_eq!(meta["model"], json!("claude-haiku-5-5"));
    assert_eq!(meta["modelId"], json!("claude-haiku-5-5"));
    assert_eq!(meta["modelSelection"]["providerId"], json!(provider_id));
    assert_eq!(meta["modelSelection"]["modelId"], json!("claude-haiku-5-5"));
    assert_eq!(
        meta["modelSelection"]["options"]["reasoningLevel"],
        json!("high")
    );

    // 4. Verify ConversationSnapshot.config preserves personal providerId, model, and thought
    let _sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": session_id })],
        )
        .await?;
    let wire: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(client.next_event(conv_event_id).await?)?;
    match wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Snapshot { snapshot } => {
                assert_eq!(snapshot.config.provider, provider_id);
                assert_eq!(snapshot.config.model, "claude-haiku-5-5");
                assert_eq!(snapshot.config.thought, "high");
                assert_eq!(
                    snapshot
                        .config
                        .model_selection
                        .as_ref()
                        .and_then(|v| v["providerId"].as_str()),
                    Some(provider_id.as_str())
                );
                assert_eq!(
                    snapshot
                        .config
                        .model_selection
                        .as_ref()
                        .and_then(|v| v["modelId"].as_str()),
                    Some("claude-haiku-5-5")
                );
                assert_eq!(
                    snapshot
                        .config
                        .model_selection
                        .as_ref()
                        .and_then(|v| v["options"]["reasoningLevel"].as_str()),
                    Some("high")
                );
            }
            other => bail!("expected Snapshot frame, got {other:?}"),
        },
        other => bail!("expected Complete wire frame, got {other:?}"),
    }

    // 5. Also verify zcode-session.createSession returns provider == "glm" + providerProfileId
    let direct_meta = client
        .call(
            channel_names::ZCODE_SESSION,
            "createSession",
            vec![json!({
                "workspacePath": ws.root_path,
                "modelSelection": {
                    "providerId": provider_id,
                    "modelId": "claude-sonnet-5-5",
                    "options": { "reasoningLevel": "medium" }
                }
            })],
        )
        .await?;
    assert_eq!(direct_meta["provider"], json!("glm"));
    assert_eq!(direct_meta["providerProfileId"], json!(provider_id));
    assert_eq!(direct_meta["model"], json!("claude-sonnet-5-5"));
    assert_eq!(
        direct_meta["modelSelection"]["options"]["reasoningLevel"],
        json!("medium")
    );

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_switch_provider_updates_sqlite_and_rebinds_session_handle() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Create two personal providers: BigModel (first/default) and Anthropic (second).
    let created_bigmodel = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "bigmodel-coding-plan",
                "providerName": "BigModel Coding Plan",
                "apiKey": "bm-test-key-0001",
                "enabled": true
            })],
        )
        .await?;
    let bigmodel_id = created_bigmodel["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing bigmodel providerId"))?
        .to_string();

    let created_anthropic = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "anthropic",
                "providerName": "Anthropic Local Proxy",
                "apiKey": "ant-test-key-0002",
                "enabled": true
            })],
        )
        .await?;
    let anthropic_id = created_anthropic["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing anthropic providerId"))?
        .to_string();
    assert_ne!(bigmodel_id, anthropic_id);

    // 2. Prewarm a draft session via subscribeConversationV4 (bound to default/BigModel)
    //    and populate CoreDaemon's live SessionHandle cache via ensure_session_handle.
    let session_id = "prewarm-switch-provider-1";
    let _sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": session_id })],
        )
        .await?;
    let before = daemon
        .storage
        .get_session(session_id)?
        .ok_or_else(|| anyhow!("prewarmed session missing from SQLite"))?;
    assert_ne!(before.provider_profile_id, anthropic_id);
    assert!(!before.session_auto_approve_shell);

    // Warm the cached SessionHandle inside CoreDaemon so we verify eviction works!
    let _old_handle = daemon
        .ensure_session_handle(session_id)
        .await
        .map_err(|e| anyhow!(e))?;

    // 3. Switch provider + model + reasoningLevel via switchModelConfig on that prewarmed session.
    let switch_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-switch-anthropic-1",
                    "clientId": "test-client",
                    "sessionId": session_id,
                    "type": "switchModelConfig",
                    "payload": {
                        "modelSelection": {
                            "providerId": anthropic_id,
                            "modelId": "claude-sonnet-5-5",
                            "options": { "reasoningLevel": "max" }
                        }
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(switch_ack["status"], json!("accepted"));

    // 4. Switch collaboration mode to Autonomous ("guarded") -> must set session_auto_approve_shell = true.
    let mode_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-switch-mode-guarded-1",
                    "clientId": "test-client",
                    "sessionId": session_id,
                    "type": "switchCollaborationMode",
                    "payload": {
                        "mode": "guarded"
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(mode_ack["status"], json!("accepted"));

    // 5. Verify SQLite agent_sessions was actually updated to Anthropic + claude-sonnet-5-5 + auto-approve!
    let after = daemon
        .storage
        .get_session(session_id)?
        .ok_or_else(|| anyhow!("session missing after switch"))?;
    assert_eq!(after.provider_profile_id, anthropic_id);
    assert_eq!(after.model_id, "claude-sonnet-5-5");
    assert!(after.session_auto_approve_shell);

    // 6. Re-acquiring the SessionHandle must succeed against the new Anthropic provider & model!
    let _new_handle = daemon
        .ensure_session_handle(session_id)
        .await
        .map_err(|e| anyhow!(e))?;

    // 7. Switching back to "default" (Ask before changes) must turn auto-approve back off.
    let mode_default_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-switch-mode-default-1",
                    "clientId": "test-client",
                    "sessionId": session_id,
                    "type": "switchCollaborationMode",
                    "payload": {
                        "mode": "default"
                    },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(mode_default_ack["status"], json!("accepted"));
    let after_default = daemon
        .storage
        .get_session(session_id)?
        .ok_or_else(|| anyhow!("session missing after mode default"))?;
    assert!(!after_default.session_auto_approve_shell);

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_mcp_live_http_connect_toggle_delete_and_restart_reload() -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    // Spin up a real loopback Streamable HTTP JSON-RPC 2.0 MCP server.
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mcp_port = listener.local_addr()?.port();
    let mcp_url = format!("http://127.0.0.1:{mcp_port}/mcp");

    let server_task = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let n = match stream.read(&mut buf).await {
                    Ok(n) if n > 0 => n,
                    _ => return,
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let parsed: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
                let id = parsed.get("id").cloned().unwrap_or(json!(1));
                let method = parsed.get("method").and_then(Value::as_str).unwrap_or("");
                let response_json = match method {
                    "initialize" => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": "2025-03-26",
                            "capabilities": { "tools": {} },
                            "serverInfo": { "name": "test-mcp-calc", "version": "1.0.0" }
                        }
                    }),
                    "tools/list" => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "tools": [{
                                "name": "demo_add",
                                "description": "Add two integers",
                                "inputSchema": {
                                    "type": "object",
                                    "properties": {
                                        "a": { "type": "integer" },
                                        "b": { "type": "integer" }
                                    },
                                    "required": ["a", "b"]
                                }
                            }]
                        }
                    }),
                    "tools/call" => {
                        let a = parsed["params"]["arguments"]["a"].as_i64().unwrap_or(0);
                        let b = parsed["params"]["arguments"]["b"].as_i64().unwrap_or(0);
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": format!("SUM={}", a + b) }],
                                "isError": false
                            }
                        })
                    }
                    _ => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
                };
                let payload = response_json.to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let tmp = TempDir::new()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.test".to_string(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths.clone())?;
    daemon.ensure_starter_workspace()?;
    let ws = daemon.storage.list_workspaces()?.remove(0);
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Add MCP server via saveMcpToUserDirectory
    let save_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({
                "workspacePath": ws.root_path,
                "action": "upsert",
                "source": "zcodeagentmcp",
                "name": "demo-calc",
                "config": { "type": "http", "url": mcp_url },
                "enabled": true,
            })],
        )
        .await?;
    assert_eq!(save_res["success"], json!(true));

    // 2. Verify loadMcpFromUserDirectory returns source="zcodeagentmcp" & scope="user"
    let loaded = client
        .call(
            channel_names::ZCODE_AGENT,
            "loadMcpFromUserDirectory",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let entry = loaded["servers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|s| s["name"] == json!("demo-calc")))
        .ok_or_else(|| anyhow!("demo-calc missing in loadMcpFromUserDirectory"))?;
    assert_eq!(entry["source"], json!("zcodeagentmcp"));
    assert_eq!(entry["scope"], json!("user"));

    // 3. Verify listWorkspaceMcpServerStatuses actually connected & discovered 1 tool
    let statuses = client
        .call(
            channel_names::ZCODE_AGENT,
            "listWorkspaceMcpServerStatuses",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(statuses["statuses"]["demo-calc"]["status"], json!("connected"));
    assert_eq!(statuses["statuses"]["demo-calc"]["toolCount"], json!(1));

    // 4. Verify live MCP tool call through mcp_manager works!
    let qualified = daemon.mcp_manager.all_qualified_tools().await;
    assert_eq!(qualified.len(), 1);
    assert_eq!(qualified[0].0, "mcp__demo_calc__demo_add");
    let (sid, tool) = daemon
        .mcp_manager
        .resolve_qualified_tool_name("mcp__demo_calc__demo_add")
        .await
        .ok_or_else(|| anyhow!("failed to resolve qualified MCP tool"))?;
    let call_res = daemon
        .mcp_manager
        .call_tool(&sid, &tool, json!({ "a": 19, "b": 23 }), std::path::Path::new(&ws.root_path))
        .await?;
    assert!(call_res.text_summary().contains("SUM=42"));

    // 5. Disable via set-enabled -> disconnects & removes from all_qualified_tools
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({
                "workspacePath": ws.root_path,
                "action": "set-enabled",
                "name": "demo-calc",
                "enabled": false,
            })],
        )
        .await?;
    let disabled_status = client
        .call(
            channel_names::ZCODE_AGENT,
            "listWorkspaceMcpServerStatuses",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(disabled_status["statuses"]["demo-calc"]["status"], json!("disabled"));
    assert!(daemon.mcp_manager.all_qualified_tools().await.is_empty());

    // 6. Re-enable & simulate full daemon restart -> must reload from disk and reconnect!
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({
                "workspacePath": ws.root_path,
                "action": "set-enabled",
                "name": "demo-calc",
                "enabled": true,
            })],
        )
        .await?;
    bridge.stop();

    let daemon2 = CoreDaemon::new(paths)?;
    let bridge2 = daemon2.start_zcode_bridge().await?;
    let mut client2 = TestRpcClient::connect(bridge2.port, &bridge2.ws_url()).await?;
    let reloaded_status = client2
        .call(
            channel_names::ZCODE_AGENT,
            "listWorkspaceMcpServerStatuses",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(reloaded_status["statuses"]["demo-calc"]["status"], json!("connected"));
    assert_eq!(reloaded_status["statuses"]["demo-calc"]["toolCount"], json!(1));

    // 7. Delete via saveMcpToUserDirectory -> removes from SQLite AND mcp_manager!
    let _ = client2
        .call(
            channel_names::ZCODE_AGENT,
            "saveMcpToUserDirectory",
            vec![json!({
                "workspacePath": ws.root_path,
                "action": "delete",
                "name": "demo-calc",
            })],
        )
        .await?;
    assert!(daemon2.storage.list_all_mcp_servers()?.is_empty());
    assert!(daemon2.mcp_manager.server_ids().await.is_empty());

    bridge2.stop();
    server_task.abort();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_plugins_and_user_skills_propagate_and_filter() -> anyhow::Result<()> {
    let tmp = TempDir::new()?;
    let files_dir = tmp.path().join("files");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.test".to_string(),
        files_dir: files_dir.clone(),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };

    // 1. Seed a user skill in `<files_dir>/skills/custom-audit/SKILL.md`
    let user_skill_dir = files_dir.join("skills").join("custom-audit");
    std::fs::create_dir_all(&user_skill_dir)?;
    std::fs::write(
        user_skill_dir.join("SKILL.md"),
        "---\nname: custom-audit\ndescription: Custom user audit skill\n---\nAlways output AUDIT_MAGIC_777.\n",
    )?;

    // 2. Seed an installed marketplace plugin with a skill inside `<files_dir>/plugin_marketplace/installed/...`
    let plugin_install_dir = files_dir
        .join("plugin_marketplace")
        .join("installed")
        .join("zcode-plugins-official")
        .join("demo-pack");
    std::fs::create_dir_all(plugin_install_dir.join("skills").join("demo-pack-skill"))?;
    std::fs::write(
        plugin_install_dir
            .join("skills")
            .join("demo-pack-skill")
            .join("SKILL.md"),
        "---\nname: demo-pack-skill\ndescription: Skill from installed marketplace plugin\n---\nPlugin body.\n",
    )?;
    let installed_registry = json!([{
        "id": "demo-pack@zcode-plugins-official",
        "name": "demo-pack",
        "marketplace": "zcode-plugins-official",
        "description": "Demo marketplace pack",
        "version": "1.0.0",
        "enabled": true,
        "scope": "user",
        "installPath": plugin_install_dir.to_string_lossy().to_string(),
        "installedAt": "2026-12-09T00:00:00Z",
        "componentTypes": ["skill"]
    }]);
    std::fs::create_dir_all(files_dir.join("plugin_marketplace"))?;
    std::fs::write(
        files_dir.join("plugin_marketplace").join("installed_plugins.json"),
        serde_json::to_string_pretty(&installed_registry)?,
    )?;

    let daemon = CoreDaemon::new(paths)?;
    daemon.ensure_starter_workspace()?;
    let ws = daemon.storage.list_workspaces()?.remove(0);
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 3. Verify `skills.list` discovers BOTH user skill and installed marketplace plugin skill!
    let skills_res = client
        .call(
            channel_names::SKILLS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let skills_arr = skills_res["skills"]
        .as_array()
        .ok_or_else(|| anyhow!("skills array missing"))?;
    let user_sk = skills_arr
        .iter()
        .find(|s| s["name"] == json!("custom-audit"))
        .ok_or_else(|| anyhow!("custom-audit missing in skills.list"))?;
    assert_eq!(user_sk["scope"], json!("user"));
    let plugin_sk = skills_arr
        .iter()
        .find(|s| s["name"] == json!("demo-pack-skill"))
        .ok_or_else(|| anyhow!("demo-pack-skill missing in skills.list"))?;
    assert_eq!(plugin_sk["scope"], json!("plugin"));
    assert_eq!(plugin_sk["pluginId"], json!("demo-pack@zcode-plugins-official"));

    // 4. Verify `plugins.getOverview` reports skillCount=1 for demo-pack
    let overview = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let demo_plugin = overview["plugins"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["id"] == json!("demo-pack@zcode-plugins-official")))
        .ok_or_else(|| anyhow!("demo-pack missing from plugins overview"))?;
    assert_eq!(demo_plugin["skillCount"], json!(1));

    // 5. Disable custom-audit skill -> disappears from getSkillReferenceCatalog
    let _ = client
        .call(
            channel_names::SKILLS,
            "setEnabled",
            vec![json!({ "skillId": "custom-audit", "enabled": false })],
        )
        .await?;
    let ref_after_skill_disable = client
        .call(
            channel_names::ZCODE_AGENT,
            "getSkillReferenceCatalog",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(!ref_after_skill_disable["skills"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s["name"] == json!("custom-audit")));

    // 6. Disable built-in `pdf` plugin AND installed `demo-pack` -> both hide their skills!
    let _ = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "setPluginEnabled",
            vec![json!({ "workspacePath": ws.root_path, "pluginId": "pdf@zcode-plugins-official", "enabled": false })],
        )
        .await?;
    let _ = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "setPluginEnabled",
            vec![json!({ "workspacePath": ws.root_path, "pluginId": "demo-pack@zcode-plugins-official", "enabled": false })],
        )
        .await?;
    let ref_after_plugin_disable = client
        .call(
            channel_names::ZCODE_AGENT,
            "getSkillReferenceCatalog",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let empty_skills = Vec::new();
    let visible_names: Vec<&str> = ref_after_plugin_disable["skills"]
        .as_array()
        .unwrap_or(&empty_skills)
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert!(!visible_names.contains(&"pdf"));
    assert!(!visible_names.contains(&"demo-pack-skill"));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_subagents_commands_hooks_personalization_git_and_automations_e2e() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let ws_root = std::path::PathBuf::from(&ws.root_path);
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // ------------------------------------------------------------------------
    // 1. Subagents: createAgent -> { agent }, discoverable by runtime, toggle, model override, delete
    // ------------------------------------------------------------------------
    let created_agent = client
        .call(
            channel_names::SUBAGENTS,
            "createAgent",
            vec![json!({
                "workspacePath": ws.root_path,
                "scope": "user",
                "config": {
                    "name": "audit-bot",
                    "description": "Custom audit subagent",
                    "systemPrompt": "Audit workspace files concisely.",
                    "tools": ["read_file", "grep"],
                },
                "provider": "zcodeAgent",
            })],
        )
        .await?;
    let agent_obj = created_agent
        .get("agent")
        .ok_or_else(|| anyhow!("createAgent must return {{ agent: ... }}, got {created_agent}"))?;
    let agent_id = agent_obj["id"]
        .as_str()
        .ok_or_else(|| anyhow!("missing agent.id"))?
        .to_string();
    let agent_path = agent_obj["path"]
        .as_str()
        .ok_or_else(|| anyhow!("missing agent.path"))?
        .to_string();
    assert_eq!(agent_obj["name"], json!("audit-bot"));

    let rt_after_agent = daemon.effective_runtime_overrides();
    let resolved = ac_agent::resolve_subagent_profile(
        &ws_root,
        "audit-bot",
        &rt_after_agent.extra_agent_dirs,
    )
    .ok_or_else(|| anyhow!("user subagent audit-bot must be discovered by resolve_subagent_profile"))?;
    assert_eq!(resolved.name, "audit-bot");
    assert!(resolved.read_only);

    let _ = client
        .call(
            channel_names::SUBAGENTS,
            "setEnabled",
            vec![json!({ "agentId": agent_id, "enabled": false })],
        )
        .await?;
    let _ = client
        .call(
            channel_names::SUBAGENTS,
            "setBuiltInModelOverride",
            vec![json!({
                "agentName": "Explore",
                "modelSelection": { "providerId": "p1", "modelId": "claude-haiku-5-5" }
            })],
        )
        .await?;
    let rt_disabled = daemon.effective_runtime_overrides();
    assert!(rt_disabled.disabled_subagents.contains("audit-bot"));
    assert_eq!(
        rt_disabled.subagent_model_overrides.get("explore").map(String::as_str),
        Some("claude-haiku-5-5")
    );

    let _ = client
        .call(
            channel_names::SUBAGENTS,
            "deleteAgent",
            vec![json!({ "agentId": agent_id, "filePath": agent_path })],
        )
        .await?;
    assert!(ac_agent::resolve_subagent_profile(
        &ws_root,
        "audit-bot",
        &daemon.effective_runtime_overrides().extra_agent_dirs,
    )
    .is_none());

    // ------------------------------------------------------------------------
    // 2. Commands: writeCommandFile({ config }) -> { command }, resolve_with_overrides, toggle, delete
    // ------------------------------------------------------------------------
    let created_cmd = client
        .call(
            channel_names::COMMANDS,
            "writeCommandFile",
            vec![json!({
                "workspacePath": ws.root_path,
                "storageLevel": "user",
                "config": {
                    "name": "ping-check",
                    "description": "Quick verification command",
                    "argumentHint": "<label>",
                    "prompt": "Reply with PING_OK:$ARGUMENTS",
                }
            })],
        )
        .await?;
    let cmd_obj = created_cmd
        .get("command")
        .ok_or_else(|| anyhow!("writeCommandFile must return {{ command: ... }}, got {created_cmd}"))?;
    assert_eq!(cmd_obj["name"], json!("ping-check"));
    assert_eq!(cmd_obj["agentSource"], json!("zcodeAgent"));
    assert_eq!(cmd_obj["scope"], json!("global"));
    let cmd_id = cmd_obj["id"].as_str().unwrap_or("user:ping-check").to_string();
    let cmd_path = cmd_obj["filePath"]
        .as_str()
        .ok_or_else(|| anyhow!("missing command.filePath"))?
        .to_string();

    let rt_cmd = daemon.effective_runtime_overrides();
    let action = ac_agent::SlashCommandRegistry::new().resolve_with_overrides(
        &ws_root,
        "/ping-check alpha",
        &[],
        &std::collections::BTreeSet::new(),
        &rt_cmd.extra_command_dirs,
        &rt_cmd.disabled_commands,
    );
    match action {
        Some(ac_agent::SlashCommandAction::ExpandedPrompt { prompt, .. }) => {
            assert_eq!(prompt, "Reply with PING_OK:alpha");
        }
        other => bail!("expected ExpandedPrompt for /ping-check, got {other:?}"),
    }

    let _ = client
        .call(
            channel_names::COMMANDS,
            "setCommandEnabled",
            vec![json!({ "commandId": cmd_id, "filePath": cmd_path, "enabled": false })],
        )
        .await?;
    let rt_cmd_dis = daemon.effective_runtime_overrides();
    let blocked_action = ac_agent::SlashCommandRegistry::new().resolve_with_overrides(
        &ws_root,
        "/ping-check alpha",
        &[],
        &std::collections::BTreeSet::new(),
        &rt_cmd_dis.extra_command_dirs,
        &rt_cmd_dis.disabled_commands,
    );
    assert!(matches!(
        blocked_action,
        Some(ac_agent::SlashCommandAction::Error { ref message }) if message.contains("disabled")
    ));

    let _ = client
        .call(
            channel_names::COMMANDS,
            "deleteCommandFile",
            vec![json!({ "commandId": cmd_id, "filePath": cmd_path })],
        )
        .await?;

    // ------------------------------------------------------------------------
    // 3. Hooks: saveHooks -> effective_runtime_overrides -> live command execution (allow+inject & exit 2 deny)
    // ------------------------------------------------------------------------
    let deny_cmd = if cfg!(windows) {
        "echo BLOCKED_BY_TEST_HOOK 1>&2 & exit /b 2"
    } else {
        "echo BLOCKED_BY_TEST_HOOK >&2; exit 2"
    };
    let _ = client
        .call(
            channel_names::HOOKS,
            "saveHooks",
            vec![json!({
                "workspacePath": ws.root_path,
                "hooksEnabled": true,
                "hooks": [
                    {
                        "id": "hook-allow-inject",
                        "event": "PreToolUse",
                        "matcher": "read_file",
                        "type": "command",
                        "command": "echo HOOK_INJECTED_MARKER",
                        "timeout": 10,
                        "enabled": true,
                        "editable": true,
                    },
                    {
                        "id": "hook-deny-shell",
                        "event": "PreToolUse",
                        "matcher": "shell_exec",
                        "type": "command",
                        "command": deny_cmd,
                        "timeout": 10,
                        "enabled": true,
                        "editable": true,
                    }
                ]
            })],
        )
        .await?;
    let rt_hooks = daemon.effective_runtime_overrides();
    assert!(rt_hooks.user_hooks_enabled);
    assert_eq!(rt_hooks.user_command_hooks.len(), 2);

    let (_, backend) = daemon
        .resolve_workspace_backend(&ws.id)
        .map_err(|e| anyhow!(e))?;
    let (eq_tx, _) = tokio::sync::broadcast::channel(16);
    let emitter = ac_agent::EventEmitter {
        session_id: "hook-test-sess".to_string(),
        storage: daemon.storage.clone(),
        tx: eq_tx,
    };
    let dispatcher = ac_agent::ToolDispatcher::new(
        ws.id.clone(),
        ws_root.clone(),
        vec![],
        ac_sandbox::ApprovalPolicy::default(),
        backend,
        daemon.checkpoint_store.clone(),
        daemon.approval_broker.clone(),
        daemon.preview_store.clone(),
        daemon.memory_store.clone(),
        None,
        Some(daemon.sel.clone()),
        emitter,
    )
    .map_err(|e| anyhow!(e))?
    .with_runtime_overrides(
        rt_hooks.extra_agent_dirs,
        rt_hooks.disabled_subagents,
        rt_hooks.subagent_model_overrides,
        rt_hooks.user_hooks_enabled,
        rt_hooks.user_command_hooks,
    );

    let (ok_read, _, _, injected_read) = dispatcher
        .evaluate_user_command_hooks(
            ac_agent::HookEvent::PreToolUse,
            Some("read_file"),
            Some("{\"path\":\"README.md\"}"),
            None,
            None,
            false,
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
    assert!(ok_read, "read_file hook should allow");
    assert!(
        injected_read.iter().any(|s| s.contains("HOOK_INJECTED_MARKER")),
        "read_file hook stdout should be injected: {injected_read:?}"
    );

    let (ok_shell, denied_id, deny_reason, _) = dispatcher
        .evaluate_user_command_hooks(
            ac_agent::HookEvent::PreToolUse,
            Some("shell_exec"),
            Some("{\"command\":\"echo hi\"}"),
            None,
            None,
            false,
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
    assert!(!ok_shell, "exit 2 hook must block shell_exec");
    assert_eq!(denied_id.as_deref(), Some("hook-deny-shell"));
    assert!(
        deny_reason
            .as_deref()
            .unwrap_or("")
            .contains("BLOCKED_BY_TEST_HOOK"),
        "expected stderr deny reason, got {deny_reason:?}"
    );

    // ------------------------------------------------------------------------
    // 4. Personalization (AGENTS.md + Output Style) -> system prompt
    // ------------------------------------------------------------------------
    let _ = client
        .call(
            channel_names::SETTING,
            "saveUserInstructions",
            vec![json!("Always end replies with [PERS_OK].")],
        )
        .await?;
    let _ = client
        .call(
            channel_names::OUTPUT_STYLE,
            "setActiveStyle",
            vec![json!({ "styleId": "explanatory" })],
        )
        .await?;
    let sys_prompt = daemon.compose_personalized_system_prompt();
    assert!(sys_prompt.contains("<user_instructions>"));
    assert!(sys_prompt.contains("[PERS_OK]"));
    assert!(sys_prompt.contains("<output_style name=\"explanatory\">"));

    // ------------------------------------------------------------------------
    // 5. Git refresh schema & pure-Rust Checkpoint rollback
    // ------------------------------------------------------------------------
    let git_refresh = client
        .call(
            channel_names::GIT,
            "refresh",
            vec![json!({ "workspacePath": ws.root_path, "includeIdentity": true })],
        )
        .await?;
    assert!(git_refresh["summary"].is_object());
    assert!(git_refresh["summary"]["isGitAvailable"].is_boolean());
    assert!(git_refresh["summary"]["isRepository"].is_boolean());
    assert!(git_refresh["unstagedChanges"].is_array());
    assert!(git_refresh["stagedChanges"].is_array());

    let readme = ws_root.join("README.md");
    let orig_readme = std::fs::read_to_string(&readme)?;
    let cp = client
        .call(
            channel_names::GIT_CHECKPOINT,
            "createCheckpoint",
            vec![json!({ "workspacePath": ws.root_path, "turnId": "t-cp-1" })],
        )
        .await?;
    let cp_id = cp["checkpointId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing checkpointId"))?
        .to_string();
    std::fs::write(&readme, "MODIFIED_FOR_ROLLBACK_TEST\n")?;
    let diff = client
        .call(
            channel_names::GIT_CHECKPOINT,
            "diffCheckpoints",
            vec![json!({ "workspacePath": ws.root_path, "checkpointId": cp_id })],
        )
        .await?;
    assert!(diff["unifiedDiff"]
        .as_str()
        .unwrap_or("")
        .contains("MODIFIED_FOR_ROLLBACK_TEST"));
    let rb = client
        .call(
            channel_names::GIT_CHECKPOINT,
            "restoreBetweenCheckpoints",
            vec![json!({ "workspacePath": ws.root_path, "checkpointId": cp_id })],
        )
        .await?;
    assert_eq!(rb["restored"], json!(true));
    assert_eq!(std::fs::read_to_string(&readme)?, orig_readme);

    // ------------------------------------------------------------------------
    // 6. Automations: create -> runAutomationNow records real run -> deleteAutomationRun -> delete
    // ------------------------------------------------------------------------
    let created_auto = client
        .call(
            channel_names::ZCODE_AGENT,
            "createAutomation",
            vec![json!({
                "workspacePath": ws.root_path,
                "title": "Hourly Health Ping",
                "cronExpr": "0 * * * *",
                "prompt": "Reply with AUTO_TEST_OK",
            })],
        )
        .await?;
    let auto_id = created_auto["automationId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing automationId"))?
        .to_string();
    assert!(created_auto["nextRunAt"].is_i64());

    let run_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "runAutomationNow",
            vec![json!({ "workspacePath": ws.root_path, "automationId": auto_id })],
        )
        .await?;
    assert_eq!(run_res["status"], json!("queued"));
    let run_id = run_res["runId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing runId from runAutomationNow"))?
        .to_string();
    assert!(run_id.contains(":manual:"));

    let runs = client
        .call(
            channel_names::ZCODE_AGENT,
            "listAutomationRuns",
            vec![json!({ "workspacePath": ws.root_path, "automationId": auto_id })],
        )
        .await?;
    let runs_arr = runs.as_array().ok_or_else(|| anyhow!("expected runs array"))?;
    assert_eq!(runs_arr.len(), 1);
    assert_eq!(runs_arr[0]["runId"], json!(run_id));
    assert_eq!(runs_arr[0]["trigger"], json!("manual"));

    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "deleteAutomationRun",
            vec![json!({ "workspacePath": ws.root_path, "runId": run_id })],
        )
        .await?;
    let runs_after_del = client
        .call(
            channel_names::ZCODE_AGENT,
            "listAutomationRuns",
            vec![json!({ "workspacePath": ws.root_path, "automationId": auto_id })],
        )
        .await?;
    assert_eq!(runs_after_del.as_array().map(Vec::len), Some(0));

    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "deleteAutomation",
            vec![json!({ "workspacePath": ws.root_path, "automationId": auto_id })],
        )
        .await?;

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_user_subagent_editable_grouping_and_automation_reconcile() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. User-created read-only subagent MUST report `readOnly: false` (editable UI config) and
    //    `scope: "user"`, `source: "user"` so `@zcode/ui` places it under `Installed`, NOT `Built-in`.
    let created = client
        .call(
            channel_names::SUBAGENTS,
            "createAgent",
            vec![json!({
                "workspacePath": ws.root_path,
                "scope": "user",
                "config": {
                    "name": "readonly-auditor",
                    "description": "Read-only user subagent",
                    "systemPrompt": "Inspect workspace files.",
                    "tools": ["Read", "Grep"]
                }
            })],
        )
        .await?;
    let agent_path = created["agent"]["path"]
        .as_str()
        .ok_or_else(|| anyhow!("missing created agent path"))?
        .to_string();
    let listed = client
        .call(
            channel_names::SUBAGENTS,
            "list",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    let user_item = listed["agents"]
        .as_array()
        .and_then(|arr| arr.iter().find(|a| a["name"] == json!("readonly-auditor")))
        .ok_or_else(|| anyhow!("readonly-auditor missing from subagents.list"))?;
    assert_eq!(user_item["scope"], json!("user"));
    assert_eq!(user_item["source"], json!("user"));
    assert_eq!(
        user_item["readOnly"],
        json!(false),
        "user subagent must be editable (readOnly=false) even when its tool allowlist is read-only"
    );
    assert_eq!(user_item["toolsReadOnly"], json!(true));

    // Canonicalized path delete must remove the file cleanly (Android /data/user/0 vs /data/data)
    let canon_path = std::fs::canonicalize(&agent_path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| agent_path.clone());
    let _ = client
        .call(
            channel_names::SUBAGENTS,
            "deleteAgent",
            vec![json!({ "workspacePath": ws.root_path, "filePath": canon_path })],
        )
        .await?;
    assert!(!std::path::Path::new(&agent_path).exists());

    // 2. Stale `running` automation run reconciles to `succeeded` when its session is idle with events.
    let sid = "sess-auto-reconcile-1";
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": sid })],
        )
        .await?;
    let (eq_tx, _) = tokio::sync::broadcast::channel(8);
    let emitter = ac_agent::EventEmitter {
        session_id: sid.to_string(),
        storage: daemon.storage.clone(),
        tx: eq_tx,
    };
    emitter.emit(
        "t-auto-1",
        "assistant_delta",
        ac_protocol::v1::session_event::Detail::AssistantDelta(ac_protocol::v1::AssistantDelta {
            text_chunk: "AUTO_RECONCILED".to_string(),
            reasoning_chunk: String::new(),
            is_final: true,
        }),
    );
    daemon.storage.update_session_state(sid, "idle")?;

    let auto_rec = client
        .call(
            channel_names::ZCODE_AGENT,
            "createAutomation",
            vec![json!({
                "workspacePath": ws.root_path,
                "title": "Reconcile Check",
                "cronExpr": "0 * * * *",
                "prompt": "Ping",
            })],
        )
        .await?;
    let auto_id = auto_rec["automationId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing automationId"))?
        .to_string();
    daemon.storage.insert_automation_run(&ac_storage::AutomationRunRecord {
        id: format!("{auto_id}:manual:reconcile-1"),
        automation_id: auto_id.clone(),
        session_id: Some(sid.to_string()),
        status: "running".to_string(),
        summary: "AUTO_RECONCILED".to_string(),
        error_message: None,
        started_at_ms: 1_700_000_000_000,
        finished_at_ms: None,
    })?;
    let runs = client
        .call(
            channel_names::ZCODE_AGENT,
            "listAutomationRuns",
            vec![json!({ "workspacePath": ws.root_path, "automationId": auto_id })],
        )
        .await?;
    assert_eq!(runs[0]["outcome"], json!("succeeded"));

    // 3. Deleting a provider profile referenced by an existing `agent_sessions` row & automation
    //    must reassign the session to a remaining provider and succeed cleanly (no SQLite FK error).
    let p_del = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "bigmodel-coding-plan",
                "providerName": "BigModel Coding Plan",
                "baseUrl": "https://open.bigmodel.cn/api/anthropic",
                "apiKey": "sk-bm-delete-test-0001",
            })],
        )
        .await?;
    let del_pid = p_del["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing created providerId"))?
        .to_string();
    daemon.storage.create_session(&ac_storage::SessionRecord {
        id: "sess-bound-to-deleted-provider".to_string(),
        workspace_id: ws.id.clone(),
        provider_profile_id: del_pid.clone(),
        model_id: "GLM-5.4".to_string(),
        title: "Bound Session".to_string(),
        state: "idle".to_string(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 200_000,
        session_auto_approve_shell: false,
        updated_at_ms: 1_700_000_000_000,
    })?;
    let view_after_del = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "deletePersonalProvider",
            vec![json!(del_pid)],
        )
        .await?;
    assert!(
        !view_after_del["providers"]
            .as_array()
            .unwrap_or(&Vec::new())
            .iter()
            .any(|p| p["providerId"] == json!(del_pid)),
        "deleted provider must be removed from providerSettingsView"
    );
    let reassigned_sess = daemon
        .storage
        .get_session("sess-bound-to-deleted-provider")?
        .ok_or_else(|| anyhow!("reassigned session missing"))?;
    assert_ne!(reassigned_sess.provider_profile_id, del_pid);

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn save_personal_model_draft_persists_all_settings_and_smart_config_flag() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let _ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    let created = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "createPersonalProvider",
            vec![json!({
                "templateId": "bigmodel-coding-plan",
                "providerName": "BigModel Test",
                "baseUrl": "https://open.bigmodel.cn/api/anthropic",
                "apiKey": "sk-model-draft-test-0001",
            })],
        )
        .await?;
    let pid = created["providerId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing providerId"))?
        .to_string();

    // Save custom model settings (Smart configuration OFF + every advanced capability + reasoning CEL).
    let custom_cel = "reasoningLevel == \"disabled\" ? {} : {\"thinking\": {\"type\": \"enabled\"}}";
    let custom_personal = json!({
        "enabled": true,
        "properties": {
            "contextWindow": 256000,
            "inputFormat": {
                "supportsText": true,
                "supportsImage": true,
                "supportsVideo": true,
                "supportsPdf": true
            },
            "supportsJsonSchemaOutput": true,
            "supportsNativeWebSearch": true,
            "supportsMidConversationSystem": true
        },
        "optionSpecs": {
            "maxOutputTokens": {
                "max": 64000
            },
            "reasoningLevel": {
                "values": ["disabled", "low", "high"],
                "map": custom_cel
            }
        }
    });

    let _saved_view = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "savePersonalModelDraft",
            vec![json!({
                "providerId": pid,
                "originalModelId": "GLM-5.4",
                "nextModelId": "GLM-5.4",
                "useRecommendedConfig": false,
                "personalConfig": custom_personal,
            })],
        )
        .await?;

    // Fresh getView must return every single persisted setting faithfully.
    let reloaded = client
        .call(channel_names::PROVIDER_SETTINGS, "getView", vec![])
        .await?;
    let prov = reloaded["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(pid)))
        .ok_or_else(|| anyhow!("provider missing from getView"))?;
    let model = prov["models"]
        .as_array()
        .and_then(|arr| arr.iter().find(|m| m["modelId"] == json!("GLM-5.4")))
        .ok_or_else(|| anyhow!("GLM-5.4 missing from getView"))?;

    assert_eq!(model["useRecommendedConfig"], json!(false));
    assert_eq!(model["effectiveConfig"]["properties"]["contextWindow"], json!(256000));
    assert_eq!(model["effectiveConfig"]["optionSpecs"]["maxOutputTokens"]["max"], json!(64000));
    assert_eq!(model["effectiveConfig"]["properties"]["inputFormat"]["supportsVideo"], json!(true));
    assert_eq!(model["effectiveConfig"]["properties"]["inputFormat"]["supportsPdf"], json!(true));
    assert_eq!(model["effectiveConfig"]["properties"]["supportsJsonSchemaOutput"], json!(true));
    assert_eq!(model["effectiveConfig"]["properties"]["supportsNativeWebSearch"], json!(true));
    assert_eq!(model["effectiveConfig"]["properties"]["supportsMidConversationSystem"], json!(true));
    assert_eq!(
        model["effectiveConfig"]["optionSpecs"]["reasoningLevel"]["values"],
        json!(["disabled", "low", "high"])
    );
    assert_eq!(
        model["effectiveConfig"]["optionSpecs"]["reasoningLevel"]["map"],
        json!(custom_cel)
    );
    assert_eq!(
        model["personalExactConfig"]["optionSpecs"]["maxOutputTokens"]["max"],
        json!(64000)
    );

    // Resetting back to Smart Configuration ON with empty personalConfig must clear overrides.
    let reset_view = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "savePersonalModelDraft",
            vec![json!({
                "providerId": pid,
                "originalModelId": "GLM-5.4",
                "nextModelId": "GLM-5.4",
                "useRecommendedConfig": true,
                "personalConfig": {},
            })],
        )
        .await?;
    let reset_model = reset_view["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(pid)))
        .and_then(|p| p["models"].as_array())
        .and_then(|arr| arr.iter().find(|m| m["modelId"] == json!("GLM-5.4")))
        .ok_or_else(|| anyhow!("GLM-5.4 missing after reset"))?;
    assert_eq!(reset_model["useRecommendedConfig"], json!(true));
    assert!(
        reset_model.get("personalExactConfig").is_none(),
        "empty personalConfig must omit personalExactConfig"
    );
    assert_eq!(
        reset_model["effectiveConfig"]["properties"]["inputFormat"],
        reset_model["effectiveBuiltinConfig"]["properties"]["inputFormat"]
    );
    assert_eq!(
        reset_model["effectiveConfig"]["properties"]["supportsNativeWebSearch"],
        reset_model["effectiveBuiltinConfig"]["properties"]["supportsNativeWebSearch"]
    );
    assert_eq!(
        reset_model["effectiveConfig"]["optionSpecs"]["maxOutputTokens"]["max"],
        reset_model["effectiveBuiltinConfig"]["optionSpecs"]["maxOutputTokens"]["max"]
    );
    assert_ne!(
        reset_model["effectiveConfig"]["optionSpecs"]["maxOutputTokens"]["max"],
        json!(64000)
    );

    // Renaming a built-in/preset Model ID updates it in-place without duplicating the old ID.
    let renamed_view = client
        .call(
            channel_names::PROVIDER_SETTINGS,
            "savePersonalModelDraft",
            vec![json!({
                "providerId": pid,
                "originalModelId": "GLM-5.4",
                "nextModelId": "  GLM-5.4-custom  ",
                "useRecommendedConfig": true,
                "personalConfig": {},
            })],
        )
        .await?;
    let renamed_models = renamed_view["providers"]
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p["providerId"] == json!(pid)))
        .and_then(|p| p["models"].as_array())
        .ok_or_else(|| anyhow!("provider models missing after rename"))?;
    assert!(
        renamed_models
            .iter()
            .any(|m| m["modelId"] == json!("GLM-5.4-custom")),
        "renamed model ID must be persisted trimmed"
    );
    assert!(
        !renamed_models
            .iter()
            .any(|m| m["modelId"] == json!("GLM-5.4")),
        "old built-in model ID must not remain duplicated after rename"
    );

    // Renaming to an existing model ID must be rejected instead of creating a duplicate entry.
    if let Some(other_id) = renamed_models
        .iter()
        .find_map(|m| m["modelId"].as_str().filter(|id| *id != "GLM-5.4-custom"))
        .map(str::to_string)
    {
        let dup_res = client
            .call(
                channel_names::PROVIDER_SETTINGS,
                "savePersonalModelDraft",
                vec![json!({
                    "providerId": pid,
                    "originalModelId": "GLM-5.4-custom",
                    "nextModelId": other_id,
                    "useRecommendedConfig": true,
                    "personalConfig": {},
                })],
            )
            .await;
        assert!(
            dup_res.is_err(),
            "duplicate target modelId must be rejected"
        );
    }

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_deferred_draft_subagents_file_changes_and_background_works_parity() -> Result<()>
{
    use ac_protocol::v1::{
        session_event, AssistantDelta, SessionEvent, SessionState as ProtoSessionState,
        SessionStateChanged, SubagentEvent, ToolCallCompleted, ToolCallStarted,
        UserPromptRecorded,
    };
    use prost::Message as ProstMessage;

    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Fresh workspace + prewarm draft createSession (no firstInput) MUST NOT leak "New Session"
    //    into project.readTree, reconcileSessionsIndexV4, subscribeSessionsIndexV4, or listSessions.
    let create_draft = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-prewarm-draft-1",
                    "clientId": "test-client",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": { "workspaceId": ws.root_path },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(create_draft["status"], json!("accepted"));
    let draft_sid = create_draft["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing draft sessionId"))?
        .to_string();

    let tree = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    let tasks = tree["tasks"].as_array().cloned().unwrap_or_default();
    assert!(
        !tasks.iter().any(|t| t["id"] == json!(draft_sid)),
        "prewarm draft session must NOT appear in project.readTree: {tasks:?}"
    );
    let reconciled = client
        .call(
            channel_names::ZCODE_AGENT,
            "reconcileSessionsIndexV4",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(
        !reconciled["sessions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .any(|s| s["id"] == json!(draft_sid)),
        "prewarm draft session must NOT appear in reconcileSessionsIndexV4"
    );

    // 2. Persist a turn with:
    //    - UserPrompt + pre-tool AssistantText + paired Task ToolCall + Subagent (with child session)
    //    - post-tool AssistantText (MUST split into 2 separate AssistantText rows!)
    //    - write_file ToolCall (MUST populate TurnHeader.fileChanges + latestFileChanges + conversationFileChangesV4!)
    let append = |sid: &str, kind: &str, detail: session_event::Detail, ts: i64| -> Result<()> {
        let ev = SessionEvent {
            seq_id: 0,
            session_id: sid.to_string(),
            turn_id: "turn-parity-1".to_string(),
            timestamp_ms: ts,
            detail: Some(detail),
        };
        let bytes = ev.encode_to_vec();
        daemon.storage.append_event(sid, "turn-parity-1", kind, &bytes)?;
        Ok(())
    };

    let t0 = current_unix_ms();
    append(
        &draft_sid,
        "user_prompt",
        session_event::Detail::UserPrompt(UserPromptRecorded {
            text: "test demo create 5 subagent".to_string(),
            agent_mode: "build".to_string(),
            attachment_refs_json: Vec::new(),
        }),
        t0,
    )?;
    let _ = daemon.storage.rename_session(&draft_sid, "Test demo create 5 subagent");
    append(
        &draft_sid,
        "assistant_delta",
        session_event::Detail::AssistantDelta(AssistantDelta {
            text_chunk: "Starting subagents now.".to_string(),
            reasoning_chunk: "Planning parallel exploration.".to_string(),
            is_final: false,
        }),
        t0 + 100,
    )?;
    append(
        &draft_sid,
        "tool_started",
        session_event::Detail::ToolStarted(ToolCallStarted {
            call_id: "call-sub-1".to_string(),
            tool_name: "delegate_subagent".to_string(),
            arguments_summary: json!({
                "subagent_type": "Explore",
                "description": "Demo agent 1: list workspace",
                "prompt": "List all files in workspace"
            })
            .to_string(),
        }),
        t0 + 200,
    )?;

    // Persist a real child subagent session hidden from sidebar yet subscribable via V4!
    let child_sid = format!("sub-explore-{}", uuid::Uuid::now_v7());
    let parent_rec = daemon.storage.get_session(&draft_sid)?.ok_or_else(|| anyhow!("missing parent"))?;
    daemon.storage.create_session(&ac_storage::SessionRecord {
        id: child_sid.clone(),
        workspace_id: parent_rec.workspace_id.clone(),
        provider_profile_id: parent_rec.provider_profile_id.clone(),
        model_id: parent_rec.model_id.clone(),
        title: "Demo agent 1: list workspace".to_string(),
        state: "idle".to_string(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: parent_rec.context_window_limit,
        session_auto_approve_shell: false,
        updated_at_ms: t0 + 210,
    })?;
    daemon.storage.mark_session_as_subagent(&child_sid, &draft_sid)?;
    append(
        &child_sid,
        "user_prompt",
        session_event::Detail::UserPrompt(UserPromptRecorded {
            text: "List all files in workspace".to_string(),
            agent_mode: "explore".to_string(),
            attachment_refs_json: Vec::new(),
        }),
        t0 + 220,
    )?;
    append(
        &child_sid,
        "assistant_delta",
        session_event::Detail::AssistantDelta(AssistantDelta {
            text_chunk: "Found README.md and src/main.py.".to_string(),
            reasoning_chunk: String::new(),
            is_final: true,
        }),
        t0 + 400,
    )?;

    append(
        &draft_sid,
        "subagent",
        session_event::Detail::Subagent(SubagentEvent {
            subagent_id: child_sid.clone(),
            role: "explore".to_string(),
            status: "started".to_string(),
            summary: "Demo agent 1: list workspace".to_string(),
            parent_tool_call_id: "call-sub-1".to_string(),
            title: "Demo agent 1: list workspace".to_string(),
        }),
        t0 + 250,
    )?;
    append(
        &draft_sid,
        "subagent",
        session_event::Detail::Subagent(SubagentEvent {
            subagent_id: child_sid.clone(),
            role: "explore".to_string(),
            status: "completed".to_string(),
            summary: "Found README.md and src/main.py.".to_string(),
            parent_tool_call_id: "call-sub-1".to_string(),
            title: "Demo agent 1: list workspace".to_string(),
        }),
        t0 + 500,
    )?;
    append(
        &draft_sid,
        "tool_completed",
        session_event::Detail::ToolCompleted(ToolCallCompleted {
            call_id: "call-sub-1".to_string(),
            tool_name: "delegate_subagent".to_string(),
            exit_code: 0,
            truncated: false,
            tokens_saved_by_economizer: 0,
            output_summary: "Found README.md and src/main.py.".to_string(),
        }),
        t0 + 510,
    )?;
    append(
        &draft_sid,
        "tool_started",
        session_event::Detail::ToolStarted(ToolCallStarted {
            call_id: "call-write-1".to_string(),
            tool_name: "write_file".to_string(),
            arguments_summary: json!({ "file_path": "demo.txt", "path": "demo.txt" }).to_string(),
        }),
        t0 + 600,
    )?;
    append(
        &draft_sid,
        "tool_completed",
        session_event::Detail::ToolCompleted(ToolCallCompleted {
            call_id: "call-write-1".to_string(),
            tool_name: "write_file".to_string(),
            exit_code: 0,
            truncated: false,
            tokens_saved_by_economizer: 0,
            output_summary: "@@ -0,0 +1,2 @@\n+hello\n+world\n".to_string(),
        }),
        t0 + 650,
    )?;
    append(
        &draft_sid,
        "assistant_delta",
        session_event::Detail::AssistantDelta(AssistantDelta {
            text_chunk: "All subagents finished and demo.txt written.".to_string(),
            reasoning_chunk: String::new(),
            is_final: false,
        }),
        t0 + 700,
    )?;
    append(
        &draft_sid,
        "state_changed",
        session_event::Detail::StateChanged(SessionStateChanged {
            state: ProtoSessionState::Idle as i32,
        }),
        t0 + 750,
    )?;

    // 3. Verify promoted parent session NOW appears in sidebar, while child subagent stays hidden!
    let tree_after = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    let tasks_after = tree_after["tasks"].as_array().cloned().unwrap_or_default();
    assert!(
        tasks_after.iter().any(|t| t["id"] == json!(draft_sid)),
        "promoted session must appear in project.readTree"
    );
    assert!(
        !tasks_after.iter().any(|t| t["id"] == json!(child_sid)),
        "subagent child session must NOT pollute sidebar project.readTree"
    );

    // 4. Subscribe to parent conversation & verify ALL ZCode parity fields on snapshot!
    let conv_ev_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": draft_sid })],
        )
        .await?;
    let wire: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(client.next_event(conv_ev_id).await?)?;
    let snap = match wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Snapshot { snapshot } => snapshot,
            other => return Err(anyhow!("expected Snapshot, got {other:?}")),
        },
        other => return Err(anyhow!("expected Complete wire frame, got {other:?}")),
    };

    // 4a. AssistantText must be split into 2 rows (NOT merged across tool call!), AND
    //     finalized to Complete with forkable actions + entity_id even when last delta had is_final=false!
    let assistant_rows: Vec<(&String, bool, bool, bool)> = snap
        .rows
        .window
        .iter()
        .filter_map(|r| match r {
            ConversationRow::AssistantText {
                text, state, base, ..
            } => Some((
                text,
                *state == ac_zcode_bridge::AssistantTextState::Complete,
                base.actions.as_ref().and_then(|a| a.can_fork) == Some(true),
                base.entity_id.is_some(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        assistant_rows.len(),
        2,
        "expected 2 split AssistantText rows across tool boundary, got {assistant_rows:?}"
    );
    assert_eq!(assistant_rows[0].0, "Starting subagents now.");
    assert_eq!(
        assistant_rows[1].0,
        "All subagents finished and demo.txt written."
    );
    for (idx, row_meta) in assistant_rows.iter().enumerate() {
        assert!(row_meta.1, "assistant row {idx} must be Complete on Idle turn");
        assert!(row_meta.2, "assistant row {idx} must have can_fork=true");
        assert!(row_meta.3, "assistant row {idx} must have entity_id for feedback/fork actions");
    }

    // 4b. Subagent row paired via parentToolCallId + subagents.ended populated for Finished N pill!
    let sa_row = snap
        .rows
        .window
        .iter()
        .find_map(|r| match r {
            ConversationRow::Subagent {
                parent_tool_call_id,
                subagent_type,
                child_session_id,
                status,
                ..
            } => Some((
                parent_tool_call_id.clone(),
                subagent_type.clone(),
                child_session_id.clone(),
                status.clone(),
            )),
            _ => None,
        })
        .ok_or_else(|| anyhow!("missing Subagent row"))?;
    assert_eq!(sa_row.0.as_deref(), Some("call-sub-1"));
    assert_eq!(sa_row.1, "Explore");
    assert_eq!(sa_row.2.as_deref(), Some(child_sid.as_str()));
    assert_eq!(sa_row.3, "success");

    let sa_state = snap
        .subagents
        .as_ref()
        .ok_or_else(|| anyhow!("missing snapshot.subagents"))?;
    assert_eq!(sa_state.ended_total, 1);
    assert_eq!(sa_state.ended.len(), 1);
    assert_eq!(sa_state.ended[0].child_session_id, child_sid);
    assert_eq!(sa_state.ended[0].title, "Demo agent 1: list workspace");
    assert_eq!(sa_state.ended[0].subagent_type, "Explore");
    assert_eq!(snap.completed_activity_count, Some(1));

    // 4c. latestFileChanges + conversationFileChangesV4 populated from write_file!
    let lfc = snap
        .latest_file_changes
        .as_ref()
        .ok_or_else(|| anyhow!("missing snapshot.latest_file_changes"))?;
    let fc_summary = lfc
        .file_changes
        .as_ref()
        .ok_or_else(|| anyhow!("missing TurnHeader.file_changes"))?;
    assert_eq!(fc_summary.files, 1);
    assert_eq!(fc_summary.additions, 2);

    let fc_detail = client
        .call(
            channel_names::ZCODE_AGENT,
            "conversationFileChangesV4",
            vec![json!({ "sessionId": draft_sid })],
        )
        .await?;
    assert_eq!(fc_detail["files"], json!(1));
    assert_eq!(fc_detail["additions"], json!(2));
    assert_eq!(
        fc_detail["items"][0]["path"],
        json!(std::path::PathBuf::from(&ws.root_path).join("demo.txt").to_string_lossy().to_string())
    );

    // 5. Subscribe directly to child subagent session (SubagentSessionSidePane flow!)
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": child_sid })],
        )
        .await?;
    let child_wire: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(client.next_event(conv_ev_id).await?)?;
    let child_snap = match child_wire {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Snapshot { snapshot } => snapshot,
            other => return Err(anyhow!("expected child Snapshot, got {other:?}")),
        },
        other => return Err(anyhow!("expected Complete child wire frame, got {other:?}")),
    };
    assert_eq!(child_snap.session_id, child_sid);
    assert!(child_snap.rows.window.iter().any(|r| matches!(
        r,
        ConversationRow::UserInput { text, .. } if text == "List all files in workspace"
    )));
    assert!(child_snap.rows.window.iter().any(|r| matches!(
        r,
        ConversationRow::AssistantText { text, .. } if text.contains("Found README.md")
    )));

    // 6. Verify stopSubagent, cancelBackgroundWork, and setAssistantFeedback commands all accept cleanly
    for (cmd_type, payload) in [
        (
            "stopSubagent",
            json!({ "taskId": draft_sid, "executionId": child_sid }),
        ),
        ("cancelBackgroundWork", json!({ "workId": "bg-1" })),
        (
            "setAssistantFeedback",
            json!({ "target": { "rowId": 1 }, "feedback": "like" }),
        ),
    ] {
        let ack = client
            .call(
                channel_names::ZCODE_AGENT,
                "sendConversationCommandV4",
                vec![json!({
                    "workspacePath": ws.root_path,
                    "envelope": {
                        "commandId": format!("cmd-{cmd_type}-1"),
                        "clientId": "test-client",
                        "sessionId": draft_sid,
                        "type": cmd_type,
                        "payload": payload,
                        "issuedAt": current_unix_ms()
                    }
                })],
            )
            .await?;
        assert_eq!(ack["status"], json!("accepted"), "command {cmd_type} rejected");
    }

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn ws_bridge_attachments_queue_goal_sidechat_and_hook_review_e2e() -> Result<()> {
    use std::path::Path;
    use ac_protocol::v1::ApprovalRequested;
    use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
    use sha2::{Digest, Sha256};

    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // Helper: resync a subscribed session and read its next Snapshot frame from the WS event stream
    async fn resync_snapshot(
        client: &mut TestRpcClient,
        conv_ev_id: u64,
        ws_root: &str,
        sub_id: &str,
        target_sid: &str,
    ) -> Result<ac_zcode_bridge::ConversationSnapshot> {
        let _ = client
            .call(
                channel_names::ZCODE_AGENT,
                "resyncConversationV4",
                vec![json!({
                    "workspacePath": ws_root,
                    "subscriptionId": sub_id,
                    "sessionId": target_sid
                })],
            )
            .await?;
        for _ in 0..128 {
            let wire: TopicWireFrame<ConversationTopicFrame> =
                serde_json::from_value(client.next_event(conv_ev_id).await?)?;
            if let TopicWireFrame::Complete {
                delivery_kind, frame, ..
            } = wire
            {
                if delivery_kind == ac_zcode_bridge::TopicFrameDeliveryKind::Recovery {
                    if let TopicFramePayload::Snapshot { snapshot } = frame.payload {
                        if snapshot.session_id == target_sid {
                            return Ok(snapshot);
                        }
                    }
                }
            }
        }
        bail!("did not receive resync snapshot for {target_sid}")
    }

    // Create a clean base session for our tests
    let created = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-5feat",
                    "clientId": "test-mobile",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": { "workspaceId": ws.id },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    assert_eq!(created["status"], json!("accepted"));
    let sid = created["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing created sessionId"))?
        .to_string();

    let send_cmd = |cmd_id: &str, session_id: &str, cmd_type: &str, payload: Value| {
        json!({
            "workspacePath": ws.root_path,
            "envelope": {
                "commandId": cmd_id,
                "clientId": "test-mobile",
                "sessionId": session_id,
                "type": cmd_type,
                "payload": payload,
                "issuedAt": current_unix_ms()
            }
        })
    };

    // =========================================================================
    // 1. ATTACHMENTS: V4 chunked upload + dedup + read + stat + preview + abort
    //    + prompt-attachment-transfer (stage/adopt/cancel) + image-only sendText
    // =========================================================================
    let png_bytes: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
        0x00, 0x1F, 0x15, 0xC4, 0x89,
    ];
    let checksum = format!("sha256:{}", hex::encode(Sha256::digest(&png_bytes)));

    let begin_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentBeginV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "uploadId": "up-img-1",
                "fileName": "screen.png",
                "mime": "image/png",
                "totalBytes": png_bytes.len(),
                "totalChunks": 1,
                "checksum": checksum
            })],
        )
        .await?;
    assert_eq!(begin_res["uploadId"], json!("up-img-1"));
    assert_eq!(begin_res["state"], json!("staging"));
    assert_eq!(begin_res["nextChunkIndex"], json!(0));

    let chunk_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentChunkV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "uploadId": "up-img-1",
                "chunkIndex": 0,
                "dataBase64": BASE64_STANDARD.encode(&png_bytes)
            })],
        )
        .await?;
    assert_eq!(chunk_res["uploadId"], json!("up-img-1"));
    assert_eq!(chunk_res["nextChunkIndex"], json!(1));

    let commit_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentCommitV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "uploadId": "up-img-1"
            })],
        )
        .await?;
    let att_ref = commit_res["ref"]
        .as_str()
        .ok_or_else(|| anyhow!("missing committed ref"))?
        .to_string();
    assert!(att_ref.starts_with("att-"));

    // Dedup check: second begin with same checksum returns immediate committed state
    let dedup_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentBeginV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "uploadId": "up-img-dup",
                "fileName": "screen.png",
                "mime": "image/png",
                "totalBytes": png_bytes.len(),
                "totalChunks": 1,
                "checksum": checksum
            })],
        )
        .await?;
    assert_eq!(dedup_res["state"], json!("committed"));
    assert_eq!(dedup_res["ref"], json!(att_ref));

    // Read back bytes & stat & preview source
    let read_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentReadV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "ref": att_ref
            })],
        )
        .await?;
    assert_eq!(read_res["mediaType"], json!("image/png"));
    assert_eq!(read_res["totalBytes"], json!(png_bytes.len()));
    assert!(read_res["nextOffset"].is_null());
    let decoded = BASE64_STANDARD.decode(
        read_res["dataBase64"]
            .as_str()
            .ok_or_else(|| anyhow!("missing dataBase64"))?,
    )?;
    assert_eq!(decoded, png_bytes);

    let stat_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "conversationAttachmentStatV4",
            vec![json!({ "sessionId": sid, "ref": att_ref })],
        )
        .await?;
    assert_eq!(stat_res["fileName"], json!("screen.png"));
    assert_eq!(stat_res["bytes"], json!(png_bytes.len()));

    let preview_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentPreviewSourceV4",
            vec![json!({ "sessionId": sid, "ref": att_ref })],
        )
        .await?;
    assert_eq!(preview_res["kind"], json!("chunked"));

    // Abort an in-progress upload
    let _ = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentBeginV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "sessionId": sid,
                "uploadId": "up-abort-1",
                "fileName": "cancel.txt",
                "mime": "text/plain",
                "totalBytes": 4,
                "totalChunks": 1
            })],
        )
        .await?;
    let abort_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "attachmentAbortV4",
            vec![json!({ "sessionId": sid, "uploadId": "up-abort-1" })],
        )
        .await?;
    assert!(abort_res.is_object());

    // prompt-attachment-transfer stage -> adopt & stage -> cancel
    let local_note = Path::new(&ws.root_path).join("note.txt");
    std::fs::write(&local_note, "hello transfer")?;
    let stage1 = client
        .call(
            channel_names::PROMPT_ATTACHMENT_TRANSFER,
            "stage",
            vec![json!({
                "operationId": "op-stage-1",
                "sessionId": sid,
                "workspacePath": ws.root_path,
                "localPath": local_note.to_string_lossy(),
                "fileName": "note.txt",
                "mime": "text/plain"
            })],
        )
        .await?;
    assert_eq!(stage1["operationId"], json!("op-stage-1"));
    assert_eq!(stage1["staged"], json!(true));
    assert_eq!(stage1["bytes"], json!(14));
    let _ = client
        .call(
            channel_names::PROMPT_ATTACHMENT_TRANSFER,
            "adopt",
            vec![json!({ "operationId": "op-stage-1" })],
        )
        .await?;

    let local_note_cancel = Path::new(&ws.root_path).join("note-cancel.txt");
    std::fs::write(&local_note_cancel, "ephemeral cancel payload")?;
    let stage2 = client
        .call(
            channel_names::PROMPT_ATTACHMENT_TRANSFER,
            "stage",
            vec![json!({
                "operationId": "op-stage-cancel",
                "sessionId": sid,
                "workspacePath": ws.root_path,
                "localPath": local_note_cancel.to_string_lossy(),
                "fileName": "note-cancel.txt",
                "mime": "text/plain"
            })],
        )
        .await?;
    let cancel_ref = stage2["ref"].as_str().unwrap_or("").to_string();
    let _ = client
        .call(
            channel_names::PROMPT_ATTACHMENT_TRANSFER,
            "cancel",
            vec![json!({ "operationId": "op-stage-cancel" })],
        )
        .await?;
    assert!(client
        .call(
            channel_names::ZCODE_AGENT,
            "conversationAttachmentStatV4",
            vec![json!({ "sessionId": sid, "ref": cancel_ref })],
        )
        .await
        .is_err());

    // Image-only sendText (empty text + attachment ref) MUST be accepted!
    let img_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-img-only-1",
                &sid,
                "sendText",
                json!({
                    "text": "",
                    "attachments": [{
                        "ref": att_ref,
                        "fileName": "screen.png",
                        "mime": "image/png",
                        "bytes": png_bytes.len()
                    }]
                }),
            )],
        )
        .await?;
    assert_eq!(img_ack["status"], json!("accepted"));

    // =========================================================================
    // 2. QUEUE COMMANDS: lock, reject-while-locked, edit, release, applyConfig,
    //    reorder, setAutoDrain, sendQueuedNow + Zod-strict QueueState projection
    // =========================================================================
    let q_created = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-queue-sess",
                    "clientId": "test-mobile",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": { "workspaceId": ws.id },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    let q_sid = q_created["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing queue sessionId"))?
        .to_string();

    // Ensure session handle & seed 2 held queued items deterministically
    let q_handle = daemon
        .ensure_session_handle(&q_sid)
        .await
        .map_err(|e| anyhow!(e))?;
    q_handle
        .inbox()
        .set_auto_drain(false, Some("manual".to_string()));
    q_handle.inbox().push(ac_agent::InboxItem {
        id: "qi-1".to_string(),
        text: "First queued prompt".to_string(),
        model_override: None,
        agent_mode: "build".to_string(),
        mode: InboxMode::Queue,
        attachments: Vec::new(),
        attachments_json: Vec::new(),
        source_command_id: Some("cmd-q-1".to_string()),
        client_id: Some("test-mobile".to_string()),
        input_origin: Some("mobile".to_string()),
        model_selection_json: None,
        plan_enabled: None,
        admission_seq: 1,
        created_at_ms: current_unix_ms(),
    });
    q_handle.inbox().push(ac_agent::InboxItem {
        id: "qi-2".to_string(),
        text: "Second queued prompt".to_string(),
        model_override: None,
        agent_mode: "build".to_string(),
        mode: InboxMode::Queue,
        attachments: Vec::new(),
        attachments_json: Vec::new(),
        source_command_id: Some("cmd-q-2".to_string()),
        client_id: Some("test-mobile".to_string()),
        input_origin: Some("mobile".to_string()),
        model_selection_json: None,
        plan_enabled: None,
        admission_seq: 2,
        created_at_ms: current_unix_ms() + 1,
    });

    // Subscribe & inspect initial QueueState projection
    let conv_ev_id = client
        .listen(
            channel_names::ZCODE_AGENT,
            "onDynamicConversationFrame",
            json!({ "workspacePath": ws.root_path }),
        )
        .await?;
    let q_sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": q_sid })],
        )
        .await?;
    let q_sub_id = q_sub["ack"]["subscriptionId"]
        .as_str()
        .or_else(|| q_sub["subscriptionId"].as_str())
        .ok_or_else(|| anyhow!("missing q subscriptionId: {q_sub}"))?
        .to_string();
    let q_snap = resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &q_sub_id, &q_sid).await?;
    assert!(!q_snap.queue.auto_drain);
    assert_eq!(q_snap.queue.pause_reason.as_deref(), Some("manual"));
    assert_eq!(q_snap.queue.items.len(), 2);
    assert_eq!(q_snap.queue.items[0]["queueItemId"], json!("qi-1"));
    assert_eq!(q_snap.queue.items[0]["kind"], json!("sendText"));
    assert_eq!(q_snap.queue.items[0]["dispatch"]["state"], json!("queued"));
    assert_eq!(q_snap.queue.items[1]["queueItemId"], json!("qi-2"));

    // Lock qi-1 for edit
    let lock_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-lock-1",
                &q_sid,
                "lockQueueItemEdit",
                json!({ "queueItemId": "qi-1", "editorId": "ed-1" }),
            )],
        )
        .await?;
    assert_eq!(lock_ack["status"], json!("accepted"));

    // While qi-1 is locked: delete, reorder, sendQueuedNow, and wrong-owner edit MUST reject!
    let del_locked = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-del-locked",
                &q_sid,
                "deleteQueueItem",
                json!({ "queueItemId": "qi-1" }),
            )],
        )
        .await?;
    assert_eq!(del_locked["status"], json!("rejected"));
    assert_eq!(del_locked["reasonCode"], json!("queue.itemLocked"));

    let reorder_locked = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-reorder-locked",
                &q_sid,
                "reorderQueueItem",
                json!({ "queueItemId": "qi-1", "beforeQueueItemId": null }),
            )],
        )
        .await?;
    assert_eq!(reorder_locked["status"], json!("rejected"));
    assert_eq!(reorder_locked["reasonCode"], json!("queue.itemLocked"));

    let promote_locked = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-promote-locked",
                &q_sid,
                "sendQueuedNow",
                json!({ "queueItemId": "qi-1" }),
            )],
        )
        .await?;
    assert_eq!(promote_locked["status"], json!("rejected"));
    assert_eq!(promote_locked["reasonCode"], json!("queue.itemLocked"));

    let edit_wrong_owner = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-edit-wrong-owner",
                &q_sid,
                "editQueueItem",
                json!({ "queueItemId": "qi-1", "newText": "hijack", "editorId": "ed-other" }),
            )],
        )
        .await?;
    assert_eq!(edit_wrong_owner["status"], json!("rejected"));
    assert_eq!(
        edit_wrong_owner["reasonCode"],
        json!("queue.lockOwnerMismatch")
    );

    // Edit qi-1 with matching editorId -> succeeds and releases lock
    let edit_ok = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-edit-ok",
                &q_sid,
                "editQueueItem",
                json!({
                    "queueItemId": "qi-1",
                    "newText": "Edited first prompt",
                    "editorId": "ed-1",
                    "mode": "plan",
                    "planEnabled": true
                }),
            )],
        )
        .await?;
    assert_eq!(edit_ok["status"], json!("accepted"));

    // Lock qi-2 then releaseQueueItemEdit
    let lock2 = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-lock-2",
                &q_sid,
                "lockQueueItemEdit",
                json!({ "queueItemId": "qi-2", "editorId": "ed-2" }),
            )],
        )
        .await?;
    assert_eq!(lock2["status"], json!("accepted"));
    let release2 = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-release-2",
                &q_sid,
                "releaseQueueItemEdit",
                json!({ "queueItemId": "qi-2" }),
            )],
        )
        .await?;
    assert_eq!(release2["status"], json!("accepted"));

    // applyQueueItemsConfig & reorderQueueItem (move qi-2 before qi-1)
    let cfg_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-apply-cfg",
                &q_sid,
                "applyQueueItemsConfig",
                json!({ "queueItemIds": ["qi-1", "qi-2"], "mode": "guarded" }),
            )],
        )
        .await?;
    assert_eq!(cfg_ack["status"], json!("accepted"));

    let reorder_ok = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-reorder-ok",
                &q_sid,
                "reorderQueueItem",
                json!({ "queueItemId": "qi-2", "beforeQueueItemId": "qi-1" }),
            )],
        )
        .await?;
    assert_eq!(reorder_ok["status"], json!("accepted"));
    let ordered_ids: Vec<String> = q_handle
        .inbox()
        .list_items()
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ordered_ids, vec!["qi-2".to_string(), "qi-1".to_string()]);

    // sendQueuedNow(qi-1) jumps the queue while paused, then setAutoDrain(true) resumes auto-drain
    let send_now_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-send-now-1",
                &q_sid,
                "sendQueuedNow",
                json!({ "queueItemId": "qi-1" }),
            )],
        )
        .await?;
    assert_eq!(send_now_ack["status"], json!("accepted"));
    assert_eq!(send_now_ack["result"]["type"], json!("inputAccepted"));
    assert_eq!(send_now_ack["result"]["delivery"], json!("startNow"));

    let drain_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-auto-drain-on",
                &q_sid,
                "setAutoDrain",
                json!({ "autoDrain": true }),
            )],
        )
        .await?;
    assert_eq!(drain_ack["status"], json!("accepted"));
    assert!(q_handle.inbox().auto_drain_state().0);

    // =========================================================================
    // 3. GOAL PAUSE / RESUME + SNOOZE INTERACTION AUTO-RESOLUTION
    // =========================================================================
    let g_created = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-create-goal-sess",
                    "clientId": "test-mobile",
                    "sessionId": null,
                    "type": "createSession",
                    "payload": { "workspaceId": ws.id },
                    "issuedAt": current_unix_ms()
                }
            })],
        )
        .await?;
    let g_sid = g_created["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing goal sessionId"))?
        .to_string();

    // Seed an unresolved ApprovalRequested event before subscribing so projector tracks it cleanly
    let approval_ev = SessionEvent {
        session_id: g_sid.clone(),
        seq_id: 1,
        turn_id: "turn-snooze-1".to_string(),
        timestamp_ms: current_unix_ms(),
        detail: Some(session_event::Detail::ApprovalRequested(ApprovalRequested {
            request_id: "ask-snooze-1".to_string(),
            tool_name: "bash".to_string(),
            summary: "cargo test".to_string(),
            cwd: ws.root_path.clone(),
            risk_level: 1,
        })),
    };
    daemon.storage.append_event(
        &g_sid,
        "turn-snooze-1",
        "approval_required",
        &approval_ev.encode_to_vec(),
    )?;

    let g_sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": g_sid })],
        )
        .await?;
    let g_sub_id = g_sub["ack"]["subscriptionId"]
        .as_str()
        .or_else(|| g_sub["subscriptionId"].as_str())
        .ok_or_else(|| anyhow!("missing g subscriptionId: {g_sub}"))?
        .to_string();

    let goal_start = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-goal-start",
                &g_sid,
                "sendGoalCommand",
                json!({ "text": "Verify all unit tests stay green" }),
            )],
        )
        .await?;
    assert_eq!(goal_start["status"], json!("accepted"));

    let pause_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd("cmd-goal-pause", &g_sid, "pauseGoal", json!({}))],
        )
        .await?;
    assert_eq!(pause_ack["status"], json!("accepted"));
    let paused_snap =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    assert_eq!(
        paused_snap.goal.as_ref().map(|g| g.status.as_str()),
        Some("paused")
    );
    assert!(paused_snap.availability.resume_goal.allowed);
    assert!(!paused_snap.availability.pause_goal.allowed);

    let resume_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd("cmd-goal-resume", &g_sid, "resumeGoal", json!({}))],
        )
        .await?;
    assert_eq!(resume_ack["status"], json!("accepted"));
    let resumed_snap =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    let resumed_status = resumed_snap.goal.as_ref().map(|g| g.status.as_str());
    assert!(
        matches!(resumed_status, Some("active" | "verifying" | "failed")),
        "expected resumed goal to leave paused state and execute, got {resumed_status:?}"
    );
    assert!(!resumed_snap.availability.resume_goal.allowed);

    // Snooze interaction auto-resolution: noop for missing interaction, accepted + snoozed for active
    let snooze_noop = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-snooze-missing",
                &g_sid,
                "snoozeInteractionAutoResolution",
                json!({ "interactionId": "missing-id" }),
            )],
        )
        .await?;
    assert_eq!(snooze_noop["status"], json!("noop"));

    let snooze_ok = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-snooze-1",
                &g_sid,
                "snoozeInteractionAutoResolution",
                json!({ "interactionId": "ask-snooze-1" }),
            )],
        )
        .await?;
    assert_eq!(snooze_ok["status"], json!("accepted"));
    let snoozed_snap =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    let snoozed_int = snoozed_snap
        .pending_interactions
        .iter()
        .find(|i| i.interaction_id == "ask-snooze-1")
        .ok_or_else(|| anyhow!("missing ask-snooze-1"))?;
    let snoozed_json = serde_json::to_value(snoozed_int)?;
    assert_eq!(snoozed_json["autoResolution"]["state"], json!("snoozed"));

    // =========================================================================
    // 4. SELECTION SIDE CHAT (`createSelectionSideSession`) + Quote Comment Cap
    // =========================================================================
    let quote_cap = client
        .call(
            channel_names::ZCODE_AGENT,
            "supportsConversationQuoteComment",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert_eq!(quote_cap, json!(true));

    let side_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-side-empty",
                &sid,
                "createSelectionSideSession",
                json!({}),
            )],
        )
        .await?;
    assert_eq!(side_ack["status"], json!("accepted"));
    assert_eq!(
        side_ack["result"]["type"],
        json!("createSelectionSideSession")
    );
    let side_sid = side_ack["result"]["sessionId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing side sessionId"))?
        .to_string();
    assert_ne!(side_sid, sid);

    // Side chat session MUST NOT appear in sidebar tree, yet MUST be subscribable directly
    let tree = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    let tree_str = serde_json::to_string(&tree)?;
    assert!(
        !tree_str.contains(&side_sid),
        "side_chat session leaked into sidebar tree: {side_sid}"
    );
    let side_sub = client
        .call(
            channel_names::ZCODE_AGENT,
            "subscribeConversationV4",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": side_sid })],
        )
        .await?;
    assert!(side_sub["ack"]["subscriptionId"]
        .as_str()
        .or_else(|| side_sub["subscriptionId"].as_str())
        .is_some());

    let side_with_input = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-side-input",
                &sid,
                "createSelectionSideSession",
                json!({ "firstInput": { "text": "Explain this function" } }),
            )],
        )
        .await?;
    assert_eq!(side_with_input["status"], json!("accepted"));
    assert_eq!(
        side_with_input["result"]["type"],
        json!("createSelectionSideSession")
    );
    assert_eq!(
        side_with_input["result"]["input"]["delivery"],
        json!("startNow")
    );

    // =========================================================================
    // 5. WORKSPACE HOOK TRUST REVIEW (All 4 Commands + Soft Gate)
    // =========================================================================
    let hooks_dir = Path::new(&ws.root_path).join(".zcode");
    std::fs::create_dir_all(&hooks_dir)?;
    std::fs::write(
        hooks_dir.join("hooks.json"),
        serde_json::to_string_pretty(&json!({
            "hooks": {
                "PreToolUse": [
                    {
                        "matcher": "bash",
                        "hooks": [
                            { "type": "command", "command": "echo pre-tool-audit", "timeout": 15 }
                        ]
                    }
                ]
            }
        }))?,
    )?;

    // Snapshot now advertises workspaceHookAdmission with pendingCount=1 & 64-hex bundleDigest
    let hook_snap_before =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    let admission = hook_snap_before
        .workspace_hook_admission
        .as_ref()
        .ok_or_else(|| anyhow!("expected workspaceHookAdmission before trust"))?;
    assert_eq!(admission.pending_count, 1);
    assert_eq!(admission.bundle_digest.len(), 64);
    let bundle_digest = admission.bundle_digest.clone();
    let ws_identity = admission
        .workspace_identity
        .clone()
        .unwrap_or_else(|| ws.root_path.clone());

    // 5a. requestWorkspaceHookReview creates Zod-strict PendingInteraction
    let req_review_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-hook-req",
                &g_sid,
                "requestWorkspaceHookReview",
                json!({
                    "sessionId": g_sid,
                    "workspaceIdentity": ws_identity,
                    "bundleDigest": bundle_digest
                }),
            )],
        )
        .await?;
    assert_eq!(req_review_ack["status"], json!("accepted"));

    let hook_snap_review =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    let review_int = hook_snap_review
        .pending_interactions
        .iter()
        .find(|i| i.kind == "workspaceHookReview")
        .ok_or_else(|| anyhow!("missing workspaceHookReview pending interaction"))?;
    assert!(review_int.auto_resolution.is_none());
    let review_json = serde_json::to_value(review_int)?;
    let review_payload = &review_json["payload"];
    assert_eq!(review_payload["kind"], json!("workspaceHookReview"));
    assert_eq!(
        review_payload["warningCode"],
        json!("workspace_hooks_execute_code")
    );
    assert_eq!(review_payload["summary"]["hookCount"], json!(1));
    assert_eq!(review_payload["summary"]["eventCount"], json!(1));
    assert_eq!(review_payload["summary"]["pendingCount"], json!(1));
    assert_eq!(
        review_payload["interactionId"],
        json!(review_int.interaction_id)
    );
    let review_flow_id = review_payload["reviewFlowId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing reviewFlowId"))?
        .to_string();
    let generation = review_payload["generation"]
        .as_u64()
        .ok_or_else(|| anyhow!("missing generation"))?;
    let review_item_id = review_payload["items"][0]["reviewItemId"]
        .as_str()
        .ok_or_else(|| anyhow!("missing reviewItemId"))?
        .to_string();
    assert_eq!(
        review_payload["items"][0]["trustState"],
        json!("pending_trust")
    );

    // 5b. toggleWorkspaceHookReviewItem updates configuredEnabled
    let toggle_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-hook-toggle",
                &g_sid,
                "toggleWorkspaceHookReviewItem",
                json!({
                    "sessionId": g_sid,
                    "taskId": g_sid,
                    "runId": format!("run-{g_sid}"),
                    "workspaceIdentity": ws_identity,
                    "bundleDigest": bundle_digest,
                    "reviewFlowId": review_flow_id,
                    "generation": generation,
                    "interactionId": review_int.interaction_id,
                    "reviewItemId": review_item_id,
                    "enabled": false
                }),
            )],
        )
        .await?;
    assert_eq!(toggle_ack["status"], json!("accepted"));
    let hook_snap_toggled =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    let toggled_int = hook_snap_toggled
        .pending_interactions
        .iter()
        .find(|i| i.kind == "workspaceHookReview")
        .ok_or_else(|| anyhow!("missing toggled review"))?;
    let toggled_json = serde_json::to_value(toggled_int)?;
    assert_eq!(
        toggled_json["payload"]["items"][0]["configuredEnabled"],
        json!(false)
    );

    // 5c. respondWorkspaceHookReview trusts selected item & clears pending admission
    let respond_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-hook-respond",
                &g_sid,
                "respondWorkspaceHookReview",
                json!({
                    "sessionId": g_sid,
                    "taskId": g_sid,
                    "runId": format!("run-{g_sid}"),
                    "workspaceIdentity": ws_identity,
                    "bundleDigest": bundle_digest,
                    "reviewFlowId": review_flow_id,
                    "generation": generation,
                    "interactionId": review_int.interaction_id,
                    "decision": {
                        "action": "trust_selected",
                        "reviewItemIds": [review_item_id]
                    }
                }),
            )],
        )
        .await?;
    assert_eq!(respond_ack["status"], json!("accepted"));
    let hook_snap_trusted =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    assert!(
        !hook_snap_trusted
            .pending_interactions
            .iter()
            .any(|i| i.kind == "workspaceHookReview"),
        "review card should be dismissed after trust_selected"
    );
    assert!(
        hook_snap_trusted.workspace_hook_admission.is_none(),
        "workspaceHookAdmission should clear once all hooks are trusted"
    );

    // 5d. revokeWorkspaceHookTrust revokes item & restores pendingCount=1
    let revoke_ack = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![send_cmd(
                "cmd-hook-revoke",
                &g_sid,
                "revokeWorkspaceHookTrust",
                json!({
                    "sessionId": g_sid,
                    "taskId": g_sid,
                    "runId": format!("run-{g_sid}"),
                    "workspaceIdentity": ws_identity,
                    "bundleDigest": bundle_digest,
                    "reviewFlowId": review_flow_id,
                    "generation": generation,
                    "interactionId": review_int.interaction_id,
                    "reviewItemIds": [review_item_id]
                }),
            )],
        )
        .await?;
    assert_eq!(revoke_ack["status"], json!("accepted"));
    let hook_snap_revoked =
        resync_snapshot(&mut client, conv_ev_id, &ws.root_path, &g_sub_id, &g_sid).await?;
    assert_eq!(
        hook_snap_revoked
            .workspace_hook_admission
            .as_ref()
            .map(|a| a.pending_count),
        Some(1)
    );

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn fresh_install_zero_sample_projects_create_project_and_worktrees() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. Fresh install MUST start with ZERO hardcoded sample projects and ZERO tasks.
    let initial_tree = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    assert_eq!(
        initial_tree["projects"].as_array().map(Vec::len),
        Some(0),
        "fresh install must not auto-seed sample projects: {initial_tree}"
    );
    assert_eq!(initial_tree["tasks"].as_array().map(Vec::len), Some(0));

    let initial_list = client
        .call(channel_names::PROJECT, "list", vec![json!({})])
        .await?;
    assert_eq!(initial_list.as_array().map(Vec::len), Some(0));

    // 2. ensureConversationWorkspace works cleanly using hidden scratch workspace without polluting Projects.
    let conv_ws = client
        .call(
            channel_names::FILE,
            "ensureConversationWorkspace",
            vec![json!({})],
        )
        .await?;
    assert!(conv_ws["path"].as_str().is_some_and(|p| !p.is_empty()));
    assert!(
        daemon.storage.get_workspace("ws-conversation-home")?.is_some(),
        "conversation home workspace must be persisted in SQLite so sessions and terminal PTY work with 0 projects"
    );
    let after_scratch_tree = client
        .call(channel_names::PROJECT, "readTree", vec![json!({})])
        .await?;
    assert_eq!(
        after_scratch_tree["projects"].as_array().map(Vec::len),
        Some(0),
        "hidden conversation scratch workspace must not appear in Projects"
    );

    // 3. Create project by name alone (no explicit folder selected) creates unique folders under projects_dir.
    let p1 = client
        .call(
            channel_names::PROJECT,
            "saveProject",
            vec![json!({
                "name": "My Mobile App",
                "defaultName": "New project",
                "roots": []
            })],
        )
        .await?;
    assert_eq!(p1["name"], json!("My Mobile App"));
    let p1_root = p1["roots"][0]["rootPath"]
        .as_str()
        .expect("p1 rootPath")
        .to_string();
    assert!(std::path::Path::new(&p1_root).is_dir());

    // Duplicate name without explicit roots gets a distinct non-colliding folder.
    let p2 = client
        .call(
            channel_names::PROJECT,
            "saveProject",
            vec![json!({
                "name": "My Mobile App",
                "defaultName": "New project",
                "roots": []
            })],
        )
        .await?;
    let p2_root = p2["roots"][0]["rootPath"]
        .as_str()
        .expect("p2 rootPath")
        .to_string();
    assert_ne!(p1_root, p2_root);
    assert!(std::path::Path::new(&p2_root).is_dir());

    // 4. Create project with explicit imported folder (no explicit name) derives project name from folder basename.
    let imported_dir = daemon.paths.projects_dir().join("imported-camera-app");
    std::fs::create_dir_all(&imported_dir)?;
    let p3 = client
        .call(
            channel_names::PROJECT,
            "saveProject",
            vec![json!({
                "defaultName": "New project",
                "roots": [imported_dir.to_string_lossy().to_string()]
            })],
        )
        .await?;
    assert_eq!(p3["name"], json!("imported-camera-app"));

    // 5. readDirectory defaults to projects_dir and emits `"type": "directory"` for subdirectories.
    let dir_listing = client
        .call(channel_names::PROJECT, "readDirectory", vec![json!({})])
        .await?;
    let entries = dir_listing["entries"].as_array().expect("entries array");
    assert!(
        entries
            .iter()
            .any(|e| e["name"] == json!("imported-camera-app") && e["type"] == json!("directory")),
        "readDirectory must emit type='directory' for subdirectories: {dir_listing}"
    );

    // 6. Worktree inventory + live onDidChangeWorktrees subscription + prune/remove.
    let wt_ev_id = client
        .listen(
            channel_names::MANAGED_WORKTREE_INVENTORY,
            "onDidChangeWorktrees",
            json!({}),
        )
        .await?;
    let wt_dir = daemon
        .paths
        .projects_dir()
        .join("worktrees")
        .join("test-wt-branch");
    std::fs::create_dir_all(&wt_dir)?;
    std::fs::write(wt_dir.join("hello.txt"), b"hello worktree")?;
    let p1_id = p1["id"].as_str().expect("p1 id").to_string();
    let now = chrono::Utc::now().timestamp_millis();
    daemon.storage.upsert_worktree(&ac_storage::WorktreeRecord {
        id: "wt-test-1".to_string(),
        workspace_id: p1_id,
        session_id: None,
        branch_name: "feat/mobile-test".to_string(),
        worktree_path: wt_dir.to_string_lossy().to_string(),
        base_ref: "HEAD".to_string(),
        status: "active".to_string(),
        created_at_ms: now,
        updated_at_ms: now,
    })?;

    let wt_list = client
        .call(
            channel_names::MANAGED_WORKTREE_INVENTORY,
            "listWorktrees",
            vec![json!({})],
        )
        .await?;
    let wt_arr = wt_list.as_array().expect("worktrees array");
    assert_eq!(wt_arr.len(), 1);
    assert_eq!(wt_arr[0]["branchName"], json!("feat/mobile-test"));
    assert_eq!(wt_arr[0]["state"], json!("ok"));

    let measured = client
        .call(
            channel_names::MANAGED_WORKTREE_INVENTORY,
            "measureWorktree",
            vec![json!({ "path": wt_dir.to_string_lossy().to_string() })],
        )
        .await?;
    assert!(measured["bytes"].as_u64().unwrap_or(0) >= 14);

    let removed = client
        .call(
            channel_names::MANAGED_WORKTREE_INVENTORY,
            "removeWorktree",
            vec![json!({ "path": wt_dir.to_string_lossy().to_string() })],
        )
        .await?;
    assert_eq!(removed["ok"], json!(true));
    assert!(!wt_dir.exists(), "managed worktree dir should be deleted");

    // Verify onDidChangeWorktrees emitted after removeWorktree
    let changed_ev = client.next_event(wt_ev_id).await?;
    assert!(changed_ev.is_null());

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn local_preview_http_serves_jailed_html_and_rejects_unauthorized_or_escaped_paths(
) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let proj_dir = daemon.paths.projects_dir().join("testandroidcode");
    std::fs::create_dir_all(&proj_dir)?;
    let html_path = proj_dir.join("pelican-bicycle.html");
    let html_body = "<!doctype html><html><body><svg id=\"pelican\"></svg></body></html>";
    std::fs::write(&html_path, html_body)?;

    let bridge = daemon.start_zcode_bridge().await?;

    async fn http_get(port: u16, target: &str) -> Result<String> {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await?;
        let req = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await?;
        s.flush().await?;
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    // 1. Valid token + jailed workspace HTML file -> 200 OK with text/html; charset=utf-8
    let full_url = bridge.local_preview_url(&html_path.to_string_lossy());
    let path_part = full_url
        .split_once(&format!("127.0.0.1:{}", bridge.port))
        .map(|(_, p)| p)
        .expect("url path part");
    let resp_ok = http_get(bridge.port, path_part).await?;
    assert!(resp_ok.starts_with("HTTP/1.1 200 OK\r\n"), "got: {resp_ok}");
    assert!(
        resp_ok.contains("Content-Type: text/html; charset=utf-8\r\n"),
        "missing html mime: {resp_ok}"
    );
    assert!(resp_ok.ends_with(html_body), "body mismatch: {resp_ok}");

    // 2. Wrong token -> 401 Unauthorized
    let wrong_target = path_part.replace(&bridge.token, "deadbeef0000");
    let resp_401 = http_get(bridge.port, &wrong_target).await?;
    assert!(
        resp_401.starts_with("HTTP/1.1 401 Unauthorized\r\n"),
        "expected 401, got: {resp_401}"
    );

    // 3. Path traversal `..` -> 403 Forbidden
    let trav_target = format!("/local-preview/{}/fs/a/../b/secret.txt", bridge.token);
    let resp_403_trav = http_get(bridge.port, &trav_target).await?;
    assert!(
        resp_403_trav.starts_with("HTTP/1.1 403 Forbidden\r\n"),
        "expected 403 traversal, got: {resp_403_trav}"
    );

    // 4. Protected SQLite DB file outside workspaces -> 403 Forbidden
    let db_url = bridge.local_preview_url(&daemon.paths.db_path().to_string_lossy());
    let db_path_part = db_url
        .split_once(&format!("127.0.0.1:{}", bridge.port))
        .map(|(_, p)| p)
        .expect("db url path part");
    let resp_403_db = http_get(bridge.port, db_path_part).await?;
    assert!(
        resp_403_db.starts_with("HTTP/1.1 403 Forbidden\r\n"),
        "expected 403 for db path, got: {resp_403_db}"
    );

    // 5. Missing file inside workspace -> 404 Not Found
    let missing_url = bridge.local_preview_url(&proj_dir.join("missing.html").to_string_lossy());
    let missing_part = missing_url
        .split_once(&format!("127.0.0.1:{}", bridge.port))
        .map(|(_, p)| p)
        .expect("missing url path part");
    let resp_404 = http_get(bridge.port, missing_part).await?;
    assert!(
        resp_404.starts_with("HTTP/1.1 404 Not Found\r\n"),
        "expected 404, got: {resp_404}"
    );

    // 6. Regular WebSocket upgrade on the exact same port still succeeds seamlessly
    let mut ws_client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;
    let init = ws_client
        .call(
            channel_names::ZCODE_AGENT,
            "initialize",
            vec![json!({ "workspacePath": proj_dir.to_string_lossy().to_string() })],
        )
        .await?;
    assert_eq!(init["available"], json!(true));

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn file_service_returns_v4_entry_types_and_text_slice_contract() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let proj_dir = std::path::PathBuf::from(&ws.root_path);
    let hidden_dir = proj_dir.join(".androidcode");
    std::fs::create_dir_all(&hidden_dir)?;
    let html_file = proj_dir.join("pelican-bicycle.html");
    let html_src = "<!doctype html>\n<html><body><svg></svg></body></html>\n";
    std::fs::write(&html_file, html_src)?;
    std::fs::write(hidden_dir.join("config.json"), "{\"ok\":true}")?;

    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    let entries = client
        .call(
            channel_names::FILE,
            "readdir",
            vec![json!({
                "path": proj_dir.to_string_lossy().to_string(),
                "includeHidden": true
            })],
        )
        .await?;
    let arr = entries.as_array().expect("readdir array");
    let dir_entry = arr
        .iter()
        .find(|e| e["name"] == ".androidcode")
        .expect(".androidcode dir");
    assert_eq!(dir_entry["type"], json!("directory"));
    assert_eq!(dir_entry["isDirectory"], json!(true));
    assert_eq!(dir_entry["isSymbolicLink"], json!(false));

    let file_entry = arr
        .iter()
        .find(|e| e["name"] == "pelican-bicycle.html")
        .expect("pelican-bicycle.html file");
    assert_eq!(file_entry["type"], json!("file"));
    assert_eq!(file_entry["isFile"], json!(true));
    assert_eq!(file_entry["isSymbolicLink"], json!(false));

    let st = client
        .call(
            channel_names::FILE,
            "stat",
            vec![json!({ "path": html_file.to_string_lossy().to_string() })],
        )
        .await?;
    assert_eq!(st["type"], json!("file"));
    assert_eq!(st["isFile"], json!(true));

    let slice = client
        .call(
            channel_names::FILE,
            "readTextFile",
            vec![json!({
                "path": html_file.to_string_lossy().to_string(),
                "offset": 0,
                "length": 4096
            })],
        )
        .await?;
    assert_eq!(slice["content"], json!(html_src));
    assert_eq!(slice["bytesRead"], json!(html_src.len()));
    assert_eq!(slice["totalBytes"], json!(html_src.len()));
    assert_eq!(slice["truncated"], json!(false));
    assert_eq!(slice["isBinary"], json!(false));

    let media = client
        .call(
            channel_names::FILE,
            "readMediaPreview",
            vec![json!({ "path": html_file.to_string_lossy().to_string() })],
        )
        .await?;
    assert!(media["mediaType"].is_string(), "expected mediaType field: {media}");

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn local_preview_resolves_relative_workspace_paths_and_rejects_traversal() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let proj_dir = std::path::PathBuf::from(&ws.root_path);
    let html_file = proj_dir.join("pelican-bicycle.html");
    let html_src = "<!doctype html><html><body>Pelican OK</body></html>";
    std::fs::write(&html_file, html_src)?;

    // Also create a sensitive file outside allowed workspace roots to confirm jail enforcement
    let outside_secret = tmp.path().join("outside-secret.html");
    std::fs::write(&outside_secret, "SECRET")?;

    let bridge = daemon.start_zcode_bridge().await?;
    let http = reqwest::Client::new();

    // 1. Relative path `/local-preview/<token>/fs/pelican-bicycle.html` resolves inside registered workspace
    let rel_url = format!(
        "http://127.0.0.1:{}/local-preview/{}/fs/pelican-bicycle.html",
        bridge.port, bridge.token
    );
    let resp = http.get(&rel_url).send().await?;
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/html"), "expected text/html, got {ct}");
    assert_eq!(resp.text().await?, html_src);

    // 2. Traversal attempt is strictly blocked
    let trav_url = format!(
        "http://127.0.0.1:{}/local-preview/{}/fs/../outside-secret.html",
        bridge.port, bridge.token
    );
    let trav_resp = http.get(&trav_url).send().await?;
    assert!(
        trav_resp.status() == reqwest::StatusCode::FORBIDDEN
            || trav_resp.status() == reqwest::StatusCode::NOT_FOUND
            || trav_resp.status() == reqwest::StatusCode::BAD_REQUEST,
        "traversal must not succeed, got {}",
        trav_resp.status()
    );

    bridge.stop();
    Ok(())
}

#[tokio::test]
async fn zcode_parity_file_diff_plugin_validation_workflows_and_output_styles() -> Result<()> {
    let tmp = TempDir::new()?;
    let daemon = test_daemon(&tmp)?;
    let ws = starter_workspace(&daemon)?;
    let ws_root = std::path::PathBuf::from(&ws.root_path);

    // Prepare a real saved workflow, custom output style, and workspace plugin with stdio+http MCP
    std::fs::create_dir_all(ws_root.join(".zcode").join("workflows"))?;
    std::fs::write(
        ws_root.join(".zcode").join("workflows").join("release-check.md"),
        "---\nname: release-check\ndescription: Verify release build invariants\n---\nRun cargo clippy and tests.\n",
    )?;
    std::fs::create_dir_all(ws_root.join(".zcode").join("output-styles"))?;
    std::fs::write(
        ws_root.join(".zcode").join("output-styles").join("terse-mobile.md"),
        "---\nname: Terse Mobile\ndescription: Short scannable responses for small screens\n---\nKeep answers short.\n",
    )?;
    let custom_plugin_dir = ws_root.join(".androidcode").join("plugins").join("demo-plug");
    std::fs::create_dir_all(custom_plugin_dir.join("skills").join("hello"))?;
    std::fs::write(
        custom_plugin_dir.join("plugin.json"),
        r#"{"id":"demo-plug","name":"Demo Plugin","version":"0.1.0","mcpServers":{"remote":{"url":"https://example.com/mcp"},"localNode":{"command":"npx","args":["-y","demo"]}}}"#,
    )?;
    std::fs::write(
        custom_plugin_dir.join("skills").join("hello").join("SKILL.md"),
        "---\nname: hello\ndescription: Demo skill\n---\nSay hello.\n",
    )?;

    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. plugin-creator official skill is exposed with exact pluginId/scope/enabled required by `Create plugin`
    let skills_res = client
        .call(
            channel_names::SKILLS,
            "list",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    let skills = skills_res["skills"]
        .as_array()
        .ok_or_else(|| anyhow!("missing skills array"))?;
    let creator = skills
        .iter()
        .find(|s| s["name"] == json!("plugin-creator"))
        .ok_or_else(|| anyhow!("missing plugin-creator skill"))?;
    assert_eq!(creator["pluginId"], json!("plugin-creator@zcode-plugins-official"));
    assert_eq!(creator["scope"], json!("plugin"));
    assert_eq!(creator["enabled"], json!(true));
    assert!(!creator["path"].as_str().unwrap_or("").trim().is_empty());

    // 2. validatePlugin detects real runnable vs Android-unsupported stdio MCP + rejects missing source
    let val_ok = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "validatePlugin",
            vec![json!({ "workspaceId": ws.id, "source": "demo-plug" })],
        )
        .await?;
    assert_eq!(val_ok["valid"], json!(true));
    assert!(
        val_ok["compatibility"]["unsupported"]
            .as_array()
            .unwrap_or(&Vec::new())
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("localNode")),
        "expected npx stdio MCP to be flagged unsupported: {val_ok}"
    );
    assert!(
        val_ok["compatibility"]["runnable"]
            .as_array()
            .unwrap_or(&Vec::new())
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("remote")),
        "expected HTTP MCP to be runnable: {val_ok}"
    );
    let val_missing = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "validatePlugin",
            vec![json!({ "workspaceId": ws.id, "source": "does-not-exist-xyz" })],
        )
        .await?;
    assert_eq!(val_missing["valid"], json!(false));

    // 3. configurePlugin / resetPluginConfig persist & clear real options
    let cfg_res = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "configurePlugin",
            vec![json!({
                "workspaceId": ws.id,
                "pluginId": "demo-plug",
                "options": { "apiMode": "fast", "retries": 3 }
            })],
        )
        .await?;
    assert_eq!(cfg_res["ok"], json!(true));
    assert_eq!(cfg_res["options"]["apiMode"], json!("fast"));
    let reset_res = client
        .call(
            channel_names::PLUGIN_MANAGEMENT,
            "resetPluginConfig",
            vec![json!({ "workspaceId": ws.id, "pluginId": "demo-plug" })],
        )
        .await?;
    assert_eq!(reset_res["ok"], json!(true));

    // 4. listSavedWorkflows & getSavedWorkflow discover real `.zcode/workflows/*.md`
    let wf_list = client
        .call(
            channel_names::ZCODE_AGENT,
            "listSavedWorkflows",
            vec![json!({ "workspaceId": ws.id, "scope": "project" })],
        )
        .await?;
    let wfs = wf_list["workflows"]
        .as_array()
        .ok_or_else(|| anyhow!("missing workflows array"))?;
    assert!(
        wfs.iter().any(|w| w["name"] == json!("release-check")),
        "expected release-check workflow: {wf_list}"
    );
    let wf_get = client
        .call(
            channel_names::ZCODE_AGENT,
            "getSavedWorkflow",
            vec![json!({ "workspaceId": ws.id, "scope": "project", "name": "release-check" })],
        )
        .await?;
    assert_eq!(wf_get["ok"], json!(true));
    assert_eq!(wf_get["name"], json!("release-check"));
    assert_eq!(wf_get["scope"], json!("project"));
    assert!(wf_get["script"].as_str().unwrap_or("").contains("cargo clippy"));

    // 5. output-style listStyles discovers custom `.zcode/output-styles/*.md` alongside built-ins
    let styles_res = client
        .call(
            channel_names::OUTPUT_STYLE,
            "listStyles",
            vec![json!({ "workspaceId": ws.id })],
        )
        .await?;
    let styles = styles_res["styles"]
        .as_array()
        .ok_or_else(|| anyhow!("missing styles array"))?;
    assert!(
        styles.iter().any(|s| s["id"] == json!("terse-mobile") && s["name"] == json!("Terse Mobile")),
        "expected custom output style terse-mobile: {styles_res}"
    );

    bridge.stop();
    Ok(())
}

/// Layer 2 Automated BE↔FE Contract Gate for ZCode v4.2.0 Parity:
/// Verifies every RPC, V4 command, and schema contract closed during the Layer 1 audit so no
/// silent wildcard fallback or schema drift can regress undetected.
#[tokio::test]
async fn zcode_v42_full_parity_contract_gate() -> anyhow::Result<()> {
    let tmp = TempDir::new()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.test".to_string(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths.clone())?;
    daemon.ensure_starter_workspace()?;
    let ws = daemon.storage.list_workspaces()?.remove(0);
    let ws_root = std::path::PathBuf::from(&ws.root_path);

    // Seed a real git commit + ignored file + saved workflow + GenUI html doc
    let _ = std::process::Command::new("git")
        .args(["init"])
        .current_dir(&ws_root)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.email", "test@androidcode.dev"])
        .current_dir(&ws_root)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.name", "AndroidCode Test"])
        .current_dir(&ws_root)
        .output();
    std::fs::write(ws_root.join(".gitignore"), "ignored.log\n")?;
    std::fs::write(ws_root.join("ignored.log"), "secret\n")?;
    std::fs::write(ws_root.join("hello.rs"), "fn main() {}\n")?;
    let _ = std::process::Command::new("git")
        .args(["add", ".gitignore", "hello.rs"])
        .current_dir(&ws_root)
        .output();
    let _ = std::process::Command::new("git")
        .args(["commit", "-m", "chore: initial test commit"])
        .current_dir(&ws_root)
        .output();
    std::fs::write(ws_root.join("hello.rs"), "fn main() { println!(\"hi\"); }\n")?;

    let wf_dir = ws_root.join(".zcode").join("workflows");
    std::fs::create_dir_all(&wf_dir)?;
    std::fs::write(
        wf_dir.join("smoke-wf.md"),
        "---\nname: smoke-wf\ndescription: Smoke test workflow\n---\nCheck git status.\n",
    )?;
    std::fs::write(ws_root.join("widget.html"), "<html><body>OK</body></html>")?;

    let bridge = daemon.start_zcode_bridge().await?;
    let mut client = TestRpcClient::connect(bridge.port, &bridge.ws_url()).await?;

    // 1. broadcast.send + commitClaim + releaseClaim
    let claimed = client
        .call(channel_names::BROADCAST, "commitClaim", vec![json!({ "key": "k" })])
        .await?;
    assert_eq!(claimed, json!(true));
    let _ = client
        .call(channel_names::BROADCAST, "send", vec![json!({ "type": "settings-updated" })])
        .await?;
    let _ = client
        .call(channel_names::BROADCAST, "releaseClaim", vec![json!({ "key": "k" })])
        .await?;

    // 2. git: generateCommitMessage, getCommitGraph, getIgnoredPaths
    let msg_res = client
        .call(
            channel_names::GIT,
            "generateCommitMessage",
            vec![json!({ "workspacePath": ws.root_path, "includeUnstaged": true })],
        )
        .await?;
    assert!(
        msg_res["message"].as_str().unwrap_or("").contains("hello.rs"),
        "expected hello.rs in generated commit message: {msg_res}"
    );
    let graph = client
        .call(
            channel_names::GIT,
            "getCommitGraph",
            vec![json!({ "workspacePath": ws.root_path, "maxCount": 10 })],
        )
        .await?;
    assert!(
        !graph["commits"].as_array().unwrap_or(&Vec::new()).is_empty(),
        "expected non-empty commit graph: {graph}"
    );
    let ignored = client
        .call(
            channel_names::GIT,
            "getIgnoredPaths",
            vec![json!({ "workspacePath": ws.root_path, "paths": ["ignored.log", "hello.rs"] })],
        )
        .await?;
    assert_eq!(ignored, json!(["ignored.log"]));

    // 3. output-style CRUD (addStyle -> listStyles -> updateStyle -> deleteStyle)
    let _ = client
        .call(
            channel_names::OUTPUT_STYLE,
            "addStyle",
            vec![json!({
                "config": {
                    "id": "concise-ops",
                    "name": "Concise Ops",
                    "description": "Short operational responses",
                    "prompt": "Always reply in bullet points."
                }
            })],
        )
        .await?;
    let list_after_add = client
        .call(channel_names::OUTPUT_STYLE, "listStyles", vec![json!({ "workspaceId": ws.id })])
        .await?;
    assert!(list_after_add["styles"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s["id"] == json!("concise-ops")));
    let _ = client
        .call(
            channel_names::OUTPUT_STYLE,
            "updateStyle",
            vec![json!({
                "id": "concise-ops",
                "config": { "name": "Concise Ops v2", "description": "Updated", "prompt": "Updated." }
            })],
        )
        .await?;
    let _ = client
        .call(channel_names::OUTPUT_STYLE, "deleteStyle", vec![json!({ "id": "concise-ops" })])
        .await?;
    let list_after_del = client
        .call(channel_names::OUTPUT_STYLE, "listStyles", vec![json!({ "workspaceId": ws.id })])
        .await?;
    assert!(!list_after_del["styles"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .any(|s| s["id"] == json!("concise-ops")));

    // 4. zcode-agent: SavedWorkflow meta update, strict get, resolveSuggestedPluginReference, listSessionSubagents, resyncSessionsIndexV4, readSessionDebug
    let meta_upd = client
        .call(
            channel_names::ZCODE_AGENT,
            "updateSavedWorkflowMeta",
            vec![json!({
                "workspacePath": ws.root_path,
                "name": "smoke-wf",
                "scope": "project",
                "meta": { "description": "Updated smoke workflow", "whenToUse": "Before release" }
            })],
        )
        .await?;
    assert_eq!(meta_upd["ok"], json!(true));
    let wf_read = client
        .call(
            channel_names::ZCODE_AGENT,
            "getSavedWorkflow",
            vec![json!({ "workspacePath": ws.root_path, "name": "smoke-wf", "scope": "project" })],
        )
        .await?;
    assert_eq!(wf_read["ok"], json!(true));
    assert_eq!(wf_read["meta"]["description"], json!("Updated smoke workflow"));
    assert!(wf_read["script"].as_str().unwrap_or("").contains("Check git status"));

    let resolved_plugin = client
        .call(
            channel_names::ZCODE_AGENT,
            "resolveSuggestedPluginReference",
            vec![json!({ "workspacePath": ws.root_path, "stableId": "plugin-creator@zcode-plugins-official" })],
        )
        .await?;
    assert_eq!(resolved_plugin["stableId"], json!("plugin-creator@zcode-plugins-official"));
    assert_eq!(resolved_plugin["sourceTrust"], json!("official"));
    assert!(matches!(
        resolved_plugin["status"].as_str(),
        Some("ready" | "disabled" | "missing")
    ));

    let subagents_res = client
        .call(
            channel_names::ZCODE_AGENT,
            "listSessionSubagents",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": "nonexistent-sess", "endedLimit": 10 })],
        )
        .await?;
    assert_eq!(subagents_res["ended"]["total"], json!(0));
    assert!(subagents_res["running"].is_array());

    let resync_idx = client
        .call(
            channel_names::ZCODE_AGENT,
            "resyncSessionsIndexV4",
            vec![json!({ "workspacePath": ws.root_path })],
        )
        .await?;
    assert!(resync_idx["ack"]["subscriptionId"].is_string());

    let debug_snap = client
        .call(
            channel_names::ZCODE_AGENT,
            "readSessionDebug",
            vec![json!({ "workspacePath": ws.root_path, "sessionId": "nonexistent-sess" })],
        )
        .await?;
    assert_eq!(debug_snap["exists"], json!(false));

    // 5. V4 commands: startSavedWorkflow, amendWorkflowRunSettings, setHighspeedMetrics, unknown command rejected
    let ack_wf = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-wf-1",
                    "clientId": "test-client",
                    "type": "startSavedWorkflow",
                    "payload": { "name": "smoke-wf", "scope": "project" }
                }
            })],
        )
        .await?;
    assert_eq!(ack_wf["status"], json!("accepted"));

    let ack_amend = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-amend-1",
                    "clientId": "test-client",
                    "type": "amendWorkflowRunSettings",
                    "payload": { "mode": "build" }
                }
            })],
        )
        .await?;
    assert_eq!(ack_amend["status"], json!("accepted"));

    let ack_hs = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-hs-1",
                    "clientId": "test-client",
                    "type": "setHighspeedMetrics",
                    "payload": {}
                }
            })],
        )
        .await?;
    assert_eq!(ack_hs["status"], json!("noop"));

    let ack_unknown = client
        .call(
            channel_names::ZCODE_AGENT,
            "sendConversationCommandV4",
            vec![json!({
                "workspacePath": ws.root_path,
                "envelope": {
                    "commandId": "cmd-unk-1",
                    "clientId": "test-client",
                    "type": "definitelyNotARealCommand",
                    "payload": {}
                }
            })],
        )
        .await?;
    assert_eq!(ack_unknown["status"], json!("rejected"));
    assert_eq!(ack_unknown["reasonCode"], json!("proto.unknownCommand"));

    // 6. usage-stats exact CodingPlanResetStatusSnapshot + gen-ui readDocument + credential recoverStore + client-config + window-controller
    let reset_status = client
        .call(channel_names::USAGE_STATS, "getCodingPlanResetStatus", vec![json!({})])
        .await?;
    assert_eq!(reset_status["hasUnreadHistory"], json!(false));
    assert!(reset_status["availableFiveHourResets"].is_array());

    let gen_doc = client
        .call(
            channel_names::GEN_UI,
            "readDocument",
            vec![json!({ "workspacePath": ws.root_path, "path": "widget.html" })],
        )
        .await?;
    assert!(gen_doc["html"].as_str().unwrap_or("").contains("OK"));

    let cred_rec = client
        .call(channel_names::CREDENTIAL, "recoverStore", vec![json!({})])
        .await?;
    assert_eq!(cred_rec["recovered"], json!(true));

    let cfg_snap = client
        .call(channel_names::CLIENT_CONFIG, "getSnapshot", vec![json!({})])
        .await?;
    assert_eq!(cfg_snap["runtime"], json!("android-local"));

    let del_arch = client
        .call(
            channel_names::WINDOW_CONTROLLER,
            "deleteArchivedTasks",
            vec![json!({ "taskIds": [] })],
        )
        .await?;
    assert_eq!(del_arch["deletedTaskIds"], json!([]));

    let sub_ctrl_err = client
        .call(channel_names::WINDOW_CONTROLLER, "subscribeControllerV4", vec![json!({})])
        .await;
    assert!(
        sub_ctrl_err.is_err(),
        "subscribeControllerV4 must return method_not_found for UI capability fallback"
    );

    bridge.stop();
    Ok(())
}
