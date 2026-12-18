//! P2-06: `ProotLinuxBackend` (Tier 2A, `sideload` only, Design 3.1 / Appendix C.1-C.3).
//!
//! Launches a Debian trixie arm64 rootfs through `libproot.so` shipped as a sideload-only 16KB-aligned
//! `jniLibs` entry (I-1, I-3). The Play flavor never exposes this backend (`PLAY_ALLOWED` is not set).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::local_pack::{is_safe_extra_env_key, read_local_file_slice, write_local_file_atomic};
use crate::oci::{OciLayout, OciPuller, OciRegistry};
use crate::{
    AndroidRuntimePaths, BackendError, BackendErrorCode, BackendKind, Capabilities, CommandOutput,
    CommandSpec, DistributionFlavor, ExecutionBackend, FileSlice, LineRange, RuntimeBackendStatus,
    SetupStep,
};

/// Fake kernel release reported to the guest (`uname -r`).
pub const PROOT_KERNEL_RELEASE: &str = "6.1.0-androidcode";
/// `setup_version` written by `ac-setup-debian.sh`; the backend is Ready only at or above it.
pub const PROOT_SETUP_VERSION: u64 = 3;
/// `/proc` files that Android denies to apps; replaced by bind-mounted fakes.
pub const FAKE_PROC_FILES: &[&str] = &["loadavg", "stat", "uptime", "version", "vmstat"];
/// Tools installable inside the guest through `ac-install`.
pub const AC_INSTALL_TOOLS: &[&str] = &[
    "node", "python", "go", "rust", "java", "php", "postgres", "redis", "bun",
];

const GUEST_PATH: &str =
    "/opt/node-22/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// First-boot provisioning script run inside the guest (Design C.2).
pub const AC_SETUP_DEBIAN_SH: &str = r##"#!/bin/bash
# ac-setup-debian.sh - first-boot provisioning inside PRoot Debian trixie.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

# DNS: Android gives no resolv.conf to the guest.
echo 'nameserver 1.1.1.1' > /etc/resolv.conf
echo 'nameserver 8.8.8.8' >> /etc/resolv.conf

# apt cannot drop to the _apt user under PRoot fake root.
mkdir -p /etc/apt/apt.conf.d /etc/dpkg/dpkg.cfg.d
echo 'APT::Sandbox::User "root";' > /etc/apt/apt.conf.d/01androidcode

# Keep the rootfs small: no docs, no man pages.
echo 'path-exclude /usr/share/doc/*' > /etc/dpkg/dpkg.cfg.d/01androidcode-nodoc
echo 'path-exclude /usr/share/man/*' >> /etc/dpkg/dpkg.cfg.d/01androidcode-nodoc

apt-get update
apt-get install -y --no-install-recommends ca-certificates curl git build-essential xz-utils unzip procps
apt-get clean

cat > /etc/androidcode-setup.json <<'EOF'
{"setup_version": 3}
EOF
echo 'ac-setup-debian: done'
"##;

/// In-guest tool installer. Tarball installs are SHA-256 verified; apt installs rely on apt signatures.
pub const AC_INSTALL_SH: &str = r##"#!/bin/bash
# ac-install <tool> - install a development tool inside the guest (arm64).
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

NODE_VERSION=22.12.0
GO_VERSION=1.23.4
BUN_VERSION=1.1.38

fetch_verified() {
  # fetch_verified <url> <expected_sha256> <dest>
  curl -fsSL -o "$3" "$1"
  actual=$(sha256sum "$3" | cut -d' ' -f1)
  if [ "$actual" != "$2" ]; then
    echo "ac-install: SHA-256 mismatch for $1" >&2
    rm -f "$3"
    exit 1
  fi
}

