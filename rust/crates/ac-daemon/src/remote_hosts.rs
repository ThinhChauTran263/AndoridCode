//! P2-10 (C4): daemon-owned live sessions to remote hosts (`hosts.connect` / `hosts.disconnect`).
//!
//! A connected host owns one multiplexed [`SshCore`] plus:
//! - a [`PortForwarder`] shared with `ExecutionBackend::expose_port` of the routed backend,
//! - a [`RemotePortDetector`] whose deltas drive forward/unforward and publish
//!   `port.opened` / `port.closed` runtime events (+ the `DevServerPorts` UI push),
//! - the routed `RemoteSsh` / `ExternalTermux` backend installed in `backend_router`.
//!
//! Termux is sideload only (I-2): `backend = "external_termux"` needs `flavor = "sideload"`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::ssh::shell_escape;
use ac_backend::{
    build_connect_config, BackendKind, ContainerHost, ContainerRuntime, ExecutionBackend,
    ExternalTermuxBackend, HostConfig, ImageRef, LocalFs, PortDelta, PortForwarder,
    RemoteContainer, RemotePortDetector, RemoteSshBackend, RuntimeConfig, RuntimePreviewConfig,
    SshCore, WorkspaceRef, DETECT_INTERVAL,
};
use ac_zcode_bridge::RpcError;
use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc, Mutex};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::hosts_rpc::{config_store, key_store, known_hosts, map_err, required};
use crate::{
    server_envelope, CoreDaemon, DevServerPort, DevServerPortsUpdated, EventBus, EventSeverity,
    RuntimeEvent, RuntimeEventKind, ServerEnvelope,
};

const MIN_POLL: Duration = Duration::from_millis(200);
const MAX_POLL: Duration = Duration::from_secs(60);
const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(20);
const SSH_DEFAULT_PORT: u16 = 22;

/// I-2: Termux integration exists in the `sideload` flavor only; anything else fails closed.
pub(crate) fn require_sideload(param: &Value) -> Result<(), RpcError> {
    let flavor = param.get("flavor").and_then(Value::as_str).unwrap_or("");
    if flavor.trim().eq_ignore_ascii_case("sideload") {
        Ok(())
    } else {
        Err(RpcError::with_code(
            "HostsError",
            "Termux integration is only available in the sideload flavor (I-2)",
            "NOT_AVAILABLE_ON_PLAY",
        ))
    }
}

/// `hosts.toml` `workdir` -> path usable by SFTP and `cd` (relative to the SSH login directory).
pub(crate) fn remote_root(workdir: &str) -> String {
    let w = workdir.trim();
    match w {
        "" | "~" => ".".to_string(),
        _ => w.strip_prefix("~/").unwrap_or(w).to_string(),
    }
}

/// Everything `sync.run` needs from a connected host.
#[derive(Clone)]
pub(crate) struct SyncTarget {
    pub core: SshCore,
    pub root: String,
}

struct ConnectedHost {
    host_id: String,
    workspace_id: String,
    kind: BackendKind,
    core: SshCore,
    root: String,
    forwarder: Arc<PortForwarder>,
    container_backend: Option<RemoteSshBackend>,
    cancel: CancellationToken,
    detector: JoinHandle<()>,
    consumer: JoinHandle<()>,
}

impl ConnectedHost {
    async fn stop(self, daemon: &CoreDaemon) {
        self.cancel.cancel();
        let _ = self.detector.await;
        let _ = self.consumer.await;
        self.forwarder.shutdown().await;
        if let Some(backend) = &self.container_backend {
            let ws = WorkspaceRef::new(&self.workspace_id, PathBuf::from(&self.root));
            if let Err(e) = backend.shutdown(&ws).await {
                tracing::warn!(host_id = %self.host_id, error = %e, "container shutdown on disconnect failed");
            }
        }
        self.core.disconnect().await;
        match self.kind {
            BackendKind::RemoteSsh => daemon.backend_router.set_remote_ssh(None),
            BackendKind::ExternalTermux => daemon.backend_router.set_external_termux(None),
            _ => {}
        }
    }
}

