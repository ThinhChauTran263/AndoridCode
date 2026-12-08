use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::{
    AndroidRuntimePaths, BackendError, BackendKind, CommandOutput, CommandSpec, ExecutionBackend,
    FileSlice, LineRange,
};

/// Allowlisted environment keys permitted from caller `extra_env` (secrets strictly excluded).
const SAFE_EXTRA_ENV_PREFIXES: &[&str] = &[
    "PORT",
    "HOST",
    "NODE_ENV",
    "VITE_",
    "NEXT_",
    "PYTHONUNBUFFERED",
    "PYTHONDONTWRITEBYTECODE",
    "RUST_BACKTRACE",
    "TERM",
    "COLORTERM",
    "NO_COLOR",
    "FORCE_COLOR",
    "GIT_AUTHOR_",
    "GIT_COMMITTER_",
];

pub struct LocalPackBackend {
    paths: AndroidRuntimePaths,
    degraded_mode: Arc<AtomicBool>,
}

impl LocalPackBackend {
    pub fn new(paths: AndroidRuntimePaths) -> Self {
        Self {
            paths,
            degraded_mode: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn paths(&self) -> &AndroidRuntimePaths {
        &self.paths
    }

    pub fn set_degraded_mode(&self, degraded: bool) {
        self.degraded_mode.store(degraded, Ordering::Relaxed);
    }

    fn is_safe_extra_key(key: &str) -> bool {
        let upper = key.to_ascii_uppercase();
        if upper.contains("SECRET")
            || upper.contains("TOKEN")
            || upper.contains("API_KEY")
            || upper.contains("PASSWORD")
            || upper.contains("CREDENTIAL")
            || upper.contains("AUTH")
        {
            return false;
        }
        SAFE_EXTRA_ENV_PREFIXES
            .iter()
            .any(|prefix| upper == *prefix || upper.starts_with(prefix))
    }
}

#[async_trait]
impl ExecutionBackend for LocalPackBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::LocalPack
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let prefix = self.paths.prefix_dir();
        let home = self.paths.home_dir();
        let tmp = self.paths.tmp_dir();

        let prefix_bin = prefix.join("bin");
        let path_val = if cfg!(windows) {
            std::env::var("PATH").unwrap_or_default()
        } else {
            format!(
                "{}:/system/bin:/system/xbin",
                prefix_bin.to_string_lossy()
            )
        };

        env.insert("PREFIX".to_string(), prefix.to_string_lossy().into_owned());
        env.insert("HOME".to_string(), home.to_string_lossy().into_owned());
        env.insert("TMPDIR".to_string(), tmp.to_string_lossy().into_owned());
        env.insert("PATH".to_string(), path_val);
        env.insert("TERM".to_string(), "xterm-256color".to_string());
        env.insert("LANG".to_string(), "en_US.UTF-8".to_string());

        let cert_pem = prefix.join("etc").join("tls").join("cert.pem");
        if cert_pem.exists() {
            let cert_str = cert_pem.to_string_lossy().into_owned();
            env.insert("SSL_CERT_FILE".to_string(), cert_str.clone());
            env.insert("NODE_EXTRA_CA_CERTS".to_string(), cert_str.clone());
            env.insert("GIT_SSL_CAINFO".to_string(), cert_str);
        }

        let termux_exec = self.paths.termux_exec_preload_path();
        if termux_exec.exists() {
            env.insert(
                "LD_PRELOAD".to_string(),
                termux_exec.to_string_lossy().into_owned(),
            );
        }

        let esbuild_bin = prefix_bin.join("esbuild");
        if esbuild_bin.exists() {
            env.insert(
                "ESBUILD_BINARY_PATH".to_string(),
                esbuild_bin.to_string_lossy().into_owned(),
            );
        }

        // Mobile memory / thermal guardrails
        let max_heap_mb = if self.degraded_mode.load(Ordering::Relaxed) {
            "384"
        } else {
            "512"
        };
        env.insert(
            "NODE_OPTIONS".to_string(),
            format!("--max-old-space-size={max_heap_mb}"),
        );
        env.insert("UV_THREADPOOL_SIZE".to_string(), "2".to_string());
        env.insert("MAKEFLAGS".to_string(), "-j2".to_string());

        for (k, v) in extra_env {
            if Self::is_safe_extra_key(k) {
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
        let env = self.build_child_env(&spec.extra_env);
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(&env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let child = cmd.spawn()?;
        let wait_fut = child.wait_with_output();

        tokio::select! {
            _ = cancel.cancelled() => {
                Ok(CommandOutput {
                    exit_code: 130,
                    stdout: String::new(),
                    stderr: "cancelled by user".to_string(),
                    timed_out: false,
                    cancelled: true,
                    suspected_phantom_kill: false,
                })
            }
            res = tokio::time::timeout(spec.timeout, wait_fut) => {
                match res {
                    Err(_) => Ok(CommandOutput {
                        exit_code: 124,
                        stdout: String::new(),
                        stderr: format!("command timed out after {}s", spec.timeout.as_secs()),
                        timed_out: true,
                        cancelled: false,
                        suspected_phantom_kill: false,
                    }),
                    Ok(Err(e)) => Err(BackendError::Io(e)),
                    Ok(Ok(out)) => {
                        let code = out.status.code().unwrap_or(137);
                        #[cfg(unix)]
                        let suspected_phantom = {
                            use std::os::unix::process::ExitStatusExt;
                            out.status.signal() == Some(libc::SIGKILL)
                        };
                        #[cfg(not(unix))]
                        let suspected_phantom = false;

                        Ok(CommandOutput {
                            exit_code: code,
                            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                            timed_out: false,
                            cancelled: false,
                            suspected_phantom_kill: suspected_phantom,
                        })
                    }
                }
            }
        }
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        let bytes = tokio::fs::read(canonical_path).await?;
        let digest = hex::encode(Sha256::digest(&bytes));
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let all_lines: Vec<&str> = text.lines().collect();
        let total_lines = all_lines.len();

        let content = match range {
            Some(r) => {
                let start = r.start_line.saturating_sub(1).min(total_lines);
                let end = start.saturating_add(r.limit_lines).min(total_lines);
                all_lines[start..end].join("\n")
            }
            None => text,
        };

        Ok(FileSlice {
            content,
            total_lines,
            sha256: digest,
        })
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        if let Some(parent) = canonical_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(canonical_path, content).await?;
        Ok(())
    }
}
