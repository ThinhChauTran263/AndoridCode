#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use bytes::Bytes;
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::error::Error as WsError;
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;

use ac_zcode_bridge::{
    channel_names, classify_channel, constant_time_eq, conversation_topic, crc32_wire_bytes,
    decode_nested_bytes, decode_rpc_request, decode_rpc_response, deserialize_from_slice,
    dispatch_offline_default_call, encode_nested_bytes, encode_rpc_request, encode_rpc_response,
    encode_topic_wire_frames, event_channel, extract_query_token, generate_secret_token,
    is_dynamic_event_name, is_event_name, is_rpc_encoded_uint8_array,
    proxy_method_not_found_message, read_int_vql, serialize_to_vec, write_int32_vql,
    AssistantTextState, BridgeServerConfig, ChannelKind, ChannelRouter, ClientCapabilities,
    ClientHello, ClientKind, CodecError, CommandAck, CommandAckStatus, CommandResult,
    ConversationDelta, ConversationRow, ConversationSnapshot, ConversationSubscribeAck,
    ConversationTopicFrame, DiffHunk, EventSender, EventStream, FileChangesState, FrameDecoder,
    HelloMessage, InputDeliveryKind, NoopLocalBackend, PendingInteraction, PlanItem,
    PlanItemStatus, PlanState, ProtocolMessage, ProtocolMessageType, ReasoningState, RpcError,
    RpcRequest, RpcResponse, RpcValue, SessionControl, StatePatch, StreamablePath, SubscribeMode,
    ToolCallStatus, ToolOutput, ToolResultDisplay, TopicFrameDeliveryKind, TopicFramePayload,
    TopicWireFrame, TurnFileChangesSummary, TurnState, UserInputOptionPayload,
    UserInputQuestionPayload, V4Builders, V4ConversationRowsRangeResult,
    V4ConversationSubscribeResult, WorkflowRunActor, WorkflowRunNode, WorkflowRunPhase,
    WorkflowRunState, WorkflowRunStatus, WorkflowRunUsage, WorkflowRunsState, ZCodeBridgeBackend,
    ZCodeBridgeServer, HEADER_SIZE, LOCAL_CORE_CHANNELS, OFFLINE_DEFAULT_CHANNELS,
    V4_WIRE_PROTOCOL_VERSION,
};

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn from_hex(hex: &str) -> Result<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        bail!("odd hex length");
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let (chunks, _) = hex.as_bytes().as_chunks::<2>();
    for pair in chunks {
        let s = std::str::from_utf8(pair)?;
        out.push(u8::from_str_radix(s, 16)?);
    }
    Ok(out)
}

// ============================================================================
// 1. Byte-exact `@zcode/rpc` Golden Vector Verification
// ============================================================================

#[test]
fn rpc_codec_matches_golden_wire_vectors_byte_for_byte() -> Result<()> {
    let cases: Vec<(&str, RpcValue, &str)> = vec![
        ("undef", RpcValue::Undefined, "00"),
        ("str_empty", RpcValue::String(String::new()), "0100"),
        (
            "str_ascii",
            RpcValue::String("zcode-agent".to_string()),
            "010b7a636f64652d6167656e74",
        ),
        (
            "str_utf8",
            RpcValue::String("Xin chào 🚀 日本語".to_string()),
            "011858696e206368c3a06f20f09f9a8020e697a5e69cace8aa9e",
        ),
        (
            "buf_raw",
            RpcValue::Buffer(vec![0, 1, 127, 128, 255]),
            "020500017f80ff",
        ),
        (
            "vsbuf",
            RpcValue::VsBuffer(vec![0xde, 0xad, 0xbe, 0xef]),
            "0304deadbeef",
        ),
        ("int_0", RpcValue::Int(0), "0600"),
        ("int_1", RpcValue::Int(1), "0601"),
        ("int_127", RpcValue::Int(127), "067f"),
        ("int_128", RpcValue::Int(128), "068001"),
        ("int_16383", RpcValue::Int(16383), "06ff7f"),
        ("int_16384", RpcValue::Int(16384), "06808001"),
        ("int_max", RpcValue::Int(i32::MAX), "06ffffffff07"),
        ("int_neg1", RpcValue::Int(-1), "06ffffffff0f"),
        ("int_neg128", RpcValue::Int(-128), "0680ffffff0f"),
        ("int_min", RpcValue::Int(i32::MIN), "068080808008"),
        ("num_float", RpcValue::from_json(json!(3.5)), "0503332e35"),
        (
            "num_ts_ms",
            RpcValue::from_json(json!(1_760_000_000_000i64)),
            "050d31373630303030303030303030",
        ),
        ("bool_true", RpcValue::from_json(json!(true)), "050474727565"),
        (
            "bool_false",
            RpcValue::from_json(json!(false)),
            "050566616c7365",
        ),
        ("null_val", RpcValue::from_json(Value::Null), "05046e756c6c"),
        (
            "arr_mixed",
            RpcValue::Array(vec![
                RpcValue::Int(100),
                RpcValue::Int(7),
                RpcValue::String("zcode-agent".to_string()),
                RpcValue::String("helloConversationV4".to_string()),
            ]),
            "040406640607010b7a636f64652d6167656e74011368656c6c6f436f6e766572736174696f6e5634",
        ),
        (
            "obj_plain",
            RpcValue::Object(json!({ "ok": true, "count": 42 })),
            "05167b226f6b223a747275652c22636f756e74223a34327d",
        ),
        (
            "obj_nested_u8",
            RpcValue::Object(json!({
                "name": "blob",
                "data": encode_nested_bytes(&[1, 2, 3, 254, 255])
            })),
            "05547b226e616d65223a22626c6f62222c2264617461223a7b225f5f7a636f64655f7270635f6e65737465645f75696e743861727261795f7631223a747275652c22626173653634223a22415149442f76383d227d7d",
        ),
    ];

    for (label, value, expected_hex) in cases {
        let encoded = serialize_to_vec(&value)?;
        assert_eq!(
            to_hex(&encoded),
            expected_hex,
            "encode mismatch for case {label}"
        );
        let decoded = deserialize_from_slice(&encoded)?;
        assert_eq!(decoded, value, "round-trip mismatch for case {label}");
    }

    Ok(())
}

