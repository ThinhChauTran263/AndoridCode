//! Security boundary helpers for `ac-daemon`:
//! - Merged platform CA DER certificate bundle (`TlsCertBundle`)
//! - Unix domain socket hardening (`0700` dir, `0600` socket, `SO_PEERCRED` UID enforcement)

use std::sync::{Arc, RwLock};

use ac_providers::{ProviderError, ProviderRouter};

/// Tracks pushed Android `AndroidCAStore` DER certificates merged into the shared `ProviderRouter`.
#[derive(Clone, Default)]
pub struct TlsCertBundle {
    certs_der: Arc<RwLock<Vec<Vec<u8>>>>,
}

impl TlsCertBundle {
    pub fn update(
        &self,
        router: &ProviderRouter,
        certs_der: Vec<Vec<u8>>,
    ) -> Result<usize, ProviderError> {
        let count = router.update_platform_ca_certs_der(&certs_der)?;
        if let Ok(mut guard) = self.certs_der.write() {
            *guard = certs_der;
        }
        Ok(count)
    }

    pub fn cert_count(&self) -> usize {
        self.certs_der.read().map(|g| g.len()).unwrap_or(0)
    }
}

#[cfg(unix)]
pub mod unix_sec {
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::io::AsRawFd;
    use std::path::Path;

    use tokio::net::{UnixListener, UnixStream};

    /// Verifies `SO_PEERCRED` on an accepted Unix domain socket and immediately rejects
    /// any peer whose UID does not match `libc::getuid()`.
    pub fn verify_peer_uid(stream: &UnixStream) -> io::Result<u32> {
        let fd = stream.as_raw_fd();
        let expected_uid = unsafe { libc::getuid() };

        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
            let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
            let rc = unsafe {
                libc::getsockopt(
                    fd,
                    libc::SOL_SOCKET,
                    libc::SO_PEERCRED,
                    &mut cred as *mut libc::ucred as *mut libc::c_void,
                    &mut len,
                )
            };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
            if cred.uid != expected_uid {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "SO_PEERCRED UID mismatch: peer={} expected={}",
                        cred.uid, expected_uid
                    ),
                ));
            }
            // V21.3 H1: Reject same-UID sandboxed shell children (including double-forked ones)
            // by checking NoNewPrivs, Seccomp_filters, and ancestor chain against self.
            if !crate::vault_security::is_guard_knocked_out("shell_seccomp") {
                fn read_status_field(pid_spec: &str, key: &str) -> Option<u32> {
                    let txt = std::fs::read_to_string(format!("/proc/{pid_spec}/status")).ok()?;
                    for line in txt.lines() {
                        if let Some(rest) = line.strip_prefix(key) {
                            return rest.trim().split_whitespace().next()?.parse::<u32>().ok();
                        }
                    }
                    None
                }
                let my_pid = unsafe { libc::getpid() };
                let my_nnp = read_status_field("self", "NoNewPrivs:").unwrap_or(0);
                let my_sf = read_status_field("self", "Seccomp_filters:").unwrap_or(0);
                if cred.pid <= 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "SO_PEERCRED invalid peer PID",
                    ));
                }
                let peer_spec = cred.pid.to_string();
                let peer_nnp = read_status_field(&peer_spec, "NoNewPrivs:").ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("cannot read /proc/{}/status for peer", cred.pid),
                    )
                })?;
                let peer_sf = read_status_field(&peer_spec, "Seccomp_filters:").unwrap_or(0);
                if peer_nnp > my_nnp || peer_sf > my_sf {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!(
                            "sandboxed peer pid={} rejected (NoNewPrivs={}/{}, Seccomp_filters={}/{})",
                            cred.pid, peer_nnp, my_nnp, peer_sf, my_sf
                        ),
                    ));
                }
                if cred.pid != my_pid {
                    let mut cur = read_status_field(&peer_spec, "PPid:").unwrap_or(0);
                    for _ in 0..64 {
                        if cur == 0 || cur == 1 {
                            break;
                        }
                        if cur as i32 == my_pid {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                format!("descendant peer pid={} rejected (ancestor daemon pid={})", cred.pid, my_pid),
                            ));
                        }
                        cur = read_status_field(&cur.to_string(), "PPid:").unwrap_or(0);
                    }
                }
            }
            Ok(cred.uid)
        }

        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            let _ = fd;
            Ok(expected_uid)
        }
    }

    /// Creates parent directory with mode `0700`, cleans stale socket safely, binds UnixListener,
    /// and restricts socket file permissions to `0600`.
    pub fn bind_secure_unix_listener(socket_path: &Path) -> io::Result<UnixListener> {
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        }

        if socket_path.exists() {
            // Only remove stale socket if no live daemon accepts connections on it
            match std::os::unix::net::UnixStream::connect(socket_path) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        format!("active daemon already listening on {}", socket_path.display()),
                    ));
                }
                Err(_) => {
                    let _ = std::fs::remove_file(socket_path);
                }
            }
        }

        let listener = UnixListener::bind(socket_path)?;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }
}