fn container_name_for(host_id: &str, workspace_id: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                let lc = c.to_ascii_lowercase();
                if lc.is_ascii_alphanumeric() || matches!(lc, '.' | '_' | '-') {
                    lc
                } else {
                    '-'
                }
            })
            .collect()
    };
    let raw = format!("ac-{}-{}", clean(host_id), clean(workspace_id));
    let mut name: String = raw.chars().take(63).collect();
    while name.ends_with(['-', '.', '_']) {
        name.pop();
    }
    if name.len() < 4 {
        "ac-remote".to_string()
    } else {
        name
    }
}

async fn resolve_host_container(
    host: &HostConfig,
    core: &SshCore,
    workspace_id: &str,
) -> Result<Option<RemoteContainer>, RpcError> {
    let mode = host.container.trim();
    if mode.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let image_str = host.container_image.trim();
    if image_str.is_empty() {
        if mode.eq_ignore_ascii_case("docker") || mode.eq_ignore_ascii_case("podman") {
            return Err(RpcError::with_code(
                "HostsError",
                format!(
                    "host `{}` sets container=`{mode}` without a digest-pinned `container_image` (I-7); set `container_image = <image>@sha256:<64hex>` or `container = none`",
                    host.id
                ),
                "SETUP_REQUIRED",
            ));
        }
        return Ok(None);
    }
    let image = ImageRef::parse(image_str).map_err(|e| {
        RpcError::invalid_params(format!("invalid container_image `{image_str}`: {e}"))
    })?;
    if !image.is_pinned() {
        return Err(RpcError::invalid_params(format!(
            "container_image `{image_str}` must be pinned by @sha256:<64hex> digest (I-7)"
        )));
    }
    let runtime = match mode {
        "docker" => ContainerRuntime::Docker,
        "podman" => ContainerRuntime::Podman,
        "auto" => {
            let probe = ContainerHost::new(Arc::new(core.clone()))
                .probe()
                .await
                .map_err(|e| RpcError::with_code("HostsError", e.to_string(), "BACKEND_ERROR"))?;
            match probe.preferred() {
                ContainerRuntime::None => {
                    return Err(RpcError::with_code(
                        "HostsError",
                        format!(
                            "host `{}` has container_image configured, but neither Docker nor Podman is available on the host",
                            host.id
                        ),
                        "SETUP_REQUIRED",
                    ));
                }
                rt => rt,
            }
        }
        other => {
            return Err(RpcError::invalid_params(format!(
                "unsupported host container mode `{other}`"
            )));
        }
    };
    let name = container_name_for(&host.id, workspace_id);
    let container = RemoteContainer::new(runtime, &name, image)
        .map_err(|e| RpcError::with_code("HostsError", e.to_string(), "BACKEND_ERROR"))?;
    Ok(Some(container))
}

/// Live host sessions keyed by `hosts.toml` id.
#[derive(Default)]
pub struct RemoteHostRegistry {
    hosts: Mutex<HashMap<String, ConnectedHost>>,
}

impl RemoteHostRegistry {
    pub(crate) async fn target_for(
        &self,
        workspace_id: &str,
        host_id: Option<&str>,
    ) -> Option<SyncTarget> {
        let guard = self.hosts.lock().await;
        guard
            .values()
            .find(|h| {
                h.workspace_id == workspace_id
                    && match host_id {
                        Some(id) => id == h.host_id,
                        None => true,
                    }
            })
            .map(|h| SyncTarget {
                core: h.core.clone(),
                root: h.root.clone(),
            })
    }
}

/// Turns detector deltas into forwards + runtime events + the UI port list.
struct PortWatcher {
    forwarder: Arc<PortForwarder>,
    bus: Arc<EventBus>,
    broadcast_tx: broadcast::Sender<ServerEnvelope>,
    ws: String,
    backend: String,
    ignored: BTreeSet<u16>,
    auto_open: bool,
}

impl PortWatcher {
    fn emit(&self, kind: RuntimeEventKind, message: String, meta: Value) {
        self.bus.publish(
            RuntimeEvent::new(
                kind,
                self.ws.clone(),
                self.backend.clone(),
                EventSeverity::Info,
                message,
            )
            .with_meta(meta),
        );
    }