case "${1:-}" in
  node)
    base="https://nodejs.org/dist/v${NODE_VERSION}"
    curl -fsSL -o /tmp/SHASUMS256.txt "$base/SHASUMS256.txt"
    name="node-v${NODE_VERSION}-linux-arm64.tar.xz"
    sum=$(grep " ${name}$" /tmp/SHASUMS256.txt | cut -d' ' -f1)
    [ -n "$sum" ] || { echo 'ac-install: no checksum for node' >&2; exit 1; }
    fetch_verified "$base/$name" "$sum" /tmp/node.tar.xz
    mkdir -p /opt/node-22
    tar -xJf /tmp/node.tar.xz -C /opt/node-22 --strip-components=1
    rm -f /tmp/node.tar.xz /tmp/SHASUMS256.txt
    ;;
  go)
    name="go${GO_VERSION}.linux-arm64.tar.gz"
    sum=$(curl -fsSL "https://dl.google.com/go/${name}.sha256")
    fetch_verified "https://dl.google.com/go/${name}" "$sum" /tmp/go.tar.gz
    rm -rf /usr/local/go
    tar -xzf /tmp/go.tar.gz -C /usr/local
    ln -sf /usr/local/go/bin/go /usr/local/bin/go
    rm -f /tmp/go.tar.gz
    ;;
  bun)
    base="https://github.com/oven-sh/bun/releases/download/bun-v${BUN_VERSION}"
    curl -fsSL -o /tmp/SHASUMS256.txt "$base/SHASUMS256.txt"
    sum=$(grep ' bun-linux-aarch64.zip$' /tmp/SHASUMS256.txt | cut -d' ' -f1)
    [ -n "$sum" ] || { echo 'ac-install: no checksum for bun' >&2; exit 1; }
    fetch_verified "$base/bun-linux-aarch64.zip" "$sum" /tmp/bun.zip
    unzip -o -j /tmp/bun.zip 'bun-linux-aarch64/bun' -d /usr/local/bin
    chmod 755 /usr/local/bin/bun
    rm -f /tmp/bun.zip /tmp/SHASUMS256.txt
    ;;
  python)   apt-get install -y --no-install-recommends python3 python3-venv python3-pip ;;
  rust)     apt-get install -y --no-install-recommends rustc cargo ;;
  java)     apt-get install -y --no-install-recommends default-jdk-headless ;;
  php)      apt-get install -y --no-install-recommends php-cli ;;
  postgres) apt-get install -y --no-install-recommends postgresql ;;
  redis)    apt-get install -y --no-install-recommends redis-server ;;
  *)
    echo 'usage: ac-install node|python|go|rust|java|php|postgres|redis|bun' >&2
    exit 1
    ;;
esac
echo "ac-install: ${1} done"
"##;

/// Install recipe metadata for one `ac-install` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcInstallRecipe {
    pub tool: &'static str,
    /// True when the recipe downloads a tarball/zip that is verified with SHA-256 before extraction.
    pub verifies_sha256: bool,
}

/// Looks up the install recipe for `tool`.
pub fn ac_install_recipe(tool: &str) -> Option<AcInstallRecipe> {
    let name = AC_INSTALL_TOOLS.iter().find(|t| **t == tool)?;
    Some(AcInstallRecipe {
        tool: name,
        verifies_sha256: matches!(*name, "node" | "go" | "bun"),
    })
}

/// Full `ac-install` shell script.
pub fn ac_install_script() -> &'static str {
    AC_INSTALL_SH
}

/// Verifies `data` against a lowercase/uppercase hex SHA-256 digest.
pub fn verify_sha256(data: &[u8], expected_hex: &str) -> Result<(), BackendError> {
    use sha2::Digest;
    let actual = hex::encode(sha2::Sha256::digest(data));
    if actual.eq_ignore_ascii_case(expected_hex.trim()) {
        Ok(())
    } else {
        Err(BackendError::coded(
            BackendErrorCode::IntegrityFailed,
            "SHA-256 mismatch for downloaded artifact",
        ))
    }
}

