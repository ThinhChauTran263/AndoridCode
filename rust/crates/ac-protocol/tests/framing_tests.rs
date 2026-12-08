use ac_protocol::v1::{
    client_envelope, server_envelope, ClientEnvelope, HelloAck, HelloRequest, ServerEnvelope,
};
use ac_protocol::{encode_frame, read_frame, validate_handshake, write_frame, MAX_FRAME_BYTES, PROTOCOL_VERSION, ProtocolError};
use tokio::io::duplex;

#[tokio::test]
async fn roundtrip_hello_handshake_over_stream() {
    let (mut client_stream, mut server_stream) = duplex(4096);

    let req = ClientEnvelope {
        request_id: 42,
        payload: Some(client_envelope::Payload::Hello(HelloRequest {
            protocol_version: PROTOCOL_VERSION,
            client_build: "0.1.0-test".to_string(),
        })),
    };

    write_frame(&mut client_stream, &req)
        .await
        .expect("write client hello");

    let received: ClientEnvelope = read_frame(&mut server_stream)
        .await
        .expect("read client hello");
    assert_eq!(received.request_id, 42);

    match received.payload {
        Some(client_envelope::Payload::Hello(h)) => {
            validate_handshake(h.protocol_version).expect("valid version");
            assert_eq!(h.client_build, "0.1.0-test");
        }
        other => panic!("unexpected payload: {other:?}"),
    }

    let ack = ServerEnvelope {
        request_id: 42,
        payload: Some(server_envelope::Payload::HelloAck(HelloAck {
            protocol_version: PROTOCOL_VERSION,
            core_pid: 1234,
            core_version: "0.1.0".to_string(),
            active_sessions: vec![],
        })),
    };
    write_frame(&mut server_stream, &ack)
        .await
        .expect("write ack");

    let got_ack: ServerEnvelope = read_frame(&mut client_stream).await.expect("read ack");
    assert_eq!(got_ack.request_id, 42);
}

#[tokio::test]
async fn rejects_oversized_frame_header() {
    let (mut writer, mut reader) = duplex(64);
    let oversized = (MAX_FRAME_BYTES as u32) + 1;
    tokio::io::AsyncWriteExt::write_all(&mut writer, &oversized.to_be_bytes())
        .await
        .expect("write oversized header");

    let err = read_frame::<_, ClientEnvelope>(&mut reader)
        .await
        .expect_err("must reject oversized frame");
    assert!(matches!(err, ProtocolError::FrameTooLarge { .. }));
}

#[test]
fn rejects_incompatible_protocol_version() {
    let err = validate_handshake(PROTOCOL_VERSION + 99).expect_err("must reject bad version");
    assert!(matches!(err, ProtocolError::IncompatibleVersion { .. }));
}

#[test]
fn encode_frame_prefixes_big_endian_length() {
    let req = ClientEnvelope {
        request_id: 7,
        payload: None,
    };
    let bytes = encode_frame(&req).expect("encode");
    let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    assert_eq!(len, bytes.len() - 4);
}