    async fn push_ports(&self) {
        let ports: Vec<DevServerPort> = self
            .forwarder
            .list()
            .await
            .into_iter()
            .map(|f| DevServerPort {
                port: u32::from(f.local_port),
                url: format!("http://127.0.0.1:{}", f.local_port),
                label: format!("remote :{}", f.remote_port),
                verified_listening: true,
            })
            .collect();
        let _ = self.broadcast_tx.send(ServerEnvelope {
            request_id: 0,
            payload: Some(server_envelope::Payload::DevServerPorts(
                DevServerPortsUpdated {
                    workspace_id: self.ws.clone(),
                    ports,
                },
            )),
        });
    }

    async fn apply(&self, delta: PortDelta) {
        for remote in delta.opened {
            if !self.auto_open || self.ignored.contains(&remote) {
                continue;
            }
            match self.forwarder.forward(remote, None).await {
                Ok(info) => {
                    let url = format!("http://127.0.0.1:{}", info.local_port);
                    self.emit(
                        RuntimeEventKind::PortOpened,
                        format!("Remote dev server :{remote} forwarded to {url}"),
                        json!({
                            "port": info.local_port,
                            "remote_port": remote,
                            "url": url,
                            "label": format!("remote :{remote}"),
                            "verified_listening": true,
                        }),
                    );
                }
                Err(e) => tracing::warn!(remote_port = remote, error = %e, "port forward failed"),
            }
        }
        for remote in delta.closed {
            let local = self
                .forwarder
                .list()
                .await
                .iter()
                .find(|f| f.remote_port == remote)
                .map(|f| f.local_port);
            if self.forwarder.unforward(remote).await {
                self.emit(
                    RuntimeEventKind::PortClosed,
                    format!("Remote dev server :{remote} closed"),
                    json!({ "remote_port": remote, "port": local }),
                );
            }
        }
        self.push_ports().await;
    }

    async fn run(self, mut rx: mpsc::UnboundedReceiver<PortDelta>) {
        while let Some(delta) = rx.recv().await {
            self.apply(delta).await;
        }
    }
}

async fn preview_config(daemon: &CoreDaemon, workspace_id: &str) -> RuntimePreviewConfig {
    let Ok(Some(rec)) = daemon.storage.get_workspace(workspace_id) else {
        return RuntimePreviewConfig::default();
    };
    let fs = LocalFs::new(PathBuf::from(rec.root_path));
    RuntimeConfig::load(&fs)
        .await
        .map(|c| c.runtime.preview)
        .unwrap_or_default()
}

fn backend_kind(param: &Value) -> Result<BackendKind, RpcError> {
    match param.get("backend").and_then(Value::as_str) {
        None | Some("remote_ssh") => Ok(BackendKind::RemoteSsh),
        Some("external_termux") => {
            require_sideload(param)?;
            Ok(BackendKind::ExternalTermux)
        }
        Some(other) => Err(RpcError::invalid_params(format!(
            "unsupported backend `{other}`"
        ))),
    }
}

