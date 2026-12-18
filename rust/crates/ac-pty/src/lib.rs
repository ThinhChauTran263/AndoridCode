pub mod port_detector;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use thiserror::Error;
use uuid::Uuid;

pub use port_detector::{strip_ansi_escapes, DetectedPort, PortDetector};

pub const DEFAULT_RING_BUFFER_BYTES: usize = 512 * 1024;
pub const DEGRADED_RING_BUFFER_BYTES: usize = 128 * 1024;

#[derive(Debug, Error)]
pub enum PtyError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("pty session not found: {0}")]
    NotFound(String),
    #[error("pty spawn failed: {0}")]
    SpawnFailed(String),
    #[error("lock poisoned")]
    LockPoisoned,
}

#[derive(Debug, Clone)]
pub struct PtySpawnSpec {
    pub workspace_id: String,
    pub title: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub cols: u16,
    pub rows: u16,
    pub helper_binary: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PtySnapshot {
    pub pty_id: String,
    pub workspace_id: String,
    pub title: String,
    pub cwd: PathBuf,
    pub running: bool,
    pub exit_code: i32,
    pub suspected_phantom_kill: bool,
}

/// Bounded FIFO byte ring buffer holding recent PTY output for Agent inspection & UI reattach.
#[derive(Debug, Clone)]
pub struct PtyRingBuffer {
    buf: VecDeque<u8>,
    cap: usize,
}

impl PtyRingBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(cap.min(64 * 1024)),
            cap: cap.max(1024),
        }
    }

    pub fn push_bytes(&mut self, data: &[u8]) {
        if data.len() >= self.cap {
            self.buf.clear();
            let tail = &data[data.len() - self.cap..];
            self.buf.extend(tail.iter().copied());
            return;
        }
        let overflow = (self.buf.len() + data.len()).saturating_sub(self.cap);
        for _ in 0..overflow {
            self.buf.pop_front();
        }
        self.buf.extend(data.iter().copied());
    }

    pub fn tail_bytes(&self, max_bytes: usize) -> Vec<u8> {
        let len = self.buf.len();
        let skip = len.saturating_sub(max_bytes);
        self.buf.iter().skip(skip).copied().collect()
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
}

/// Classifies whether a process exit code/signal indicates an Android Phantom Process Killer kill.
pub fn is_suspected_phantom_kill(exit_code: i32, signal: Option<i32>, user_cancelled: bool) -> bool {
    if user_cancelled {
        return false;
    }
    if let Some(sig) = signal {
        if sig == 9 {
            return true;
        }
    }
    exit_code == 137
}

/// Reference-counted POSIX file descriptor wrapper guaranteeing the PTY master FD is closed
/// strictly once, only after all reader, writer, and resize references have exited.
#[cfg(unix)]
struct OwnedMasterFd(libc::c_int);

#[cfg(unix)]
impl OwnedMasterFd {
    fn raw(&self) -> libc::c_int {
        self.0
    }
}

#[cfg(unix)]
impl Drop for OwnedMasterFd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

struct ActivePty {
    snapshot: Arc<Mutex<PtySnapshot>>,
    ring: Arc<Mutex<PtyRingBuffer>>,
    #[cfg(unix)]
    master_fd: Arc<OwnedMasterFd>,
    #[cfg(unix)]
    child_pid: libc::pid_t,
    #[cfg(unix)]
    attached_fds: Arc<Mutex<Vec<libc::c_int>>>,
    #[cfg(unix)]
    closed: Arc<AtomicBool>,
    #[cfg(unix)]
    user_closed: Arc<AtomicBool>,
    #[cfg(not(unix))]
    child_handle: Option<std::process::Child>,
    #[cfg(not(unix))]
    child_stdin: Option<std::process::ChildStdin>,
}

pub type PortListenerCallback = Arc<dyn Fn(&str, &[DetectedPort]) + Send + Sync>;

pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, ActivePty>>>,
    ring_capacity: usize,
    port_detectors: Arc<Mutex<HashMap<String, PortDetector>>>,
    port_listener: Arc<Mutex<Option<PortListenerCallback>>>,
}

impl PtyManager {
    pub fn new(ring_capacity: usize) -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            ring_capacity,
            port_detectors: Arc::new(Mutex::new(HashMap::new())),
            port_listener: Arc::new(Mutex::new(None)),
        }
    }

    /// Registers a live callback invoked whenever any PTY emits a newly detected localhost dev-server URL.
    pub fn set_port_listener(&self, cb: PortListenerCallback) {
        if let Ok(mut guard) = self.port_listener.lock() {
            *guard = Some(cb);
        }
    }

    /// Feeds raw PTY output bytes into the workspace `PortDetector` and notifies the registered listener
    /// whenever the set of detected localhost dev-server ports changes.
    pub fn feed_output_for_ports(&self, workspace_id: &str, bytes: &[u8]) -> Vec<DetectedPort> {
        let text = String::from_utf8_lossy(bytes);
        let changed = {
            let Ok(mut map) = self.port_detectors.lock() else {
                return Vec::new();
            };
            let detector = map.entry(workspace_id.to_string()).or_default();
            let before = detector.list().len();
            let newly = detector.feed_chunk(&text);
            let after = detector.list();
            if !newly.is_empty() || after.len() != before {
                Some(after)
            } else {
                None
            }
        };
        if let Some(ports) = changed {
            let cb_opt = self.port_listener.lock().ok().and_then(|g| g.clone());
            if let Some(cb) = cb_opt {
                cb(workspace_id, &ports);
            }
            return ports;
        }
        Vec::new()
    }

    pub fn detected_ports(&self, workspace_id: &str) -> Vec<DetectedPort> {
        self.port_detectors
            .lock()
            .ok()
            .and_then(|map| map.get(workspace_id).map(|d| d.list()))
            .unwrap_or_default()
    }

    pub fn clear_workspace_ports(&self, workspace_id: &str) {
        if let Ok(mut map) = self.port_detectors.lock() {
            map.remove(workspace_id);
        }
    }

    pub fn spawn(&self, spec: PtySpawnSpec) -> Result<PtySnapshot, PtyError> {
        let pty_id = Uuid::now_v7().to_string();
        let ring = Arc::new(Mutex::new(PtyRingBuffer::new(self.ring_capacity)));

        #[cfg(unix)]
        let active = self.spawn_unix_posix_spawn(&pty_id, &spec, Arc::clone(&ring))?;

        #[cfg(not(unix))]
        let active = self.spawn_host_windows(&pty_id, &spec, Arc::clone(&ring))?;

        let snap = active
            .snapshot
            .lock()
            .map_err(|_| PtyError::LockPoisoned)?
            .clone();
        let mut map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        map.insert(pty_id, active);
        Ok(snap)
    }

    pub fn snapshot(&self, pty_id: &str) -> Result<PtySnapshot, PtyError> {
        let mut map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get_mut(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;

        #[cfg(not(unix))]
        if let Some(child) = active.child_handle.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                if let Ok(mut snap) = active.snapshot.lock() {
                    snap.running = false;
                    snap.exit_code = status.code().unwrap_or(1);
                    snap.suspected_phantom_kill =
                        is_suspected_phantom_kill(snap.exit_code, None, false);
                }
            }
        }

        let snap = active
            .snapshot
            .lock()
            .map_err(|_| PtyError::LockPoisoned)?
            .clone();
        Ok(snap)
    }

    pub fn list_sessions(&self) -> Vec<PtySnapshot> {
        let Ok(mut map) = self.sessions.lock() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(map.len());
        for active in map.values_mut() {
            #[cfg(not(unix))]
            if let Some(child) = active.child_handle.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    if let Ok(mut snap) = active.snapshot.lock() {
                        snap.running = false;
                        snap.exit_code = status.code().unwrap_or(1);
                    }
                }
            }
            if let Ok(snap) = active.snapshot.lock() {
                out.push(snap.clone());
            }
        }
        out
    }

    /// Writes raw input bytes directly to a live PTY session (useful for keyboard input & tests).
    pub fn write_input(&self, pty_id: &str, data: &[u8]) -> Result<(), PtyError> {
        if data.is_empty() {
            return Ok(());
        }
        let mut map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get_mut(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;

        #[cfg(unix)]
        {
            if active.closed.load(Ordering::Acquire) {
                return Err(PtyError::NotFound(pty_id.to_string()));
            }
            let fd = active.master_fd.raw();
            let mut written = 0usize;
            while written < data.len() {
                let w = unsafe {
                    libc::write(
                        fd,
                        data[written..].as_ptr() as *const libc::c_void,
                        data.len() - written,
                    )
                };
                if w < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(PtyError::Io(err));
                }
                if w == 0 {
                    break;
                }
                written += w as usize;
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            use std::io::Write;
            if let Some(stdin) = active.child_stdin.as_mut() {
                stdin.write_all(data)?;
                stdin.flush()?;
            }
            Ok(())
        }
    }

    #[cfg(unix)]
    fn spawn_unix_posix_spawn(
        &self,
        pty_id: &str,
        spec: &PtySpawnSpec,
        ring: Arc<Mutex<PtyRingBuffer>>,
    ) -> Result<ActivePty, PtyError> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        // SAFETY: Direct POSIX PTY allocation via posix_openpt + ptsname_r (thread-safe).
        // Child spawns strictly via posix_spawn invoking libandroidcode_pty_helper.so.
        unsafe {
            let master_fd_raw = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
            if master_fd_raw < 0 {
                return Err(PtyError::Io(std::io::Error::last_os_error()));
            }
            if libc::grantpt(master_fd_raw) != 0 || libc::unlockpt(master_fd_raw) != 0 {
                let err = std::io::Error::last_os_error();
                libc::close(master_fd_raw);
                return Err(PtyError::Io(err));
            }

            let mut name_buf = [0 as libc::c_char; 256];
            if libc::ptsname_r(master_fd_raw, name_buf.as_mut_ptr(), name_buf.len()) != 0 {
                let err = std::io::Error::last_os_error();
                libc::close(master_fd_raw);
                return Err(PtyError::Io(err));
            }

            // Open slave FD WITHOUT O_CLOEXEC so posix_spawn passes it to libandroidcode_pty_helper.so.
            let slave_fd = libc::open(name_buf.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
            if slave_fd < 0 {
                let err = std::io::Error::last_os_error();
                libc::close(master_fd_raw);
                return Err(PtyError::Io(err));
            }

            let ws = libc::winsize {
                ws_row: spec.rows.max(1),
                ws_col: spec.cols.max(1),
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            let _ = libc::ioctl(master_fd_raw, libc::TIOCSWINSZ as _, &ws);

            let mut child_pid: libc::pid_t = 0;

            #[cfg(not(target_os = "android"))]
            let use_host_pty_fallback = !spec.helper_binary.is_file();
            #[cfg(target_os = "android")]
            let use_host_pty_fallback = false;

            if use_host_pty_fallback {
                #[cfg(not(target_os = "android"))]
                {
                    use std::os::unix::io::FromRawFd;
                    use std::os::unix::process::CommandExt;
                    use std::process::{Command, Stdio};

                    // Ensure the parent's slave_fd is not leaked into the child across exec.
                    let _ = libc::fcntl(slave_fd, libc::F_SETFD, libc::FD_CLOEXEC);
                    let in_fd = libc::dup(slave_fd);
                    let out_fd = libc::dup(slave_fd);
                    let err_fd = libc::dup(slave_fd);
                    if in_fd < 0 || out_fd < 0 || err_fd < 0 {
                        let err = std::io::Error::last_os_error();
                        if in_fd >= 0 {
                            libc::close(in_fd);
                        }
                        if out_fd >= 0 {
                            libc::close(out_fd);
                        }
                        if err_fd >= 0 {
                            libc::close(err_fd);
                        }
                        libc::close(slave_fd);
                        libc::close(master_fd_raw);
                        return Err(PtyError::Io(err));
                    }

                    let mut cmd = Command::new(&spec.program);
                    cmd.args(&spec.args)
                        .current_dir(&spec.cwd)
                        .env_clear()
                        .envs(&spec.env)
                        .stdin(Stdio::from_raw_fd(in_fd))
                        .stdout(Stdio::from_raw_fd(out_fd))
                        .stderr(Stdio::from_raw_fd(err_fd));
                    cmd.pre_exec(|| {
                        libc::setsid();
                        let _ = libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                        Ok(())
                    });

                    let spawn_res = cmd.spawn();
                    libc::close(slave_fd);
                    match spawn_res {
                        Ok(child) => {
                            child_pid = child.id() as libc::pid_t;
                        }
                        Err(err) => {
                            libc::close(master_fd_raw);
                            return Err(PtyError::SpawnFailed(err.to_string()));
                        }
                    }
                }
            } else {
                let helper_c = CString::new(spec.helper_binary.as_os_str().as_bytes())
                    .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;
                let slave_str = CString::new(slave_fd.to_string())
                    .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;
                let cwd_c = CString::new(spec.cwd.as_os_str().as_bytes())
                    .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;
                let prog_c = CString::new(spec.program.as_bytes())
                    .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

                let mut argv_storage: Vec<CString> =
                    vec![helper_c.clone(), slave_str, cwd_c, prog_c];
                for a in &spec.args {
                    argv_storage.push(
                        CString::new(a.as_bytes())
                            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?,
                    );
                }
                let mut argv_ptrs: Vec<*mut libc::c_char> = argv_storage
                    .iter()
                    .map(|s| s.as_ptr() as *mut libc::c_char)
                    .collect();
                argv_ptrs.push(std::ptr::null_mut());

                let mut env_storage: Vec<CString> = Vec::with_capacity(spec.env.len());
                for (k, v) in &spec.env {
                    env_storage.push(
                        CString::new(format!("{k}={v}"))
                            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?,
                    );
                }
                let mut env_ptrs: Vec<*mut libc::c_char> = env_storage
                    .iter()
                    .map(|s| s.as_ptr() as *mut libc::c_char)
                    .collect();
                env_ptrs.push(std::ptr::null_mut());

                #[cfg(target_os = "android")]
                let rc = {
                    extern "C" {
                        fn posix_spawn(
                            pid: *mut libc::pid_t,
                            path: *const libc::c_char,
                            file_actions: *const libc::c_void,
                            attrp: *const libc::c_void,
                            argv: *const *mut libc::c_char,
                            envp: *const *mut libc::c_char,
                        ) -> libc::c_int;
                    }
                    posix_spawn(
                        &mut child_pid,
                        helper_c.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        argv_ptrs.as_ptr(),
                        env_ptrs.as_ptr(),
                    )
                };
                #[cfg(not(target_os = "android"))]
                let rc = libc::posix_spawn(
                    &mut child_pid,
                    helper_c.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    argv_ptrs.as_ptr(),
                    env_ptrs.as_ptr(),
                );
                // Close slave in parent regardless of spawn result
                libc::close(slave_fd);

                if rc != 0 {
                    libc::close(master_fd_raw);
                    return Err(PtyError::SpawnFailed(format!(
                        "posix_spawn failed with errno {rc}"
                    )));
                }
            }

            // Set master FD non-blocking so poll + read never stalls shutdown
            let flags = libc::fcntl(master_fd_raw, libc::F_GETFL);
            if flags >= 0 {
                let _ = libc::fcntl(master_fd_raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }

            let master_fd = Arc::new(OwnedMasterFd(master_fd_raw));
            let attached_fds: Arc<Mutex<Vec<libc::c_int>>> = Arc::new(Mutex::new(Vec::new()));
            let closed = Arc::new(AtomicBool::new(false));
            let user_closed = Arc::new(AtomicBool::new(false));
            let snapshot = Arc::new(Mutex::new(PtySnapshot {
                pty_id: pty_id.to_string(),
                workspace_id: spec.workspace_id.clone(),
                title: spec.title.clone(),
                cwd: spec.cwd.clone(),
                running: true,
                exit_code: 0,
                suspected_phantom_kill: false,
            }));

            // Background reader thread pumping PTY master output -> ring buffer + attached UI socketpairs + PortDetector,
            // then reaping the child process cleanly so zero zombies ever leak.
            let master_reader = Arc::clone(&master_fd);
            let ring_reader = Arc::clone(&ring);
            let clients_reader = Arc::clone(&attached_fds);
            let closed_reader = Arc::clone(&closed);
            let user_closed_reader = Arc::clone(&user_closed);
            let snap_reader = Arc::clone(&snapshot);
            let detectors_reader = Arc::clone(&self.port_detectors);
            let listener_reader = Arc::clone(&self.port_listener);
            let ws_id_reader = spec.workspace_id.clone();

            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let fd = master_reader.raw();
                while !closed_reader.load(Ordering::Acquire) {
                    let mut pfd = libc::pollfd {
                        fd,
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    let prc = libc::poll(&mut pfd, 1, 100);
                    if prc == 0 {
                        continue;
                    }
                    if prc < 0 {
                        let err = std::io::Error::last_os_error();
                        if err.kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                    if (pfd.revents & libc::POLLIN) != 0 {
                        let n = libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len());
                        if n <= 0 {
                            if n < 0 {
                                let err = std::io::Error::last_os_error();
                                if err.kind() == std::io::ErrorKind::Interrupted
                                    || err.kind() == std::io::ErrorKind::WouldBlock
                                {
                                    continue;
                                }
                            }
                            break;
                        }
                        let slice = &buf[..n as usize];
                        if let Ok(mut guard) = ring_reader.lock() {
                            guard.push_bytes(slice);
                        }
                        notify_ports_from_slice(
                            &detectors_reader,
                            &listener_reader,
                            &ws_id_reader,
                            slice,
                        );
                        if let Ok(mut clients) = clients_reader.lock() {
                            clients.retain(|&cfd| {
                                let sent = libc::send(
                                    cfd,
                                    slice.as_ptr() as *const libc::c_void,
                                    slice.len(),
                                    libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
                                );
                                if sent >= 0 {
                                    true
                                } else {
                                    let err = std::io::Error::last_os_error();
                                    // Keep transiently busy clients; evict broken sockets
                                    err.kind() == std::io::ErrorKind::WouldBlock
                                        || err.kind() == std::io::ErrorKind::Interrupted
                                }
                            });
                        }
                    } else if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
                        break;
                    }
                }

                // Signal EOF to attached UI clients
                if let Ok(mut clients) = clients_reader.lock() {
                    for cfd in clients.drain(..) {
                        let _ = libc::shutdown(cfd, libc::SHUT_WR);
                    }
                }

                // Reap child process cleanly (zero zombie processes)
                let (exit_code, sig) =
                    reap_unix_child(child_pid, user_closed_reader.load(Ordering::Acquire));
                let phantom = is_suspected_phantom_kill(
                    exit_code,
                    sig,
                    user_closed_reader.load(Ordering::Acquire),
                );
                if let Ok(mut s) = snap_reader.lock() {
                    s.running = false;
                    s.exit_code = exit_code;
                    s.suspected_phantom_kill = phantom;
                }
                closed_reader.store(true, Ordering::Release);
            });

            Ok(ActivePty {
                snapshot,
                ring,
                master_fd,
                child_pid,
                attached_fds,
                closed,
                user_closed,
            })
        }
    }

    #[cfg(not(unix))]
    fn spawn_host_windows(
        &self,
        pty_id: &str,
        spec: &PtySpawnSpec,
        ring: Arc<Mutex<PtyRingBuffer>>,
    ) -> Result<ActivePty, PtyError> {
        use std::io::Read;
        use std::process::{Command, Stdio};

        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(&spec.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| PtyError::SpawnFailed(e.to_string()))?;

        let child_stdin = child.stdin.take();

        if let Some(mut stdout) = child.stdout.take() {
            let ring_clone = Arc::clone(&ring);
            let detectors_clone = Arc::clone(&self.port_detectors);
            let listener_clone = Arc::clone(&self.port_listener);
            let ws_id_clone = spec.workspace_id.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = stdout.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let slice = &buf[..n];
                    if let Ok(mut guard) = ring_clone.lock() {
                        guard.push_bytes(slice);
                    }
                    notify_ports_from_slice(&detectors_clone, &listener_clone, &ws_id_clone, slice);
                }
            });
        }

        if let Some(mut stderr) = child.stderr.take() {
            let ring_clone = Arc::clone(&ring);
            let detectors_clone = Arc::clone(&self.port_detectors);
            let listener_clone = Arc::clone(&self.port_listener);
            let ws_id_clone = spec.workspace_id.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = stderr.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let slice = &buf[..n];
                    if let Ok(mut guard) = ring_clone.lock() {
                        guard.push_bytes(slice);
                    }
                    notify_ports_from_slice(&detectors_clone, &listener_clone, &ws_id_clone, slice);
                }
            });
        }

        let snapshot = Arc::new(Mutex::new(PtySnapshot {
            pty_id: pty_id.to_string(),
            workspace_id: spec.workspace_id.clone(),
            title: spec.title.clone(),
            cwd: spec.cwd.clone(),
            running: true,
            exit_code: 0,
            suspected_phantom_kill: false,
        }));

        Ok(ActivePty {
            snapshot,
            ring,
            child_handle: Some(child),
            child_stdin,
        })
    }

    pub fn resize(&self, pty_id: &str, cols: u16, rows: u16) -> Result<(), PtyError> {
        let map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;

        #[cfg(unix)]
        unsafe {
            let ws = libc::winsize {
                ws_row: rows.max(1),
                ws_col: cols.max(1),
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            let _ = libc::ioctl(active.master_fd.raw(), libc::TIOCSWINSZ as _, &ws);
        }
        #[cfg(not(unix))]
        {
            let _ = (active, cols, rows);
        }
        Ok(())
    }

    pub fn read_history(&self, pty_id: &str, max_bytes: usize) -> Result<Vec<u8>, PtyError> {
        let map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;
        let ring = active.ring.lock().map_err(|_| PtyError::LockPoisoned)?;
        Ok(ring.tail_bytes(max_bytes))
    }

    /// Sends an OS signal to the child process group (`-pgid`) on Unix or terminates on Windows.
    pub fn signal(&self, pty_id: &str, sig: i32) -> Result<(), PtyError> {
        let mut map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get_mut(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;

        #[cfg(unix)]
        unsafe {
            let _ = libc::kill(-active.child_pid, sig);
        }
        #[cfg(not(unix))]
        {
            if sig == 9 || sig == 15 {
                if let Some(child) = active.child_handle.as_mut() {
                    let _ = child.kill();
                }
            }
        }
        Ok(())
    }

    pub fn close(&self, pty_id: &str) -> Result<(), PtyError> {
        let removed = {
            let mut map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
            map.remove(pty_id)
        };
        if let Some(active) = removed {
            close_active_pty(active);
        }
        Ok(())
    }

    /// Gracefully closes all active PTY sessions (called on daemon shutdown).
    pub fn close_all(&self) {
        let drained: Vec<ActivePty> = {
            let Ok(mut map) = self.sessions.lock() else {
                return;
            };
            map.drain().map(|(_, v)| v).collect()
        };
        for active in drained {
            close_active_pty(active);
        }
    }

    /// Bridges a `core_end` socketpair FD bidirectionally with the PTY master FD:
    /// returns the current scrollback history (up to `max_history_bytes`), registers `core_end`
    /// to receive all live PTY output, and spawns a reader thread forwarding UI keystrokes
    /// from `core_end` into `master_fd`. Owns and closes `core_end` when UI disconnects.
    #[cfg(unix)]
    pub fn attach_bridge(
        &self,
        pty_id: &str,
        core_end: libc::c_int,
        max_history_bytes: usize,
    ) -> Result<Vec<u8>, PtyError> {
        let map = self.sessions.lock().map_err(|_| PtyError::LockPoisoned)?;
        let active = map
            .get(pty_id)
            .ok_or_else(|| PtyError::NotFound(pty_id.to_string()))?;

        let history = active
            .ring
            .lock()
            .map_err(|_| PtyError::LockPoisoned)?
            .tail_bytes(max_history_bytes);

        let master_fd = Arc::clone(&active.master_fd);
        let attached_fds = Arc::clone(&active.attached_fds);
        let closed = Arc::clone(&active.closed);

        if let Ok(mut clients) = attached_fds.lock() {
            clients.push(core_end);
        }

        // Pump keystrokes from UI (`core_end`) -> PTY master (`master_fd`).
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while !closed.load(Ordering::Acquire) {
                let mut pfd = libc::pollfd {
                    fd: core_end,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let prc = unsafe { libc::poll(&mut pfd, 1, 100) };
                if prc == 0 {
                    continue;
                }
                if prc < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if (pfd.revents & libc::POLLIN) != 0 {
                    let n = unsafe {
                        libc::read(
                            core_end,
                            buf.as_mut_ptr() as *mut libc::c_void,
                            buf.len(),
                        )
                    };
                    if n <= 0 {
                        if n < 0 {
                            let err = std::io::Error::last_os_error();
                            if err.kind() == std::io::ErrorKind::Interrupted
                                || err.kind() == std::io::ErrorKind::WouldBlock
                            {
                                continue;
                            }
                        }
                        break;
                    }
                    let mut written = 0usize;
                    let total = n as usize;
                    let mfd = master_fd.raw();
                    while written < total && !closed.load(Ordering::Acquire) {
                        let w = unsafe {
                            libc::write(
                                mfd,
                                buf[written..].as_ptr() as *const libc::c_void,
                                total - written,
                            )
                        };
                        if w < 0 {
                            let err = std::io::Error::last_os_error();
                            if err.kind() == std::io::ErrorKind::Interrupted {
                                continue;
                            }
                            if err.kind() == std::io::ErrorKind::WouldBlock {
                                std::thread::sleep(std::time::Duration::from_millis(2));
                                continue;
                            }
                            break;
                        }
                        if w == 0 {
                            break;
                        }
                        written += w as usize;
                    }
                } else if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
                    break;
                }
            }
            if let Ok(mut clients) = attached_fds.lock() {
                clients.retain(|&fd| fd != core_end);
            }
            unsafe {
                libc::close(core_end);
            }
        });

        Ok(history)
    }

    /// Creates a `socketpair(AF_UNIX, SOCK_STREAM)` and returns `(core_end_fd, ui_end_fd)`
    /// for zero-copy `SCM_RIGHTS` FD transfer to Android `TerminalView`.
    #[cfg(unix)]
    pub fn create_attach_socketpair() -> Result<(libc::c_int, libc::c_int), PtyError> {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: Standard POSIX socketpair syscall.
        let rc = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
                0,
                fds.as_mut_ptr(),
            )
        };
        if rc != 0 {
            return Err(PtyError::Io(std::io::Error::last_os_error()));
        }
        Ok((fds[0], fds[1]))
    }
}

