//! Pure-Rust multiplexed SSH transport (`russh` + `russh-sftp`) shared across T1-Termux, T2B AVF,
//! and T3 Remote SSH (Design Doc §4.1, Invariants I-4, I-8).

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, AuthResult, Handle, Msg};
use russh::keys::ssh_key::{HashAlg, PrivateKey};
use russh::keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{Channel, ChannelMsg, ChannelStream, Disconnect};
use russh_sftp::client::SftpSession;
use tokio::net::TcpStream;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::ssh::keys::{parse_openssh_private_key, EncryptedSshKeyStore};
use crate::ssh::known_hosts::{HostKeyPolicy, HostKeyVerification, KnownHostsStore};
use crate::{BackendError, BackendErrorCode, CommandOutput};

/// Default reconnect backoff schedule (seconds) per Design Doc §4.1: `1 -> 2 -> 5 -> 10 -> 30`.
pub const DEFAULT_RECONNECT_BACKOFF_SECS: &[u64] = &[1, 2, 5, 10, 30];

/// Default SSH keepalive interval (15 s) and max missed replies (3) per Design Doc §4.1 & C.4.
pub const DEFAULT_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
pub const DEFAULT_KEEPALIVE_MAX: usize = 3;

type SessionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Arc<Handle<SshClientHandler>>, BackendError>> + Send + 'a>>;

/// Authentication material for [`SshCore`]. Custom `Debug` redacts all secrets (Invariant I-4).
#[derive(Clone)]
pub enum SshAuth {
    /// Already-loaded private key in memory.
    PrivateKey(Arc<PrivateKey>),
    /// Key reference inside the AES-256-GCM Keystore-backed [`EncryptedSshKeyStore`].
    KeyStoreRef {
        store: Arc<EncryptedSshKeyStore>,
        key_id: String,
    },
    /// OpenSSH private key file path on disk (for backwards compatibility & local CLI tests).
    IdentityFile {
        path: PathBuf,
        passphrase: Option<Zeroizing<String>>,
    },
    /// Password authentication (zeroized in memory, never logged).
    Password(Zeroizing<String>),
    /// Passwordless / Tailscale SSH (`none` auth method).
    None,
}

impl fmt::Debug for SshAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PrivateKey(_) => f.write_str("SshAuth::PrivateKey([REDACTED])"),
            Self::KeyStoreRef { key_id, .. } => f
                .debug_struct("SshAuth::KeyStoreRef")
                .field("key_id", key_id)
                .finish(),
            Self::IdentityFile { path, passphrase } => f
                .debug_struct("SshAuth::IdentityFile")
                .field("path", path)
                .field("has_passphrase", &passphrase.is_some())
                .finish(),
            Self::Password(_) => f.write_str("SshAuth::Password([REDACTED])"),
            Self::None => f.write_str("SshAuth::None"),
        }
    }
}

/// Configuration for connecting [`SshCore`] to a host (with optional `ProxyJump`).
#[derive(Debug, Clone)]
pub struct SshConnectConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: SshAuth,
    pub known_hosts: Arc<KnownHostsStore>,
    pub host_key_policy: HostKeyPolicy,
    pub connect_timeout: Duration,
    pub keepalive_interval: Duration,
    pub keepalive_max: usize,
    pub reconnect_backoff_secs: Vec<u64>,
    pub jump: Option<Box<SshConnectConfig>>,
}

impl SshConnectConfig {
    pub fn new(
        host: impl Into<String>,
        port: u16,
        user: impl Into<String>,
        auth: SshAuth,
        known_hosts: Arc<KnownHostsStore>,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            user: user.into(),
            auth,
            known_hosts,
            host_key_policy: HostKeyPolicy::Strict,
            connect_timeout: Duration::from_secs(10),
            keepalive_interval: DEFAULT_KEEPALIVE_INTERVAL,
            keepalive_max: DEFAULT_KEEPALIVE_MAX,
            reconnect_backoff_secs: DEFAULT_RECONNECT_BACKOFF_SECS.to_vec(),
            jump: None,
        }
    }

    pub fn with_policy(mut self, policy: HostKeyPolicy) -> Self {
        self.host_key_policy = policy;
        self
    }

    pub fn with_jump(mut self, jump: SshConnectConfig) -> Self {
        self.jump = Some(Box::new(jump));
        self
    }
}