fn fake_proc_body(name: &str) -> String {
    match name {
        "loadavg" => "0.00 0.00 0.00 1/100 1\n".to_string(),
        "stat" => "cpu  0 0 0 0 0 0 0 0 0 0\ncpu0 0 0 0 0 0 0 0 0 0 0\nintr 0\nctxt 0\nbtime 0\nprocesses 1\nprocs_running 1\nprocs_blocked 0\n".to_string(),
        "uptime" => "1000.00 1000.00\n".to_string(),
        "version" => format!("Linux version {PROOT_KERNEL_RELEASE} (androidcode@proot) (gcc) #1 SMP\n"),
        _ => "nr_free_pages 100000\nnr_inactive_anon 0\nnr_active_anon 0\n".to_string(),
    }
}

/// Writes the five fake `/proc` files (idempotent).
pub fn write_fake_proc(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for name in FAKE_PROC_FILES {
        std::fs::write(dir.join(name), fake_proc_body(name))?;
    }
    Ok(())
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Fully resolved PRoot invocation.
#[derive(Debug, Clone)]
pub struct ProotLaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

/// On-device layout of the PRoot runtime.
#[derive(Debug, Clone)]
pub struct ProotLayout {
    native_lib_dir: PathBuf,
    base: PathBuf,
}

impl ProotLayout {
    pub fn new(paths: &AndroidRuntimePaths) -> Self {
        Self {
            native_lib_dir: paths.native_lib_dir.clone(),
            base: paths.files_dir.join("proot"),
        }
    }

    pub fn libproot(&self) -> PathBuf {
        self.native_lib_dir.join("libproot.so")
    }

    pub fn loader(&self) -> PathBuf {
        self.native_lib_dir.join("libproot-loader.so")
    }

    pub fn rootfs(&self) -> PathBuf {
        self.base.join("debian-trixie").join("rootfs")
    }

    pub fn fake_proc_dir(&self) -> PathBuf {
        self.base.join("fake-proc")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.base.join("tmp")
    }

    pub fn shm_dir(&self) -> PathBuf {
        self.base.join("shm")
    }

    pub fn setup_marker(&self) -> PathBuf {
        self.rootfs().join("etc").join("androidcode-setup.json")
    }

    /// Builds the PRoot argv/env per Design C.1. `extra_env` is filtered through the secret-safe allowlist.
    pub fn launch(
        &self,
        workspace: &Path,
        program: &str,
        args: &[String],
        extra_env: &BTreeMap<String, String>,
        no_seccomp: bool,
    ) -> ProotLaunch {
        let mut a: Vec<String> = vec![
            "--kill-on-exit".into(),
            "--link2symlink".into(),
            "--sysvipc".into(),
            "-0".into(),
            "-L".into(),
            format!("--kernel-release={PROOT_KERNEL_RELEASE}"),
            "-r".into(),
            s(&self.rootfs()),
            "-w".into(),
            "/workspace".into(),
        ];
        let mut bind = |spec: String| {
            a.push("-b".into());
            a.push(spec);
        };
        bind("/dev".into());
        bind("/proc".into());
        bind("/sys".into());
        for name in FAKE_PROC_FILES {
            bind(format!(
                "{}:/proc/{name}",
                s(&self.fake_proc_dir().join(name))
            ));
        }
        bind(format!("{}:/workspace", s(workspace)));
        bind(format!("{}:/dev/shm", s(&self.shm_dir())));
        bind("/dev/urandom:/dev/random".into());

        a.extend([
            "/usr/bin/env".to_string(),
            "-i".to_string(),
            "HOME=/root".to_string(),
            "USER=root".to_string(),
            "TMPDIR=/tmp".to_string(),
            "LANG=C.UTF-8".to_string(),
            "TERM=xterm-256color".to_string(),
            format!("PATH={GUEST_PATH}"),
        ]);
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                a.push(format!("{k}={v}"));
            }
        }
        a.push(program.to_string());
        a.extend(args.iter().cloned());

        let mut env = BTreeMap::new();
        env.insert("PROOT_LOADER".to_string(), s(&self.loader()));
        env.insert("PROOT_TMP_DIR".to_string(), s(&self.tmp_dir()));
        env.insert("LD_LIBRARY_PATH".to_string(), s(&self.native_lib_dir));
        if no_seccomp {
            env.insert("PROOT_NO_SECCOMP".to_string(), "1".to_string());
        }
        ProotLaunch {
            program: self.libproot(),
            args: a,
            env,
        }
    }
}

