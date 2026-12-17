//! Pure command builders: `ContainerRuntime` + `ContainerSpec` -> argv / shell string.
//! Nothing here executes anything.

use crate::ssh::session::shell_escape;

use super::spec::{validate_name, ContainerSpec, ImagePolicy, ImageRef, NetworkPolicy};
use super::spec::{MANAGED_LABEL, WORKSPACE_MOUNT_TARGET};
use super::{docker, podman, ContainerError, ContainerRuntime};

/// An argv for a container CLI. `to_shell` renders it for `SshCore::exec`, escaping every word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerCommand {
    program: String,
    args: Vec<String>,
}

impl ContainerCommand {
    fn new(program: &str, args: Vec<String>) -> Self {
        Self {
            program: program.to_string(),
            args,
        }
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Shell line with every word escaped. Words made only of `[A-Za-z0-9/._:=@-]` stay bare
    /// (so a digest reference reads naturally); everything else goes through `shell_escape`.
    pub fn to_shell(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .map(quote)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn quote(word: &str) -> String {
    let bare = |b: u8| {
        b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':' | b'=' | b'@')
    };
    if !word.is_empty() && word.bytes().all(bare) {
        word.to_string()
    } else {
        shell_escape(word)
    }
}

fn words<const N: usize>(list: [&str; N]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

impl ContainerRuntime {
    /// The CLI binary used on the host, or the stable error for `None` / unverified `Kiri`.
    pub(crate) fn cli(self) -> Result<&'static str, ContainerError> {
        match self {
            Self::Docker => Ok(docker::BINARY),
            Self::Podman => Ok(podman::BINARY),
            Self::None => Err(ContainerError::NoRuntime),
            Self::Kiri => Err(ContainerError::KiriUnverified),
        }
    }

    /// `docker|podman run -d ...` built from the spec. Refuses (with a code) an invalid spec, a
    /// mutable tag under `RequireDigest` (I-7), `None` and `Kiri`.
    pub fn run_command(self, spec: &ContainerSpec) -> Result<ContainerCommand, ContainerError> {
        let bin = self.cli()?;
        spec.validate()?;
        if spec.image_policy == ImagePolicy::RequireDigest && !spec.image.is_pinned() {
            return Err(ContainerError::ImageDigestRequired(
                spec.image.as_str().to_string(),
            ));
        }
        let mut a = words(["run", "-d", "--name"]);
        a.push(spec.name.clone());
        a.extend(words(["--label", MANAGED_LABEL]));
        a.push("-v".into());
        a.push(format!("{}:{WORKSPACE_MOUNT_TARGET}", spec.root()));
        for m in &spec.mounts {
            let ro = if m.read_only { ":ro" } else { "" };
            a.push("-v".into());
            a.push(format!("{}:{}{ro}", spec.host_source(m), m.target));
        }
        a.push("-w".into());
        a.push(spec.workdir.clone());
        for (k, v) in &spec.env {
            a.push("-e".into());
            a.push(format!("{k}={v}"));
        }
        for p in &spec.ports {
            a.push("-p".into());
            a.push(format!("127.0.0.1:{p}:{p}"));
        }
        if let Some(cpus) = spec.cpu_limit {
            a.push("--cpus".into());
            a.push(format!("{cpus}"));
        }
        if let Some(mem) = spec.mem_limit_mb {
            a.push("--memory".into());
            a.push(format!("{mem}m"));
        }
        if spec.network == NetworkPolicy::None {
            a.extend(words(["--network", "none"]));
        }
        a.push(spec.image.as_str().to_string());
        a.extend(words(["sleep", "infinity"]));
        Ok(ContainerCommand::new(bin, a))
    }

    /// `<cli> pull <image>`. For `None` / `Kiri` there is no CLI: the result is inert and fails
    /// closed (empty program name -> `command not found`); `ContainerHost::pull` refuses first.
    pub fn pull_command(self, image: &ImageRef) -> ContainerCommand {
        ContainerCommand::new(
            self.cli().unwrap_or(""),
            vec!["pull".to_string(), image.as_str().to_string()],
        )
    }

    /// `<cli> image inspect --format '{{json .RepoDigests}}' <image>`, used to verify a pull.
    pub fn inspect_digests_command(
        self,
        image: &ImageRef,
    ) -> Result<ContainerCommand, ContainerError> {
        let bin = self.cli()?;
        let mut a = words(["image", "inspect", "--format", "{{json .RepoDigests}}"]);
        a.push(image.as_str().to_string());
        Ok(ContainerCommand::new(bin, a))
    }

    /// `<cli> exec <name> <argv...>`.
    pub fn exec_command(
        self,
        name: &str,
        argv: &[&str],
    ) -> Result<ContainerCommand, ContainerError> {
        let bin = self.cli()?;
        validate_name(name)?;
        if argv.is_empty() || argv.iter().any(|w| w.contains('\0')) {
            return Err(ContainerError::InvalidSpec(
                "exec: argv must be non-empty and free of NUL".into(),
            ));
        }
        let mut a = vec!["exec".to_string(), name.to_string()];
        a.extend(argv.iter().map(|w| (*w).to_string()));
        Ok(ContainerCommand::new(bin, a))
    }

    /// `<cli> rm -f <name>`.
    pub fn remove_command(self, name: &str) -> Result<ContainerCommand, ContainerError> {
        let bin = self.cli()?;
        validate_name(name)?;
        let mut a = words(["rm", "-f"]);
        a.push(name.to_string());
        Ok(ContainerCommand::new(bin, a))
    }

    /// Version query that only succeeds when the runtime is actually usable.
    pub fn version_command(self) -> Result<ContainerCommand, ContainerError> {
        let (bin, args) = match self {
            Self::Docker => (docker::BINARY, docker::version_args()),
            Self::Podman => (podman::BINARY, podman::version_args()),
            Self::None => return Err(ContainerError::NoRuntime),
            Self::Kiri => return Err(ContainerError::KiriUnverified),
        };
        Ok(ContainerCommand::new(
            bin,
            args.iter().map(|s| (*s).to_string()).collect(),
        ))
    }
}