/// Server host key metadata collected during a TOFU probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbedHostKey {
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint_sha256: String,
}

#[derive(Debug)]
struct HostKeyRejection {
    code: BackendErrorCode,
    message: String,
}

struct SshClientHandler {
    host: String,
    port: u16,
    known_hosts: Arc<KnownHostsStore>,
    policy: HostKeyPolicy,
    rejection: Arc<Mutex<Option<HostKeyRejection>>>,
    seen_key: Arc<Mutex<Option<ProbedHostKey>>>,
}

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pub_key = server_public_key.public_key();
        let key_type = pub_key.algorithm().as_str().to_string();
        let fingerprint = pub_key.fingerprint(HashAlg::Sha256).to_string();

        if let Ok(mut guard) = self.seen_key.lock() {
            *guard = Some(ProbedHostKey {
                host: self.host.clone(),
                port: self.port,
                key_type: key_type.clone(),
                fingerprint_sha256: fingerprint.clone(),
            });
        }

        match self.known_hosts.verify_or_record(
            &self.host,
            self.port,
            &key_type,
            &fingerprint,
            self.policy,
        ) {
            Ok(HostKeyVerification::Matched | HostKeyVerification::TrustedOnFirstUse { .. }) => {
                Ok(true)
            }
            Ok(HostKeyVerification::Mismatch {
                expected_fingerprint,
                actual_fingerprint,
                ..
            }) => {
                if let Ok(mut guard) = self.rejection.lock() {
                    *guard = Some(HostKeyRejection {
                        code: BackendErrorCode::HostKeyMismatch,
                        message: format!(
                            "HostKeyMismatch for {}:{}: expected {}, server presented {} (connection blocked)",
                            self.host, self.port, expected_fingerprint, actual_fingerprint
                        ),
                    });
                }
                Ok(false)
            }
            Ok(HostKeyVerification::Unknown {
                fingerprint_sha256,
                key_type,
                ..
            }) => {
                if let Ok(mut guard) = self.rejection.lock() {
                    *guard = Some(HostKeyRejection {
                        code: BackendErrorCode::SetupRequired,
                        message: format!(
                            "Unknown SSH host key for {}:{} ({} {}). Confirm TOFU fingerprint before connecting.",
                            self.host, self.port, key_type, fingerprint_sha256
                        ),
                    });
                }
                Ok(false)
            }
            Err(err) => {
                if let Ok(mut guard) = self.rejection.lock() {
                    *guard = Some(HostKeyRejection {
                        code: BackendErrorCode::HostKeyMismatch,
                        message: format!("known_hosts verification failed: {err}"),
                    });
                }
                Ok(false)
            }
        }
    }
}

struct ProbeKeyHandler {
    host: String,
    port: u16,
    captured: Arc<Mutex<Option<ProbedHostKey>>>,
}

impl client::Handler for ProbeKeyHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pub_key = server_public_key.public_key();
        if let Ok(mut guard) = self.captured.lock() {
            *guard = Some(ProbedHostKey {
                host: self.host.clone(),
                port: self.port,
                key_type: pub_key.algorithm().as_str().to_string(),
                fingerprint_sha256: pub_key.fingerprint(HashAlg::Sha256).to_string(),
            });
        }
        // Reject immediately after capturing host key — never complete auth on an unverified probe
        Ok(false)
    }
}

/// Interactive PTY session handle opened over a multiplexed [`SshCore`] connection.
pub struct SshPtyHandle {
    channel: Channel<Msg>,
    tmux_session: Option<String>,
}

