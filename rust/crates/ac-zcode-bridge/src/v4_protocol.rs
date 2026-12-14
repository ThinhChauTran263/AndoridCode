//! Strongly-typed Rust models and builders for ZCode Protocol V4 frames,
//! row projections, interactive prompts, workflow runs, and command ACKs.
//!
//! Every struct serializes directly to the JSON schema validated by `@zcode/ui`'s
//! `TopicWireFrameAssembler` and `conversationTopicFrameSchema`.

use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Physical V4 wire framing protocol version (`V4_WIRE_PROTOCOL_VERSION`).
pub const V4_WIRE_PROTOCOL_VERSION: u32 = 3;

/// Projection snapshot schema version (`protocolVersion: 1`).
pub const V4_PROJECTION_PROTOCOL_VERSION: u32 = 1;

/// Maximum single physical wire frame size in bytes (1 MiB).
pub const PROTOCOL_V4_MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Maximum reassembled logical frame size in bytes (16 MiB).
pub const PROTOCOL_V4_LOGICAL_FRAME_MAX_BYTES: usize = 16 * 1024 * 1024;

/// Maximum fragments per logical frame.
pub const PROTOCOL_V4_MAX_FRAGMENTS: usize = 1024;

/// Maximum rows returned by a single `rowsRange` query.
pub const PROTOCOL_V4_ROWS_RANGE_MAX_LIMIT: usize = 200;

/// Compute the IEEE 802.3 CRC-32 checksum formatted as 8 lowercase hex characters,
/// matching `crc32WireBytes` in `@zcode/shared/zcode-protocol-v4`.
pub fn crc32_wire_bytes(bytes: &[u8]) -> String {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    format!("{:08x}", crc ^ 0xFFFF_FFFF)
}

// ============================================================================
// Handshake (`HelloMessage` / `ClientHello`)
// ============================================================================

/// Delivery mode advertised by the host during V4 handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMode {
    #[serde(rename = "desktop-continuous")]
    DesktopContinuous,
    #[serde(rename = "web-remote-replayable")]
    WebRemoteReplayable,
}

/// Delivery profile paired 1:1 with [`ClientMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeliveryProfile {
    Continuous,
    Replayable,
}

/// Compression algorithm advertised in [`HostCapabilities`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireCompression {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "permessage-deflate")]
    PermessageDeflate,
}

/// Feature flags advertised by the bridge host in [`HelloMessage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCapabilities {
    pub native_dialogs: bool,
    pub local_terminal: bool,
    pub binary_frames: bool,
    pub compression: WireCompression,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_hook_review: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub independent_plan_state: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gen_ui_context: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow_run_deltas: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_discovery: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_first: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_prediction: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resident_rows_range: Option<bool>,
}

impl Default for HostCapabilities {
    fn default() -> Self {
        Self {
            native_dialogs: false,
            local_terminal: true,
            binary_frames: true,
            compression: WireCompression::None,
            workspace_hook_review: Some(true),
            independent_plan_state: Some(true),
            gen_ui_context: Some(true),
            workflow_run_deltas: Some(true),
            plugin_discovery: Some(true),
            history_first: Some(true),
            input_prediction: Some(false),
            resident_rows_range: Some(true),
        }
    }
}

/// Auth section of [`HelloMessage`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloAuth {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

/// Server-to-client V4 handshake payload returned by `helloConversationV4()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloMessage {
    pub kind: String,
    pub protocol_version: u32,
    pub connection_id: String,
    pub client_mode: ClientMode,
    pub delivery_profile: DeliveryProfile,
    pub server_time: i64,
    pub capabilities: HostCapabilities,
    pub auth: HelloAuth,
}

impl HelloMessage {
    /// Construct a standard loopback continuous-mode V4 hello response.
    pub fn local_continuous(connection_id: impl Into<String>, server_time_ms: i64) -> Self {
        Self {
            kind: "hello".to_string(),
            protocol_version: V4_WIRE_PROTOCOL_VERSION,
            connection_id: connection_id.into(),
            client_mode: ClientMode::DesktopContinuous,
            delivery_profile: DeliveryProfile::Continuous,
            server_time: server_time_ms,
            capabilities: HostCapabilities::default(),
            auth: HelloAuth::default(),
        }
    }
}

/// Client kind reported in [`ClientHello`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientKind {
    Desktop,
    Web,
    MobileRemote,
    MobileApp,
}

/// Optional client capability flags passed in [`ClientHello`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_hook_review_ui: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow_run_deltas: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_discovery_ui: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_first: Option<bool>,
}

/// Client-to-server V4 handshake payload passed to `initializeConversationV4(clientHello)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientHello {
    pub kind: String,
    pub protocol_version: u32,
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_kind: Option<ClientKind>,
    pub app_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<ClientCapabilities>,
}

// ============================================================================
// Physical Topic Wire Envelope (`TopicWireFrame`) & Logical `TopicFrame`
// ============================================================================

/// Authoritative publisher marker describing how a physical wire frame was emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TopicFrameDeliveryKind {
    Initial,
    Online,
    Recovery,
}

/// Checksum block attached to fragmented wire frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicWireChecksum {
    pub algorithm: String,
    pub value: String,
}

impl TopicWireChecksum {
    pub fn crc32(bytes: &[u8]) -> Self {
        Self {
            algorithm: "crc32".to_string(),
            value: crc32_wire_bytes(bytes),
        }
    }
}

/// Physical wire envelope emitted over `onDynamicConversationFrame`,
/// `onDynamicSessionsIndexFrame`, and `onDynamicWorkspaceConfigFrame`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TopicWireFrame<F> {
    #[serde(rename = "complete", rename_all = "camelCase")]
    Complete {
        wire_version: u32,
        delivery_kind: TopicFrameDeliveryKind,
        logical_frame_id: String,
        logical_frame_ordinal: u64,
        topic: String,
        subscription_id: String,
        frame: F,
    },
    #[serde(rename = "fragment", rename_all = "camelCase")]
    Fragment {
        wire_version: u32,
        delivery_kind: TopicFrameDeliveryKind,
        logical_frame_id: String,
        logical_frame_ordinal: u64,
        topic: String,
        subscription_id: String,
        fragment_index: usize,
        fragment_count: usize,
        logical_bytes: usize,
        checksum: TopicWireChecksum,
        data_base64: String,
    },
}

