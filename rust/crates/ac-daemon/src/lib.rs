//! AndroidCode core daemon library shared between Android `libandroidcode.so` (`ac-android-jni`)
//! and desktop/host binary `androidcode-cored`.

pub mod handlers;
pub mod resource_guard;
pub mod security;
pub mod server;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ac_agent::{ApprovalBroker, MemoryStore, SessionHandle};
use ac_backend::{AndroidRuntimePaths, LocalPackBackend};
use ac_mcp::McpClientManager;
use ac_protocol::v1::{
    server_envelope, DevServerPort, DevServerPortsUpdated, PreviewScreenshotReply, ServerEnvelope,
    SessionEvent, SystemHealthEvent,
};
use ac_providers::{ProviderError, ProviderRouter, SecretStore};
use ac_pty::{PtyManager, DEFAULT_RING_BUFFER_BYTES};
use ac_sandbox::SecurityEventLog;
use ac_storage::{SessionRecord, Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use chrono::Utc;
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, oneshot, RwLock};

pub use resource_guard::{
    ResourceBudget, ResourceGuard, SystemHealthSnapshot, LOW_MEMORY_THRESHOLD_MB,
    THERMAL_STATUS_LIGHT, THERMAL_STATUS_MODERATE, THERMAL_STATUS_NONE, THERMAL_STATUS_SEVERE,
};
pub use security::TlsCertBundle;

pub struct CoreDaemon {
    pub paths: AndroidRuntimePaths,
    pub storage: Storage,
    pub backend: Arc<LocalPackBackend>,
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
}

impl CoreDaemon {
    pub fn new(paths: AndroidRuntimePaths) -> anyhow::Result<Arc<Self>> {
        paths.ensure_layout()?;

        let storage = Storage::open(&paths.db_path())?;
        let _ = storage.mark_inflight_sessions_interrupted()?;

        let backend = Arc::new(LocalPackBackend::new(paths.clone()));
        let secrets = SecretStore::default();
        let router = ProviderRouter::new(secrets.clone())
            .map_err(|e| anyhow::anyhow!("init provider router: {e}"))?;
        let tls_bundle = TlsCertBundle::default();
        let pty_manager = Arc::new(PtyManager::new(DEFAULT_RING_BUFFER_BYTES));
        let (broadcast_tx, _) = broadcast::channel::<ServerEnvelope>(128);
        let (session_events_tx, _) = broadcast::channel::<SessionEvent>(512);
        {
            let btx = broadcast_tx.clone();
            pty_manager.set_port_listener(Arc::new(move |workspace_id, ports| {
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
        let resource_guard = ResourceGuard::new(Arc::clone(&backend));
        let approval_broker = ApprovalBroker::default();

        // Derive stable per-install SEL HMAC key from app_id + db path (not a secret token)
        let mut h = Sha256::new();
        h.update(b"androidcode-sel-key-v1:");
        h.update(paths.app_id.as_bytes());
        h.update(paths.db_path().to_string_lossy().as_bytes());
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
        }))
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

        // Auto-create initial session only if a provider profile is already configured (respects FK constraint).
        if let Ok(profiles) = self.storage.list_provider_profiles() {
            if let Some(prof) = profiles
                .iter()
                .find(|p| p.is_default && p.enabled)
                .or_else(|| profiles.iter().find(|p| p.enabled))
            {
                let sess_id = Storage::new_id();
                let _ = self.storage.create_session(&SessionRecord {
                    id: sess_id,
                    workspace_id: ws_id.clone(),
                    provider_profile_id: prof.id.clone(),
                    model_id: prof.default_model.clone(),
                    title: "Session 1".to_string(),
                    state: "idle".to_string(),
                    last_seq_id: 0,
                    input_tokens_total: 0,
                    output_tokens_total: 0,
                    cached_tokens_total: 0,
                    saved_tokens_total: 0,
                    context_window_limit: 200_000,
                    session_auto_approve_shell: false,
                    updated_at_ms: now,
                });
            }
        }

        Ok(Some(ws_id))
    }

    pub fn put_secret(&self, credential_ref: &str, secret: String) {
        self.secrets.put(credential_ref, secret);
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

    pub async fn shutdown_sessions(&self) {
        let handles: Vec<SessionHandle> = self.sessions.write().await.drain().map(|(_, h)| h).collect();
        for h in handles {
            h.shutdown().await;
        }
    }
}
