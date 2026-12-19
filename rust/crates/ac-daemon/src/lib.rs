//! AndroidCode core daemon library shared between Android `libandroidcode.so` (`ac-android-jni`)
//! and desktop/host binary `androidcode-cored`.

pub mod bot_file_reader;
pub mod bots_manager;
pub mod bots_manager_ext;
pub mod bots_manager_surpass;
pub mod bots_marketplace;
pub mod connectors_manager;
pub mod events;
pub mod handlers;
pub mod hosts_rpc;
pub mod model_oauth_manager;
pub mod notifications;
pub mod pack_flow;
pub mod plugin_marketplace;
pub mod preview;
pub mod remote_hosts;
pub mod resource_guard;
pub mod runtime_settings;
pub mod security;
pub mod server;
pub mod supervisor;
mod sync_termux_rpc;
pub mod taint_ledger;
pub mod vault_security;
pub mod zcode_bridge_adapter;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ac_agent::{AgentEvent, ApprovalBroker, MemoryStore, SessionHandle};
use ac_backend::{
    AndroidRuntimePaths, AvfLinuxBackend, BackendKind, BackendRouter, BackendStatus,
    ExecutionBackend, ExternalTermuxBackend, LocalKiriBackend, LocalPackBackend, RemoteSshBackend,
};
use ac_mcp::McpClientManager;
use ac_protocol::v1::{
    server_envelope, DevServerPort, DevServerPortsUpdated, PreviewScreenshotReply, ServerEnvelope,
    SessionEvent, SystemHealthEvent,
};
use ac_providers::{ProviderError, ProviderRouter, SecretStore};
use ac_pty::{PtyManager, DEFAULT_RING_BUFFER_BYTES};
use ac_sandbox::SecurityEventLog;
use ac_storage::{Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use ac_zcode_bridge::{BridgeHandle, BridgeServerConfig, ZCodeBridgeServer};
use chrono::Utc;
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, oneshot, RwLock};

pub use bots_manager::BotsManager;
pub use connectors_manager::ConnectorsManager;
pub use model_oauth_manager::ModelOAuthManager;
pub use events::{
    EventBus, EventLocation, EventSeverity, RuntimeEvent, RuntimeEventKind, EVENT_DEDUP_WINDOW_MS,
    MAX_AGENT_CONTEXT_EVENTS, MAX_STACK_LINES, MAX_TERMINAL_TAIL_BYTES,
    RUNTIME_EVENT_SCHEMA_VERSION,
};
pub use notifications::{CoreNotificationEvent, NotificationActionOption, NotificationHub};
pub use preview::{
    EsmMirror, EsmMirrorConfig, LockResolver, PreviewHost, PreviewHostConfig, PreviewLock,
    PublishedPreview,
};
pub use resource_guard::{
    ResourceBudget, ResourceGuard, SystemHealthSnapshot, LOW_MEMORY_THRESHOLD_MB,
    THERMAL_STATUS_LIGHT, THERMAL_STATUS_MODERATE, THERMAL_STATUS_NONE, THERMAL_STATUS_SEVERE,
};
pub use security::TlsCertBundle;
pub use supervisor::{
    ProcessSupervisor, RestartPolicy, ServiceRestartDecision, ServiceRestartTracker, ServiceSpec,
    ServicesConfig, SpawnGateDecision, SupervisorSnapshot, DEFAULT_MEMORY_PRESSURE_PCT,
    PROCESS_COUNT_BLOCK_THRESHOLD, PROCESS_COUNT_WARN_THRESHOLD,
};
pub use zcode_bridge_adapter::ZCodeBridgeState;

