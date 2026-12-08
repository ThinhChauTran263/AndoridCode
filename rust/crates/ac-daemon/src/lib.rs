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
use ac_protocol::v1::{PreviewScreenshotReply, SystemHealthEvent};
use ac_providers::{ProviderError, ProviderRouter, SecretStore};
use ac_pty::{PtyManager, DEFAULT_RING_BUFFER_BYTES};
use ac_sandbox::SecurityEventLog;
use ac_storage::Storage;
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, RwLock};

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
        }))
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
