//! Byte-exact Rust implementation of the ZCode `@zcode/rpc` binary serialization,
//! 13-byte `SocketProtocol` framing, `ChannelServer`/`ChannelClient` envelopes,
//! and `ProxyChannel` naming conventions.

use std::fmt;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use bytes::{Buf, BufMut, Bytes, BytesMut};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Marker key used inside JSON-encoded `DataType::Object` payloads to preserve nested binary arrays.
pub const RPC_NESTED_UINT8_ARRAY_MARKER: &str = "__zcode_rpc_nested_uint8array_v1";
/// Base64 payload key paired with [`RPC_NESTED_UINT8_ARRAY_MARKER`].
pub const RPC_NESTED_UINT8_ARRAY_BASE64_KEY: &str = "base64";

/// Fixed 13-byte header length of a `SocketProtocol` frame: `[type:1][id:4 BE][ack:4 BE][len:4 BE]`.
pub const HEADER_SIZE: usize = 13;

/// Maximum single frame payload accepted by [`FrameDecoder`] (100 MiB, matching the WS ceiling).
pub const MAX_FRAME_PAYLOAD_BYTES: usize = 100 * 1024 * 1024;

/// Maximum nesting depth allowed when decoding `DataType::Array` to prevent stack exhaustion.
pub const MAX_DESERIALIZE_DEPTH: usize = 128;

/// Error returned when encoding or decoding `@zcode/rpc` payloads or frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// Input buffer ended before the expected bytes could be read.
    UnexpectedEof,
    /// VQL integer exceeded the 5-byte 32-bit encoding bound.
    VqlOverflow,
    /// Negative length encountered where a non-negative byte or item length was required.
    NegativeLength(i32),
    /// Unknown `DataType` discriminant byte.
    InvalidDataType(u8),
    /// Unknown `ProtocolMessageType` discriminant byte.
    InvalidProtocolMessageType(u8),
    /// Unknown `RequestType` integer discriminant.
    InvalidRequestType(i32),
    /// Unknown `ResponseType` integer discriminant.
    InvalidResponseType(i32),
    /// String or JSON object payload was not valid UTF-8.
    InvalidUtf8(String),
    /// JSON serialization or deserialization failed.
    InvalidJson(String),
    /// Base64 decoding failed for a nested binary payload.
    InvalidBase64(String),
    /// Frame payload length exceeded [`MAX_FRAME_PAYLOAD_BYTES`].
    FrameTooLarge { len: usize, max: usize },
    /// Malformed RPC message header structure.
    InvalidHeader(String),
    /// Array nesting exceeded [`MAX_DESERIALIZE_DEPTH`].
    MaxDepthExceeded,
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected EOF while decoding RPC payload"),
            Self::VqlOverflow => write!(f, "VQL integer overflow (exceeded 5 bytes)"),
            Self::NegativeLength(len) => write!(f, "invalid negative length in RPC payload: {len}"),
            Self::InvalidDataType(tag) => write!(f, "unknown RPC DataType tag: {tag}"),
            Self::InvalidProtocolMessageType(t) => {
                write!(f, "unknown SocketProtocol message type: {t}")
            }
            Self::InvalidRequestType(t) => write!(f, "unknown RPC RequestType: {t}"),
            Self::InvalidResponseType(t) => write!(f, "unknown RPC ResponseType: {t}"),
            Self::InvalidUtf8(err) => write!(f, "invalid UTF-8 in RPC payload: {err}"),
            Self::InvalidJson(err) => write!(f, "invalid JSON in RPC Object payload: {err}"),
            Self::InvalidBase64(err) => write!(f, "invalid base64 in nested binary field: {err}"),
            Self::FrameTooLarge { len, max } => {
                write!(f, "protocol frame payload {len} exceeds maximum {max} bytes")
            }
            Self::InvalidHeader(msg) => write!(f, "invalid RPC envelope header: {msg}"),
            Self::MaxDepthExceeded => {
                write!(f, "RPC array nesting exceeded {MAX_DESERIALIZE_DEPTH}")
            }
        }
    }
}

impl std::error::Error for CodecError {}

// ============================================================================
// Layer 1: Binary Serialization (`DataType` + VQL)
// ============================================================================

/// The 7 binary value tags defined by `@zcode/rpc` serialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DataType {
    Undefined = 0,
    String = 1,
    Buffer = 2,
    VsBuffer = 3,
    Array = 4,
    Object = 5,
    Int = 6,
}