#[test]
fn nested_uint8array_marker_roundtrip_and_strict_detection() -> Result<()> {
    let raw = vec![0u8, 1, 2, 3, 127, 128, 254, 255];
    let encoded = encode_nested_bytes(&raw);
    assert!(is_rpc_encoded_uint8_array(&encoded));

    let decoded = decode_nested_bytes(&encoded)
        .ok_or_else(|| anyhow!("expected Some from decode_nested_bytes"))??;
    assert_eq!(decoded, raw);

    // Extra keys must fail the strict 2-key marker check (matching TS `Object.keys(record).length === 2`).
    let extra_key = json!({
        "__zcode_rpc_nested_uint8array_v1": true,
        "base64": "AQID",
        "extra": 1
    });
    assert!(!is_rpc_encoded_uint8_array(&extra_key));
    assert!(decode_nested_bytes(&extra_key).is_none());

    // Top-level conversion of a nested marker produces `RpcValue::Buffer`.
    let rpc_buf = RpcValue::from_json(encoded);
    assert_eq!(rpc_buf, RpcValue::Buffer(raw));

    Ok(())
}

#[test]
fn channel_envelopes_and_socket_protocol_frames_match_golden_vectors() -> Result<()> {
    assert_eq!(
        to_hex(&encode_rpc_response(&RpcResponse::Initialize)?),
        "040106c80100"
    );

    let promise_req = RpcRequest::Promise {
        id: 1,
        channel_name: "file".to_string(),
        name: "stat".to_string(),
        arg: RpcValue::Array(vec![RpcValue::Object(json!({ "path": "/workspace" }))]),
    };
    let req_bytes = encode_rpc_request(&promise_req)?;
    assert_eq!(
        to_hex(&req_bytes),
        "040406640601010466696c65010473746174040105157b2270617468223a222f776f726b7370616365227d"
    );
    assert_eq!(decode_rpc_request(&req_bytes)?, Some(promise_req));

    let cancel_req = RpcRequest::PromiseCancel { id: 1 };
    let cancel_bytes = encode_rpc_request(&cancel_req)?;
    assert_eq!(to_hex(&cancel_bytes), "04020665060100");
    assert_eq!(decode_rpc_request(&cancel_bytes)?, Some(cancel_req));

    let listen_req = RpcRequest::EventListen {
        id: 2,
        channel_name: "zcode-agent".to_string(),
        name: "onDynamicConversationFrame".to_string(),
        arg: RpcValue::Object(json!({ "workspacePath": "/ws" })),
    };
    let listen_bytes = encode_rpc_request(&listen_req)?;
    assert_eq!(
        to_hex(&listen_bytes),
        "040406660602010b7a636f64652d6167656e74011a6f6e44796e616d6963436f6e766572736174696f6e4672616d6505177b22776f726b737061636550617468223a222f7773227d"
    );
    assert_eq!(decode_rpc_request(&listen_bytes)?, Some(listen_req));

    let dispose_req = RpcRequest::EventDispose { id: 2 };
    let dispose_bytes = encode_rpc_request(&dispose_req)?;
    assert_eq!(to_hex(&dispose_bytes), "04020667060200");
    assert_eq!(decode_rpc_request(&dispose_bytes)?, Some(dispose_req));

    let ok_resp = RpcResponse::PromiseSuccess {
        id: 1,
        data: RpcValue::Object(json!({ "size": 128, "isFile": true })),
    };
    let ok_bytes = encode_rpc_response(&ok_resp)?;
    assert_eq!(
        to_hex(&ok_bytes),
        "040206c9010601051a7b2273697a65223a3132382c22697346696c65223a747275657d"
    );
    assert_eq!(decode_rpc_response(&ok_bytes)?, Some(ok_resp));

    let ev_fire = RpcResponse::EventFire {
        id: 2,
        data: RpcValue::Object(json!({ "kind": "complete", "wireVersion": 3 })),
    };
    let ev_bytes = encode_rpc_response(&ev_fire)?;
    assert_eq!(
        to_hex(&ev_bytes),
        "040206cc01060205237b226b696e64223a22636f6d706c657465222c227769726556657273696f6e223a337d"
    );
    assert_eq!(decode_rpc_response(&ev_bytes)?, Some(ev_fire));

    // 13-byte SocketProtocol framing golden vectors.
    let f_reg = ProtocolMessage::regular(42, 7, vec![1u8, 2, 3]);
    assert_eq!(f_reg.byte_length(), HEADER_SIZE + 3);
    assert_eq!(
        to_hex(&f_reg.encode()?),
        "010000002a0000000700000003010203"
    );

    let f_ka = ProtocolMessage::keep_alive(99);
    assert_eq!(to_hex(&f_ka.encode()?), "09000000000000006300000000");

    let f_ack = ProtocolMessage::ack_frame(123_456);
    assert_eq!(to_hex(&f_ack.encode()?), "03000000000001e24000000000");

    let f_disc = ProtocolMessage::disconnect(5);
    assert_eq!(to_hex(&f_disc.encode()?), "05000000000000000500000000");

    Ok(())
}