pub struct CoreDaemon {
    pub paths: AndroidRuntimePaths,
    pub storage: Storage,
    pub backend: Arc<LocalPackBackend>,
    pub backend_router: Arc<BackendRouter>,
    pub secrets: SecretStore,
    pub router: ProviderRouter,
    pub tls_bundle: TlsCertBundle,
    pub pty_manager: Arc<PtyManager>,
    pub checkpoint_store: Arc<CheckpointStore>,
    pub preview_store: PreviewFeedbackStore,
    pub memory_store: MemoryStore,
    pub mcp_manager: Arc<McpClientManager>,
    pub resource_guard: ResourceGuard,
    pub approval_broker: ApprovalBroker,
    pub sel: Arc<Mutex<SecurityEventLog>>,
    pub sessions: Arc<RwLock<HashMap<String, SessionHandle>>>,
    pub screenshot_waiters: Arc<Mutex<HashMap<String, oneshot::Sender<PreviewScreenshotReply>>>>,
    pub last_screenshots: Arc<Mutex<HashMap<String, PreviewScreenshotReply>>>,
    pub broadcast_tx: broadcast::Sender<ServerEnvelope>,
    pub session_events_tx: broadcast::Sender<SessionEvent>,
    pub agent_events_tx: broadcast::Sender<(String, AgentEvent)>,
    pub zcode_state: Arc<ZCodeBridgeState>,
    pub notification_hub: Arc<NotificationHub>,
    pub connectors: Arc<ConnectorsManager>,
    pub model_oauth: Arc<ModelOAuthManager>,
    pub bots: Arc<BotsManager>,
    pub pack_verifying_pubkey: Arc<std::sync::RwLock<Option<[u8; 32]>>>,
    pub event_bus: Arc<EventBus>,
    pub supervisor: Arc<ProcessSupervisor>,
    pub esm_mirror: Arc<EsmMirror>,
    pub preview_host: Arc<tokio::sync::Mutex<Option<Arc<PreviewHost>>>>,
    pub ws_bridge_handle: Arc<Mutex<Option<BridgeHandle>>>,
    /// Serializes `PackInstall` RPCs so two installs never share the journal or the `.part` files.
    pub pack_install_lock: tokio::sync::Mutex<()>,
    /// P2-10: live SSH/Termux host sessions (`hosts.connect`) with port detection + forwards.
    pub remote_hosts: remote_hosts::RemoteHostRegistry,
    /// C14 / P2-07: one PRoot rootfs provisioning at a time (it replaces the rootfs directory).
    pub proot_provision_lock: tokio::sync::Mutex<()>,
}