impl TryFrom<u8> for DataType {
    type Error = CodecError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Undefined),
            1 => Ok(Self::String),
            2 => Ok(Self::Buffer),
            3 => Ok(Self::VsBuffer),
            4 => Ok(Self::Array),
            5 => Ok(Self::Object),
            6 => Ok(Self::Int),
            other => Err(CodecError::InvalidDataType(other)),
        }
    }
}

/// Lossless representation of a `@zcode/rpc` serialized value.
#[derive(Debug, Clone, PartialEq)]
pub enum RpcValue {
    Undefined,
    String(String),
    Buffer(Vec<u8>),
    VsBuffer(Vec<u8>),
    Array(Vec<RpcValue>),
    /// JSON fallback (covers JSON objects, `null`, `bool`, floats, and integers outside `i32`).
    Object(Value),
    /// 32-bit signed integer encoded compactly via VQL.
    Int(i32),
}

impl RpcValue {
    /// Convert a `serde_json::Value` into the exact `RpcValue` tag that TypeScript
    /// `@zcode/rpc` `serialize()` produces for the equivalent JS runtime value.
    ///
    /// - JSON strings -> [`RpcValue::String`]
    /// - JSON arrays -> [`RpcValue::Array`] (recursively)
    /// - JSON integers fitting exact `i32` (matching JS `(n | 0) === n`) -> [`RpcValue::Int`]
    /// - Top-level/array-element objects carrying the nested Uint8Array marker -> [`RpcValue::Buffer`]
    /// - Everything else (`null`, `bool`, floats, `i64`/`u64` outside `i32`, JSON objects) -> [`RpcValue::Object`]
    pub fn from_json(value: Value) -> Self {
        match value {
            Value::String(s) => Self::String(s),
            Value::Array(items) => {
                Self::Array(items.into_iter().map(Self::from_json).collect())
            }
            Value::Number(ref n) => {
                if let Some(i) = n.as_i64() {
                    if let Ok(i32_val) = i32::try_from(i) {
                        return Self::Int(i32_val);
                    }
                } else if let Some(u) = n.as_u64() {
                    if let Ok(i32_val) = i32::try_from(u) {
                        return Self::Int(i32_val);
                    }
                }
                Self::Object(value)
            }
            Value::Object(_) if is_rpc_encoded_uint8_array(&value) => {
                match decode_nested_bytes(&value) {
                    Some(Ok(bytes)) => Self::Buffer(bytes),
                    _ => Self::Object(value),
                }
            }
            other => Self::Object(other),
        }
    }

    /// Convert this `RpcValue` into a `serde_json::Value` for uniform JSON dispatch.
    ///
    /// `Undefined` becomes `Value::Null`; `Buffer`/`VsBuffer` become nested-Uint8Array marker
    /// objects so binary payloads remain lossless inside JSON structures.
    pub fn into_json(self) -> Value {
        match self {
            Self::Undefined => Value::Null,
            Self::String(s) => Value::String(s),
            Self::Buffer(b) | Self::VsBuffer(b) => encode_nested_bytes(&b),
            Self::Array(items) => {
                Value::Array(items.into_iter().map(Self::into_json).collect())
            }
            Self::Object(v) => v,
            Self::Int(n) => Value::Number(n.into()),
        }
    }

    /// Borrow as string if this is [`RpcValue::String`].
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Extract a non-negative request/response identifier (either `Int` or JSON integer `Object`).
    pub fn as_u64_id(&self) -> Option<u64> {
        match self {
            Self::Int(n) if *n >= 0 => Some(*n as u64),
            Self::Object(Value::Number(n)) => n.as_u64(),
            _ => None,
        }
    }

    /// Build an `RpcValue` from a `u64` identifier using `Int` when it fits `i32`, else JSON `Object`.
    pub fn from_u64_id(id: u64) -> Self {
        match i32::try_from(id) {
            Ok(i) => Self::Int(i),
            Err(_) => Self::Object(Value::Number(id.into())),
        }
    }
}

/// Encode raw bytes into the `@zcode/rpc` nested-Uint8Array JSON marker object.
pub fn encode_nested_bytes(bytes: &[u8]) -> Value {
    let mut map = serde_json::Map::with_capacity(2);
    map.insert(RPC_NESTED_UINT8_ARRAY_MARKER.to_string(), Value::Bool(true));
    map.insert(
        RPC_NESTED_UINT8_ARRAY_BASE64_KEY.to_string(),
        Value::String(BASE64_STANDARD.encode(bytes)),
    );
    Value::Object(map)
}

