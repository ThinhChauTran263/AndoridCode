//! Runs container commands on the remote host through `SshCore::exec` (never on this machine).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::ssh::session::shell_escape;
use crate::{CommandOutput, SshCore};

use super::command::ContainerCommand;
use super::spec::{ContainerSpec, ImagePolicy, ImageRef};
use super::{ContainerError, ContainerRuntime, RuntimeAvailability, RuntimeProbe};

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const MOUNT_CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const PULL_TIMEOUT: Duration = Duration::from_secs(900);

/// Result of a pull. `digest_verified` is `true` only when the image was pinned and the host's
/// `RepoDigests` contained the expected digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullOutcome {
    pub reference: String,
    pub digest_verified: bool,
    pub repo_digests: Vec<String>,
}

pub struct ContainerHost {
    core: Arc<SshCore>,
}

fn sh_c(script: &str) -> String {
    format!("sh -c {}", shell_escape(script))
}

fn clip(text: &str) -> String {
    text.trim().chars().take(2000).collect()
}

fn expect_success(
    command: &'static str,
    out: CommandOutput,
) -> Result<CommandOutput, ContainerError> {
    if out.timed_out || out.cancelled || out.exit_code != 0 {
        let stderr = if out.timed_out {
            "timed out".to_string()
        } else {
            clip(&out.stderr)
        };
        return Err(ContainerError::CommandFailed {
            command,
            exit_code: out.exit_code,
            stderr,
        });
    }
    Ok(out)
}

fn unusable_detail(out: &CommandOutput) -> String {
    if out.timed_out {
        return "timed out".to_string();
    }
    match out.stderr.lines().find(|l| !l.trim().is_empty()) {
        Some(line) => clip(line),
        None => format!("exit code {}", out.exit_code),
    }
}

/// Shell script (run via `sh -c`) re-checking every mount on the host (I-6): the workspace root
/// must be a directory, every source must exist, and its symlink-resolved path must stay inside
/// the resolved root. Exit 3 = missing (`MISSING <i>`), 4 = root, 5 = escape (`ESCAPE <i>`).
/// Residual risk: check-then-run is not atomic (a symlink swapped in between is not caught).
fn mount_check_script(spec: &ContainerSpec) -> String {
    let root = shell_escape(spec.root());
    let mut parts = vec![format!(
        "r=$(readlink -f -- {root}) && [ -d \"$r\" ] || {{ echo ROOT; exit 4; }}"
    )];
    for (i, m) in spec.mounts.iter().enumerate() {
        let src = shell_escape(&spec.host_source(m));
        parts.push(format!("[ -e {src} ] || {{ echo MISSING {i}; exit 3; }}"));
        parts.push(format!("p=$(readlink -f -- {src})"));
        parts.push(format!(
            "case \"$p\" in \"$r\"|\"$r\"/*) ;; *) echo ESCAPE {i}; exit 5;; esac"
        ));
    }
    parts.join("; ")
}

impl ContainerHost {
    pub fn new(core: Arc<SshCore>) -> Self {
        Self { core }
    }

    async fn sh(&self, cmd: &str, timeout: Duration) -> Result<CommandOutput, ContainerError> {
        self.core
            .exec(cmd, &BTreeMap::new(), timeout, CancellationToken::new())
            .await
            .map_err(|e| ContainerError::Host(e.to_string()))
    }

    async fn run(
        &self,
        cmd: &ContainerCommand,
        timeout: Duration,
    ) -> Result<CommandOutput, ContainerError> {
        self.sh(&cmd.to_shell(), timeout).await
    }

    async fn cli_present(&self, bin: &str) -> Result<Option<bool>, ContainerError> {
        let out = self
            .sh(&sh_c(&format!("command -v {bin}")), PROBE_TIMEOUT)
            .await?;
        if out.timed_out {
            return Ok(None);
        }
        Ok(Some(out.exit_code == 0))
    }

    async fn probe_one(
        &self,
        runtime: ContainerRuntime,
    ) -> Result<RuntimeAvailability, ContainerError> {
        let Some(bin) = runtime.cli_name() else {
            return Ok(RuntimeAvailability::Absent);
        };
        match self.cli_present(bin).await? {
            Some(true) => {}
            Some(false) => return Ok(RuntimeAvailability::Absent),
            None => {
                return Ok(RuntimeAvailability::Unusable {
                    detail: "timed out looking for the CLI".into(),
                })
            }
        }
        let out = self.run(&runtime.version_command()?, PROBE_TIMEOUT).await?;
        let version = out.stdout.trim();
        if out.exit_code == 0 && !out.timed_out && !version.is_empty() {
            Ok(RuntimeAvailability::Ready {
                version: version.to_string(),
            })
        } else {
            Ok(RuntimeAvailability::Unusable {
                detail: unusable_detail(&out),
            })
        }
    }

    /// Detects Docker / Podman / kiri-CLI presence on the host with its own probe commands.
    pub async fn probe(&self) -> Result<RuntimeProbe, ContainerError> {
        let docker = self.probe_one(ContainerRuntime::Docker).await?;
        let podman = self.probe_one(ContainerRuntime::Podman).await?;
        let kiri_cli_present = self.cli_present("kiri").await? == Some(true);
        Ok(RuntimeProbe {
            docker,
            podman,
            kiri_cli_present,
        })
    }