impl<F> TopicWireFrame<F> {
    /// Wrap a logical topic frame in a single unfragmented `complete` wire envelope.
    pub fn complete(
        delivery_kind: TopicFrameDeliveryKind,
        logical_frame_id: impl Into<String>,
        logical_frame_ordinal: u64,
        topic: impl Into<String>,
        subscription_id: impl Into<String>,
        frame: F,
    ) -> Self {
        Self::Complete {
            wire_version: V4_WIRE_PROTOCOL_VERSION,
            delivery_kind,
            logical_frame_id: logical_frame_id.into(),
            logical_frame_ordinal,
            topic: topic.into(),
            subscription_id: subscription_id.into(),
            frame,
        }
    }
}

/// Encode a logical frame into either a single `Complete` wire envelope or CRC-32 verified
/// base64 `Fragment` wire frames when the serialized JSON exceeds `max_physical_bytes`.
pub fn encode_topic_wire_frames<F: Serialize>(
    frame: F,
    delivery_kind: TopicFrameDeliveryKind,
    logical_frame_id: impl Into<String>,
    logical_frame_ordinal: u64,
    topic: impl Into<String>,
    subscription_id: impl Into<String>,
    max_physical_bytes: usize,
) -> Result<Vec<TopicWireFrame<F>>, String> {
    let logical_frame_id = logical_frame_id.into();
    let topic = topic.into();
    let subscription_id = subscription_id.into();
    let max_frame_bytes = max_physical_bytes.min(PROTOCOL_V4_MAX_FRAME_BYTES);

    let logical_bytes =
        serde_json::to_vec(&frame).map_err(|e| format!("failed to serialize logical frame: {e}"))?;
    if logical_bytes.len() > PROTOCOL_V4_LOGICAL_FRAME_MAX_BYTES {
        return Err("proto.frameAssemblyTooLarge".to_string());
    }

    let complete = TopicWireFrame::complete(
        delivery_kind,
        logical_frame_id.clone(),
        logical_frame_ordinal,
        topic.clone(),
        subscription_id.clone(),
        frame,
    );
    let complete_size = serde_json::to_vec(&complete)
        .map_err(|e| format!("failed to measure wire frame: {e}"))?
        .len();
    if complete_size <= max_frame_bytes {
        return Ok(vec![complete]);
    }

    // Reserve conservative envelope overhead and split raw UTF-8 bytes into base64 chunks.
    let envelope_overhead = 512usize;
    if max_frame_bytes <= envelope_overhead + 16 {
        return Err("proto.frameEnvelopeTooLarge".to_string());
    }
    let max_b64_bytes = max_frame_bytes - envelope_overhead;
    let chunk_raw_bytes = ((max_b64_bytes / 4) * 3).max(1);
    let fragment_count = logical_bytes.len().div_ceil(chunk_raw_bytes);
    if fragment_count > PROTOCOL_V4_MAX_FRAGMENTS {
        return Err("proto.frameFragmentCountExceeded".to_string());
    }

    let checksum = TopicWireChecksum::crc32(&logical_bytes);
    let mut frames = Vec::with_capacity(fragment_count);
    for (fragment_index, chunk) in logical_bytes.chunks(chunk_raw_bytes).enumerate() {
        frames.push(TopicWireFrame::Fragment {
            wire_version: V4_WIRE_PROTOCOL_VERSION,
            delivery_kind,
            logical_frame_id: logical_frame_id.clone(),
            logical_frame_ordinal,
            topic: topic.clone(),
            subscription_id: subscription_id.clone(),
            fragment_index,
            fragment_count,
            logical_bytes: logical_bytes.len(),
            checksum: checksum.clone(),
            data_base64: BASE64_STANDARD.encode(chunk),
        });
    }
    Ok(frames)
}

/// Discriminated payload inside a logical [`TopicFrame`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TopicFramePayload<S, D> {
    Snapshot { snapshot: S },
    Deltas { deltas: Vec<D> },
}

/// Logical topic frame shared across `conversation/*`, `sessions-index/*`, and `workspace-config/*`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicFrame<S, D> {
    pub topic: String,
    pub subscription_id: String,
    pub from_seq: u64,
    pub to_seq: u64,
    pub sent_at: i64,
    pub payload: TopicFramePayload<S, D>,
}

/// Concrete conversation topic frame (`topic = "conversation/<sessionId>"`).
pub type ConversationTopicFrame = TopicFrame<ConversationSnapshot, ConversationDelta>;

/// Concrete sessions-index topic frame (`topic = "sessions-index/<workspaceId>"`).
pub type SessionsIndexTopicFrame = TopicFrame<SessionsIndexSnapshot, SessionsIndexDelta>;

/// Concrete workspace-config topic frame (`topic = "workspace-config/<workspaceId>"`).
pub type WorkspaceConfigTopicFrame = TopicFrame<WorkspaceConfigSnapshot, WorkspaceConfigDelta>;

/// Format a canonical conversation topic key (`conversation/<sessionId>`).
pub fn conversation_topic(session_id: &str) -> String {
    format!("conversation/{session_id}")
}

/// Format a canonical sessions-index topic key (`sessions-index/<workspaceId>`).
pub fn sessions_index_topic(workspace_id: &str) -> String {
    format!("sessions-index/{workspace_id}")
}

/// Format a canonical workspace-config topic key (`workspace-config/<workspaceId>`).
pub fn workspace_config_topic(workspace_id: &str) -> String {
    format!("workspace-config/{workspace_id}")
}

