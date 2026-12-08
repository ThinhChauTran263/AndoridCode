//! The Rust port of `packages/sandbox/sandbox/src/diagnostics.ts`.


use serde_json::Value;


fn is_usable_workdir(path: &str) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_dir() && (meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        meta.is_dir()
    }
}

/// Port of `isRunnerSpawnFailure` (`packages/sandbox/sandbox/src/diagnostics.ts:33`).
pub fn is_runner_spawn_failure(
    error: Value,
    runner_program: Option<String>,
    workdir: String,
) -> Result<bool, String> {
    let Some(runner) = runner_program else {
        return Ok(false);
    };
    let Some(map) = error.as_object() else {
        return Ok(false);
    };
    let Some(code) = map.get("code").and_then(Value::as_str) else {
        return Ok(false);
    };
    if code != "EACCES" && code != "ENOENT" {
        return Ok(false);
    }
    let Some(syscall) = map.get("syscall").and_then(Value::as_str) else {
        return Ok(false);
    };
    let exact = format!("spawn {runner}");
    let matched = match map.get("path").filter(|v| !crate::js::is_undefined(v)) {
        None => syscall == exact,
        Some(v) => {
            v.as_str().is_some_and(|p| !p.is_empty() && p == runner)
                && (syscall == "spawn" || syscall == exact)
        }
    };
    Ok(matched && is_usable_workdir(&workdir))
}

/// Port of `matchesSignature` (`packages/sandbox/sandbox/src/diagnostics.ts:96`).
pub fn matches_signature(
    exit_code: Value,
    stderr: String,
    signatures: Vec<String>,
) -> Result<bool, String> {
    if exit_code.is_null() || crate::js::as_number(&exit_code) == Some(0.0) {
        return Ok(false);
    }
    let lowered = stderr.to_lowercase();
    Ok(signatures
        .iter()
        .any(|sig| lowered.contains(&sig.to_lowercase())))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spawn_failure_checks_fields_and_workdir() {
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        let gone = format!("{dir}/nonexistent-workdir-rs-test");
        let e1 = json!({"code": "ENOENT", "syscall": "spawn node", "path": "node"});
        let e2 = json!({"code": "EACCES", "syscall": "spawn", "path": "node"});
        let e3 = json!({"code": "ENOENT", "syscall": "spawn node"});
        let e4 = json!({"code": "ENOENT", "syscall": "spawn node", "path": crate::js::undefined()});
        let e5 = json!({"code": "ENOENT", "syscall": "spawn"});
        let e6 = json!({"code": "EPERM", "syscall": "spawn node", "path": "node"});
        let e7 = json!({"code": "ENOENT", "syscall": "spawn ", "path": ""});
        assert_eq!(
            is_runner_spawn_failure(e1.clone(), Some("node".into()), dir.clone()),
            Ok(true)
        );
        assert_eq!(
            is_runner_spawn_failure(e2, Some("node".into()), dir.clone()),
            Ok(true)
        );
        assert_eq!(
            is_runner_spawn_failure(e3, Some("node".into()), dir.clone()),
            Ok(true)
        );
        assert_eq!(
            is_runner_spawn_failure(e4, Some("node".into()), dir.clone()),
            Ok(true)
        );
        assert_eq!(
            is_runner_spawn_failure(e5, Some("node".into()), dir.clone()),
            Ok(false)
        );
        assert_eq!(
            is_runner_spawn_failure(e6, Some("node".into()), dir.clone()),
            Ok(false)
        );
        assert_eq!(
            is_runner_spawn_failure(e1, Some("node".into()), gone),
            Ok(false)
        );
        assert_eq!(is_runner_spawn_failure(e7, Some("".into()), dir), Ok(false));
    }

    #[test]
    fn matches_signature_handles_exit_codes_and_case() {
        assert_eq!(
            matches_signature(Value::Null, "err".into(), vec!["err".into()]),
            Ok(false)
        );
        assert_eq!(
            matches_signature(json!(0), "err".into(), vec!["err".into()]),
            Ok(false)
        );
        assert_eq!(
            matches_signature(json!({"$num": "-0"}), "err".into(), vec!["err".into()]),
            Ok(false)
        );
        assert_eq!(
            matches_signature(crate::js::undefined(), "ns:a".into(), vec!["A".into()]),
            Ok(true)
        );
        assert_eq!(
            matches_signature(json!(1), "DENIED".into(), vec!["denied".into()]),
            Ok(true)
        );
        assert_eq!(
            matches_signature(json!(-1), "İstanbul".into(), vec!["b".into(), "a".into()]),
            Ok(true)
        );
    }
}