impl SshPtyHandle {
    pub fn tmux_session(&self) -> Option<&str> {
        self.tmux_session.as_deref()
    }

    pub async fn write(&self, data: &[u8]) -> Result<(), BackendError> {
        self.channel
            .data(data)
            .await
            .map_err(|e| BackendError::Exec(format!("SSH PTY write failed: {e}")))
    }

    pub async fn resize(&self, cols: u16, rows: u16) -> Result<(), BackendError> {
        self.channel
            .window_change(u32::from(cols), u32::from(rows), 0, 0)
            .await
            .map_err(|e| BackendError::Exec(format!("SSH PTY resize failed: {e}")))
    }

    pub async fn next_msg(&mut self) -> Option<ChannelMsg> {
        self.channel.wait().await
    }

    pub async fn send_eof(&self) -> Result<(), BackendError> {
        self.channel
            .eof()
            .await
            .map_err(|e| BackendError::Exec(format!("SSH PTY EOF failed: {e}")))
    }

    pub async fn close(self) -> Result<(), BackendError> {
        self.channel
            .close()
            .await
            .map_err(|e| BackendError::Exec(format!("SSH PTY close failed: {e}")))
    }
}

/// Multiplexed pure-Rust SSH client supporting exec, PTY (`tmux` attach), SFTP, `direct-tcpip`,
/// ProxyJump, keepalive, TOFU `known_hosts` with hard-block on mismatch, and reconnect backoff.
#[derive(Clone)]
pub struct SshCore {
    config: SshConnectConfig,
    session: Arc<AsyncMutex<Option<Arc<Handle<SshClientHandler>>>>>,
}

impl fmt::Debug for SshCore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshCore")
            .field("host", &self.config.host)
            .field("port", &self.config.port)
            .field("user", &self.config.user)
            .field("auth", &self.config.auth)
            .field("host_key_policy", &self.config.host_key_policy)
            .finish()
    }
}

impl SshCore {
    pub fn new(config: SshConnectConfig) -> Self {
        Self {
            config,
            session: Arc::new(AsyncMutex::new(None)),
        }
    }

    pub fn config(&self) -> &SshConnectConfig {
        &self.config
    }