fn cancelled_output() -> CommandOutput {
    CommandOutput {
        exit_code: 130,
        stdout: String::new(),
        stderr: "cancelled by user".to_string(),
        timed_out: false,
        cancelled: true,
        suspected_phantom_kill: false,
    }
}

/// BUG-16: SIGKILL the whole process group led by proot (`pgid` = proot's pid, set via `process_group(0)`).
/// Called before the child is dropped/reaped, so the group id cannot have been reused yet.
fn kill_process_group(pgid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pgid) = pgid.and_then(|p| libc::pid_t::try_from(p).ok()) {
        if pgid > 0 {
            // SAFETY: killpg only delivers a signal to the group this backend created; no memory is touched.
            unsafe {
                libc::killpg(pgid, libc::SIGKILL);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = pgid;
}

/// Tier 2A backend: Debian trixie under PRoot (sideload only).
pub struct ProotLinuxBackend {
    paths: AndroidRuntimePaths,
    flavor: DistributionFlavor,
    no_seccomp: AtomicBool,
}

impl ProotLinuxBackend {
    pub fn new(paths: AndroidRuntimePaths, flavor: DistributionFlavor) -> Self {
        Self {
            paths,
            flavor,
            no_seccomp: AtomicBool::new(false),
        }
    }

    pub fn layout(&self) -> ProotLayout {
        ProotLayout::new(&self.paths)
    }

    /// Enables the `PROOT_NO_SECCOMP=1` fallback for devices where seccomp acceleration misbehaves.
    pub fn set_no_seccomp(&self, enabled: bool) {
        self.no_seccomp.store(enabled, Ordering::Relaxed);
    }

    /// Writes `ac-setup-debian` and `ac-install` into the rootfs (`/usr/local/bin`).
    pub fn install_guest_scripts(&self) -> std::io::Result<()> {
        let bin = self.layout().rootfs().join("usr").join("local").join("bin");
        std::fs::create_dir_all(&bin)?;
        for (name, body) in [
            ("ac-setup-debian", AC_SETUP_DEBIAN_SH),
            ("ac-install", AC_INSTALL_SH),
        ] {
            let path = bin.join(name);
            std::fs::write(&path, body)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        Ok(())
    }

    /// C14 / P2-07: the production caller of [`OciPuller`]. Pulls `repository:reference` (digest-verified,
    /// I-7), moves the resulting rootfs to [`ProotLayout::rootfs`] and installs the guest scripts.
    ///
    /// It never writes the setup marker: that is `ac-setup-debian`'s job inside the guest, so the backend
    /// stays `NeedsSetup` until the guest really ran it. Refused in the `play` flavor before any I/O (I-1).
    pub async fn provision(
        &self,
        registry: Arc<dyn OciRegistry>,
        repository: &str,
        reference: &str,
    ) -> Result<(), BackendError> {
        if self.flavor == DistributionFlavor::Play {
            return Err(BackendError::coded(
                BackendErrorCode::NotAllowedInFlavor,
                "PRoot Linux backend is sideload-only",
            ));
        }
        let puller = OciPuller::new(OciLayout::new(self.paths.files_dir.join("linux")), registry);
        let image = puller.pull(repository, reference).await?;
        let from = image.rootfs_dir;
        let dest = self.layout().rootfs();
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if dest.exists() {
                std::fs::remove_dir_all(&dest)?;
            }
            std::fs::rename(&from, &dest)
        })
        .await
        .map_err(|e| BackendError::Exec(format!("provision task failed: {e}")))??;
        self.install_guest_scripts()?;
        Ok(())
    }

    fn is_setup_complete(&self) -> bool {
        let layout = self.layout();
        if !layout.libproot().is_file() {
            return false;
        }
        let Ok(raw) = std::fs::read_to_string(layout.setup_marker()) else {
            return false;
        };
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("setup_version").and_then(serde_json::Value::as_u64))
            .is_some_and(|ver| ver >= PROOT_SETUP_VERSION)
    }

    fn ensure_runnable(&self) -> Result<(), BackendError> {
        if self.flavor == DistributionFlavor::Play {
            return Err(BackendError::coded(
                BackendErrorCode::NotAllowedInFlavor,
                "PRoot Linux backend is sideload-only",
            ));
        }
        if !self.is_setup_complete() {
            return Err(BackendError::coded(
                BackendErrorCode::SetupRequired,
                "PRoot Debian rootfs is not provisioned; run ac-setup-debian first",
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl ExecutionBackend for ProotLinuxBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::ProotLinux
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::GLIBC
            | Capabilities::APT
            | Capabilities::NODE
            | Capabilities::PYTHON
            | Capabilities::LOCAL_FS
            | Capabilities::OFFLINE
    }

    async fn status(&self) -> RuntimeBackendStatus {
        if self.flavor == DistributionFlavor::Play {
            return RuntimeBackendStatus::Error {
                code: BackendErrorCode::NotAllowedInFlavor,
                message: "PRoot Linux backend is sideload-only".to_string(),
            };
        }
        if self.is_setup_complete() {
            RuntimeBackendStatus::Ready
        } else {
            RuntimeBackendStatus::NeedsSetup {
                steps: vec![SetupStep {
                    title: "Provision PRoot Debian".to_string(),
                    description:
                        "Download the Debian trixie arm64 rootfs and run ac-setup-debian.sh."
                            .to_string(),
                    command_hint: Some("ac-setup-debian".to_string()),
                }],
            }
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("HOME".to_string(), "/root".to_string());
        env.insert("PATH".to_string(), GUEST_PATH.to_string());
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        self.ensure_runnable()?;
        if cancel.is_cancelled() {
            return Ok(cancelled_output());
        }
        let layout = self.layout();
        write_fake_proc(&layout.fake_proc_dir())?;
        std::fs::create_dir_all(layout.tmp_dir())?;
        std::fs::create_dir_all(layout.shm_dir())?;
        let launch = layout.launch(
            &spec.cwd,
            &spec.program,
            &spec.args,
            &spec.extra_env,
            self.no_seccomp.load(Ordering::Relaxed),
        );
        let mut cmd = Command::new(&launch.program);
        cmd.args(&launch.args)
            .env_clear()
            .envs(&launch.env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // BUG-16: proot ignores SIGTERM and a SIGKILL to proot alone orphans its tracees, so it runs as the
        // leader of its own process group and the whole group is killed on timeout / cancel.
        #[cfg(unix)]
        cmd.process_group(0);
        let child = cmd.spawn()?;
        let pgid = child.id();
        let wait_fut = child.wait_with_output();
        tokio::select! {
            _ = cancel.cancelled() => {
                kill_process_group(pgid);
                Ok(cancelled_output())
            }
            res = tokio::time::timeout(spec.timeout, wait_fut) => match res {
                Err(_) => {
                    kill_process_group(pgid);
                    Ok(CommandOutput {
                        exit_code: 124,
                        stdout: String::new(),
                        stderr: format!("command timed out after {}s", spec.timeout.as_secs()),
                        timed_out: true,
                        cancelled: false,
                        suspected_phantom_kill: false,
                    })
                }
                Ok(Err(e)) => Err(BackendError::Io(e)),
                Ok(Ok(out)) => {
                    #[cfg(unix)]
                    let phantom = {
                        use std::os::unix::process::ExitStatusExt;
                        out.status.signal() == Some(libc::SIGKILL)
                    };
                    #[cfg(not(unix))]
                    let phantom = false;
                    Ok(CommandOutput {
                        exit_code: out.status.code().unwrap_or(137),
                        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                        timed_out: false,
                        cancelled: false,
                        suspected_phantom_kill: phantom,
                    })
                }
            }
        }
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}