/// Returns `true` iff `value` matches the exact 2-key `@zcode/rpc` nested-Uint8Array marker shape.
pub fn is_rpc_encoded_uint8_array(value: &Value) -> bool {
    let Some(map) = value.as_object() else {
        return false;
    };
    map.len() == 2
        && matches!(map.get(RPC_NESTED_UINT8_ARRAY_MARKER), Some(Value::Bool(true)))
        && matches!(
            map.get(RPC_NESTED_UINT8_ARRAY_BASE64_KEY),
            Some(Value::String(_))
        )
}

/// Decode a nested-Uint8Array JSON marker object back into raw bytes.
/// Returns `None` if `value` is not a nested-Uint8Array marker.
pub fn decode_nested_bytes(value: &Value) -> Option<Result<Vec<u8>, CodecError>> {
    if !is_rpc_encoded_uint8_array(value) {
        return None;
    }
    let b64 = value
        .as_object()
        .and_then(|m| m.get(RPC_NESTED_UINT8_ARRAY_BASE64_KEY))
        .and_then(Value::as_str)?;
    Some(
        BASE64_STANDARD
            .decode(b64)
            .map_err(|e| CodecError::InvalidBase64(e.to_string())),
    )
}

/// Write a 32-bit integer using the exact unsigned-7-bit-shift VQL algorithm from `@zcode/rpc`.
///
/// Examples:
/// - `0` -> `[0x00]`
/// - `127` -> `[0x7F]`
/// - `128` -> `[0x80, 0x01]`
/// - `-1` (`0xFFFF_FFFF`) -> `[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]`
pub fn write_int32_vql(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    if v == 0 {
        out.push(0);
        return;
    }
    while v != 0 {
        let mut byte = (v & 0x7F) as u8;
        v >>= 7;
        if v > 0 {
            byte |= 0x80;
        }
        out.push(byte);
    }
}

/// Write a non-negative `usize` length as a 32-bit VQL integer.
fn write_len_vql(out: &mut Vec<u8>, len: usize) -> Result<(), CodecError> {
    let len_u32 = u32::try_from(len).map_err(|_| CodecError::FrameTooLarge {
        len,
        max: MAX_FRAME_PAYLOAD_BYTES,
    })?;
    write_int32_vql(out, len_u32 as i32);
    Ok(())
}

/// Read a 32-bit VQL integer from `slice`, advancing `cursor`.
pub fn read_int_vql(slice: &[u8], cursor: &mut usize) -> Result<i32, CodecError> {
    let mut value: u32 = 0;
    let mut shift: u32 = 0;
    for _ in 0..5 {
        let byte = read_u8(slice, cursor)?;
        value |= u32::from(byte & 0x7F).wrapping_shl(shift);
        if (byte & 0x80) == 0 {
            return Ok(value as i32);
        }
        shift += 7;
    }
    Err(CodecError::VqlOverflow)
}

fn read_len_vql(slice: &[u8], cursor: &mut usize) -> Result<usize, CodecError> {
    let raw = read_int_vql(slice, cursor)?;
    if raw < 0 {
        return Err(CodecError::NegativeLength(raw));
    }
    let len = raw as usize;
    if len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(CodecError::FrameTooLarge {
            len,
            max: MAX_FRAME_PAYLOAD_BYTES,
        });
    }
    Ok(len)
}

fn read_u8(slice: &[u8], cursor: &mut usize) -> Result<u8, CodecError> {
    let byte = *slice.get(*cursor).ok_or(CodecError::UnexpectedEof)?;
    *cursor += 1;
    Ok(byte)
}

fn read_bytes<'a>(slice: &'a [u8], cursor: &mut usize, len: usize) -> Result<&'a [u8], CodecError> {
    let end = cursor.checked_add(len).ok_or(CodecError::UnexpectedEof)?;
    let chunk = slice.get(*cursor..end).ok_or(CodecError::UnexpectedEof)?;
    *cursor = end;
    Ok(chunk)
}