#[test]
fn frame_decoder_handles_byte_by_byte_fragmentation_coalescing_and_limits() -> Result<()> {
    let f1 = ProtocolMessage::regular(1, 0, b"hello".to_vec());
    let f2 = ProtocolMessage::keep_alive(1);
    let f3 = ProtocolMessage::regular(2, 1, b"world!".to_vec());

    let mut combined = Vec::new();
    combined.extend_from_slice(&f1.encode()?);
    combined.extend_from_slice(&f2.encode()?);
    combined.extend_from_slice(&f3.encode()?);

    // Feed 1 byte at a time to stress ChunkStream peek-before-consume invariant.
    let mut decoder = FrameDecoder::new();
    let mut decoded = Vec::new();
    for byte in &combined {
        decoder.accept_chunk(&[*byte]);
        while let Some(frame) = decoder.next_frame()? {
            decoded.push(frame);
        }
    }
    assert_eq!(decoded, vec![f1, f2, f3]);
    assert_eq!(decoder.buffered_len(), 0);

    // Oversized frame must fail closed before reading payload.
    let mut strict = FrameDecoder::with_max_payload_bytes(8);
    let oversized = ProtocolMessage::regular(1, 0, vec![0u8; 9]).encode()?;
    strict.accept_chunk(&oversized);
    assert!(matches!(
        strict.next_frame(),
        Err(CodecError::FrameTooLarge { len: 9, max: 8 })
    ));

    // VQL overflow (> 5 continuation bytes) must fail closed.
    let mut cursor = 0;
    let bad_vql = [0x80u8, 0x80, 0x80, 0x80, 0x80, 0x01];
    assert_eq!(read_int_vql(&bad_vql, &mut cursor), Err(CodecError::VqlOverflow));

    // Round-trip VQL directly across signed 32-bit extrema.
    for val in [i32::MIN, -100_000, -1, 0, 1, 127, 128, 16_384, i32::MAX] {
        let mut buf = Vec::new();
        write_int32_vql(&mut buf, val);
        let mut pos = 0;
        assert_eq!(read_int_vql(&buf, &mut pos)?, val);
        assert_eq!(pos, buf.len());
    }

    // Reverse-direction frames (ResponseType on request decoder) return Ok(None) cleanly.
    let init_bytes = from_hex("040106c80100")?;
    assert_eq!(decode_rpc_request(&init_bytes)?, None);

    Ok(())
}

#[test]
fn proxy_channel_helpers_and_auth_utilities_behave_accurately() {
    assert!(is_event_name("onDidChange"));
    assert!(is_event_name("onDynamicConversationFrame"));
    assert!(!is_event_name("on"));
    assert!(!is_event_name("online"));
    assert!(!is_event_name("callMethod"));

    assert!(is_dynamic_event_name("onDynamicConversationFrame"));
    assert!(!is_dynamic_event_name("onDynamic"));
    assert!(!is_dynamic_event_name("onDynamicx"));
    assert!(!is_dynamic_event_name("onDidChange"));

    assert_eq!(
        proxy_method_not_found_message("readFile"),
        "Method not found: readFile"
    );

    assert!(constant_time_eq(b"secret-token-123", b"secret-token-123"));
    assert!(!constant_time_eq(b"secret-token-123", b"secret-token-124"));
    assert!(!constant_time_eq(b"short", b"longer-token"));

    assert_eq!(
        extract_query_token(Some("foo=1&token=abc%2D123&bar=2")).as_deref(),
        Some("abc-123")
    );
    assert_eq!(extract_query_token(Some("foo=1")), None);
    assert_eq!(extract_query_token(None), None);

    let tok1 = generate_secret_token();
    let tok2 = generate_secret_token();
    assert_eq!(tok1.len(), 64);
    assert_ne!(tok1, tok2);
}

// ============================================================================
// 2. V4 Conversation Protocol, CRC32 & Fragmentation Verification
// ============================================================================

