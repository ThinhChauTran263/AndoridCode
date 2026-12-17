//! Pure-Rust SSH core (`russh` + `russh-sftp` + AES-256-GCM key storage + TOFU `known_hosts`).

pub mod keys;
pub mod known_hosts;
pub mod port_detect;
pub mod port_forward;
pub mod session;
pub mod sftp_fs;
pub(crate) mod sftp_remote_cmd;

pub use keys::{
    generate_ed25519_keypair, parse_openssh_private_key, public_key_info, sanitize_key_id,
    EncryptedSshKeyStore, GeneratedSshKey, SshPublicKeyInfo,
};
pub use known_hosts::{HostKeyPolicy, HostKeyVerification, KnownHostEntry, KnownHostsStore};
pub use port_detect::{
    parse_listen_ports, parse_url_ports, PortDelta, RemotePortDetector, DETECT_INTERVAL,
};
pub use port_forward::{ForwardInfo, PortForwarder};
pub use session::{
    build_tmux_attach_command, shell_escape, ProbedHostKey, SshAuth, SshConnectConfig, SshCore,
    SshPtyHandle, DEFAULT_KEEPALIVE_INTERVAL, DEFAULT_KEEPALIVE_MAX,
    DEFAULT_RECONNECT_BACKOFF_SECS,
};
pub use sftp_fs::SftpFs;
