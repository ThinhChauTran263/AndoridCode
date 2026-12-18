//! Docker CLI specifics. Everything else (run/pull/exec/rm) is shared with Podman, whose CLI is
//! argument-compatible for the subset used here.

pub(super) const BINARY: &str = "docker";

/// `docker version --format '{{.Server.Version}}'`: succeeds only when the daemon answers, so a
/// present-but-stopped Docker is reported as unusable, not ready.
pub(super) fn version_args() -> &'static [&'static str] {
    &["version", "--format", "{{.Server.Version}}"]
}