/// Serialize a single [`RpcValue`] into `out`.
pub fn serialize(out: &mut Vec<u8>, value: &RpcValue) -> Result<(), CodecError> {
    match value {
        RpcValue::Undefined => {
            out.push(DataType::Undefined as u8);
        }
        RpcValue::String(s) => {
            let bytes = s.as_bytes();
            out.push(DataType::String as u8);
            write_len_vql(out, bytes.len())?;
            out.extend_from_slice(bytes);
        }
        RpcValue::Buffer(bytes) => {
            out.push(DataType::Buffer as u8);
            write_len_vql(out, bytes.len())?;
            out.extend_from_slice(bytes);
        }
        RpcValue::VsBuffer(bytes) => {
            out.push(DataType::VsBuffer as u8);
            write_len_vql(out, bytes.len())?;
            out.extend_from_slice(bytes);
        }
        RpcValue::Array(items) => {
            out.push(DataType::Array as u8);
            write_len_vql(out, items.len())?;
            for item in items {
                serialize(out, item)?;
            }
        }
        RpcValue::Object(json_val) => {
            let json_bytes = serde_json::to_vec(json_val)
                .map_err(|e| CodecError::InvalidJson(e.to_string()))?;
            out.push(DataType::Object as u8);
            write_len_vql(out, json_bytes.len())?;
            out.extend_from_slice(&json_bytes);
        }
        RpcValue::Int(n) => {
            out.push(DataType::Int as u8);
            write_int32_vql(out, *n);
        }
    }
    Ok(())
}

/// Serialize a single [`RpcValue`] into a fresh `Vec<u8>`.
pub fn serialize_to_vec(value: &RpcValue) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    serialize(&mut out, value)?;
    Ok(out)
}

/// Deserialize a single [`RpcValue`] from `slice` starting at `*cursor`.
pub fn deserialize(slice: &[u8], cursor: &mut usize) -> Result<RpcValue, CodecError> {
    deserialize_inner(slice, cursor, 0)
}

/// Deserialize a single [`RpcValue`] starting from byte offset 0.
pub fn deserialize_from_slice(slice: &[u8]) -> Result<RpcValue, CodecError> {
    let mut cursor = 0;
    deserialize(slice, &mut cursor)
}

fn deserialize_inner(
    slice: &[u8],
    cursor: &mut usize,
    depth: usize,
) -> Result<RpcValue, CodecError> {
    if depth > MAX_DESERIALIZE_DEPTH {
        return Err(CodecError::MaxDepthExceeded);
    }
    let tag = DataType::try_from(read_u8(slice, cursor)?)?;
    match tag {
        DataType::Undefined => Ok(RpcValue::Undefined),
        DataType::String => {
            let len = read_len_vql(slice, cursor)?;
            let raw = read_bytes(slice, cursor, len)?;
            let text = std::str::from_utf8(raw)
                .map_err(|e| CodecError::InvalidUtf8(e.to_string()))?
                .to_owned();
            Ok(RpcValue::String(text))
        }
        DataType::Buffer => {
            let len = read_len_vql(slice, cursor)?;
            let raw = read_bytes(slice, cursor, len)?;
            Ok(RpcValue::Buffer(raw.to_vec()))
        }
        DataType::VsBuffer => {
            let len = read_len_vql(slice, cursor)?;
            let raw = read_bytes(slice, cursor, len)?;
            Ok(RpcValue::VsBuffer(raw.to_vec()))
        }
        DataType::Array => {
            let len = read_len_vql(slice, cursor)?;
            // Prevent pre-allocating absurd capacities from malformed lengths before EOF.
            let remaining = slice.len().saturating_sub(*cursor);
            if len > remaining {
                return Err(CodecError::UnexpectedEof);
            }
            let mut items = Vec::with_capacity(len);
            for _ in 0..len {
                items.push(deserialize_inner(slice, cursor, depth + 1)?);
            }
            Ok(RpcValue::Array(items))
        }
        DataType::Object => {
            let len = read_len_vql(slice, cursor)?;
            let raw = read_bytes(slice, cursor, len)?;
            let val: Value = serde_json::from_slice(raw)
                .map_err(|e| CodecError::InvalidJson(e.to_string()))?;
            Ok(RpcValue::Object(val))
        }
        DataType::Int => {
            let n = read_int_vql(slice, cursor)?;
            Ok(RpcValue::Int(n))
        }
    }
}

// ============================================================================
// Layer 2: 13-byte `SocketProtocol` Framing
// ============================================================================

/// Frame type discriminants matching `@zcode/rpc` `ProtocolMessageType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ProtocolMessageType {
    None = 0,
    Regular = 1,
    Control = 2,
    Ack = 3,
    Disconnect = 5,
    ReplayRequest = 6,
    Pause = 7,
    Resume = 8,
    KeepAlive = 9,
}

