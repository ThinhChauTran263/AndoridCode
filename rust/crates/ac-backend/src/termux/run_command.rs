//! P4-03 auxiliary Termux integration: the one-tap `sshd` setup command and the
//! `com.termux.RUN_COMMAND` intent spec (design Appendix C.6, mechanism b).
//!
//! Rust only describes the intent; the sideload-only Kotlin bridge
//! (`android/app/src/sideload/.../termux/TermuxRunCommandBridge.kt`) dispatches it. The `play`
//! flavor never declares the permission nor ships that bridge (I-2).

use serde::{Deserialize, Serialize};

use crate::{BackendError, BackendErrorCode};

/// Termux application package (used for `<queries>` and the intent component).
pub const TERMUX_PACKAGE: &str = "com.termux";
/// Runtime permission the user must grant AndroidCode (sideload manifest only).
pub const RUN_COMMAND_PERMISSION: &str = "com.termux.permission.RUN_COMMAND";
/// Intent action handled by Termux `RunCommandService`.
pub const RUN_COMMAND_ACTION: &str = "com.termux.RUN_COMMAND";
/// Fully-qualified service class inside [`TERMUX_PACKAGE`].
pub const RUN_COMMAND_SERVICE: &str = "com.termux.app.RunCommandService";
pub const RUN_COMMAND_EXTRA_PATH: &str = "com.termux.RUN_COMMAND_PATH";
pub const RUN_COMMAND_EXTRA_ARGUMENTS: &str = "com.termux.RUN_COMMAND_ARGUMENTS";
pub const RUN_COMMAND_EXTRA_WORKDIR: &str = "com.termux.RUN_COMMAND_WORKDIR";
pub const RUN_COMMAND_EXTRA_BACKGROUND: &str = "com.termux.RUN_COMMAND_BACKGROUND";

/// One-shot command for Termux `RunCommandService`. Never used for interactive PTYs; those go
/// through `SshCore` + `tmux`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermuxRunCommand {
    pub path: String,
    pub arguments: Vec<String>,
    pub workdir: Option<String>,
    pub background: bool,
}

impl TermuxRunCommand {
    /// Starts Termux `sshd` when it is not running (`RUN_COMMAND_PATH=$PREFIX/bin/sshd`).
    pub fn start_sshd(prefix: &str) -> Self {
        Self {
            path: format!("{}/bin/sshd", prefix.trim_end_matches('/')),
            arguments: Vec::new(),
            workdir: None,
            background: true,
        }
    }

    /// Checks that `sshd` and `tmux` are installed inside Termux.
    pub fn version_probe(prefix: &str) -> Self {
        Self {
            path: format!("{}/bin/sh", prefix.trim_end_matches('/')),
            arguments: vec![
                "-c".into(),
                "command -v sshd && command -v tmux && echo androidcode-termux-ok".into(),
            ],
            workdir: None,
            background: true,
        }
    }
}

const ALLOWED_KEY_TYPES: &[&str] = &["ssh-ed25519", "ssh-rsa", "ecdsa-sha2-nistp256"];

/// Builds the copy-to-Termux one-tap setup command (Appendix C.6 step 1) for `public_key`.
///
/// The key is embedded inside single quotes, so it is validated against a strict OpenSSH
/// public-key charset first: no quotes, newlines or shell metacharacters can slip through.
pub fn termux_setup_command(public_key: &str) -> Result<String, BackendError> {
    let key = public_key.trim();
    let mut parts = key.split(' ');
    let key_type = parts.next().unwrap_or_default();
    let body = parts.next().unwrap_or_default();
    let charset_ok = key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" +/=._-@:".contains(&b));
    if !ALLOWED_KEY_TYPES.contains(&key_type) || body.len() < 16 || !charset_ok {
        return Err(BackendError::coded(
            BackendErrorCode::SetupRequired,
            "invalid OpenSSH public key for Termux setup command",
        ));
    }
    Ok(format!(
        "pkg install -y openssh tmux && mkdir -p ~/.ssh && echo '{key}' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys && sshd"
    ))
}
