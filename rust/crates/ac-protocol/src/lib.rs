use bytes::{BufMut, BytesMut};
use prost::Message;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/androidcode.v1.rs"));
}

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub const LENGTH_PREFIX_BYTES: usize = 4;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("frame length {size} exceeds maximum {max}")]
    FrameTooLarge { size: usize, max: usize },
    #[error("connection closed cleanly at frame boundary")]
    Eof,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("protobuf decode error: {0}")]
    Decode(#[from] prost::DecodeError),
    #[error("protobuf encode error: {0}")]
    Encode(#[from] prost::EncodeError),
    #[error("incompatible protocol version: client={client}, server={server}")]
    IncompatibleVersion { client: u32, server: u32 },
}

pub fn encode_frame<M: Message>(msg: &M) -> Result<Vec<u8>, ProtocolError> {
    let len = msg.encoded_len();
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            size: len,
            max: MAX_FRAME_BYTES,
        });
    }
    let mut buf = BytesMut::with_capacity(LENGTH_PREFIX_BYTES + len);
    buf.put_u32(len as u32);
    msg.encode(&mut buf)?;
    Ok(buf.to_vec())
}

pub async fn write_frame<W, M>(writer: &mut W, msg: &M) -> Result<(), ProtocolError>
where
    W: AsyncWrite + Unpin,
    M: Message,
{
    let frame = encode_frame(msg)?;
    writer.write_all(&frame).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame<R, M>(reader: &mut R) -> Result<M, ProtocolError>
where
    R: AsyncRead + Unpin,
    M: Message + Default,
{
    let mut len_buf = [0u8; LENGTH_PREFIX_BYTES];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(ProtocolError::Eof),
        Err(e) => return Err(ProtocolError::Io(e)),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            size: len,
            max: MAX_FRAME_BYTES,
        });
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    let decoded = M::decode(payload.as_slice())?;
    Ok(decoded)
}

pub fn validate_handshake(client_version: u32) -> Result<(), ProtocolError> {
    if client_version != PROTOCOL_VERSION {
        return Err(ProtocolError::IncompatibleVersion {
            client: client_version,
            server: PROTOCOL_VERSION,
        });
    }
    Ok(())
}
