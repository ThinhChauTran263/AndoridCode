//! The Rust port of `packages/sandbox/sandbox/src/escalation.ts`.

#![forbid(unsafe_code)]

/// Port of `sandboxDenialMarker` (`packages/sandbox/sandbox/src/escalation.ts:108`).
pub fn sandbox_denial_marker(mode: String) -> Result<String, String> {
    Ok(format!("[sandbox: file access denied under {mode} mode]"))
}

/// Port of `escalationHintMarker` (`packages/sandbox/sandbox/src/escalation.ts:121`).
pub fn escalation_hint_marker(subject: String) -> Result<String, String> {
    Ok(format!(
        "[sandbox: escalation available — retry this exact {subject} once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]"
    ))
}

/// Port of `sandboxPermissionsDescription` (`packages/sandbox/sandbox/src/escalation.ts:132`).
pub fn sandbox_permissions_description(subject: String) -> Result<String, String> {
    Ok(format!(
        "The narrowest wider sandbox mode for a one-shot retry of the exact {subject} the sandbox just denied; the retry asks the user for approval."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denial_marker_formats_all_modes() {
        assert_eq!(
            sandbox_denial_marker("read-only".into()),
            Ok("[sandbox: file access denied under read-only mode]".into())
        );
        assert_eq!(
            sandbox_denial_marker("workspace-write".into()),
            Ok("[sandbox: file access denied under workspace-write mode]".into())
        );
        assert_eq!(
            sandbox_denial_marker("danger-full-access".into()),
            Ok("[sandbox: file access denied under danger-full-access mode]".into())
        );
    }

    #[test]
    fn hint_marker_and_description_embed_subject_verbatim() {
        assert_eq!(
            escalation_hint_marker("command".into()),
            Ok("[sandbox: escalation available — retry this exact command once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]".into())
        );
        assert_eq!(
            escalation_hint_marker("operation".into()),
            Ok("[sandbox: escalation available — retry this exact operation once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]".into())
        );
        assert_eq!(
            sandbox_permissions_description("command".into()),
            Ok("The narrowest wider sandbox mode for a one-shot retry of the exact command the sandbox just denied; the retry asks the user for approval.".into())
        );
        assert_eq!(
            sandbox_permissions_description("operation".into()),
            Ok("The narrowest wider sandbox mode for a one-shot retry of the exact operation the sandbox just denied; the retry asks the user for approval.".into())
        );
    }
}