impl TryFrom<u8> for ProtocolMessageType {
    type Error = CodecError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Regular),
            2 => Ok(Self::Control),
            3 => Ok(Self::Ack),
            5 => Ok(Self::Disconnect),
            6 => Ok(Self::ReplayRequest),
            7 => Ok(Self::Pause),
            8 => Ok(Self::Resume),
            9 => Ok(Self::KeepAlive),
            other => Err(CodecError::InvalidProtocolMessageType(other)),
        }
    }
}

/// A framed `SocketProtocol` / `PersistentProtocol` wire message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolMessage {
    pub msg_type: ProtocolMessageType,
    pub id: u32,
    pub ack: u32,
    pub data: Bytes,
}

impl ProtocolMessage {
    /// Construct a new protocol frame.
    pub fn new(msg_type: ProtocolMessageType, id: u32, ack: u32, data: impl Into<Bytes>) -> Self {
        Self {
            msg_type,
            id,
            ack,
            data: data.into(),
        }
    }

    /// Construct a `Regular` data frame carrying an RPC payload.
    pub fn regular(id: u32, ack: u32, data: impl Into<Bytes>) -> Self {
        Self::new(ProtocolMessageType::Regular, id, ack, data)
    }

    /// Construct an `Ack` control frame.
    pub fn ack_frame(ack: u32) -> Self {
        Self::new(ProtocolMessageType::Ack, 0, ack, Bytes::new())
    }

    /// Construct a `KeepAlive` heartbeat frame.
    pub fn keep_alive(ack: u32) -> Self {
        Self::new(ProtocolMessageType::KeepAlive, 0, ack, Bytes::new())
    }

    /// Construct a `Disconnect` control frame.
    pub fn disconnect(ack: u32) -> Self {
        Self::new(ProtocolMessageType::Disconnect, 0, ack, Bytes::new())
    }

    /// Total encoded frame size in bytes (`13 + data.len()`).
    pub fn byte_length(&self) -> usize {
        HEADER_SIZE + self.data.len()
    }

    /// Encode this frame into a contiguous 13-byte header + payload buffer.
    pub fn encode(&self) -> Result<Bytes, CodecError> {
        let len_u32 = u32::try_from(self.data.len()).map_err(|_| CodecError::FrameTooLarge {
            len: self.data.len(),
            max: MAX_FRAME_PAYLOAD_BYTES,
        })?;
        let mut buf = BytesMut::with_capacity(HEADER_SIZE + self.data.len());
        buf.put_u8(self.msg_type as u8);
        buf.put_u32(self.id);
        buf.put_u32(self.ack);
        buf.put_u32(len_u32);
        buf.extend_from_slice(&self.data);
        Ok(buf.freeze())
    }

    /// Decode a single complete frame from an exact byte slice.
    pub fn decode_exact(raw: &[u8]) -> Result<Self, CodecError> {
        let mut decoder = FrameDecoder::new();
        decoder.accept_chunk(raw);
        let msg = decoder
            .next_frame()?
            .ok_or(CodecError::UnexpectedEof)?;
        if decoder.buffered_len() != 0 {
            return Err(CodecError::InvalidHeader(format!(
                "trailing {} bytes after frame",
                decoder.buffered_len()
            )));
        }
        Ok(msg)
    }
}

/// Streaming reassembly decoder equivalent to `@zcode/rpc`'s `ChunkStream` + `SocketProtocol`.
///
/// Peeks the 13-byte header without consuming bytes until the entire frame payload has arrived,
/// handling both fragmented chunks and coalesced multi-frame packets cleanly.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buf: BytesMut,
    max_payload_bytes: usize,
}

impl FrameDecoder {
    /// Create a decoder with [`MAX_FRAME_PAYLOAD_BYTES`] limit.
    pub fn new() -> Self {
        Self {
            buf: BytesMut::new(),
            max_payload_bytes: MAX_FRAME_PAYLOAD_BYTES,
        }
    }

    /// Create a decoder with a custom maximum payload byte limit.
    pub fn with_max_payload_bytes(max_payload_bytes: usize) -> Self {
        Self {
            buf: BytesMut::new(),
            max_payload_bytes,
        }
    }

    /// Append incoming bytes from a WebSocket or stream chunk.
    pub fn accept_chunk(&mut self, chunk: &[u8]) {
        self.buf.extend_from_slice(chunk);
    }

    /// Number of currently buffered unread bytes.
    pub fn buffered_len(&self) -> usize {
        self.buf.len()
    }

