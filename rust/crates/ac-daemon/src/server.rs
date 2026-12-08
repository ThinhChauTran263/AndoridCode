//! Length-prefixed Protobuf IPC server over `UnixListener` (`0700`/`0600` + `SO_PEERCRED` +
//! `SCM_RIGHTS` FD handoff on `PtyAttach`) and cross-platform loopback `TcpListener` (`serve_tcp`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ac_protocol::v1::{
    client_envelope, server_envelope, ClientEnvelope, ServerEnvelope, SessionEvent,
};
use ac_protocol::{read_frame, write_frame, ProtocolError};
use prost::Message;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::handlers::{ack_envelope, error_envelope};
use crate::CoreDaemon;

impl CoreDaemon {
    /// Serves Protobuf IPC connections on a TCP loopback listener (host tests & `androidcode-cored --tcp`).
    pub async fn serve_tcp(
        self: Arc<Self>,
        listener: TcpListener,
        shutdown: CancellationToken,
    ) -> anyhow::Result<()> {
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                res = listener.accept() => {
                    let (stream, _peer) = match res {
                        Ok(pair) => pair,
                        Err(err) => {
                            tracing::warn!("Transient TCP accept error: {err}");
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            continue;
                        }
                    };
                    let daemon = Arc::clone(&self);
                    let conn_cancel = shutdown.child_token();
                    tokio::spawn(async move {
                        let (reader, writer) = stream.into_split();
                        let _ = daemon.serve_stream(reader, writer, None, conn_cancel).await;
                    });
                }
            }
        }
        Ok(())
    }

    /// Serves Protobuf IPC connections on a hardened Unix domain socket (`0700` parent dir,
    /// `0600` socket file, `SO_PEERCRED` UID check, and `SCM_RIGHTS` FD handoff on `PtyAttach`).
    #[cfg(unix)]
    pub async fn serve_unix(
        self: Arc<Self>,
        socket_path: &std::path::Path,
        shutdown: CancellationToken,
    ) -> anyhow::Result<()> {
        use std::os::unix::io::AsRawFd;

        use crate::security::unix_sec::{bind_secure_unix_listener, verify_peer_uid};

        let listener = bind_secure_unix_listener(socket_path)?;

        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                res = listener.accept() => {
                    let (stream, _addr) = match res {
                        Ok(pair) => pair,
                        Err(err) => {
                            tracing::warn!("Transient Unix accept error: {err}");
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            continue;
                        }
                    };
                    if let Err(err) = verify_peer_uid(&stream) {
                        tracing::warn!("Rejected Unix IPC peer: {err}");
                        drop(stream);
                        continue;
                    }
                    let raw_fd = stream.as_raw_fd();
                    let daemon = Arc::clone(&self);
                    let conn_cancel = shutdown.child_token();
                    tokio::spawn(async move {
                        let (reader, writer) = stream.into_split();
                        let _ = daemon
                            .serve_stream(reader, writer, Some(raw_fd), conn_cancel)
                            .await;
                    });
                }
            }
        }

        let _ = std::fs::remove_file(socket_path);
        Ok(())
    }

    async fn serve_stream<R, W>(
        self: Arc<Self>,
        mut reader: R,
        mut writer: W,
        unix_raw_fd: Option<i32>,
        cancel: CancellationToken,
    ) -> Result<(), ProtocolError>
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        // Enforce mandatory Hello handshake as the very first frame on every connection
        let first = tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            res = read_frame::<_, ClientEnvelope>(&mut reader) => res?,
        };
        let first_id = first.request_id;
        let hello_req = match first.payload {
            Some(client_envelope::Payload::Hello(h)) => h,
            _ => {
                let err = error_envelope(
                    first_id,
                    "HANDSHAKE_REQUIRED",
                    "first frame must be HelloRequest",
                    false,
                );
                let _ = write_frame(&mut writer, &err).await;
                return Ok(());
            }
        };

        let (hello_resp, ok) = self.handle_hello(first_id, hello_req).await;
        write_frame(&mut writer, &hello_resp).await?;
        if !ok {
            return Ok(());
        }

        // Single writer channel so RPC replies, subscribed SessionEvents, and SystemHealthEvents
        // never interleave partial frames on the wire!
        enum OutgoingFrame {
            Envelope(ServerEnvelope),
            #[cfg(unix)]
            EnvelopeWithScmFd {
                envelope: ServerEnvelope,
                fd_to_send: libc::c_int,
                socket_fd: libc::c_int,
            },
        }

        let (out_tx, mut out_rx) = mpsc::channel::<OutgoingFrame>(256);
        let write_cancel = cancel.child_token();
        let writer_task = tokio::spawn(async move {
            while let Some(item) = out_rx.recv().await {
                match item {
                    OutgoingFrame::Envelope(env) => {
                        if write_frame(&mut writer, &env).await.is_err() {
                            break;
                        }
                    }
                    #[cfg(unix)]
                    OutgoingFrame::EnvelopeWithScmFd {
                        envelope,
                        fd_to_send,
                        socket_fd,
                    } => {
                        if write_frame(&mut writer, &envelope).await.is_err() {
                            unsafe {
                                libc::close(fd_to_send);
                            }
                            break;
                        }
                        let _ = ac_pty::send_fd_scm_rights(socket_fd, fd_to_send);
                        unsafe {
                            libc::close(fd_to_send);
                        }
                    }
                }
            }
            write_cancel.cancel();
        });

        // Forward broadcast SystemHealthEvents and daemon-wide unsolicited ServerEnvelopes
        // (DevServerPortsUpdated, PreviewScreenshotRequest, PackInstallProgress) to this client.
        let mut health_rx = self.resource_guard.subscribe();
        let mut broadcast_rx = self.broadcast_tx.subscribe();
        let health_tx = out_tx.clone();
        let health_cancel = cancel.child_token();
        let health_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = health_cancel.cancelled() => break,
                    ev = health_rx.recv() => {
                        match ev {
                            Ok(h) => {
                                let env = ServerEnvelope {
                                    request_id: 0,
                                    payload: Some(server_envelope::Payload::SystemHealth(h)),
                                };
                                if health_tx.send(OutgoingFrame::Envelope(env)).await.is_err() {
                                    break;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(_) => break,
                        }
                    }
                    bcast = broadcast_rx.recv() => {
                        match bcast {
                            Ok(env) => {
                                if health_tx.send(OutgoingFrame::Envelope(env)).await.is_err() {
                                    break;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(_) => break,
                        }
                    }
                }
            }
        });

        // Track background session-event forwarding tasks keyed by session_id so re-subscribing
        // replaces the prior forwarder instead of delivering duplicate SessionEvents.
        let mut sub_handles: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
        let mut read_result: Result<(), ProtocolError> = Ok(());

        loop {
            let env = tokio::select! {
                _ = cancel.cancelled() => break,
                res = read_frame::<_, ClientEnvelope>(&mut reader) => {
                    match res {
                        Ok(m) => m,
                        Err(ProtocolError::Eof) => break,
                        Err(e) => {
                            read_result = Err(e);
                            break;
                        }
                    }
                }
            };

            let req_id = env.request_id;
            match env.payload {
                Some(client_envelope::Payload::Subscribe(sub_req)) => {
                    let exists = self
                        .storage
                        .get_session(&sub_req.session_id)
                        .ok()
                        .flatten()
                        .is_some();
                    if !exists {
                        let _ = out_tx
                            .send(OutgoingFrame::Envelope(error_envelope(
                                req_id,
                                "NOT_FOUND",
                                format!("session '{}' not found", sub_req.session_id),
                                false,
                            )))
                            .await;
                        continue;
                    }

                    // Abort any prior subscription for the same session on this connection.
                    if let Some(prev) = sub_handles.remove(&sub_req.session_id) {
                        prev.abort();
                    }

                    // Subscribe to daemon-wide persistent SessionEvent bus BEFORE replaying SQLite
                    // so zero events are missed AND subscriptions survive SessionActor evictions
                    // when provider settings are updated!
                    let mut live_rx = self.session_events_tx.subscribe();
                    let replayed = self
                        .storage
                        .replay_events(&sub_req.session_id, sub_req.after_seq_id)
                        .unwrap_or_default();

                    let _ = out_tx
                        .send(OutgoingFrame::Envelope(ack_envelope(
                            req_id,
                            true,
                            format!("subscribed:{}:replayed={}", sub_req.session_id, replayed.len()),
                        )))
                        .await;

                    let mut last_seq = sub_req.after_seq_id;
                    for row in replayed {
                        if let Ok(mut sev) = SessionEvent::decode(row.payload_proto.as_slice()) {
                            sev.seq_id = row.seq_id;
                            last_seq = last_seq.max(row.seq_id);
                            if out_tx
                                .send(OutgoingFrame::Envelope(ServerEnvelope {
                                    request_id: 0,
                                    payload: Some(server_envelope::Payload::SessionEvent(sev)),
                                }))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                    }

                    let target_session_id = sub_req.session_id;
                    let session_key = target_session_id.clone();
                    let storage_replay = self.storage.clone();
                    let tx_clone = out_tx.clone();
                    let sub_cancel = cancel.child_token();
                    let handle = tokio::spawn(async move {
                        loop {
                            tokio::select! {
                                _ = sub_cancel.cancelled() => break,
                                item = live_rx.recv() => {
                                    match item {
                                        Ok(ev) => {
                                            if ev.session_id != target_session_id {
                                                continue;
                                            }
                                            if ev.seq_id > 0 && ev.seq_id <= last_seq {
                                                continue;
                                            }
                                            if ev.seq_id > last_seq {
                                                last_seq = ev.seq_id;
                                            }
                                            let frame = ServerEnvelope {
                                                request_id: 0,
                                                payload: Some(server_envelope::Payload::SessionEvent(ev)),
                                            };
                                            if tx_clone.send(OutgoingFrame::Envelope(frame)).await.is_err() {
                                                break;
                                            }
                                        }
                                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                            // Catch up seamlessly from SQLite event log so lagged clients never miss persisted events.
                                            if let Ok(missed) = storage_replay.replay_events(&target_session_id, last_seq) {
                                                for row in missed {
                                                    if row.seq_id <= last_seq {
                                                        continue;
                                                    }
                                                    if let Ok(mut sev) = SessionEvent::decode(row.payload_proto.as_slice()) {
                                                        sev.seq_id = row.seq_id;
                                                        last_seq = last_seq.max(row.seq_id);
                                                        let frame = ServerEnvelope {
                                                            request_id: 0,
                                                            payload: Some(server_envelope::Payload::SessionEvent(sev)),
                                                        };
                                                        if tx_clone.send(OutgoingFrame::Envelope(frame)).await.is_err() {
                                                            return;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        Err(_) => break,
                                    }
                                }
                            }
                        }
                    });
                    sub_handles.insert(session_key, handle);
                }
                #[cfg(unix)]
                Some(client_envelope::Payload::PtyAttach(attach_req)) if unix_raw_fd.is_some() => {
                    let sock_fd = unix_raw_fd.unwrap_or(-1);
                    match ac_pty::PtyManager::create_attach_socketpair() {
                        Ok((core_end, ui_end)) => {
                            match self
                                .pty_manager
                                .attach_bridge(&attach_req.pty_id, core_end, 64 * 1024)
                            {
                                Ok(history_replay) => {
                                    let resp = ServerEnvelope {
                                        request_id: req_id,
                                        payload: Some(server_envelope::Payload::PtyAttached(
                                            ac_protocol::v1::PtyAttachedAck {
                                                pty_id: attach_req.pty_id,
                                                history_replay,
                                                fd_transferred_via_scm_rights: true,
                                            },
                                        )),
                                    };
                                    let _ = out_tx
                                        .send(OutgoingFrame::EnvelopeWithScmFd {
                                            envelope: resp,
                                            fd_to_send: ui_end,
                                            socket_fd: sock_fd,
                                        })
                                        .await;
                                }
                                Err(e) => {
                                    unsafe {
                                        libc::close(core_end);
                                        libc::close(ui_end);
                                    }
                                    let _ = out_tx
                                        .send(OutgoingFrame::Envelope(error_envelope(
                                            req_id,
                                            "PTY_NOT_FOUND",
                                            e.to_string(),
                                            false,
                                        )))
                                        .await;
                                }
                            }
                        }
                        Err(e) => {
                            let _ = out_tx
                                .send(OutgoingFrame::Envelope(error_envelope(
                                    req_id,
                                    "PTY_SOCKETPAIR_ERROR",
                                    e.to_string(),
                                    false,
                                )))
                                .await;
                        }
                    }
                }
                other_payload => {
                    let _ = unix_raw_fd;
                    let resp = self
                        .dispatch_envelope(ClientEnvelope {
                            request_id: req_id,
                            payload: other_payload,
                        })
                        .await;
                    if out_tx.send(OutgoingFrame::Envelope(resp)).await.is_err() {
                        break;
                    }
                }
            }
        }

        // Always tear down all connection-scoped tasks even when read_frame ended with an IO error!
        cancel.cancel();
        for (_, h) in sub_handles {
            h.abort();
        }
        health_task.abort();
        drop(out_tx);
        let _ = writer_task.await;
        read_result
    }
}