#[test]
fn v4_crc32_matches_golden_vectors_and_fragmentation_reassembles_losslessly() -> Result<()> {
    assert_eq!(crc32_wire_bytes(b""), "00000000");
    assert_eq!(crc32_wire_bytes(b"123456789"), "cbf43926");
    assert_eq!(
        crc32_wire_bytes(br#"{"topic":"conversation/s1"}"#),
        "03fbfcca"
    );

    let mut snap = ConversationSnapshot::empty("sess-1", "epoch-1", "anthropic", "claude-sonnet");
    snap.seq = 5;
    snap.revision = 3;
    snap.control = SessionControl::running(1_760_000_000_000, "exec-1");
    snap.plan = Some(PlanState::new(
        vec![
            PlanItem {
                id: "todo-1".to_string(),
                content: "Inspect RPC codec".to_string(),
                status: PlanItemStatus::Completed,
            },
            PlanItem {
                id: "todo-2".to_string(),
                content: "Run WebSocket E2E".to_string(),
                status: PlanItemStatus::InProgress,
            },
        ],
        1_760_000_005_000,
    ));
    snap.pending_interactions = vec![
        PendingInteraction::permission_approval(
            "perm-1",
            Some(4),
            1_760_000_004_000,
            "tc-bash-1",
            "Bash",
            "Run cargo test",
            json!({ "command": "cargo test -p ac-zcode-bridge" }),
        ),
        PendingInteraction::ask_user_question(
            "ask-1",
            Some(5),
            1_760_000_005_000,
            Some("tc-ask-1".to_string()),
            "Choose target architecture",
            vec![UserInputQuestionPayload {
                question: "Which ABI should we build first?".to_string(),
                header: "ABI".to_string(),
                options: vec![
                    UserInputOptionPayload {
                        value: "arm64-v8a".to_string(),
                        label: "arm64-v8a (Recommended)".to_string(),
                        description: Some("Modern Android phones".to_string()),
                        preview: None,
                    },
                    UserInputOptionPayload {
                        value: "x86_64".to_string(),
                        label: "x86_64".to_string(),
                        description: Some("Android Emulator".to_string()),
                        preview: None,
                    },
                ],
                multi_select: Some(false),
            }],
        ),
    ];
    snap.workflow_runs = Some(WorkflowRunsState {
        revision: 1,
        runs: vec![WorkflowRunState {
            run_id: "wf-1".to_string(),
            tool_call_id: Some("tc-wf-1".to_string()),
            status: WorkflowRunStatus::Running,
            stop_reason: None,
            usage: WorkflowRunUsage {
                spent_tokens: 1200,
                nodes_used: 2,
            },
            error: None,
            resumable: None,
            result_preview: None,
            actors: vec![WorkflowRunActor {
                site_id: "explore".to_string(),
                ordinal: 0,
                name: Some("Explorer".to_string()),
                session_id: None,
                status: "running".to_string(),
                phase_name: Some("Explore".to_string()),
                model: None,
            }],
            nodes: vec![WorkflowRunNode {
                site_id: "explore".to_string(),
                ordinal: 0,
                kind: Some("ask".to_string()),
                phase: "executing".to_string(),
                outcome: None,
                actor_site_id: Some("explore".to_string()),
                actor_ordinal: Some(0),
                phase_name: Some("Explore".to_string()),
                instructions_head: Some("Map workspace modules".to_string()),
            }],
            phases: Some(vec![WorkflowRunPhase {
                name: "Explore".to_string(),
                rounds: 1,
            }]),
            current_phase: Some("Explore".to_string()),
            phase_names: Some(vec![
                "Explore".to_string(),
                "Plan".to_string(),
                "Implement".to_string(),
            ]),
            last_event_sequence: 4,
        }],
    });
    snap.rows.window = vec![
        V4Builders::turn_header(
            1,
            "turn-1",
            1_760_000_000_000,
            1,
            TurnState::Running,
            Some(12_500),
            Some(TurnFileChangesSummary {
                version: Some(1),
                discontinuous: None,
                additions: 42,
                deletions: 7,
                files: 2,
                state: Some(FileChangesState::Active),
            }),
        ),
        V4Builders::user_message(
            2,
            "turn-1",
            1_760_000_000_100,
            2,
            "Implement the Rust WS bridge",
            Some("cmd-1".to_string()),
        ),
        V4Builders::reasoning(
            3,
            "turn-1",
            1_760_000_000_500,
            3,
            "Checking framing header layout...",
            ReasoningState::Complete,
            Some(3_000),
        ),
        V4Builders::tool_call(
            4,
            "turn-1",
            1_760_000_001_000,
            4,
            "tc-edit-1",
            "Edit",
            ToolCallStatus::Success,
            json!({ "file_path": "src/server.rs" }),
            Some(ToolOutput {
                text: "Updated src/server.rs".to_string(),
                display: Some(ToolResultDisplay::FileDiff {
                    file_path: "src/server.rs".to_string(),
                    additions: 42,
                    deletions: 7,
                    structured_patch: vec![DiffHunk {
                        old_start: 1,
                        old_lines: 1,
                        new_start: 1,
                        new_lines: 2,
                        lines: vec!["-old".to_string(), "+new".to_string(), "+line".to_string()],
                    }],
                    truncated: None,
                }),
                truncated: None,
            }),
        ),
        V4Builders::assistant_text(
            5,
            "turn-1",
            1_760_000_002_000,
            5,
            "Bridge implemented cleanly.",
            AssistantTextState::Complete,
            Some("claude-sonnet".to_string()),
        ),
    ];
    snap.rows.total_count = snap.rows.window.len();
    snap.rows.first_row_id = Some(1);

    let frame = V4Builders::snapshot_frame("sess-1", "sub-1", 1_760_000_005_000, snap);
    let expected_json = serde_json::to_vec(&frame)?;

    // Force multi-fragment wire encoding with a small 1 KiB cap, then verify CRC-32 reassembly.
    let wire_frames = encode_topic_wire_frames(
        frame.clone(),
        TopicFrameDeliveryKind::Initial,
        "lf-1",
        1,
        conversation_topic("sess-1"),
        "sub-1",
        1024,
    )
    .map_err(|e| anyhow!(e))?;
    assert!(wire_frames.len() > 1, "expected multi-fragment wire output");

    let mut reassembled = Vec::new();
    let mut expected_crc = String::new();
    for (idx, wf) in wire_frames.iter().enumerate() {
        match wf {
            TopicWireFrame::Fragment {
                wire_version,
                fragment_index,
                fragment_count,
                logical_bytes,
                checksum,
                data_base64,
                ..
            } => {
                assert_eq!(*wire_version, V4_WIRE_PROTOCOL_VERSION);
                assert_eq!(*fragment_index, idx);
                assert_eq!(*fragment_count, wire_frames.len());
                assert_eq!(*logical_bytes, expected_json.len());
                expected_crc = checksum.value.clone();
                reassembled.extend_from_slice(&BASE64_STANDARD.decode(data_base64)?);
            }
            TopicWireFrame::Complete { .. } => bail!("expected Fragment frame"),
        }
    }
    assert_eq!(reassembled, expected_json);
    assert_eq!(crc32_wire_bytes(&reassembled), expected_crc);
    let roundtripped: ConversationTopicFrame = serde_json::from_slice(&reassembled)?;
    assert_eq!(roundtripped, frame);

    Ok(())
}

// ============================================================================
// 3. Complete 67-Channel Registry & Offline Default Safety
// ============================================================================

#[tokio::test]
async fn all_local_and_offline_channels_are_registered_and_crash_free() -> Result<()> {
    assert_eq!(LOCAL_CORE_CHANNELS.len(), 38);
    assert_eq!(OFFLINE_DEFAULT_CHANNELS.len(), 29);

    let mut seen = std::collections::HashSet::new();
    for ch in LOCAL_CORE_CHANNELS {
        assert!(seen.insert(*ch), "duplicate local channel {ch}");
        assert_eq!(classify_channel(ch), Some(ChannelKind::LocalCore));
    }
    for ch in OFFLINE_DEFAULT_CHANNELS {
        assert!(seen.insert(*ch), "duplicate offline channel {ch}");
        assert_eq!(classify_channel(ch), Some(ChannelKind::OfflineDefault));
    }
    assert_eq!(seen.len(), 67);

    let router = ChannelRouter::new(Arc::new(NoopLocalBackend));

    // Verify every offline cloud/desktop channel handles both calls and event subscriptions cleanly.
    for ch in OFFLINE_DEFAULT_CHANNELS {
        let resp = router.call(ch, "getSnapshot", Vec::new()).await?;
        assert_ne!(resp, RpcValue::Undefined, "offline channel {ch} returned Unexpected Undefined");
        let _sub = router
            .listen(ch, "onDidChange", RpcValue::Undefined)
            .await?;
    }

    // Spot-check critical offline-default shapes expected by `@zcode/ui`.
    let cua = dispatch_offline_default_call(channel_names::CUA_PERMISSION, "getStatus", &[])
        .into_json();
    assert_eq!(cua["available"], json!(false));

    let hs = dispatch_offline_default_call(channel_names::HIGHSPEED_CARD, "getSnapshot", &[])
        .into_json();
    assert_eq!(hs["drawing"], json!(false));
    assert!(hs["card"].is_null());

    let oauth =
        dispatch_offline_default_call(channel_names::OAUTH, "restoreCachedSessionState", &[])
            .into_json();
    assert_eq!(oauth["status"], json!("signed-out"));

    let onboard = router
        .call(channel_names::ONBOARDING_RECORD, "shouldOnboard", Vec::new())
        .await?
        .into_json();
    assert_eq!(onboard, json!(false));

    Ok(())
}

// ============================================================================
// 4. Live Loopback Authenticated WebSocket RPC E2E Tests
// ============================================================================

struct MockBridgeBackend {
    frame_sender_slot: Mutex<Option<EventSender>>,
    client_hello_seen: AtomicBool,
    commands_received: AtomicUsize,
}

impl MockBridgeBackend {
    fn new() -> Self {
        Self {
            frame_sender_slot: Mutex::new(None),
            client_hello_seen: AtomicBool::new(false),
            commands_received: AtomicUsize::new(0),
        }
    }

    async fn take_frame_sender(&self) -> Option<EventSender> {
        self.frame_sender_slot.lock().await.clone()
    }
}

#[async_trait]
impl ZCodeBridgeBackend for MockBridgeBackend {
    async fn agent_hello_v4(&self) -> Result<HelloMessage, RpcError> {
        Ok(HelloMessage::local_continuous("conn-e2e-1", 1_760_000_000_000))
    }

    async fn agent_initialize_v4(&self, client_hello: ClientHello) -> Result<(), RpcError> {
        if client_hello.protocol_version != V4_WIRE_PROTOCOL_VERSION {
            return Err(RpcError::invalid_params("protocolVersion mismatch"));
        }
        self.client_hello_seen.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn agent_subscribe_conversation_v4(
        &self,
        _params: Value,
    ) -> Result<V4ConversationSubscribeResult, RpcError> {
        Ok(V4ConversationSubscribeResult {
            ack: ConversationSubscribeAck {
                subscription_id: "sub-e2e-1".to_string(),
                mode: SubscribeMode::Snapshot,
                log_epoch: "epoch-e2e".to_string(),
                open_timing: None,
            },
        })
    }

    async fn agent_send_command_v4(&self, params: Value) -> Result<CommandAck, RpcError> {
        self.commands_received.fetch_add(1, Ordering::SeqCst);
        let cmd_id = params
            .get("envelope")
            .and_then(|e| e.get("commandId"))
            .and_then(Value::as_str)
            .unwrap_or("cmd-missing")
            .to_string();
        Ok(CommandAck::accepted(
            cmd_id,
            1,
            Some(CommandResult::InputAccepted {
                delivery: InputDeliveryKind::StartNow,
                input_id: "input-1".to_string(),
                message_id: Some("msg-1".to_string()),
            }),
        ))
    }

    async fn agent_rows_range_v4(
        &self,
        _params: Value,
    ) -> Result<V4ConversationRowsRangeResult, RpcError> {
        Ok(V4ConversationRowsRangeResult {
            rows: vec![V4Builders::user_message(
                1,
                "turn-0",
                1_760_000_000_000,
                1,
                "Earlier message",
                None,
            )],
            at_seq: 1,
            at_revision: 1,
            at_log_epoch: "epoch-e2e".to_string(),
            has_more: false,
        })
    }

    async fn agent_listen_conversation_frames(
        &self,
        _workspace: Value,
    ) -> Result<EventStream, RpcError> {
        let (tx, rx) = event_channel(32);
        *self.frame_sender_slot.lock().await = Some(tx);
        Ok(rx)
    }

    async fn call_file(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "stat" => {
                let path = args
                    .first()
                    .and_then(|v| v.clone().into_json().get("path").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_default();
                Ok(RpcValue::from_json(json!({
                    "path": path,
                    "isFile": true,
                    "size": 256
                })))
            }
            "slowOp" => {
                tokio::time::sleep(Duration::from_secs(30)).await;
                Ok(RpcValue::from_json(json!({ "done": true })))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }
}

async fn recv_protocol_frame<S>(ws_rx: &mut S, decoder: &mut FrameDecoder) -> Result<ProtocolMessage>
where
    S: futures::Stream<Item = std::result::Result<Message, WsError>> + Unpin,
{
    loop {
        if let Some(frame) = decoder.next_frame()? {
            return Ok(frame);
        }
        let next = timeout(Duration::from_secs(5), ws_rx.next())
            .await
            .map_err(|_| anyhow!("timed out waiting for WS frame"))?;
        match next {
            Some(Ok(Message::Binary(data))) => decoder.accept_chunk(&data),
            Some(Ok(other)) => bail!("unexpected non-binary WS message: {other:?}"),
            Some(Err(err)) => bail!("WS receive error: {err}"),
            None => bail!("WS stream closed unexpectedly"),
        }
    }
}

async fn send_rpc_req<S>(ws_tx: &mut S, msg_id: u32, req: &RpcRequest) -> Result<()>
where
    S: futures::Sink<Message, Error = WsError> + Unpin,
{
    let payload = encode_rpc_request(req)?;
    let frame = ProtocolMessage::regular(msg_id, 0, payload).encode()?;
    ws_tx.send(Message::Binary(frame)).await?;
    Ok(())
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

#[tokio::test]
async fn ws_server_enforces_401_auth_and_runs_full_v4_rpc_and_event_stream_e2e() -> Result<()> {
    let backend = Arc::new(MockBridgeBackend::new());
    let handle = ZCodeBridgeServer::start_with_config(
        Arc::clone(&backend) as Arc<dyn ZCodeBridgeBackend>,
        BridgeServerConfig::default(),
    )
    .await?;

    // 1. Missing token -> HTTP 401 Unauthorized.
    let no_token_url = format!("ws://127.0.0.1:{}/", handle.port);
    let err_missing = ws_connect(handle.port, &no_token_url)
        .await
        .err()
        .ok_or_else(|| anyhow!("expected 401 for missing token"))?;
    match err_missing {
        WsError::Http(resp) => assert_eq!(resp.status(), StatusCode::UNAUTHORIZED),
        other => bail!("expected Http(401) for missing token, got {other:?}"),
    }

    // 2. Wrong token -> HTTP 401 Unauthorized.
    let bad_token_url = format!("ws://127.0.0.1:{}/?token=wrong-secret", handle.port);
    let err_wrong = ws_connect(handle.port, &bad_token_url)
        .await
        .err()
        .ok_or_else(|| anyhow!("expected 401 for wrong token"))?;
    match err_wrong {
        WsError::Http(resp) => assert_eq!(resp.status(), StatusCode::UNAUTHORIZED),
        other => bail!("expected Http(401) for wrong token, got {other:?}"),
    }

    // 3. Valid token -> 101 Switching Protocols + immediate ResponseType::Initialize (200).
    let (ws_stream, http_resp) = ws_connect(handle.port, &handle.ws_url()).await?;
    assert_eq!(http_resp.status(), StatusCode::SWITCHING_PROTOCOLS);

    let (mut ws_tx, mut ws_rx) = ws_stream.split();
    let mut decoder = FrameDecoder::new();

    let init_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    assert_eq!(init_frame.msg_type, ProtocolMessageType::Regular);
    assert_eq!(
        decode_rpc_response(&init_frame.data)?,
        Some(RpcResponse::Initialize)
    );

    // 4. V4 Handshake: helloConversationV4 + initializeConversationV4.
    send_rpc_req(
        &mut ws_tx,
        1,
        &RpcRequest::Promise {
            id: 1,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "helloConversationV4".to_string(),
            arg: RpcValue::Array(Vec::new()),
        },
    )
    .await?;
    let hello_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) = decode_rpc_response(&hello_frame.data)?
    else {
        bail!("expected PromiseSuccess for helloConversationV4");
    };
    assert_eq!(id, 1);
    let hello: HelloMessage = serde_json::from_value(data.into_json())?;
    assert_eq!(hello.protocol_version, V4_WIRE_PROTOCOL_VERSION);
    assert_eq!(hello.connection_id, "conn-e2e-1");

    let client_hello = ClientHello {
        kind: "clientHello".to_string(),
        protocol_version: V4_WIRE_PROTOCOL_VERSION,
        client_id: "android-webview-1".to_string(),
        client_kind: Some(ClientKind::MobileApp),
        app_version: "1.0.0".to_string(),
        capabilities: Some(ClientCapabilities {
            workspace_hook_review_ui: Some(true),
            workflow_run_deltas: Some(true),
            plugin_discovery_ui: Some(true),
            history_first: Some(true),
        }),
    };
    send_rpc_req(
        &mut ws_tx,
        2,
        &RpcRequest::Promise {
            id: 2,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "initializeConversationV4".to_string(),
            arg: RpcValue::Array(vec![RpcValue::from_json(serde_json::to_value(&client_hello)?)]),
        },
    )
    .await?;
    let init_v4_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    assert_eq!(
        decode_rpc_response(&init_v4_frame.data)?,
        Some(RpcResponse::PromiseSuccess {
            id: 2,
            data: RpcValue::Undefined
        })
    );
    assert!(backend.client_hello_seen.load(Ordering::SeqCst));

    // 5. Promise RPC call to `file.stat` split across two binary WS chunks to verify streaming reassembly!
    let stat_payload = encode_rpc_request(&RpcRequest::Promise {
        id: 3,
        channel_name: channel_names::FILE.to_string(),
        name: "stat".to_string(),
        arg: RpcValue::Array(vec![RpcValue::from_json(json!({ "path": "/ws/Cargo.toml" }))]),
    })?;
    let stat_wire = ProtocolMessage::regular(3, 0, stat_payload).encode()?;
    let split_at = 7; // split right inside the 13-byte header!
    ws_tx
        .send(Message::Binary(Bytes::copy_from_slice(&stat_wire[..split_at])))
        .await?;
    ws_tx
        .send(Message::Binary(Bytes::copy_from_slice(&stat_wire[split_at..])))
        .await?;
    let stat_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) = decode_rpc_response(&stat_frame.data)?
    else {
        bail!("expected PromiseSuccess for file.stat");
    };
    assert_eq!(id, 3);
    assert_eq!(
        data.into_json(),
        json!({ "path": "/ws/Cargo.toml", "isFile": true, "size": 256 })
    );

    // 6. Promise call to custom `androidcode-extensions` channel (`getSnapshot` matching AndroidCodeExtensionsPanel).
    send_rpc_req(
        &mut ws_tx,
        4,
        &RpcRequest::Promise {
            id: 4,
            channel_name: channel_names::ANDROIDCODE_EXTENSIONS.to_string(),
            name: "getSnapshot".to_string(),
            arg: RpcValue::Array(Vec::new()),
        },
    )
    .await?;
    let ext_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) = decode_rpc_response(&ext_frame.data)?
    else {
        bail!("expected PromiseSuccess for androidcode-extensions");
    };
    assert_eq!(id, 4);
    let ext_json = data.into_json();
    assert_eq!(ext_json["economizer"]["enabled"], json!(true));
    assert_eq!(ext_json["crew"]["pausedAll"], json!(false));
    assert_eq!(ext_json["modsSecurity"]["selChainValid"], json!(true));

    // 7. V4 subscribeConversationV4 + sendConversationCommandV4 + conversationRowsRangeV4.
    send_rpc_req(
        &mut ws_tx,
        5,
        &RpcRequest::Promise {
            id: 5,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "subscribeConversationV4".to_string(),
            arg: RpcValue::Array(vec![RpcValue::from_json(json!({
                "workspacePath": "/ws",
                "sessionId": "sess-e2e"
            }))]),
        },
    )
    .await?;
    let sub_ack_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) =
        decode_rpc_response(&sub_ack_frame.data)?
    else {
        bail!("expected PromiseSuccess for subscribeConversationV4");
    };
    assert_eq!(id, 5);
    assert_eq!(data.into_json()["ack"]["subscriptionId"], json!("sub-e2e-1"));

    send_rpc_req(
        &mut ws_tx,
        6,
        &RpcRequest::Promise {
            id: 6,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "sendConversationCommandV4".to_string(),
            arg: RpcValue::Array(vec![RpcValue::from_json(json!({
                "workspacePath": "/ws",
                "envelope": {
                    "commandId": "cmd-e2e-1",
                    "clientId": "android-webview-1",
                    "sessionId": "sess-e2e",
                    "type": "sendText",
                    "payload": { "text": "Hello from Android WebView" },
                    "issuedAt": 1_760_000_000_000i64
                }
            }))]),
        },
    )
    .await?;
    let cmd_ack_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) =
        decode_rpc_response(&cmd_ack_frame.data)?
    else {
        bail!("expected PromiseSuccess for sendConversationCommandV4");
    };
    assert_eq!(id, 6);
    let ack: CommandAck = serde_json::from_value(data.into_json())?;
    assert_eq!(ack.status, CommandAckStatus::Accepted);
    assert_eq!(ack.command_id, "cmd-e2e-1");
    assert_eq!(backend.commands_received.load(Ordering::SeqCst), 1);

    // 8. EventListen (102) -> stream V4 snapshot + delta frames as EventFire (204) -> EventDispose (103).
    send_rpc_req(
        &mut ws_tx,
        7,
        &RpcRequest::EventListen {
            id: 100,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "onDynamicConversationFrame".to_string(),
            arg: RpcValue::from_json(json!({ "workspacePath": "/ws" })),
        },
    )
    .await?;

    // Wait briefly until backend registers the EventSender for this subscription.
    let frame_tx = loop {
        if let Some(tx) = backend.take_frame_sender().await {
            break tx;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };

    let snap = ConversationSnapshot::empty("sess-e2e", "epoch-e2e", "anthropic", "claude-sonnet");
    let wire_snap = TopicWireFrame::complete(
        TopicFrameDeliveryKind::Initial,
        "lf-1",
        1,
        conversation_topic("sess-e2e"),
        "sub-e2e-1",
        V4Builders::snapshot_frame("sess-e2e", "sub-e2e-1", 1_760_000_000_100, snap),
    );
    assert!(frame_tx.emit_json(&wire_snap).await);

    let wire_delta = TopicWireFrame::complete(
        TopicFrameDeliveryKind::Online,
        "lf-2",
        2,
        conversation_topic("sess-e2e"),
        "sub-e2e-1",
        V4Builders::deltas_frame(
            "sess-e2e",
            "sub-e2e-1",
            0,
            1,
            1_760_000_000_200,
            vec![
                ConversationDelta::RowAppended {
                    row: Box::new(V4Builders::assistant_text(
                        2,
                        "turn-1",
                        1_760_000_000_150,
                        1,
                        "Hello ",
                        AssistantTextState::Streaming,
                        Some("claude-sonnet".to_string()),
                    )),
                },
                ConversationDelta::RowDelta {
                    row_id: 2,
                    path: StreamablePath::Text,
                    append: "world!".to_string(),
                },
                ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(2),
                        ..StatePatch::default()
                    }),
                },
            ],
        ),
    );
    assert!(frame_tx.emit_json(&wire_delta).await);

    let ev1_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::EventFire { id, data }) = decode_rpc_response(&ev1_frame.data)? else {
        bail!("expected EventFire for snapshot");
    };
    assert_eq!(id, 100);
    let recv_snap: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(data.into_json())?;
    assert_eq!(recv_snap, wire_snap);

    let ev2_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::EventFire { id, data }) = decode_rpc_response(&ev2_frame.data)? else {
        bail!("expected EventFire for delta");
    };
    assert_eq!(id, 100);
    let recv_delta: TopicWireFrame<ConversationTopicFrame> =
        serde_json::from_value(data.into_json())?;
    match recv_delta {
        TopicWireFrame::Complete { frame, .. } => match frame.payload {
            TopicFramePayload::Deltas { deltas } => assert_eq!(deltas.len(), 3),
            TopicFramePayload::Snapshot { .. } => bail!("expected Deltas payload"),
        },
        TopicWireFrame::Fragment { .. } => bail!("expected Complete frame"),
    }

    // Dispose subscription and verify backend sender closes cleanly.
    send_rpc_req(&mut ws_tx, 8, &RpcRequest::EventDispose { id: 100 }).await?;
    timeout(Duration::from_secs(2), async {
        while !frame_tx.is_closed() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| anyhow!("subscription did not dispose after EventDispose"))?;

    // 9. KeepAlive (9) heartbeat round-trip + Ack (3).
    ws_tx
        .send(Message::Binary(ProtocolMessage::ack_frame(4).encode()?))
        .await?;
    ws_tx
        .send(Message::Binary(ProtocolMessage::keep_alive(4).encode()?))
        .await?;
    let ka_reply = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    assert_eq!(ka_reply.msg_type, ProtocolMessageType::KeepAlive);

    // 10. EventError (205) for invalid non-event name + PromiseError (202) for missing method.
    send_rpc_req(
        &mut ws_tx,
        9,
        &RpcRequest::EventListen {
            id: 101,
            channel_name: channel_names::ZCODE_AGENT.to_string(),
            name: "notAnEvent".to_string(),
            arg: RpcValue::Undefined,
        },
    )
    .await?;
    let ev_err_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::EventError { id, error }) = decode_rpc_response(&ev_err_frame.data)?
    else {
        bail!("expected EventError for invalid event name");
    };
    assert_eq!(id, 101);
    assert!(error.message.contains("Event not found: notAnEvent"));

    send_rpc_req(
        &mut ws_tx,
        10,
        &RpcRequest::Promise {
            id: 102,
            channel_name: channel_names::FILE.to_string(),
            name: "doesNotExist".to_string(),
            arg: RpcValue::Array(Vec::new()),
        },
    )
    .await?;
    let p_err_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseError { id, error }) = decode_rpc_response(&p_err_frame.data)?
    else {
        bail!("expected PromiseError for unknown method");
    };
    assert_eq!(id, 102);
    assert_eq!(error.message, "Method not found: doesNotExist");

    // 11. PromiseCancel (101) cancels an in-flight slow request cleanly.
    send_rpc_req(
        &mut ws_tx,
        11,
        &RpcRequest::Promise {
            id: 103,
            channel_name: channel_names::FILE.to_string(),
            name: "slowOp".to_string(),
            arg: RpcValue::Array(Vec::new()),
        },
    )
    .await?;
    send_rpc_req(&mut ws_tx, 12, &RpcRequest::PromiseCancel { id: 103 }).await?;

    // Follow-up fast call proves connection stayed healthy after cancellation.
    send_rpc_req(
        &mut ws_tx,
        13,
        &RpcRequest::Promise {
            id: 104,
            channel_name: channel_names::SYSTEM.to_string(),
            name: "info".to_string(),
            arg: RpcValue::Array(Vec::new()),
        },
    )
    .await?;
    let sys_frame = recv_protocol_frame(&mut ws_rx, &mut decoder).await?;
    let Some(RpcResponse::PromiseSuccess { id, data }) = decode_rpc_response(&sys_frame.data)?
    else {
        bail!("expected PromiseSuccess for system.info");
    };
    assert_eq!(id, 104);
    assert_eq!(data.into_json()["platform"], json!("android"));

    // 12. Graceful server shutdown closes connection cleanly.
    handle.stop();
    let _ = ws_tx.close().await;
    Ok(())
}

#[test]
fn v4_rows_range_and_row_actions_serialize_with_exact_camel_case_keys() -> Result<()> {
    let row = V4Builders::user_message(
        7,
        "turn-2",
        1_760_000_000_000,
        7,
        "Edit me",
        Some("cmd-edit".to_string()),
    );
    let val = serde_json::to_value(&row)?;
    assert_eq!(val["kind"], json!("userInput"));
    assert_eq!(val["rowId"], json!(7));
    assert_eq!(val["turnId"], json!("turn-2"));
    assert_eq!(val["createdAtSeq"], json!(7));
    assert_eq!(val["actions"]["canEdit"], json!(true));
    assert_eq!(val["actions"]["canRewindFiles"], json!(true));
    assert_eq!(val["actions"]["editDisposition"], json!("rewind"));

    let roundtripped: ConversationRow = serde_json::from_value(val)?;
    assert_eq!(roundtripped, row);
    Ok(())
}