    /// Attempt to decode the next complete [`ProtocolMessage`], returning `Ok(None)` if
    /// more bytes are required.
    pub fn next_frame(&mut self) -> Result<Option<ProtocolMessage>, CodecError> {
        if self.buf.len() < HEADER_SIZE {
            return Ok(None);
        }

        let msg_type = ProtocolMessageType::try_from(self.buf[0])?;
        let id = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]);
        let ack = u32::from_be_bytes([self.buf[5], self.buf[6], self.buf[7], self.buf[8]]);
        let payload_len =
            u32::from_be_bytes([self.buf[9], self.buf[10], self.buf[11], self.buf[12]]) as usize;

        if payload_len > self.max_payload_bytes {
            return Err(CodecError::FrameTooLarge {
                len: payload_len,
                max: self.max_payload_bytes,
            });
        }

        let total_len = HEADER_SIZE
            .checked_add(payload_len)
            .ok_or(CodecError::FrameTooLarge {
                len: payload_len,
                max: self.max_payload_bytes,
            })?;
        if self.buf.len() < total_len {
            return Ok(None);
        }

        self.buf.advance(HEADER_SIZE);
        let data = if payload_len == 0 {
            Bytes::new()
        } else {
            self.buf.split_to(payload_len).freeze()
        };

        Ok(Some(ProtocolMessage {
            msg_type,
            id,
            ack,
            data,
        }))
    }
}

// ============================================================================
// Layer 3: Channel RPC Envelopes (`RequestType` 100..103 / `ResponseType` 200..205)
// ============================================================================

/// RPC request message types matching `@zcode/rpc` `RequestType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestType {
    Promise = 100,
    PromiseCancel = 101,
    EventListen = 102,
    EventDispose = 103,
}

impl TryFrom<i32> for RequestType {
    type Error = CodecError;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            100 => Ok(Self::Promise),
            101 => Ok(Self::PromiseCancel),
            102 => Ok(Self::EventListen),
            103 => Ok(Self::EventDispose),
            other => Err(CodecError::InvalidRequestType(other)),
        }
    }
}

/// RPC response message types matching `@zcode/rpc` `ResponseType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ResponseType {
    Initialize = 200,
    PromiseSuccess = 201,
    PromiseError = 202,
    PromiseErrorObj = 203,
    EventFire = 204,
    EventError = 205,
}

impl TryFrom<i32> for ResponseType {
    type Error = CodecError;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            200 => Ok(Self::Initialize),
            201 => Ok(Self::PromiseSuccess),
            202 => Ok(Self::PromiseError),
            203 => Ok(Self::PromiseErrorObj),
            204 => Ok(Self::EventFire),
            205 => Ok(Self::EventError),
            other => Err(CodecError::InvalidResponseType(other)),
        }
    }
}

/// Structured error payload serialized inside `ResponseType::PromiseError` (202).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcErrorPayload {
    pub message: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retryable: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<Value>,
}

/// Structured error payload serialized inside `ResponseType::EventError` (205).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcEventErrorPayload {
    pub name: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<Vec<String>>,
}

/// Decoded incoming request sent by `ChannelClient` over a `Regular` frame.
#[derive(Debug, Clone, PartialEq)]
pub enum RpcRequest {
    Promise {
        id: u64,
        channel_name: String,
        name: String,
        arg: RpcValue,
    },
    PromiseCancel {
        id: u64,
    },
    EventListen {
        id: u64,
        channel_name: String,
        name: String,
        arg: RpcValue,
    },
    EventDispose {
        id: u64,
    },
}

/// Outgoing response sent by `ChannelServer` over a `Regular` frame.
#[derive(Debug, Clone, PartialEq)]
pub enum RpcResponse {
    Initialize,
    PromiseSuccess { id: u64, data: RpcValue },
    PromiseError { id: u64, error: Box<RpcErrorPayload> },
    PromiseErrorObj { id: u64, data: RpcValue },
    EventFire { id: u64, data: RpcValue },
    EventError { id: u64, error: RpcEventErrorPayload },
}