    /// Probes a remote SSH server's public key fingerprint without authenticating (for UI TOFU).
    pub async fn probe_host_key(
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> Result<ProbedHostKey, BackendError> {
        let captured = Arc::new(Mutex::new(None));
        let handler = ProbeKeyHandler {
            host: host.to_string(),
            port,
            captured: Arc::clone(&captured),
        };
        let cfg = Arc::new(client::Config {
            nodelay: true,
            ..Default::default()
        });
        let addr = format!("{host}:{port}");
        let tcp = tokio::time::timeout(timeout, TcpStream::connect(&addr))
            .await
            .map_err(|_| {
                BackendError::coded(
                    BackendErrorCode::Unreachable,
                    format!("SSH probe to {addr} timed out after {}s", timeout.as_secs()),
                )
            })?
            .map_err(|e| {
                BackendError::coded(
                    BackendErrorCode::Unreachable,
                    format!("SSH probe to {addr} failed: {e}"),
                )
            })?;
        let _ = tcp.set_nodelay(true);
        let _ = tokio::time::timeout(timeout, client::connect_stream(cfg, tcp, handler)).await;
        let result = captured.lock().ok().and_then(|mut g| g.take());
        result.ok_or_else(|| {
            BackendError::coded(
                BackendErrorCode::Unreachable,
                format!("failed to retrieve SSH host key from {addr}"),
            )
        })
    }

    /// Returns whether an active multiplexed SSH session is currently open.
    pub async fn is_connected(&self) -> bool {
        let guard = self.session.lock().await;
        guard.as_ref().is_some_and(|h| !h.is_closed())
    }

    /// Establishes (or reuses) the multiplexed SSH connection.
    pub async fn connect(&self) -> Result<(), BackendError> {
        let _ = self.get_or_connect().await?;
        Ok(())
    }

    /// Attempts reconnection using the configured exponential backoff schedule (`1->2->5->10->30s`).
    /// Never retries on `HostKeyMismatch` or `SetupRequired` (auth/TOFU failures fail fast).
    pub async fn reconnect_with_backoff(
        &self,
        cancel: CancellationToken,
    ) -> Result<(), BackendError> {
        self.invalidate_session().await;
        let mut last_err: Option<BackendError> = None;
        let schedule: &[u64] = if self.config.reconnect_backoff_secs.is_empty() {
            DEFAULT_RECONNECT_BACKOFF_SECS
        } else {
            &self.config.reconnect_backoff_secs
        };

        for (attempt, &delay_secs) in schedule.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(BackendError::Exec("SSH reconnect cancelled".into()));
            }
            if attempt > 0 {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(BackendError::Exec("SSH reconnect cancelled".into()));
                    }
                    _ = tokio::time::sleep(Duration::from_secs(delay_secs)) => {}
                }
            }
            match self.get_or_connect().await {
                Ok(_) => return Ok(()),
                Err(err) => {
                    if is_non_retryable_ssh_error(&err) {
                        return Err(err);
                    }
                    last_err = Some(err);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| {
            BackendError::coded(
                BackendErrorCode::Unreachable,
                format!(
                    "SSH reconnect to {}:{} exhausted backoff schedule",
                    self.config.host, self.config.port
                ),
            )
        }))
    }

    /// Executes a command over a multiplexed SSH `exec` channel.
    pub async fn exec(
        &self,
        command: &str,
        extra_env: &BTreeMap<String, String>,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        if cancel.is_cancelled() {
            return Ok(cancelled_output());
        }

        let mut channel = match self.open_session_channel().await {
            Ok(ch) => ch,
            Err(first_err) if !is_non_retryable_ssh_error(&first_err) => {
                self.invalidate_session().await;
                self.open_session_channel().await?
            }
            Err(err) => return Err(err),
        };

        let full_cmd = prepend_safe_env_exports(command, extra_env);
        channel
            .exec(true, full_cmd.as_bytes().to_vec())
            .await
            .map_err(|e| BackendError::Exec(format!("SSH exec request failed: {e}")))?;

        let read_fut = collect_channel_output(&mut channel);
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = channel.close().await;
                Ok(cancelled_output())
            }
            res = tokio::time::timeout(timeout, read_fut) => match res {
                Ok(out) => Ok(out),
                Err(_) => {
                    let _ = channel.close().await;
                    Ok(CommandOutput {
                        exit_code: 124,
                        stdout: String::new(),
                        stderr: format!("Remote SSH command timed out after {}s", timeout.as_secs()),
                        timed_out: true,
                        cancelled: false,
                        suspected_phantom_kill: false,
                    })
                }
            }
        }
    }

    /// Opens an SFTP subsystem session over the multiplexed SSH connection.
    pub async fn open_sftp(&self) -> Result<SftpSession, BackendError> {
        let channel = match self.open_session_channel().await {
            Ok(ch) => ch,
            Err(first_err) if !is_non_retryable_ssh_error(&first_err) => {
                self.invalidate_session().await;
                self.open_session_channel().await?
            }
            Err(err) => return Err(err),
        };
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|e| BackendError::Exec(format!("failed to open SFTP subsystem: {e}")))?;
        SftpSession::new(channel.into_stream())
            .await
            .map_err(|e| BackendError::Exec(format!("failed to initialize SFTP session: {e}")))
    }

    /// Opens an interactive PTY channel, optionally attaching to or creating a persistent `tmux`
    /// session (`tmux new-session -A -s <name>`) so reconnects preserve long-running processes.
    pub async fn open_pty(
        &self,
        cols: u16,
        rows: u16,
        tmux_session: Option<&str>,
        workdir: Option<&str>,
    ) -> Result<SshPtyHandle, BackendError> {
        let channel = self.open_session_channel().await?;
        channel
            .request_pty(
                true,
                "xterm-256color",
                u32::from(cols.max(20)),
                u32::from(rows.max(5)),
                0,
                0,
                &[],
            )
            .await
            .map_err(|e| BackendError::Exec(format!("SSH request_pty failed: {e}")))?;

        if let Some(session_name) = tmux_session.filter(|s| !s.trim().is_empty()) {
            let cmd = build_tmux_attach_command(session_name, workdir);
            channel
                .exec(true, cmd.into_bytes())
                .await
                .map_err(|e| BackendError::Exec(format!("SSH tmux attach failed: {e}")))?;
            Ok(SshPtyHandle {
                channel,
                tmux_session: Some(session_name.to_string()),
            })
        } else {
            channel
                .request_shell(true)
                .await
                .map_err(|e| BackendError::Exec(format!("SSH request_shell failed: {e}")))?;
            Ok(SshPtyHandle {
                channel,
                tmux_session: None,
            })
        }
    }

    /// Opens a `direct-tcpip` forwarded stream over the multiplexed SSH connection.
    pub async fn open_direct_tcpip(
        &self,
        remote_host: &str,
        remote_port: u16,
        origin_host: &str,
        origin_port: u16,
    ) -> Result<ChannelStream<Msg>, BackendError> {
        let handle = self.get_or_connect().await?;
        let channel = handle
            .channel_open_direct_tcpip(
                remote_host,
                u32::from(remote_port),
                origin_host,
                u32::from(origin_port),
            )
            .await
            .map_err(|e| {
                BackendError::coded(
                    BackendErrorCode::Unreachable,
                    format!("SSH direct-tcpip to {remote_host}:{remote_port} failed: {e}"),
                )
            })?;
        Ok(channel.into_stream())
    }

    /// Cleanly disconnects the multiplexed SSH session.
    pub async fn disconnect(&self) {
        let handle = {
            let mut guard = self.session.lock().await;
            guard.take()
        };
        if let Some(h) = handle {
            let _ = h
                .disconnect(Disconnect::ByApplication, "AndroidCode disconnect", "en")
                .await;
        }
    }

    async fn invalidate_session(&self) {
        let mut guard = self.session.lock().await;
        *guard = None;
    }

    async fn open_session_channel(&self) -> Result<Channel<Msg>, BackendError> {
        let handle = self.get_or_connect().await?;
        handle.channel_open_session().await.map_err(|e| {
            BackendError::coded(
                BackendErrorCode::Unreachable,
                format!("SSH channel_open_session failed: {e}"),
            )
        })
    }

    fn get_or_connect(&self) -> SessionFuture<'_> {
        Box::pin(async move {
            let mut guard = self.session.lock().await;
            if let Some(ref existing) = *guard {
                if !existing.is_closed() {
                    return Ok(Arc::clone(existing));
                }
            }

            let handle = self.establish_new_session().await?;
            let arc = Arc::new(handle);
            *guard = Some(Arc::clone(&arc));
            Ok(arc)
        })
    }

    async fn establish_new_session(&self) -> Result<Handle<SshClientHandler>, BackendError> {
        let rejection = Arc::new(Mutex::new(None));
        let seen_key = Arc::new(Mutex::new(None));
        let handler = SshClientHandler {
            host: self.config.host.clone(),
            port: self.config.port,
            known_hosts: Arc::clone(&self.config.known_hosts),
            policy: self.config.host_key_policy,
            rejection: Arc::clone(&rejection),
            seen_key,
        };
        let cfg = Arc::new(client::Config {
            keepalive_interval: Some(self.config.keepalive_interval),
            keepalive_max: self.config.keepalive_max,
            nodelay: true,
            ..Default::default()
        });

        let timeout = self.config.connect_timeout;
        let connect_res = if let Some(ref jump_cfg) = self.config.jump {
            let jump_core = SshCore::new((**jump_cfg).clone());
            let stream = jump_core
                .open_direct_tcpip(&self.config.host, self.config.port, "127.0.0.1", 0)
                .await?;
            tokio::time::timeout(timeout, client::connect_stream(cfg, stream, handler)).await
        } else {
            let addr = format!("{}:{}", self.config.host, self.config.port);
            let tcp = tokio::time::timeout(timeout, TcpStream::connect(&addr))
                .await
                .map_err(|_| {
                    BackendError::coded(
                        BackendErrorCode::Unreachable,
                        format!(
                            "SSH connection to {addr} timed out after {}s",
                            timeout.as_secs()
                        ),
                    )
                })?
                .map_err(|e| {
                    BackendError::coded(
                        BackendErrorCode::Unreachable,
                        format!("SSH TCP connect to {addr} failed: {e}"),
                    )
                })?;
            let _ = tcp.set_nodelay(true);
            tokio::time::timeout(timeout, client::connect_stream(cfg, tcp, handler)).await
        };

        let mut handle = match connect_res {
            Ok(Ok(h)) => h,
            Ok(Err(err)) => {
                if let Some(rej) = rejection.lock().ok().and_then(|mut g| g.take()) {
                    return Err(BackendError::coded(rej.code, rej.message));
                }
                return Err(BackendError::coded(
                    BackendErrorCode::Unreachable,
                    format!(
                        "SSH handshake to {}:{} failed: {err}",
                        self.config.host, self.config.port
                    ),
                ));
            }
            Err(_) => {
                return Err(BackendError::coded(
                    BackendErrorCode::Unreachable,
                    format!(
                        "SSH handshake to {}:{} timed out after {}s",
                        self.config.host,
                        self.config.port,
                        timeout.as_secs()
                    ),
                ));
            }
        };

        self.authenticate(&mut handle).await?;
        Ok(handle)
    }

    async fn authenticate(
        &self,
        handle: &mut Handle<SshClientHandler>,
    ) -> Result<(), BackendError> {
        let user = &self.config.user;
        let auth_res = match &self.config.auth {
            SshAuth::PrivateKey(key) => {
                let hash_alg = resolve_key_hash_alg(handle, key).await?;
                handle
                    .authenticate_publickey(
                        user,
                        PrivateKeyWithHashAlg::new(Arc::clone(key), hash_alg),
                    )
                    .await
            }
            SshAuth::KeyStoreRef { store, key_id } => {
                let key = Arc::new(store.load_private_key(key_id)?);
                let hash_alg = resolve_key_hash_alg(handle, &key).await?;
                handle
                    .authenticate_publickey(user, PrivateKeyWithHashAlg::new(key, hash_alg))
                    .await
            }
            SshAuth::IdentityFile { path, passphrase } => {
                let pem = Zeroizing::new(std::fs::read_to_string(path).map_err(|e| {
                    BackendError::coded(
                        BackendErrorCode::SetupRequired,
                        format!("failed to read SSH identity file '{}': {e}", path.display()),
                    )
                })?);
                let key = Arc::new(parse_openssh_private_key(
                    &pem,
                    passphrase.as_deref().map(String::as_str),
                )?);
                let hash_alg = resolve_key_hash_alg(handle, &key).await?;
                handle
                    .authenticate_publickey(user, PrivateKeyWithHashAlg::new(key, hash_alg))
                    .await
            }
            SshAuth::Password(pass) => handle.authenticate_password(user, pass.as_str()).await,
            SshAuth::None => handle.authenticate_none(user).await,
        };

        match auth_res {
            Ok(AuthResult::Success) => Ok(()),
            Ok(AuthResult::Failure {
                remaining_methods, ..
            }) => Err(BackendError::coded(
                BackendErrorCode::SetupRequired,
                format!(
                    "SSH authentication rejected for {user}@{}:{} (remaining methods: {:?})",
                    self.config.host, self.config.port, remaining_methods
                ),
            )),
            Err(err) => Err(BackendError::coded(
                BackendErrorCode::Unreachable,
                format!(
                    "SSH authentication transport error for {user}@{}:{}: {err}",
                    self.config.host, self.config.port
                ),
            )),
        }
    }
}