    /// Refuses with a stable code unless the runtime is verified AND usable on the host.
    async fn ensure_ready(&self, runtime: ContainerRuntime) -> Result<String, ContainerError> {
        runtime.cli()?;
        match self.probe_one(runtime).await? {
            RuntimeAvailability::Ready { version } => Ok(version),
            RuntimeAvailability::Absent => Err(ContainerError::RuntimeUnavailable {
                runtime,
                detail: "CLI not found on host".into(),
            }),
            RuntimeAvailability::Unusable { detail } => {
                Err(ContainerError::RuntimeUnavailable { runtime, detail })
            }
        }
    }

    async fn verify_mounts(&self, spec: &ContainerSpec) -> Result<(), ContainerError> {
        let out = self
            .sh(&sh_c(&mount_check_script(spec)), MOUNT_CHECK_TIMEOUT)
            .await?;
        let source_of = |out: &CommandOutput| {
            out.stdout
                .split_whitespace()
                .nth(1)
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|i| spec.mounts.get(i))
                .map(|m| m.source.as_str().to_string())
                .unwrap_or_else(|| "?".to_string())
        };
        if out.timed_out {
            return expect_success("mount check", out).map(|_| ());
        }
        match out.exit_code {
            0 => Ok(()),
            3 => Err(ContainerError::MountSourceMissing(source_of(&out))),
            4 => Err(ContainerError::WorkspaceRootMissing),
            5 => Err(ContainerError::MountOutsideWorkspace(source_of(&out))),
            _ => expect_success("mount check", out).map(|_| ()),
        }
    }

    /// Creates and starts a detached container; returns its id. Order of refusals: runtime kind
    /// (`None`/`Kiri`) -> spec validation + I-7 -> host mount check (I-6) -> runtime usable.
    pub async fn create(
        &self,
        runtime: ContainerRuntime,
        spec: &ContainerSpec,
    ) -> Result<String, ContainerError> {
        runtime.cli()?;
        let cmd = runtime.run_command(spec)?;
        self.verify_mounts(spec).await?;
        self.ensure_ready(runtime).await?;
        let out = expect_success("run", self.run(&cmd, RUN_TIMEOUT).await?)?;
        Ok(out.stdout.trim().to_string())
    }

    /// Pulls an image under the default I-7 policy (`RequireDigest`).
    pub async fn pull(
        &self,
        runtime: ContainerRuntime,
        image: &ImageRef,
    ) -> Result<PullOutcome, ContainerError> {
        self.pull_with_policy(runtime, image, ImagePolicy::RequireDigest)
            .await
    }

    /// Pulls an image; when it is pinned, verifies the host's `RepoDigests` contain the digest.
    pub async fn pull_with_policy(
        &self,
        runtime: ContainerRuntime,
        image: &ImageRef,
        policy: ImagePolicy,
    ) -> Result<PullOutcome, ContainerError> {
        runtime.cli()?;
        if policy == ImagePolicy::RequireDigest && !image.is_pinned() {
            return Err(ContainerError::ImageDigestRequired(image.as_str().into()));
        }
        self.ensure_ready(runtime).await?;
        expect_success(
            "pull",
            self.run(&runtime.pull_command(image), PULL_TIMEOUT).await?,
        )?;
        let Some(expected) = image.digest() else {
            return Ok(PullOutcome {
                reference: image.as_str().to_string(),
                digest_verified: false,
                repo_digests: Vec::new(),
            });
        };
        let inspect = runtime.inspect_digests_command(image)?;
        let out = expect_success("image inspect", self.run(&inspect, RUN_TIMEOUT).await?)?;
        let found = serde_json::from_str::<Option<Vec<String>>>(out.stdout.trim())
            .map_err(|e| ContainerError::Host(format!("unparseable RepoDigests: {e}")))?
            .unwrap_or_default();
        let matches = |r: &String| r.rsplit_once('@').map(|(_, d)| d) == Some(expected);
        if !found.iter().any(matches) {
            return Err(ContainerError::DigestMismatch {
                expected: expected.to_string(),
                found,
            });
        }
        Ok(PullOutcome {
            reference: image.as_str().to_string(),
            digest_verified: true,
            repo_digests: found,
        })
    }

    /// Runs `argv` inside a container; a non-zero exit code is returned in the output, not an error.
    pub async fn exec(
        &self,
        runtime: ContainerRuntime,
        container: &str,
        argv: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, ContainerError> {
        let cmd = runtime.exec_command(container, argv)?;
        self.ensure_ready(runtime).await?;
        self.run(&cmd, timeout).await
    }

    /// `rm -f` of a container.
    pub async fn remove(
        &self,
        runtime: ContainerRuntime,
        container: &str,
    ) -> Result<(), ContainerError> {
        let cmd = runtime.remove_command(container)?;
        self.ensure_ready(runtime).await?;
        expect_success("rm", self.run(&cmd, RUN_TIMEOUT).await?)?;
        Ok(())
    }
}