/// Encode an [`RpcRequest`] into the two-part `[header][body]` `@zcode/rpc` payload.
pub fn encode_rpc_request(request: &RpcRequest) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    match request {
        RpcRequest::Promise {
            id,
            channel_name,
            name,
            arg,
        } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(RequestType::Promise as i32),
                RpcValue::from_u64_id(*id),
                RpcValue::String(channel_name.clone()),
                RpcValue::String(name.clone()),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, arg)?;
        }
        RpcRequest::PromiseCancel { id } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(RequestType::PromiseCancel as i32),
                RpcValue::from_u64_id(*id),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, &RpcValue::Undefined)?;
        }
        RpcRequest::EventListen {
            id,
            channel_name,
            name,
            arg,
        } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(RequestType::EventListen as i32),
                RpcValue::from_u64_id(*id),
                RpcValue::String(channel_name.clone()),
                RpcValue::String(name.clone()),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, arg)?;
        }
        RpcRequest::EventDispose { id } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(RequestType::EventDispose as i32),
                RpcValue::from_u64_id(*id),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, &RpcValue::Undefined)?;
        }
    }
    Ok(out)
}

/// Decode an incoming [`RpcRequest`] from a `Regular` frame body.
///
/// Returns `Ok(None)` if the message header carries a `ResponseType` (200..205) from a reverse
/// direction channel on a bidirectional socket, matching `ChannelServer.onRawMessage`.
pub fn decode_rpc_request(payload: &[u8]) -> Result<Option<RpcRequest>, CodecError> {
    let mut cursor = 0;
    let header = deserialize(payload, &mut cursor)?;
    let RpcValue::Array(items) = header else {
        return Err(CodecError::InvalidHeader(
            "expected RPC header array".to_string(),
        ));
    };
    let Some(RpcValue::Int(raw_type)) = items.first() else {
        return Err(CodecError::InvalidHeader(
            "missing integer message type in header[0]".to_string(),
        ));
    };

    if ResponseType::try_from(*raw_type).is_ok() {
        return Ok(None);
    }

    let req_type = RequestType::try_from(*raw_type)?;
    let id = items
        .get(1)
        .and_then(RpcValue::as_u64_id)
        .ok_or_else(|| CodecError::InvalidHeader("missing request id in header[1]".to_string()))?;

    match req_type {
        RequestType::Promise => {
            let channel_name = items
                .get(2)
                .and_then(RpcValue::as_str)
                .ok_or_else(|| {
                    CodecError::InvalidHeader("missing channelName in header[2]".to_string())
                })?
                .to_owned();
            let name = items
                .get(3)
                .and_then(RpcValue::as_str)
                .ok_or_else(|| {
                    CodecError::InvalidHeader("missing method name in header[3]".to_string())
                })?
                .to_owned();
            let arg = if cursor < payload.len() {
                deserialize(payload, &mut cursor)?
            } else {
                RpcValue::Undefined
            };
            Ok(Some(RpcRequest::Promise {
                id,
                channel_name,
                name,
                arg,
            }))
        }
        RequestType::EventListen => {
            let channel_name = items
                .get(2)
                .and_then(RpcValue::as_str)
                .ok_or_else(|| {
                    CodecError::InvalidHeader("missing channelName in header[2]".to_string())
                })?
                .to_owned();
            let name = items
                .get(3)
                .and_then(RpcValue::as_str)
                .ok_or_else(|| {
                    CodecError::InvalidHeader("missing event name in header[3]".to_string())
                })?
                .to_owned();
            let arg = if cursor < payload.len() {
                deserialize(payload, &mut cursor)?
            } else {
                RpcValue::Undefined
            };
            Ok(Some(RpcRequest::EventListen {
                id,
                channel_name,
                name,
                arg,
            }))
        }
        RequestType::PromiseCancel => Ok(Some(RpcRequest::PromiseCancel { id })),
        RequestType::EventDispose => Ok(Some(RpcRequest::EventDispose { id })),
    }
}

/// Encode an [`RpcResponse`] into the two-part `[header][body]` `@zcode/rpc` payload.
pub fn encode_rpc_response(response: &RpcResponse) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    match response {
        RpcResponse::Initialize => {
            let header = RpcValue::Array(vec![RpcValue::Int(ResponseType::Initialize as i32)]);
            serialize(&mut out, &header)?;
            serialize(&mut out, &RpcValue::Undefined)?;
        }
        RpcResponse::PromiseSuccess { id, data } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(ResponseType::PromiseSuccess as i32),
                RpcValue::from_u64_id(*id),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, data)?;
        }
        RpcResponse::PromiseError { id, error } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(ResponseType::PromiseError as i32),
                RpcValue::from_u64_id(*id),
            ]);
            let body = RpcValue::Object(
                serde_json::to_value(error)
                    .map_err(|e| CodecError::InvalidJson(e.to_string()))?,
            );
            serialize(&mut out, &header)?;
            serialize(&mut out, &body)?;
        }
        RpcResponse::PromiseErrorObj { id, data } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(ResponseType::PromiseErrorObj as i32),
                RpcValue::from_u64_id(*id),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, data)?;
        }
        RpcResponse::EventFire { id, data } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(ResponseType::EventFire as i32),
                RpcValue::from_u64_id(*id),
            ]);
            serialize(&mut out, &header)?;
            serialize(&mut out, data)?;
        }
        RpcResponse::EventError { id, error } => {
            let header = RpcValue::Array(vec![
                RpcValue::Int(ResponseType::EventError as i32),
                RpcValue::from_u64_id(*id),
            ]);
            let body = RpcValue::Object(
                serde_json::to_value(error)
                    .map_err(|e| CodecError::InvalidJson(e.to_string()))?,
            );
            serialize(&mut out, &header)?;
            serialize(&mut out, &body)?;
        }
    }
    Ok(out)
}

