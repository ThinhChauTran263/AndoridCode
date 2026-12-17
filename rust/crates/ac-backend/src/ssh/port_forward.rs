//! `PortForwarder`: local `127.0.0.1:<port>` listeners that tunnel every accepted TCP connection
//! through an SSH `direct-tcpip` channel to `127.0.0.1:<remote_port>` on the remote host.
//! The tunnel is a byte-transparent bidirectional copy, so HTTP, WebSocket upgrades and HMR
//! streams pass unchanged (Design Doc §4.3).

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

use super::session::SshCore;
use crate::BackendError;

const REMOTE_LOOPBACK: &str = "127.0.0.1";
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// An active forward: `127.0.0.1:<local_port>` (device) -> `127.0.0.1:<remote_port>` (host).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForwardInfo {
    pub remote_port: u16,
    pub local_port: u16,
}

struct Entry {
    info: ForwardInfo,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

impl Entry {
    async fn stop(self) {
        self.cancel.cancel();
        let _ = self.task.await;
    }
}

/// Manages local->remote port forwards over a shared [`SshCore`] connection.
pub struct PortForwarder {
    core: Arc<SshCore>,
    entries: Mutex<BTreeMap<u16, Entry>>,
}

async fn pump(core: Arc<SshCore>, mut local: TcpStream, remote_port: u16) {
    let _ = local.set_nodelay(true);
    let origin_port = local.peer_addr().map(|a| a.port()).unwrap_or(0);
    let opened = tokio::time::timeout(
        OPEN_TIMEOUT,
        core.open_direct_tcpip(REMOTE_LOOPBACK, remote_port, REMOTE_LOOPBACK, origin_port),
    )
    .await;
    // Refused / timed-out remote port: drop `local` so the client sees EOF instead of hanging.
    let Ok(Ok(channel)) = opened else {
        return;
    };
    let mut channel = Box::pin(channel);
    let _ = tokio::io::copy_bidirectional(&mut local, &mut channel).await;
}

async fn accept_loop(
    core: Arc<SshCore>,
    listener: TcpListener,
    remote_port: u16,
    cancel: CancellationToken,
) {
    let mut conns = JoinSet::new();
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            accepted = listener.accept() => match accepted {
                Ok((socket, _)) => {
                    conns.spawn(pump(Arc::clone(&core), socket, remote_port));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
        while conns.try_join_next().is_some() {}
    }
    // Dropping `conns` aborts in-flight tunnels; dropping `listener` frees the local port.
}

impl PortForwarder {
    pub fn new(core: Arc<SshCore>) -> Self {
        Self {
            core,
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    /// Starts (or returns the existing) forward for `remote_port`. `local_port = None` picks a
    /// free ephemeral port on 127.0.0.1.
    pub async fn forward(
        &self,
        remote_port: u16,
        local_port: Option<u16>,
    ) -> Result<ForwardInfo, BackendError> {
        let mut entries = self.entries.lock().await;
        if let Some(existing) = entries.get(&remote_port) {
            return Ok(existing.info);
        }
        let want = local_port.unwrap_or(0);
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, want)))
            .await
            .map_err(|e| {
                BackendError::Exec(format!(
                    "port forward bind 127.0.0.1:{want} (remote {remote_port}) failed: {e}"
                ))
            })?;
        let bound = listener
            .local_addr()
            .map_err(|e| BackendError::Exec(format!("port forward local_addr failed: {e}")))?
            .port();
        let cancel = CancellationToken::new();
        let task = tokio::spawn(accept_loop(
            Arc::clone(&self.core),
            listener,
            remote_port,
            cancel.clone(),
        ));
        let info = ForwardInfo {
            remote_port,
            local_port: bound,
        };
        entries.insert(remote_port, Entry { info, cancel, task });
        Ok(info)
    }

    /// Stops the forward for `remote_port`; returns whether one existed.
    pub async fn unforward(&self, remote_port: u16) -> bool {
        let entry = self.entries.lock().await.remove(&remote_port);
        match entry {
            Some(e) => {
                e.stop().await;
                true
            }
            None => false,
        }
    }

    /// Active forwards, ordered by remote port.
    pub async fn list(&self) -> Vec<ForwardInfo> {
        self.entries.lock().await.values().map(|e| e.info).collect()
    }

    /// Stops every forward and waits for the listeners to close.
    pub async fn shutdown(&self) {
        let drained = std::mem::take(&mut *self.entries.lock().await);
        for (_, entry) in drained {
            entry.stop().await;
        }
    }
}

impl std::fmt::Debug for PortForwarder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortForwarder").finish_non_exhaustive()
    }
}

impl Drop for PortForwarder {
    fn drop(&mut self) {
        for entry in self.entries.get_mut().values() {
            entry.cancel.cancel();
        }
    }
}
