#![forbid(unsafe_code)]
//! Loopback authenticated WebSocket RPC bridge implementing the ZCode binary
//! `@zcode/rpc` framing/serialization protocol, V4 conversation frames, and
//! complete local/offline service channel dispatch for the embedded Android WebView UI.

pub mod backend;
pub mod channels;
pub mod rpc_codec;
pub mod server;
pub mod v4_protocol;

pub use backend::{
    current_unix_ms, event_channel, EventSender, EventStream, LocalPreviewFile, NoopLocalBackend,
    OAuthCallbackOutcome, RpcError, ZCodeBridgeBackend, DEFAULT_EVENT_CHANNEL_CAPACITY,
};
pub use channels::{
    channel_names, classify_channel, dispatch_offline_default_call, ChannelKind, ChannelRouter,
    LOCAL_CORE_CHANNELS, OFFLINE_DEFAULT_CHANNELS,
};
pub use rpc_codec::{
    decode_nested_bytes, decode_rpc_request, decode_rpc_response, deserialize,
    deserialize_from_slice, encode_nested_bytes, encode_rpc_request, encode_rpc_response,
    is_dynamic_event_name, is_event_name, is_rpc_encoded_uint8_array, normalize_call_args,
    proxy_method_not_found_message, read_int_vql, serialize, serialize_to_vec, write_int32_vql,
    CodecError, DataType, FrameDecoder, ProtocolMessage, ProtocolMessageType, RequestType,
    ResponseType, RpcErrorPayload, RpcEventErrorPayload, RpcRequest, RpcResponse, RpcValue,
    HEADER_SIZE, MAX_FRAME_PAYLOAD_BYTES, RPC_NESTED_UINT8_ARRAY_BASE64_KEY,
    RPC_NESTED_UINT8_ARRAY_MARKER,
};
pub use server::{
    constant_time_eq, extract_query_token, generate_secret_token, is_blocked_preview_origin,
    BridgeHandle, BridgeServerConfig, ZCodeBridgeServer, OAUTH_CALLBACK_PATH,
};
pub use v4_protocol::{
    conversation_topic, crc32_wire_bytes, encode_topic_wire_frames, sessions_index_topic,
    workspace_config_topic, ActionAvailability, ActiveWorkKind, ActiveWorkSummary, ApiRetryState,
    AssistantTextState, BackgroundWorkKind, BackgroundWorkStatus, BackgroundWorkSummary,
    ClientCapabilities, ClientHello, ClientKind, ClientMode, CommandAck, CommandAckStatus,
    CommandEnvelope, CommandKey, CommandQueryItem, CommandQueryLookupResult, CommandResult,
    CommandStateSummary, CommandsQueryResult, ContextWindowUsage, ConversationDelta,
    ConversationRow, ConversationRowTarget, ConversationSnapshot, ConversationSubscribeAck,
    ConversationTopicFrame, CumulativeUsage, DeliveryProfile, DiffHunk, EndedSubagentSummary,
    FileChangeItem, FileChangesState, FileDiffEntry, FollowupMode, GoalState, GoalVerification, HelloAuth,
    HelloMessage, HostCapabilities, InputAcceptedDetail, InputDeliveryKind, InputRouting,
    InputRoutingMode, InteractionAutoResolution, PendingInteraction, PendingInteractionPayload,
    PermissionOption,
    PermissionOptionKind, PermissionRequestPayload, PlanItem, PlanItemStatus, PlanState,
    QueueState, ReasoningState, ResolvedByInfo, RowActions, RowBase, RowsWindow,
    RunningSubagentSummary, RuntimeInitialization, SessionActionAvailability, SessionConfigState,
    SessionControl, SessionErrorInfo, SessionErrorSource, SessionMetaState, SessionPhase,
    SessionSummary, SessionUsageState, SessionsIndexDelta, SessionsIndexSnapshot,
    SessionsIndexTopicFrame, StatePatch, StopState, StopTargetKind, StreamablePath,
    SubagentProjectionState, SubagentStopControl, SubscribeAck, SubscribeMode,
    TitleSource, ToolCallError, ToolCallRow, ToolCallStatus, ToolOutput, ToolOutputTruncated,
    ToolProgress,
    ToolResultDisplay, TopicFrame, TopicFrameDeliveryKind, TopicFramePayload, TopicWireChecksum,
    TopicWireFrame, TurnFileChangesSummary, TurnHeaderRow, TurnState, UserInputOptionPayload,
    UserInputQuestionPayload, UserInputRequestPayload, UserInputSimpleOption, V4Builders,
    V4ConversationFileChangesResult, V4ConversationResyncResult, V4ConversationRowsRangeResult,
    V4ConversationSubscribeResult, V4SessionsIndexSubscribeResult,
    V4WorkspaceConfigSubscribeResult, WireCompression, WorkflowRunActor, WorkflowRunNode,
    WorkflowRunPhase, WorkflowRunState, WorkflowRunStatus, WorkflowRunUsage, WorkflowRunsState,
    WorkspaceAdmissionState, WorkspaceConfigDelta, WorkspaceConfigOption,
    WorkspaceConfigSelectValue, WorkspaceConfigSnapshot, WorkspaceConfigState,
    WorkspaceConfigTopicFrame, WorkspaceSlashCommand, PROTOCOL_V4_LOGICAL_FRAME_MAX_BYTES,
    PROTOCOL_V4_MAX_FRAGMENTS, PROTOCOL_V4_MAX_FRAME_BYTES, PROTOCOL_V4_ROWS_RANGE_MAX_LIMIT,
    V4_PROJECTION_PROTOCOL_VERSION, V4_WIRE_PROTOCOL_VERSION,
};