async fn resolve_key_hash_alg(
    handle: &mut Handle<SshClientHandler>,
    key: &PrivateKey,
) -> Result<Option<HashAlg>, BackendError> {
    if key.algorithm().is_rsa() {
        let negotiated = handle
            .best_supported_rsa_hash()
            .await
            .map_err(|e| BackendError::Exec(format!("failed RSA hash negotiation: {e}")))?
            .flatten();
        Ok(negotiated.or(Some(HashAlg::Sha256)))
    } else {
        Ok(None)
    }
}

async fn collect_channel_output(channel: &mut Channel<Msg>) -> CommandOutput {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut exit_code: Option<i32> = None;

    while let Some(msg) = channel.wait().await {
        match msg {
            ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
            ChannelMsg::ExtendedData { data, ext } => {
                if ext == 1 {
                    stderr.extend_from_slice(&data);
                } else {
                    stdout.extend_from_slice(&data);
                }
            }
            ChannelMsg::ExitStatus { exit_status } => {
                exit_code = Some(exit_status as i32);
            }
            ChannelMsg::ExitSignal {
                signal_name,
                error_message,
                ..
            } => {
                if !error_message.is_empty() {
                    stderr.extend_from_slice(error_message.as_bytes());
                }
                let code = match signal_name {
                    russh::Sig::KILL => 137,
                    russh::Sig::TERM => 143,
                    russh::Sig::INT => 130,
                    _ => 128,
                };
                exit_code = Some(code);
            }
            ChannelMsg::Close => break,
            _ => {}
        }
    }

    let code = exit_code.unwrap_or(0);
    CommandOutput {
        exit_code: code,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out: false,
        cancelled: false,
        suspected_phantom_kill: code == 137,
    }
}