/// Decode an [`RpcResponse`] from a `Regular` frame body (used by tests and loopback clients).
pub fn decode_rpc_response(payload: &[u8]) -> Result<Option<RpcResponse>, CodecError> {
    let mut cursor = 0;
    let header = deserialize(payload, &mut cursor)?;
    let RpcValue::Array(items) = header else {
        return Err(CodecError::InvalidHeader(
            "expected RPC response header array".to_string(),
        ));
    };
    let Some(RpcValue::Int(raw_type)) = items.first() else {
        return Err(CodecError::InvalidHeader(
            "missing integer response type in header[0]".to_string(),
        ));
    };

    if RequestType::try_from(*raw_type).is_ok() {
        return Ok(None);
    }

    let resp_type = ResponseType::try_from(*raw_type)?;
    if resp_type == ResponseType::Initialize {
        return Ok(Some(RpcResponse::Initialize));
    }

    let id = items
        .get(1)
        .and_then(RpcValue::as_u64_id)
        .ok_or_else(|| CodecError::InvalidHeader("missing response id in header[1]".to_string()))?;

    let body = if cursor < payload.len() {
        deserialize(payload, &mut cursor)?
    } else {
        RpcValue::Undefined
    };

    match resp_type {
        ResponseType::Initialize => Ok(Some(RpcResponse::Initialize)),
        ResponseType::PromiseSuccess => Ok(Some(RpcResponse::PromiseSuccess { id, data: body })),
        ResponseType::PromiseError => {
            let error: RpcErrorPayload = serde_json::from_value(body.into_json())
                .map_err(|e| CodecError::InvalidJson(e.to_string()))?;
            Ok(Some(RpcResponse::PromiseError {
                id,
                error: Box::new(error),
            }))
        }
        ResponseType::PromiseErrorObj => Ok(Some(RpcResponse::PromiseErrorObj { id, data: body })),
        ResponseType::EventFire => Ok(Some(RpcResponse::EventFire { id, data: body })),
        ResponseType::EventError => {
            let error: RpcEventErrorPayload = serde_json::from_value(body.into_json())
                .map_err(|e| CodecError::InvalidJson(e.to_string()))?;
            Ok(Some(RpcResponse::EventError { id, error }))
        }
    }
}

// ============================================================================
// Layer 5: ProxyChannel Naming & Argument Conventions
// ============================================================================

/// Returns `true` if `name` follows the `ProxyChannel` event naming rule (`on` + ASCII uppercase).
pub fn is_event_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 3 && bytes[0] == b'o' && bytes[1] == b'n' && bytes[2].is_ascii_uppercase()
}

/// Returns `true` if `name` follows the `ProxyChannel` dynamic event rule (`onDynamic` + uppercase).
pub fn is_dynamic_event_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 10 && name.starts_with("onDynamic") && bytes[9].is_ascii_uppercase()
}

/// Exact error message emitted by `ProxyChannel` when a remote method is not implemented.
pub fn proxy_method_not_found_message(command: &str) -> String {
    format!("Method not found: {command}")
}

/// Normalize the `arg` payload of a `RequestType::Promise` message into positional call arguments.
///
/// `ProxyChannel.toService` always sends an array of positional arguments (`[arg0, arg1, ...]`);
/// raw `IChannel.call` callers may send `Undefined` (0 args) or a single value (1 arg).
pub fn normalize_call_args(arg: RpcValue) -> Vec<RpcValue> {
    match arg {
        RpcValue::Undefined => Vec::new(),
        RpcValue::Array(items) => items,
        single => vec![single],
    }
}