// ============================================================================
// Subscribe / Resync / RowsRange / FileChanges / Commands
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubscribeMode {
    Snapshot,
    Resume,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeAck {
    pub subscription_id: String,
    pub mode: SubscribeMode,
    pub log_epoch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSubscribeAck {
    pub subscription_id: String,
    pub mode: SubscribeMode,
    pub log_epoch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_timing: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V4ConversationSubscribeResult {
    pub ack: ConversationSubscribeAck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V4ConversationResyncResult {
    pub ack: SubscribeAck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V4SessionsIndexSubscribeResult {
    pub ack: SubscribeAck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V4WorkspaceConfigSubscribeResult {
    pub ack: SubscribeAck,
}

/// Response to `conversationRowsRangeV4` (cursor-based history paging).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4ConversationRowsRangeResult {
    pub rows: Vec<ConversationRow>,
    pub at_seq: u64,
    pub at_revision: u64,
    pub at_log_epoch: String,
    pub has_more: bool,
}

/// Unified diff hunk used by `fileChanges` and `file_diff` tool call cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub old_start: i32,
    pub old_lines: i32,
    pub new_start: i32,
    pub new_lines: i32,
    pub lines: Vec<String>,
}

/// Per-file diff entry in [`V4ConversationFileChangesResult`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChangeItem {
    pub path: String,
    pub additions: u64,
    pub deletions: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discontinuous: Option<bool>,
    pub write_count: u64,
    pub tool_names: Vec<String>,
    pub patches: Vec<DiffHunk>,
}

/// Response to `conversationFileChangesV4` (`N files changed +A -B` detail drawer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4ConversationFileChangesResult {
    pub files: u64,
    pub additions: u64,
    pub deletions: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<FileChangesState>,
    pub items: Vec<FileChangeItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileChangesState {
    Active,
    Reverted,
}

/// Target pair `(rowId, entityId)` used by edit/retry/fork/rewind commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationRowTarget {
    pub row_id: u64,
    pub entity_id: String,
}

/// Command envelope submitted via `sendConversationCommandV4`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandEnvelope {
    pub command_id: String,
    pub client_id: String,
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_log_epoch: Option<String>,
    #[serde(rename = "type")]
    pub command_type: String,
    pub payload: Value,
    pub issued_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandAckStatus {
    Accepted,
    Rejected,
    Stale,
    Duplicate,
    Noop,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputDeliveryKind {
    StartNow,
    Queue,
    Guide,
}

/// Typed `result` payload inside [`CommandAck`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CommandResult {
    #[serde(rename = "createSession", rename_all = "camelCase")]
    CreateSession {
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        input: Option<InputAcceptedDetail>,
    },
    #[serde(rename = "createSelectionSideSession", rename_all = "camelCase")]
    CreateSelectionSideSession {
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        input: Option<InputAcceptedDetail>,
    },
    #[serde(rename = "forkAssistant", rename_all = "camelCase")]
    ForkAssistant {
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        input: Option<InputAcceptedDetail>,
    },
    #[serde(rename = "inputAccepted", rename_all = "camelCase")]
    InputAccepted {
        delivery: InputDeliveryKind,
        input_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        message_id: Option<String>,
    },
    #[serde(rename = "resolveInteraction", rename_all = "camelCase")]
    ResolveInteraction {
        resolved_by: ResolvedByInfo,
    },
    #[serde(rename = "editUserQuery", rename_all = "camelCase")]
    EditUserQuery {
        disposition: String,
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason_code: Option<String>,
    },
    #[serde(rename = "startSavedWorkflow", rename_all = "camelCase")]
    StartSavedWorkflow {
        run_id: String,
        tool_call_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputAcceptedDetail {
    pub delivery: InputDeliveryKind,
    pub input_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedByInfo {
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option_id: Option<String>,
}

/// Authoritative ACK returned for every `sendConversationCommandV4` call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandAck {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_enabled: Option<bool>,
    pub command_id: String,
    pub status: CommandAckStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub revision_at_decision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<CommandResult>,
}

impl CommandAck {
    pub fn accepted(
        command_id: impl Into<String>,
        revision_at_decision: u64,
        result: Option<CommandResult>,
    ) -> Self {
        Self {
            memory_enabled: Some(true),
            command_id: command_id.into(),
            status: CommandAckStatus::Accepted,
            reason_code: None,
            message: None,
            revision_at_decision,
            result,
        }
    }

    pub fn rejected(
        command_id: impl Into<String>,
        revision_at_decision: u64,
        reason_code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            memory_enabled: None,
            command_id: command_id.into(),
            status: CommandAckStatus::Rejected,
            reason_code: Some(reason_code.into()),
            message: Some(message.into()),
            revision_at_decision,
            result: None,
        }
    }

    pub fn noop(
        command_id: impl Into<String>,
        revision_at_decision: u64,
        reason_code: impl Into<String>,
    ) -> Self {
        Self {
            memory_enabled: None,
            command_id: command_id.into(),
            status: CommandAckStatus::Noop,
            reason_code: Some(reason_code.into()),
            message: None,
            revision_at_decision,
            result: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandKey {
    pub session_id: Option<String>,
    pub command_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CommandQueryLookupResult {
    Ack(CommandAck),
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandQueryItem {
    pub key: CommandKey,
    pub result: CommandQueryLookupResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandsQueryResult {
    pub results: Vec<CommandQueryItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<Value>,
}

// ============================================================================
// Conversation Snapshot A-Zone State
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionPhase {
    Draft,
    Prewarming,
    Running,
    CompletedSuccess,
    CompletedInterrupted,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopState {
    Idle,
    Stoppable,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopTargetKind {
    Assistant,
    Tool,
    Subagent,
    Compact,
    GoalVerifier,
    GoalContinuation,
    TurnSteer,
    Mixed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActiveWorkKind {
    PrimaryTurn,
    ForegroundSubagent,
    Compact,
    GoalVerifier,
    GoalContinuation,
    TurnSteer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWorkSummary {
    pub kind: ActiveWorkKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreground_execution_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_command_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    pub started_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionErrorSource {
    Provider,
    Runtime,
    Tool,
    Network,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionErrorInfo {
    pub code: String,
    pub message: String,
    pub recoverable: bool,
    pub at: i64,
    pub source: SessionErrorSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiRetryState {
    pub attempt: u32,
    pub max_attempts: u32,
    pub next_retry_at: i64,
    pub reason_code: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionControl {
    pub phase: SessionPhase,
    pub session_ended: bool,
    pub can_stop: bool,
    pub stop_state: StopState,
    pub stop_target_kind: StopTargetKind,
    pub active_works: Vec<ActiveWorkSummary>,
    pub last_error: Option<SessionErrorInfo>,
    pub api_retry: Option<ApiRetryState>,
}

impl SessionControl {
    pub fn idle(phase: SessionPhase) -> Self {
        let session_ended = matches!(
            phase,
            SessionPhase::CompletedSuccess | SessionPhase::CompletedInterrupted
        );
        Self {
            phase,
            session_ended,
            can_stop: false,
            stop_state: StopState::Idle,
            stop_target_kind: StopTargetKind::Unknown,
            active_works: Vec::new(),
            last_error: None,
            api_retry: None,
        }
    }

    pub fn running(started_at_ms: i64, execution_id: impl Into<String>) -> Self {
        Self {
            phase: SessionPhase::Running,
            session_ended: false,
            can_stop: true,
            stop_state: StopState::Stoppable,
            stop_target_kind: StopTargetKind::Assistant,
            active_works: vec![ActiveWorkSummary {
                kind: ActiveWorkKind::PrimaryTurn,
                foreground_execution_id: Some(execution_id.into()),
                source_command_id: None,
                client_id: None,
                started_at: started_at_ms,
            }],
            last_error: None,
            api_retry: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionAvailability {
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
}

impl ActionAvailability {
    pub fn allow() -> Self {
        Self {
            allowed: true,
            reason_code: None,
        }
    }

    pub fn deny(reason_code: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason_code: Some(reason_code.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActionAvailability {
    pub fork: ActionAvailability,
    pub compact: ActionAvailability,
    pub switch_model_config: ActionAvailability,
    pub set_followup_mode: ActionAvailability,
    pub queue_edit: ActionAvailability,
    pub send_queued_now: ActionAvailability,
    pub pause_goal: ActionAvailability,
    pub resume_goal: ActionAvailability,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rewind_files: Option<ActionAvailability>,
}

impl Default for SessionActionAvailability {
    fn default() -> Self {
        Self {
            fork: ActionAvailability::allow(),
            compact: ActionAvailability::allow(),
            switch_model_config: ActionAvailability::allow(),
            set_followup_mode: ActionAvailability::allow(),
            queue_edit: ActionAvailability::allow(),
            send_queued_now: ActionAvailability::allow(),
            pause_goal: ActionAvailability::deny("guard.goal.notActive"),
            resume_goal: ActionAvailability::deny("guard.goal.notPaused"),
            rewind_files: Some(ActionAvailability::allow()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputRoutingMode {
    StartNow,
    Enqueue,
    Guide,
    Reject,
    Choice,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputRouting {
    pub mode: InputRoutingMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
}

impl Default for InputRouting {
    fn default() -> Self {
        Self {
            mode: InputRoutingMode::StartNow,
            reason_code: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleSource {
    Default,
    Generated,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetaState {
    pub title: String,
    pub title_source: TitleSource,
}

impl Default for SessionMetaState {
    fn default() -> Self {
        Self {
            title: String::new(),
            title_source: TitleSource::Default,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FollowupMode {
    Queue,
    Guide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionConfigState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_selection: Option<Value>,
    pub provider: String,
    pub model: String,
    pub thought: String,
    pub thought_levels: Vec<String>,
    pub followup_mode: FollowupMode,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextWindowUsage {
    pub used_tokens: u64,
    pub max_tokens: u64,
    pub auto_compact_threshold_tokens: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CumulativeUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUsageState {
    pub context_window: Option<ContextWindowUsage>,
    pub cumulative: CumulativeUsage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueState {
    pub items: Vec<Value>,
    pub auto_drain: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            auto_drain: true,
            pause_reason: None,
        }
    }
}

// ── Blocking Interactive Prompts (Permission Approval & AskUserQuestion) ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionOptionKind {
    AllowOnce,
    AllowAlways,
    Deny,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub label: String,
    pub kind: PermissionOptionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequestPayload {
    pub kind: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub summary: String,
    pub detail: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_text: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_switch: Option<String>,
    pub options: Vec<PermissionOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInputOptionPayload {
    pub value: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInputQuestionPayload {
    pub question: String,
    pub header: String,
    pub options: Vec<UserInputOptionPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_select: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInputRequestPayload {
    pub kind: String,
    pub prompt: String,
    pub free_text: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<UserInputSimpleOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensitive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<UserInputQuestionPayload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_question_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer_drafts: Option<BTreeMap<String, Vec<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserInputSimpleOption {
    pub option_id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum InteractionAutoResolution {
    #[serde(rename = "hiddenGrace", rename_all = "camelCase")]
    HiddenGrace {
        started_at: i64,
        visible_at: i64,
        deadline_at: i64,
    },
    #[serde(rename = "visibleCountdown", rename_all = "camelCase")]
    VisibleCountdown {
        started_at: i64,
        visible_at: i64,
        deadline_at: i64,
    },
    #[serde(rename = "snoozed", rename_all = "camelCase")]
    Snoozed {
        started_at: i64,
        snoozed_at: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PendingInteractionPayload {
    Permission(PermissionRequestPayload),
    UserInput(UserInputRequestPayload),
    WorkspaceHookReview(Value),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingInteraction {
    pub interaction_id: String,
    pub kind: String,
    pub anchor_row_id: Option<u64>,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_resolution: Option<InteractionAutoResolution>,
    pub payload: PendingInteractionPayload,
}

impl PendingInteraction {
    /// Build a standard tool permission approval prompt (`Allow once`, `Allow always`, `Deny`).
    pub fn permission_approval(
        interaction_id: impl Into<String>,
        anchor_row_id: Option<u64>,
        created_at: i64,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        summary: impl Into<String>,
        detail: Value,
    ) -> Self {
        Self {
            interaction_id: interaction_id.into(),
            kind: "permission".to_string(),
            anchor_row_id,
            created_at,
            auto_resolution: None,
            payload: PendingInteractionPayload::Permission(PermissionRequestPayload {
                kind: "permission".to_string(),
                tool_call_id: tool_call_id.into(),
                tool_name: tool_name.into(),
                summary: summary.into(),
                detail,
                free_text: Some(true),
                mode_switch: None,
                options: vec![
                    PermissionOption {
                        option_id: "allowOnce".to_string(),
                        label: "Allow once".to_string(),
                        kind: PermissionOptionKind::AllowOnce,
                        response: None,
                    },
                    PermissionOption {
                        option_id: "allowAlways".to_string(),
                        label: "Allow for session".to_string(),
                        kind: PermissionOptionKind::AllowAlways,
                        response: None,
                    },
                    PermissionOption {
                        option_id: "deny".to_string(),
                        label: "Deny".to_string(),
                        kind: PermissionOptionKind::Deny,
                        response: None,
                    },
                ],
            }),
        }
    }

    /// Build an interactive `AskUserQuestion` form prompt rendered inline in the conversation pane.
    pub fn ask_user_question(
        interaction_id: impl Into<String>,
        anchor_row_id: Option<u64>,
        created_at: i64,
        tool_call_id: Option<String>,
        prompt: impl Into<String>,
        questions: Vec<UserInputQuestionPayload>,
    ) -> Self {
        Self {
            interaction_id: interaction_id.into(),
            kind: "userInput".to_string(),
            anchor_row_id,
            created_at,
            auto_resolution: None,
            payload: PendingInteractionPayload::UserInput(UserInputRequestPayload {
                kind: "userInput".to_string(),
                prompt: prompt.into(),
                free_text: true,
                options: None,
                sensitive: Some(false),
                tool_name: Some("AskUserQuestion".to_string()),
                tool_call_id,
                questions: Some(questions),
                current_question_index: Some(0),
                answer_drafts: None,
            }),
        }
    }

    /// Build a session-level workspace hook trust review interaction matching
    /// `workspaceHookReviewRequestPayloadSchema`.
    pub fn workspace_hook_review(
        interaction_id: impl Into<String>,
        created_at: i64,
        payload: Value,
    ) -> Self {
        Self {
            interaction_id: interaction_id.into(),
            kind: "workspaceHookReview".to_string(),
            anchor_row_id: None,
            created_at,
            auto_resolution: None,
            payload: PendingInteractionPayload::WorkspaceHookReview(payload),
        }
    }
}

// ── Pending Commands, Background Works, Subagents, Workflow Runs, Plan / Todo ──

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandStateSummary {
    pub command_id: String,
    pub client_id: String,
    #[serde(rename = "type")]
    pub command_type: String,
    pub state: String,
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundWorkKind {
    Bash,
    Subagent,
    Workflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundWorkStatus {
    Running,
    ResultPending,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkSummary {
    pub work_id: String,
    pub kind: BackgroundWorkKind,
    pub title: String,
    pub status: BackgroundWorkStatus,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancellable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_summary: Option<String>,
    pub anchor_row_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentStopControl {
    pub task_id: String,
    pub execution_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningSubagentSummary {
    pub child_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    pub subagent_type: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_control: Option<SubagentStopControl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndedSubagentSummary {
    pub child_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    pub subagent_type: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentProjectionState {
    pub revision: u64,
    pub child_session_ids: Vec<String>,
    pub running: Vec<RunningSubagentSummary>,
    pub ended_total: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<EndedSubagentSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkflowRunStatus {
    Pending,
    Running,
    Completed,
    Errored,
    Stopped,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunUsage {
    pub spent_tokens: u64,
    pub nodes_used: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunPhase {
    pub name: String,
    pub rounds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunActor {
    pub site_id: String,
    pub ordinal: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunNode {
    pub site_id: String,
    pub ordinal: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_site_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_ordinal: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions_head: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunState {
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    pub status: WorkflowRunStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
    pub usage: WorkflowRunUsage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_preview: Option<String>,
    pub actors: Vec<WorkflowRunActor>,
    pub nodes: Vec<WorkflowRunNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phases: Option<Vec<WorkflowRunPhase>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_phase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase_names: Option<Vec<String>>,
    pub last_event_sequence: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunsState {
    pub revision: u64,
    pub runs: Vec<WorkflowRunState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanItemStatus {
    Pending,
    InProgress,
    Completed,
}

/// Todo/plan item powering the `In progress X/Y` dock above the composer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub id: String,
    pub content: String,
    pub status: PlanItemStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanState {
    pub items: Vec<PlanItem>,
    pub updated_at: i64,
}

impl PlanState {
    pub fn new(items: Vec<PlanItem>, updated_at: i64) -> Self {
        Self { items, updated_at }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalVerification {
    pub iteration: u32,
    pub outcome: String,
    pub at: i64,
    pub anchor_row_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_action: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalState {
    pub target_id: String,
    pub objective: String,
    pub summary_title: Option<String>,
    pub time_used_seconds: u64,
    pub active_run_started_at_ms: Option<i64>,
    pub status: String,
    pub iteration: u32,
    pub verifications: Vec<GoalVerification>,
    pub iterations: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceAdmissionState {
    pub pending_count: u64,
    pub bundle_digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_identity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum RuntimeInitialization {
    #[serde(rename = "initializing", rename_all = "camelCase")]
    Initializing { attempt_id: String },
    #[serde(rename = "ready", rename_all = "camelCase")]
    Ready { attempt_id: String },
    #[serde(rename = "failed", rename_all = "camelCase")]
    Failed {
        attempt_id: String,
        reason_code: String,
        message: String,
    },
}

// ============================================================================
// Conversation Rows (B-Zone)
// ============================================================================

/// Row-level action flags (only `true` flags are serialized, matching `rows.ts`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowActions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_fork: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_edit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_retry: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_rewind_files: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_disposition: Option<String>,
}

impl RowActions {
    pub fn editable_user_message() -> Self {
        Self {
            can_fork: None,
            can_edit: Some(true),
            can_retry: Some(true),
            can_rewind_files: Some(true),
            edit_disposition: Some("rewind".to_string()),
        }
    }

    pub fn forkable_assistant_message() -> Self {
        Self {
            can_fork: Some(true),
            can_edit: None,
            can_retry: None,
            can_rewind_files: None,
            edit_disposition: None,
        }
    }
}

/// Common base fields flattened onto every [`ConversationRow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowBase {
    pub row_id: u64,
    pub turn_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_turn_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    pub created_at: i64,
    pub created_at_seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actions: Option<RowActions>,
}

impl RowBase {
    pub fn new(row_id: u64, turn_id: impl Into<String>, created_at: i64, seq: u64) -> Self {
        let turn_id = turn_id.into();
        let product_turn_id = (!turn_id.trim().is_empty()).then(|| turn_id.clone());
        Self {
            row_id,
            entity_id: Some(format!("row-{row_id}")),
            product_turn_id,
            turn_id,
            visibility: Some("visible".to_string()),
            created_at,
            created_at_seq: seq,
            actions: None,
        }
    }
}

/// Summary of changed files attached to a `turnHeader` row (`N files changed +A -B`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnFileChangesSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discontinuous: Option<bool>,
    pub additions: u64,
    pub deletions: u64,
    pub files: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<FileChangesState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TurnState {
    Running,
    CompletedSuccess,
    CompletedInterrupted,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnHeaderRow {
    #[serde(flatten)]
    pub base: RowBase,
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_command_id: Option<String>,
    pub state: TurnState,
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    /// Authoritative elapsed working duration in ms (drives `Working Mm Ss`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_changes: Option<TurnFileChangesSummary>,
}

/// Serializes standalone `TurnHeaderRow` values (such as `latestFileChanges` on
/// [`ConversationSnapshot`] and [`StatePatch`]) with `"kind": "turnHeader"` so they satisfy
/// `@zcode/shared`'s `turnHeaderRowSchema` without emitting duplicate `"kind"` keys inside
/// [`ConversationRow::TurnHeader`].
mod serde_opt_tagged_turn_header {
    use super::TurnHeaderRow;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize)]
    struct TaggedRef<'a> {
        kind: &'static str,
        #[serde(flatten)]
        row: &'a TurnHeaderRow,
    }

    #[derive(Deserialize)]
    struct TaggedOwned {
        #[serde(default)]
        #[allow(dead_code)]
        kind: Option<String>,
        #[serde(flatten)]
        row: TurnHeaderRow,
    }

    pub fn serialize<S>(val: &Option<TurnHeaderRow>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match val {
            Some(row) => TaggedRef {
                kind: "turnHeader",
                row,
            }
            .serialize(serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<TurnHeaderRow>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<TaggedOwned>::deserialize(deserializer)?;
        Ok(opt.map(|t| t.row))
    }
}

mod serde_opt_opt_tagged_turn_header {
    use super::{serde_opt_tagged_turn_header, TurnHeaderRow};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(
        val: &Option<Option<TurnHeaderRow>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match val {
            Some(inner) => serde_opt_tagged_turn_header::serialize(inner, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<Option<Option<TurnHeaderRow>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        serde_opt_tagged_turn_header::deserialize(deserializer).map(Some)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AssistantTextState {
    Streaming,
    Complete,
    Interrupted,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReasoningState {
    Streaming,
    Complete,
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolCallStatus {
    InputStreaming,
    PendingApproval,
    Running,
    Success,
    Error,
    Cancelled,
}

/// Single file entry inside [`ToolResultDisplay::FileDiffs`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiffEntry {
    pub file_path: String,
    pub additions: u64,
    pub deletions: u64,
    pub structured_patch: Vec<DiffHunk>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
}

/// Structured tool result display payload rendered by `@zcode/ui` tool call cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ToolResultDisplay {
    #[serde(rename = "bash_output", rename_all = "camelCase")]
    BashOutput {
        output: String,
        truncated: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        output_path: Option<String>,
    },
    #[serde(rename = "file_diff", rename_all = "camelCase")]
    FileDiff {
        file_path: String,
        additions: u64,
        deletions: u64,
        structured_patch: Vec<DiffHunk>,
        #[serde(skip_serializing_if = "Option::is_none")]
        truncated: Option<bool>,
    },
    #[serde(rename = "file_diffs", rename_all = "camelCase")]
    FileDiffs {
        files: Vec<FileDiffEntry>,
    },
    #[serde(rename = "mcp_tool", rename_all = "camelCase")]
    McpTool {
        server_name: String,
        tool_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutputTruncated {
    pub total_bytes: u64,
    #[serde(rename = "ref")]
    pub output_ref: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutput {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<ToolResultDisplay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<ToolOutputTruncated>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolProgress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub updated_at: i64,
}

/// Full `toolCall` row payload boxed inside [`ConversationRow::ToolCall`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallRow {
    #[serde(flatten)]
    pub base: RowBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assistant_response_id: Option<String>,
    pub tool_call_id: String,
    pub tool_name: String,
    pub status: ToolCallStatus,
    pub input_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<ToolOutput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ToolCallError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<ToolProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_interaction_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backgrounded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
}

/// Discriminated union of all wire conversation row projections (`kind`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ConversationRow {
    #[serde(rename = "turnHeader")]
    TurnHeader(Box<TurnHeaderRow>),

    #[serde(rename = "userInput", rename_all = "camelCase")]
    UserInput {
        #[serde(flatten)]
        base: RowBase,
        text: String,
        origin: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        input_kind: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        input_origin: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        guided: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_command_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        attachments: Option<Vec<Value>>,
    },

    #[serde(rename = "assistantText", rename_all = "camelCase")]
    AssistantText {
        #[serde(flatten)]
        base: RowBase,
        #[serde(skip_serializing_if = "Option::is_none")]
        assistant_response_id: Option<String>,
        text: String,
        state: AssistantTextState,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },

    /// Collapsible thinking trace rendered as `Thought N seconds`.
    #[serde(rename = "reasoning", rename_all = "camelCase")]
    Reasoning {
        #[serde(flatten)]
        base: RowBase,
        #[serde(skip_serializing_if = "Option::is_none")]
        assistant_response_id: Option<String>,
        text: String,
        state: ReasoningState,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },

    /// Tool call row powering `Explored N items, Ran M commands` and `Changed <file>` blocks.
    #[serde(rename = "toolCall")]
    ToolCall(Box<ToolCallRow>),

    #[serde(rename = "artifact", rename_all = "camelCase")]
    Artifact {
        #[serde(flatten)]
        base: RowBase,
        artifact_version_id: String,
        logical_artifact_key: String,
        display_name: String,
        artifact_type: String,
        mime_type: String,
        size_bytes: u64,
        sha256: String,
        #[serde(rename = "ref")]
        artifact_ref: String,
        state: String,
    },

    #[serde(rename = "subagent", rename_all = "camelCase")]
    Subagent {
        #[serde(flatten)]
        base: RowBase,
        #[serde(skip_serializing_if = "Option::is_none")]
        parent_tool_call_id: Option<String>,
        subagent_type: String,
        status: String,
        summary_text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        child_session_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        started_at: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ended_at: Option<i64>,
    },

    #[serde(rename = "hookInvocation", rename_all = "camelCase")]
    HookInvocation {
        #[serde(flatten)]
        base: RowBase,
        hook_invocation_id: String,
        hook_event_name: String,
        hook_count: u32,
        state: String,
        started_at: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        ended_at: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        lane: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        anchor_tool_call_id: Option<String>,
        executions: Vec<Value>,
    },

    #[serde(rename = "timelineMarker", rename_all = "camelCase")]
    TimelineMarker {
        #[serde(flatten)]
        base: RowBase,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_command_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        lane: Option<String>,
        marker: Value,
    },
}

/// Tail row window carried inside [`ConversationSnapshot`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowsWindow {
    pub window: Vec<ConversationRow>,
    pub total_count: usize,
    pub first_row_id: Option<u64>,
}

/// Complete authoritative V4 conversation snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_initialization: Option<RuntimeInitialization>,
    pub protocol_version: u32,
    pub session_id: String,
    pub log_epoch: String,
    pub seq: u64,
    pub revision: u64,
    pub control: SessionControl,
    pub availability: SessionActionAvailability,
    pub input_routing: InputRouting,
    pub meta: SessionMetaState,
    pub config: SessionConfigState,
    pub model_transition: Option<Value>,
    pub usage: SessionUsageState,
    pub queue: QueueState,
    pub pending_interactions: Vec<PendingInteraction>,
    pub pending_commands: Vec<CommandStateSummary>,
    pub background_works: Vec<BackgroundWorkSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_activity_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subagents: Option<SubagentProjectionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow_runs: Option<WorkflowRunsState>,
    pub goal: Option<GoalState>,
    pub plan: Option<PlanState>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "serde_opt_tagged_turn_header"
    )]
    pub latest_file_changes: Option<TurnHeaderRow>,
    pub workspace_hook_admission: Option<WorkspaceAdmissionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_mcp_admission: Option<WorkspaceAdmissionState>,
    pub rows: RowsWindow,
}

impl ConversationSnapshot {
    /// Construct a valid empty draft snapshot ready for immediate rendering in `@zcode/ui`.
    pub fn empty(
        session_id: impl Into<String>,
        log_epoch: impl Into<String>,
        provider: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            runtime_initialization: Some(RuntimeInitialization::Ready {
                attempt_id: "init-1".to_string(),
            }),
            protocol_version: V4_PROJECTION_PROTOCOL_VERSION,
            session_id: session_id.into(),
            log_epoch: log_epoch.into(),
            seq: 0,
            revision: 0,
            control: SessionControl::idle(SessionPhase::Draft),
            availability: SessionActionAvailability::default(),
            input_routing: InputRouting::default(),
            meta: SessionMetaState::default(),
            config: SessionConfigState {
                model_selection: None,
                provider: provider.into(),
                model: model.into(),
                thought: "default".to_string(),
                thought_levels: vec![
                    "default".to_string(),
                    "off".to_string(),
                    "low".to_string(),
                    "medium".to_string(),
                    "high".to_string(),
                    "extra_high".to_string(),
                ],
                followup_mode: FollowupMode::Queue,
                mode: "build".to_string(),
                plan_enabled: Some(false),
            },
            model_transition: None,
            usage: SessionUsageState::default(),
            queue: QueueState::default(),
            pending_interactions: Vec::new(),
            pending_commands: Vec::new(),
            background_works: Vec::new(),
            completed_activity_count: None,
            subagents: Some(SubagentProjectionState::default()),
            workflow_runs: Some(WorkflowRunsState::default()),
            goal: None,
            plan: None,
            latest_file_changes: None,
            workspace_hook_admission: None,
            workspace_mcp_admission: None,
            rows: RowsWindow::default(),
        }
    }
}

// ============================================================================
// Conversation Deltas (`StatePatch` & `ConversationDelta`)
// ============================================================================

/// Streamable text field path for `row.delta` append operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamablePath {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "inputText")]
    InputText,
    #[serde(rename = "output.text")]
    OutputText,
    #[serde(rename = "summaryText")]
    SummaryText,
}

/// Key-level replacement patch for A-zone snapshot fields (`state.updated`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_initialization: Option<RuntimeInitialization>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<SessionControl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability: Option<SessionActionAvailability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_routing: Option<InputRouting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<SessionMetaState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<SessionConfigState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<SessionUsageState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<QueueState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_interactions: Option<Vec<PendingInteraction>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_commands: Option<Vec<CommandStateSummary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_works: Option<Vec<BackgroundWorkSummary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_activity_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subagents: Option<SubagentProjectionState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow_runs: Option<WorkflowRunsState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<Option<GoalState>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Option<PlanState>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "serde_opt_opt_tagged_turn_header"
    )]
    pub latest_file_changes: Option<Option<TurnHeaderRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_hook_admission: Option<Option<WorkspaceAdmissionState>>,
}

/// Discriminated union of V4 conversation incremental operations (`op`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum ConversationDelta {
    #[serde(rename = "row.appended")]
    RowAppended { row: Box<ConversationRow> },

    #[serde(rename = "row.upserted")]
    RowUpserted { row: Box<ConversationRow> },

    #[serde(rename = "row.removed", rename_all = "camelCase")]
    RowRemoved { from_row_id: u64 },

    #[serde(rename = "row.delta", rename_all = "camelCase")]
    RowDelta {
        row_id: u64,
        path: StreamablePath,
        append: String,
    },

    #[serde(rename = "state.updated")]
    StateUpdated { patch: Box<StatePatch> },

    #[serde(rename = "workflowRun.updated", rename_all = "camelCase")]
    WorkflowRunUpdated {
        run_id: String,
        revision: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        run: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        actors: Option<Vec<WorkflowRunActor>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        nodes: Option<Vec<WorkflowRunNode>>,
    },

    #[serde(rename = "workflowRun.removed", rename_all = "camelCase")]
    WorkflowRunRemoved { run_id: String, revision: u64 },
}

// ============================================================================
// Sessions-Index & Workspace-Config Topics
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub session_id: String,
    pub workspace_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_source: Option<TitleSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
    pub phase: SessionPhase,
    pub session_ended: bool,
    pub has_background_work: bool,
    pub last_activity_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_assistant_preview: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsIndexSnapshot {
    pub protocol_version: u32,
    pub workspace_id: String,
    pub log_epoch: String,
    pub sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum SessionsIndexDelta {
    #[serde(rename = "session.upserted")]
    SessionUpserted { session: SessionSummary },
    #[serde(rename = "session.removed", rename_all = "camelCase")]
    SessionRemoved { session_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceConfigSelectValue {
    pub value: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_provider_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_provider_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_thought_levels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_default_thought_level: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceConfigOption {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(rename = "type")]
    pub option_type: String,
    pub current_value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<WorkspaceConfigSelectValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSlashCommand {
    pub name: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceConfigState {
    pub config_options: Vec<WorkspaceConfigOption>,
    pub slash_commands: Vec<WorkspaceSlashCommand>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceConfigSnapshot {
    pub protocol_version: u32,
    pub workspace_id: String,
    pub log_epoch: String,
    pub config: WorkspaceConfigState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum WorkspaceConfigDelta {
    #[serde(rename = "config.updated")]
    ConfigUpdated { config: WorkspaceConfigState },
}

// ============================================================================
// Ergonomic Row & Frame Builders
// ============================================================================

/// Ergonomic builders for constructing protocol-valid V4 rows and frames.
pub struct V4Builders;

impl V4Builders {
    /// Build a `turnHeader` row tracking elapsed active working duration (`Working Mm Ss`)
    /// and per-turn changed files summary (`N files changed +A -B`).
    pub fn turn_header(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        state: TurnState,
        active_ms: Option<u64>,
        file_changes: Option<TurnFileChangesSummary>,
    ) -> ConversationRow {
        let ended_at = match state {
            TurnState::Running => None,
            _ => Some(created_at + active_ms.unwrap_or(0) as i64),
        };
        let mut base = RowBase::new(row_id, turn_id, created_at, seq);
        if file_changes.as_ref().is_some_and(|fc| fc.files > 0) {
            base.actions = Some(RowActions {
                can_fork: None,
                can_edit: None,
                can_retry: None,
                can_rewind_files: Some(true),
                edit_disposition: None,
            });
        }
        ConversationRow::TurnHeader(Box::new(TurnHeaderRow {
            base,
            origin: "userInput".to_string(),
            execution_kind: Some("agent".to_string()),
            source_command_id: None,
            state,
            started_at: created_at,
            ended_at,
            active_ms,
            output_tokens: None,
            file_changes,
        }))
    }

    /// Build a `userInput` row with copy/edit/rewind actions enabled.
    pub fn user_message(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        text: impl Into<String>,
        source_command_id: Option<String>,
    ) -> ConversationRow {
        Self::user_message_with_attachments(
            row_id,
            turn_id,
            created_at,
            seq,
            text,
            source_command_id,
            None,
        )
    }

    /// Build a `userInput` row with optional structured `AttachmentRef` list.
    pub fn user_message_with_attachments(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        text: impl Into<String>,
        source_command_id: Option<String>,
        attachments: Option<Vec<Value>>,
    ) -> ConversationRow {
        let mut base = RowBase::new(row_id, turn_id, created_at, seq);
        base.actions = Some(RowActions::editable_user_message());
        ConversationRow::UserInput {
            base,
            text: text.into(),
            origin: "realUser".to_string(),
            input_kind: Some("sendText".to_string()),
            input_origin: Some("mobile".to_string()),
            guided: None,
            source_command_id,
            attachments: attachments.filter(|v| !v.is_empty()),
        }
    }

    /// Build a `reasoning` row (`Thought N seconds`).
    pub fn reasoning(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        text: impl Into<String>,
        state: ReasoningState,
        duration_ms: Option<u64>,
    ) -> ConversationRow {
        ConversationRow::Reasoning {
            base: RowBase::new(row_id, turn_id, created_at, seq),
            assistant_response_id: None,
            text: text.into(),
            state,
            duration_ms,
        }
    }

    /// Build an `assistantText` row with optional streaming state.
    pub fn assistant_text(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        text: impl Into<String>,
        state: AssistantTextState,
        model: Option<String>,
    ) -> ConversationRow {
        let mut base = RowBase::new(row_id, turn_id, created_at, seq);
        if state == AssistantTextState::Complete {
            base.actions = Some(RowActions::forkable_assistant_message());
        }
        ConversationRow::AssistantText {
            base,
            assistant_response_id: None,
            text: text.into(),
            state,
            model,
            feedback: None,
        }
    }

    /// Build a `toolCall` row (e.g. `Read`, `Grep`, `Bash`, `Edit`, `Write`) powering grouped
    /// `Explored N items, Ran M commands` and `Changed <file>` UI blocks.
    #[allow(clippy::too_many_arguments)]
    pub fn tool_call(
        row_id: u64,
        turn_id: impl Into<String>,
        created_at: i64,
        seq: u64,
        tool_call_id: impl Into<String>,
        tool_name: impl Into<String>,
        status: ToolCallStatus,
        input: Value,
        output: Option<ToolOutput>,
    ) -> ConversationRow {
        let input_text = serde_json::to_string(&input).unwrap_or_default();
        ConversationRow::ToolCall(Box::new(ToolCallRow {
            base: RowBase::new(row_id, turn_id, created_at, seq),
            assistant_response_id: None,
            tool_call_id: tool_call_id.into(),
            tool_name: tool_name.into(),
            status,
            input_text,
            input: Some(input),
            output,
            display: None,
            error: None,
            progress: None,
            approval_interaction_id: None,
            backgrounded: None,
            work_id: None,
            started_at: Some(created_at),
            ended_at: matches!(
                status,
                ToolCallStatus::Success | ToolCallStatus::Error | ToolCallStatus::Cancelled
            )
            .then_some(created_at),
        }))
    }

    /// Build a `snapshot` [`ConversationTopicFrame`].
    pub fn snapshot_frame(
        session_id: &str,
        subscription_id: impl Into<String>,
        sent_at: i64,
        snapshot: ConversationSnapshot,
    ) -> ConversationTopicFrame {
        let to_seq = snapshot.seq;
        TopicFrame {
            topic: conversation_topic(session_id),
            subscription_id: subscription_id.into(),
            from_seq: 0,
            to_seq,
            sent_at,
            payload: TopicFramePayload::Snapshot { snapshot },
        }
    }

    /// Build a `deltas` [`ConversationTopicFrame`].
    pub fn deltas_frame(
        session_id: &str,
        subscription_id: impl Into<String>,
        from_seq: u64,
        to_seq: u64,
        sent_at: i64,
        deltas: Vec<ConversationDelta>,
    ) -> ConversationTopicFrame {
        TopicFrame {
            topic: conversation_topic(session_id),
            subscription_id: subscription_id.into(),
            from_seq,
            to_seq,
            sent_at,
            payload: TopicFramePayload::Deltas { deltas },
        }
    }
}

#[cfg(test)]
mod latest_file_changes_serde_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn latest_file_changes_serializes_with_turn_header_kind_and_roundtrips() {
        let hdr_row = V4Builders::turn_header(
            7,
            "turn-1",
            1_700_000_000_000,
            12,
            TurnState::CompletedSuccess,
            Some(1200),
            Some(TurnFileChangesSummary {
                version: Some(1),
                discontinuous: None,
                additions: 42,
                deletions: 3,
                files: 4,
                state: Some(FileChangesState::Active),
            }),
        );
        let hdr = match hdr_row {
            ConversationRow::TurnHeader(h) => *h,
            _ => panic!("expected TurnHeader"),
        };

        let mut snap = ConversationSnapshot::empty("sess-1", "epoch-1", "anthropic", "claude-sonnet-5-5");
        snap.latest_file_changes = Some(hdr.clone());
        let snap_val = serde_json::to_value(&snap).expect("serialize snapshot");
        assert_eq!(snap_val["latestFileChanges"]["kind"], json!("turnHeader"));
        assert_eq!(snap_val["latestFileChanges"]["fileChanges"]["files"], json!(4));
        let snap_back: ConversationSnapshot =
            serde_json::from_value(snap_val).expect("deserialize snapshot");
        assert_eq!(snap_back.latest_file_changes, Some(hdr.clone()));

        let patch = StatePatch {
            revision: Some(5),
            latest_file_changes: Some(Some(hdr.clone())),
            ..Default::default()
        };
        let patch_val = serde_json::to_value(&patch).expect("serialize patch");
        assert_eq!(patch_val["latestFileChanges"]["kind"], json!("turnHeader"));
        assert_eq!(patch_val["latestFileChanges"]["rowId"], json!(7));
        let patch_back: StatePatch = serde_json::from_value(patch_val).expect("deserialize patch");
        assert_eq!(patch_back.latest_file_changes, Some(Some(hdr)));

        let clear_patch = StatePatch {
            revision: Some(6),
            latest_file_changes: Some(None),
            ..Default::default()
        };
        let clear_val = serde_json::to_value(&clear_patch).expect("serialize clear patch");
        assert_eq!(clear_val["latestFileChanges"], serde_json::Value::Null);
    }
}