fn cancelled_output() -> CommandOutput {
    CommandOutput {
        exit_code: 130,
        stdout: String::new(),
        stderr: "Cancelled by user".into(),
        timed_out: false,
        cancelled: true,
        suspected_phantom_kill: false,
    }
}

fn is_non_retryable_ssh_error(err: &BackendError) -> bool {
    matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::HostKeyMismatch
                | BackendErrorCode::SetupRequired
                | BackendErrorCode::IntegrityFailed,
            ..
        }
    )
}

/// Builds a shell-safe persistent PTY launch command using `tmux new-session -A -s <name>`,
/// falling back cleanly to a login shell if `tmux` is not installed on the remote host.
pub fn build_tmux_attach_command(session_name: &str, workdir: Option<&str>) -> String {
    let safe_session: String = session_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_session = if safe_session.is_empty() {
        "androidcode".to_string()
    } else {
        safe_session
    };
    let cd_prefix = match workdir {
        Some(dir) if !dir.trim().is_empty() => {
            format!("cd {} 2>/dev/null || true; ", shell_escape(dir))
        }
        _ => String::new(),
    };
    format!(
        "{cd_prefix}if command -v tmux >/dev/null 2>&1; then exec tmux new-session -A -s {}; else exec \"${{SHELL:-/bin/sh}}\" -l; fi",
        shell_escape(&safe_session)
    )
}

fn prepend_safe_env_exports(command: &str, extra_env: &BTreeMap<String, String>) -> String {
    let mut exports = String::new();
    for (k, v) in extra_env {
        if !k.is_empty()
            && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !k.as_bytes()[0].is_ascii_digit()
        {
            exports.push_str(&format!("export {}={}; ", k, shell_escape(v)));
        }
    }
    if exports.is_empty() {
        command.to_string()
    } else {
        format!("{exports}{command}")
    }
}

/// POSIX single-quote shell escaping helper.
pub fn shell_escape(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':' | b'='))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}
