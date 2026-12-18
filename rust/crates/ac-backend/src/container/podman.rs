//! Podman CLI specifics (daemonless; the `version` output is client-side).

pub(super) const BINARY: &str = "podman";

/// `podman version --format '{{.Client.Version}}'`.
/// NOT yet exercised against a real Podman binary (no Podman host available to this task).
pub(super) fn version_args() -> &'static [&'static str] {
    &["version", "--format", "{{.Client.Version}}"]
}