#[cfg_attr(unix, allow(unused_mut))]
fn close_active_pty(mut active: ActivePty) {
    #[cfg(unix)]
    unsafe {
        active.user_closed.store(true, Ordering::SeqCst);
        active.closed.store(true, Ordering::SeqCst);
        if let Ok(mut clients) = active.attached_fds.lock() {
            for fd in clients.drain(..) {
                let _ = libc::shutdown(fd, libc::SHUT_RDWR);
            }
        }
        let _ = libc::kill(-active.child_pid, libc::SIGTERM);
        // Reader thread reaps child_pid and closes master_fd once all Arc<OwnedMasterFd> drop.
    }
    #[cfg(not(unix))]
    {
        drop(active.child_stdin.take());
        if let Some(mut child) = active.child_handle.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(unix)]
unsafe fn reap_unix_child(pid: libc::pid_t, escalate_kill: bool) -> (i32, Option<i32>) {
    let mut status: libc::c_int = 0;
    for attempt in 0..20 {
        let r = libc::waitpid(pid, &mut status, libc::WNOHANG);
        if r == pid {
            return decode_wait_status(status);
        }
        if r < 0 {
            return (0, None);
        }
        if escalate_kill && attempt == 5 {
            let _ = libc::kill(-pid, libc::SIGKILL);
            let _ = libc::kill(pid, libc::SIGKILL);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if escalate_kill {
        let _ = libc::kill(-pid, libc::SIGKILL);
        let _ = libc::kill(pid, libc::SIGKILL);
        let r = libc::waitpid(pid, &mut status, 0);
        if r == pid {
            return decode_wait_status(status);
        }
    }
    (0, None)
}

#[cfg(unix)]
fn decode_wait_status(status: libc::c_int) -> (i32, Option<i32>) {
    if libc::WIFEXITED(status) {
        (libc::WEXITSTATUS(status), None)
    } else if libc::WIFSIGNALED(status) {
        let sig = libc::WTERMSIG(status);
        (128 + sig, Some(sig))
    } else {
        (1, None)
    }
}

fn notify_ports_from_slice(
    detectors: &Arc<Mutex<HashMap<String, PortDetector>>>,
    listener: &Arc<Mutex<Option<PortListenerCallback>>>,
    workspace_id: &str,
    slice: &[u8],
) {
    let text = String::from_utf8_lossy(slice);
    let updated = {
        let Ok(mut map) = detectors.lock() else {
            return;
        };
        let detector = map.entry(workspace_id.to_string()).or_default();
        let newly = detector.feed_chunk(&text);
        if newly.is_empty() {
            None
        } else {
            Some(detector.list())
        }
    };
    if let Some(ports) = updated {
        let cb_opt = listener.lock().ok().and_then(|g| g.clone());
        if let Some(cb) = cb_opt {
            cb(workspace_id, &ports);
        }
    }
}

/// Sends a single file descriptor over a Unix domain socket via `SCM_RIGHTS`.
#[cfg(unix)]
pub fn send_fd_scm_rights(socket_fd: libc::c_int, fd_to_send: libc::c_int) -> std::io::Result<()> {
    use std::mem;

    let mut dummy = [1u8; 1];
    let mut iov = libc::iovec {
        iov_base: dummy.as_mut_ptr() as *mut libc::c_void,
        iov_len: dummy.len(),
    };

    // SAFETY: Properly aligned ancillary control message buffer for 1 c_int FD.
    unsafe {
        let cmsg_space = libc::CMSG_SPACE(mem::size_of::<libc::c_int>() as u32) as usize;
        let mut cmsg_buf = vec![0u8; cmsg_space];

        let mut msg: libc::msghdr = mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cmsg_buf.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = cmsg_space as _;

        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        if cmsg.is_null() {
            return Err(std::io::Error::other("CMSG_FIRSTHDR returned null"));
        }
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(mem::size_of::<libc::c_int>() as u32) as _;

        let data_ptr = libc::CMSG_DATA(cmsg) as *mut libc::c_int;
        std::ptr::write_unaligned(data_ptr, fd_to_send);

        let sent = libc::sendmsg(socket_fd, &msg, 0);
        if sent < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