impl CoreDaemon {
    pub fn new(paths: AndroidRuntimePaths) -> anyhow::Result<Arc<Self>> {
        // WS1.1: Prevent same-UID shell processes from reading /proc/<pid>/mem, environ, or ptrace.
        let _ = crate::vault_security::set_process_non_dumpable();
        paths.ensure_layout()?;

        let storage = Storage::open(&paths.db_path())?;
        let _ = storage.mark_inflight_sessions_interrupted()?;

        let backend = Arc::new(LocalPackBackend::new(paths.clone()));
        let backend_router = Arc::new(BackendRouter::from_local_pack(Arc::clone(&backend)));
        let secrets = SecretStore::default();
        let router = ProviderRouter::new(secrets.clone())
            .map_err(|e| anyhow::anyhow!("init provider router: {e}"))?;
        let tls_bundle = TlsCertBundle::default();
        let pty_manager = Arc::new(PtyManager::new(DEFAULT_RING_BUFFER_BYTES));
        let (broadcast_tx, _) = broadcast::channel::<ServerEnvelope>(256);
        let (session_events_tx, _) = broadcast::channel::<SessionEvent>(2048);
        let (agent_events_tx, _) = broadcast::channel::<(String, AgentEvent)>(512);
        let zcode_state = Arc::new(ZCodeBridgeState::new(&paths.files_dir));
        let notification_hub = Arc::new(NotificationHub::new());
        let event_bus = Arc::new(EventBus::default());
        let supervisor = Arc::new(ProcessSupervisor::new(Arc::clone(&event_bus)));
        let esm_cache_dir = paths.files_dir.join("cache").join("npm-esm");
        let esm_mirror = Arc::new(
            EsmMirror::open(EsmMirrorConfig::for_cache_dir(esm_cache_dir))
                .map_err(|e| anyhow::anyhow!("init EsmMirror: {e}"))?,
        );
        let preview_host = Arc::new(tokio::sync::Mutex::new(None));
        let ws_bridge_handle = Arc::new(Mutex::new(None));
        {
            let btx = broadcast_tx.clone();
            let ev_bus = Arc::clone(&event_bus);
            pty_manager.set_port_listener(Arc::new(move |workspace_id, ports| {
                for p in ports {
                    ev_bus.publish(
                        RuntimeEvent::new(
                            RuntimeEventKind::PortOpened,
                            workspace_id,
                            "local_pack",
                            EventSeverity::Info,
                            format!("Dev server listening on {} ({})", p.url, p.label),
                        )
                        .with_meta(serde_json::json!({
                            "port": p.port,
                            "url": p.url,
                            "label": p.label,
                            "verified_listening": p.verified_listening,
                        })),
                    );
                }
                let proto_ports: Vec<DevServerPort> = ports
                    .iter()
                    .map(|p| DevServerPort {
                        port: u32::from(p.port),
                        url: p.url.clone(),
                        label: p.label.clone(),
                        verified_listening: p.verified_listening,
                    })
                    .collect();
                let _ = btx.send(ServerEnvelope {
                    request_id: 0,
                    payload: Some(server_envelope::Payload::DevServerPorts(
                        DevServerPortsUpdated {
                            workspace_id: workspace_id.to_string(),
                            ports: proto_ports,
                        },
                    )),
                });
            }));
        }
        let checkpoint_store = Arc::new(CheckpointStore::new(paths.files_dir.join("checkpoints")));
        let preview_store = PreviewFeedbackStore::default();
        let memory_store = MemoryStore::new(Some(storage.clone()));
        let mcp_cache = paths.files_dir.join("db").join("mcp-tool-cache.json");
        let mcp_manager = Arc::new(McpClientManager::new(Some(mcp_cache)));
        let connectors = Arc::new(ConnectorsManager::new(
            storage.clone(),
            secrets.clone(),
            Arc::clone(&mcp_manager),
        ));
        let model_oauth = Arc::new(ModelOAuthManager::new(storage.clone(), secrets.clone()));
        router.set_credential_resolver(
            Arc::clone(&model_oauth) as Arc<dyn ac_providers::CredentialResolver>,
        );
        let bots = Arc::new(
            BotsManager::new(
                storage.clone(),
                secrets.clone(),
                router.clone(),
                Arc::clone(&connectors),
                Arc::clone(&notification_hub),
            )
            .with_data_dir(paths.files_dir.clone()),
        );
        let resource_guard = ResourceGuard::new(Arc::clone(&backend));
        let approval_broker = ApprovalBroker::default();

        // F12: Generate a CSPRNG per-process RAM HMAC key for SEL (never derived deterministically
        // from predictable app_id or db_path!).
        let mut h = Sha256::new();
        h.update(uuid::Uuid::new_v4().as_bytes());
        h.update(uuid::Uuid::new_v4().as_bytes());
        let mut sel_key = [0u8; 32];
        sel_key.copy_from_slice(&h.finalize());
        let sel = Arc::new(Mutex::new(SecurityEventLog::open(
            paths.files_dir.join("db").join("security-events.jsonl"),
            sel_key,
        )?));

        Ok(Arc::new(Self {
            paths,
            storage,
            backend,
            backend_router,
            secrets,
            router,
            tls_bundle,
            pty_manager,
            checkpoint_store,
            preview_store,
            memory_store,
            mcp_manager,
            resource_guard,
            approval_broker,
            sel,
            sessions: Arc::new(RwLock::new(HashMap::new())),
            screenshot_waiters: Arc::new(Mutex::new(HashMap::new())),
            last_screenshots: Arc::new(Mutex::new(HashMap::new())),
            broadcast_tx,
            session_events_tx,
            agent_events_tx,
            zcode_state,
            notification_hub,
            connectors,
            model_oauth,
            bots,
            pack_verifying_pubkey: Arc::new(std::sync::RwLock::new(None)),
            event_bus,
            supervisor,
            esm_mirror,
            preview_host,
            ws_bridge_handle,
            pack_install_lock: tokio::sync::Mutex::new(()),
            remote_hosts: remote_hosts::RemoteHostRegistry::default(),
            proot_provision_lock: tokio::sync::Mutex::new(()),
        }))
    }