/// `hosts.connect`: connect (strict host key, I-8), install the routed backend, start port detection.
pub async fn connect(daemon: &CoreDaemon, param: &Value) -> Result<Value, RpcError> {
    let id = required(param, "id")?;
    let kind = backend_kind(param)?;
    let workspace_id = param
        .get("workspaceId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_string();
    let interval = param
        .get("pollIntervalMs")
        .and_then(Value::as_u64)
        .map_or(DETECT_INTERVAL, |ms| {
            Duration::from_millis(ms).clamp(MIN_POLL, MAX_POLL)
        });

    let file = config_store(daemon).load().map_err(map_err)?;
    let host = file
        .get(id)
        .cloned()
        .ok_or_else(|| RpcError::invalid_params(format!("unknown host id `{id}`")))?;
    let cfg = build_connect_config(
        &file,
        id,
        Arc::new(key_store(daemon)?),
        Arc::new(known_hosts(daemon)?),
    )
    .map_err(map_err)?;
    let core = SshCore::new(cfg);
    core.connect().await.map_err(map_err)?;

    let root = remote_root(&host.workdir);
    let mkdir = core
        .exec(
            &format!("mkdir -p {}", shell_escape(&root)),
            &BTreeMap::new(),
            PREFLIGHT_TIMEOUT,
            CancellationToken::new(),
        )
        .await;
    match mkdir {
        Ok(out) if out.exit_code == 0 => {}
        Ok(out) => {
            core.disconnect().await;
            return Err(RpcError::with_code(
                "HostsError",
                format!(
                    "cannot create remote workdir `{root}`: {}",
                    out.stderr.trim()
                ),
                "BACKEND_ERROR",
            ));
        }
        Err(e) => {
            core.disconnect().await;
            return Err(map_err(e));
        }
    }

    // Replace a previous session of the same host only after the new one is proven reachable.
    let previous = daemon.remote_hosts.hosts.lock().await.remove(id);
    if let Some(old) = previous {
        old.stop(daemon).await;
    }

    let forwarder = Arc::new(PortForwarder::new(Arc::new(core.clone())));
    let mut container_backend: Option<RemoteSshBackend> = None;
    let mut container_meta: Value = Value::Null;
    match kind {
        BackendKind::ExternalTermux => {
            daemon
                .backend_router
                .set_external_termux(Some(ExternalTermuxBackend::with_ssh_core(
                    core.clone(),
                    root.clone(),
                )))
        }
        _ => {
            let mut backend = RemoteSshBackend::with_ssh_core(core.clone(), root.clone())
                .with_port_forwarder(Arc::clone(&forwarder));
            let resolved = match resolve_host_container(&host, &core, &workspace_id).await {
                Ok(c) => c,
                Err(e) => {
                    core.disconnect().await;
                    return Err(e);
                }
            };
            if let Some(rc) = resolved {
                let meta = json!({
                    "runtime": rc.runtime().as_str(),
                    "name": rc.name(),
                    "image": rc.image().as_str(),
                });
                backend = backend.with_container(rc);
                if let Err(e) = backend.start_container().await {
                    core.disconnect().await;
                    return Err(map_err(e));
                }
                container_backend = Some(backend.clone());
                container_meta = meta;
            }
            daemon.backend_router.set_remote_ssh(Some(backend));
        }
    }

    let preview = preview_config(daemon, &workspace_id).await;
    let mut ignored: BTreeSet<u16> = preview.ignore_ports.iter().copied().collect();
    ignored.insert(host.port);
    ignored.insert(SSH_DEFAULT_PORT);
    let watcher = PortWatcher {
        forwarder: Arc::clone(&forwarder),
        bus: Arc::clone(&daemon.event_bus),
        broadcast_tx: daemon.broadcast_tx.clone(),
        ws: workspace_id.clone(),
        backend: kind.as_str().to_string(),
        ignored,
        auto_open: preview.auto_open_ports,
    };
    let cancel = CancellationToken::new();
    let (tx, rx) = mpsc::unbounded_channel();
    let detector = RemotePortDetector::new(Arc::new(core.clone()))
        .with_interval(interval)
        .spawn(tx, cancel.clone());
    let consumer = tokio::spawn(watcher.run(rx));

    daemon.remote_hosts.hosts.lock().await.insert(
        id.to_string(),
        ConnectedHost {
            host_id: id.to_string(),
            workspace_id: workspace_id.clone(),
            kind,
            core,
            root: root.clone(),
            forwarder,
            container_backend,
            cancel,
            detector,
            consumer,
        },
    );
    Ok(json!({
        "connected": true,
        "id": id,
        "workspaceId": workspace_id,
        "backend": kind.as_str(),
        "root": root,
        "container": container_meta,
        "pollIntervalMs": u64::try_from(interval.as_millis()).unwrap_or(u64::MAX),
    }))
}

/// `hosts.disconnect`: stop detection, drop every forward, close SSH, unroute the backend.
pub async fn disconnect(daemon: &CoreDaemon, param: &Value) -> Result<Value, RpcError> {
    let id = required(param, "id")?;
    let entry = daemon.remote_hosts.hosts.lock().await.remove(id);
    match entry {
        Some(host) => {
            host.stop(daemon).await;
            Ok(json!({ "disconnected": true, "id": id }))
        }
        None => Ok(json!({ "disconnected": false, "id": id })),
    }
}