    /// Starts the authenticated loopback `@zcode/rpc` WebSocket bridge server backed directly
    /// by this `CoreDaemon` on an ephemeral `127.0.0.1:0` port with a 256-bit random token.
    pub async fn start_zcode_bridge(self: &Arc<Self>) -> anyhow::Result<BridgeHandle> {
        self.start_zcode_bridge_with_config(BridgeServerConfig::default())
            .await
    }

    /// Starts the authenticated loopback `@zcode/rpc` WebSocket bridge server with custom config.
    pub async fn start_zcode_bridge_with_config(
        self: &Arc<Self>,
        config: BridgeServerConfig,
    ) -> anyhow::Result<BridgeHandle> {
        self.ensure_notification_listener();
        self.sync_persisted_mcp_servers(None).await;
        self.connectors.sync_connected_mcp_connectors().await;
        self.model_oauth.rehydrate_from_storage().await;
        // Start lightweight 60-second proactive Bot Heartbeat & Schedule tick
        {
            let bots_bg = Arc::clone(&self.bots);
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                interval.tick().await; // skip immediate tick at boot
                loop {
                    interval.tick().await;
                    bots_bg.tick_proactive_scheduler().await;
                }
            });
        }
        let daemon: Arc<Self> = Arc::clone(self);
        let handle = ZCodeBridgeServer::start_with_config(daemon, config).await?;
        self.connectors.set_bridge_port(handle.port);
        self.model_oauth.set_bridge_port(handle.port);
        if let Ok(mut guard) = self.ws_bridge_handle.lock() {
            *guard = Some(handle.clone());
        }
        if let Some(ref ph) = *self.preview_host.lock().await {
            handle.block_preview_origin(ph.origin());
        }
        Ok(handle)
    }

    /// Resolves a workspace's stored record together with a dynamically routed `ExecutionBackend`
    /// honoring `workspace.backend_kind` via `self.backend_router`.
    pub fn resolve_workspace_backend(
        &self,
        workspace_id: &str,
    ) -> Result<(WorkspaceRecord, Arc<dyn ExecutionBackend>), String> {
        let ws = self
            .storage
            .get_workspace(workspace_id)
            .map_err(|e| format!("storage error: {e}"))?
            .ok_or_else(|| format!("workspace '{workspace_id}' not found"))?;
        let kind = BackendKind::parse(&ws.backend_kind);
        // C14 / P4-04: bind the workspace root so failed T1 commands become escalation proposals.
        let routed = self
            .backend_router
            .routed_backend_in(kind, std::path::PathBuf::from(&ws.root_path));
        Ok((ws, routed))
    }

    /// Probes all runtime backends (`LocalPack`, `LocalKiri`, `AvfLinux`, `ExternalTermux`,
    /// `RemoteSsh`) and returns structured diagnostic statuses including Kiri availability.
    pub async fn probe_backends(&self) -> Vec<BackendStatus> {
        self.backend_router.probe_all().await
    }

    /// Serializes live backend & Kiri runtime diagnostics as structured JSON.
    pub async fn backend_diagnostics_json(&self) -> String {
        let statuses = self.probe_backends().await;
        serde_json::to_string_pretty(&statuses).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn configure_local_kiri(&self, backend: Option<LocalKiriBackend>) {
        self.backend_router.set_local_kiri(backend);
    }

    pub fn configure_avf_linux(&self, backend: AvfLinuxBackend) {
        self.backend_router.set_avf_linux(backend);
    }

    pub fn configure_external_termux(&self, backend: Option<ExternalTermuxBackend>) {
        self.backend_router.set_external_termux(backend);
    }

    pub fn configure_remote_ssh(&self, backend: Option<RemoteSshBackend>) {
        self.backend_router.set_remote_ssh(backend);
    }

    /// C14 / P2-07: enables the sideload PRoot backend in the router and provisions its Debian rootfs
    /// through `OciPuller` (digest-verified, I-7). Serialized; refused in `play` before any I/O (I-1).
    pub async fn provision_proot_for_flavor(
        &self,
        flavor: ac_backend::DistributionFlavor,
        registry: Arc<dyn ac_backend::oci::OciRegistry>,
        repository: &str,
        reference: &str,
    ) -> Result<(), ac_backend::BackendError> {
        self.backend_router
            .enable_proot_linux(self.paths.clone(), flavor)?;
        let backend = self.backend_router.proot_linux().ok_or_else(|| {
            ac_backend::BackendError::Unavailable("PRoot backend was not enabled".into())
        })?;
        let _guard = self.proot_provision_lock.lock().await;
        backend.provision(registry, repository, reference).await
    }

    /// Sideload shorthand for [`Self::provision_proot_for_flavor`].
    pub async fn provision_proot(
        &self,
        registry: Arc<dyn ac_backend::oci::OciRegistry>,
        repository: &str,
        reference: &str,
    ) -> Result<(), ac_backend::BackendError> {
        self.provision_proot_for_flavor(
            ac_backend::DistributionFlavor::Sideload,
            registry,
            repository,
            reference,
        )
        .await
    }

    /// Provisions a clean starter workspace with runnable TypeScript/Python samples and a default
    /// session if SQLite currently has zero workspaces (idempotent; safe on every Android cold boot).
    pub fn ensure_starter_workspace(&self) -> anyhow::Result<Option<String>> {
        let existing = self.storage.list_workspaces()?;
        if !existing.is_empty() {
            return Ok(None);
        }

        let ws_id = Storage::new_id();
        let ws_root = self.paths.projects_dir().join("sample-workspace");
        std::fs::create_dir_all(ws_root.join("src"))?;
        std::fs::create_dir_all(ws_root.join(".androidcode").join("rules"))?;

        let readme_path = ws_root.join("README.md");
        if !readme_path.exists() {
            std::fs::write(
                &readme_path,
                "# AndroidCode Starter Workspace\n\nEdit `src/index.ts` or `src/main.py`, open the Terminal tab, or ask the Agent to build and test features.\n",
            )?;
        }
        let ts_path = ws_root.join("src").join("index.ts");
        if !ts_path.exists() {
            std::fs::write(
                &ts_path,
                "export interface GreetingConfig {\n  name: string;\n  retries: number;\n}\n\nexport function formatGreeting(cfg: GreetingConfig): string {\n  // Ready for live edits and Agent patches\n  return `Hello, ${cfg.name}! Ready for ${cfg.retries} fast iterations.`;\n}\n\nconsole.log(formatGreeting({ name: 'AndroidCode', retries: 3 }));\n",
            )?;
        }
        let py_path = ws_root.join("src").join("main.py");
        if !py_path.exists() {
            std::fs::write(
                &py_path,
                "from dataclasses import dataclass\n\n@dataclass\nclass TaskMetrics:\n    passed: int\n    total: int\n\ndef summarize(metrics: TaskMetrics) -> str:\n    pct = (metrics.passed / metrics.total * 100.0) if metrics.total else 0.0\n    return f\"{metrics.passed}/{metrics.total} checks passing ({pct:.1f}%)\"\n\nif __name__ == \"__main__\":\n    print(summarize(TaskMetrics(passed=12, total=12)))\n",
            )?;
        }
        let rule_path = ws_root.join(".androidcode").join("rules").join("coding.md");
        if !rule_path.exists() {
            std::fs::write(
                &rule_path,
                "# Workspace Engineering Rules\n\n- Keep functions concise, pure, and covered by unit tests.\n- Never hardcode secrets or credentials in source files.\n",
            )?;
        }

        let now = Utc::now().timestamp_millis();
        self.storage.create_workspace(&WorkspaceRecord {
            id: ws_id.clone(),
            name: "sample-workspace".to_string(),
            root_path: ws_root.to_string_lossy().to_string(),
            backend_kind: "local_pack".to_string(),
            created_at_ms: now,
            last_opened_at_ms: now,
        })?;

        Ok(Some(ws_id))
    }

    pub fn put_secret(&self, credential_ref: &str, secret: String) {
        self.secrets.put(credential_ref, secret);
        if credential_ref == crate::vault_security::VAULT_INTEGRITY_HMAC_KEY_REF {
            self.bots.hydrate_vault_security_state_once();
        }
    }

    /// FX3: Registers AndroidKeyStore ECDSA P-256 verification public keys (65-byte uncompressed
    /// points `0x04 || X || Y`) directly into daemon RAM over JNI on every launch.
    pub fn set_pack_public_key(&self, pubkey: [u8; 32]) {
        if let Ok(mut guard) = self.pack_verifying_pubkey.write() {
            *guard = Some(pubkey);
        }
    }

    pub fn set_vault_policy_public_keys(
        &self,
        auth_pubkey_uncompressed: Option<[u8; 65]>,
        raise_pubkey_uncompressed: Option<[u8; 65]>,
        auth_key_per_use_enforced: bool,
    ) {
        self.bots.set_vault_policy_public_keys(
            auth_pubkey_uncompressed,
            raise_pubkey_uncompressed,
            auth_key_per_use_enforced,
        );
    }

    pub fn delete_secret(&self, credential_ref: &str) {
        self.secrets.delete(credential_ref);
    }

    pub fn has_secret(&self, credential_ref: &str) -> bool {
        self.secrets.contains(credential_ref)
    }

    pub fn push_ca_certs_der(&self, certs_der: Vec<Vec<u8>>) -> Result<usize, ProviderError> {
        self.tls_bundle.update(&self.router, certs_der)
    }

    pub fn notify_system_state(
        &self,
        thermal_status: u32,
        network_available: bool,
        avail_mem_mb: u32,
    ) -> SystemHealthEvent {
        self.resource_guard
            .notify_system_state(thermal_status, network_available, avail_mem_mb)
    }

    pub async fn ensure_preview_host(
        &self,
        workspace_id: &str,
    ) -> anyhow::Result<Arc<PreviewHost>> {
        let mut guard = self.preview_host.lock().await;
        if let Some(ref existing) = *guard {
            existing.set_workspace_id(workspace_id);
            return Ok(Arc::clone(existing));
        }
        let host = Arc::new(
            PreviewHost::start(
                PreviewHostConfig::new(workspace_id),
                Arc::clone(&self.esm_mirror),
                Arc::clone(&self.event_bus),
            )
            .await?,
        );
        if let Ok(guard) = self.ws_bridge_handle.lock() {
            if let Some(ref bridge) = *guard {
                bridge.block_preview_origin(host.origin());
            }
        }
        *guard = Some(Arc::clone(&host));
        Ok(host)
    }

    pub async fn shutdown_sessions(&self) {
        if let Some(host) = self.preview_host.lock().await.take() {
            host.shutdown();
        }
        let handles: Vec<SessionHandle> = self
            .sessions
            .write()
            .await
            .drain()
            .map(|(_, h)| h)
            .collect();
        for h in handles {
            h.shutdown().await;
        }
        self.pty_manager.close_all();
    }
}
