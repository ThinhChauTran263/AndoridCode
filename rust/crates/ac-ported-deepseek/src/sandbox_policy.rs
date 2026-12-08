//! Pure safe Rust port of `deepseek-harness` sandbox policy resolution,
//! escalation choreography, 8-locale approval prompts, and remote policy
//! derivation (`src/sandbox-policy.ts`).

#![forbid(unsafe_code)]

use std::collections::HashSet;

use serde_json::{Map, Value, json};

fn is_win32_host() -> bool {
    cfg!(windows)
}

fn is_host_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    if b.is_empty() {
        return false;
    }
    if is_win32_host() {
        b[0] == b'/'
            || b[0] == b'\\'
            || (b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && (b[2] == b'/' || b[2] == b'\\'))
    } else {
        b[0] == b'/'
    }
}

fn is_exec_world_path(path: &str) -> bool {
    is_host_absolute(path) && !path.contains('\0')
}

fn is_js_trim_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

fn is_object_proto_prop(key: &str) -> bool {
    matches!(
        key,
        "constructor"
            | "__proto__"
            | "toString"
            | "valueOf"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toLocaleString"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
    )
}

fn wider_modes(mode: &str) -> Result<&'static [&'static str], String> {
    if is_object_proto_prop(mode) {
        return Err("TypeError: (WIDER_MODES[mode] ?? []).includes is not a function".to_string());
    }
    Ok(match mode {
        "read-only" => &["workspace-write", "danger-full-access"],
        "workspace-write" => &["danger-full-access"],
        _ => &[],
    })
}

fn js_to_string(v: Option<&Value>) -> String {
    let Some(v) = v else {
        return "undefined".to_string();
    };
    if crate::js::is_undefined(v) {
        "undefined".to_string()
    } else if v.is_null() {
        "null".to_string()
    } else if let Some(b) = v.as_bool() {
        b.to_string()
    } else if let Some(s) = v.as_str() {
        s.to_string()
    } else if let Some(n) = crate::js::as_number(v) {
        crate::js::number_to_string(n)
    } else if let Some(arr) = v.as_array() {
        arr.iter()
            .map(|x| {
                if x.is_null() || crate::js::is_undefined(x) {
                    String::new()
                } else {
                    js_to_string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    } else {
        "[object Object]".to_string()
    }
}

fn js_truthy(v: Option<&Value>) -> bool {
    let Some(v) = v else {
        return false;
    };
    if crate::js::is_undefined(v) || v.is_null() {
        return false;
    }
    if let Some(b) = v.as_bool() {
        return b;
    }
    if let Some(n) = crate::js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    if let Some(s) = v.as_str() {
        return !s.is_empty();
    }
    true
}

fn js_prop<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    if v.is_null() || crate::js::is_undefined(v) {
        return Err(format!(
            "TypeError: Cannot read properties of null or undefined (reading '{key}')"
        ));
    }
    let Some(map) = v.as_object() else {
        return Ok(None);
    };
    if map.len() == 1 {
        if let Some(inner) = map.get("$object").and_then(Value::as_object) {
            return Ok(inner.get(key));
        }
        if map.contains_key("$undefined")
            || map.contains_key("$utf16")
            || map.contains_key("$num")
            || map.contains_key("$bigint")
            || map.contains_key("$date")
            || map.contains_key("$map")
            || map.contains_key("$set")
            || map.contains_key("$bytes")
            || map.contains_key("$buffer")
        {
            return Ok(None);
        }
    }
    Ok(map.get(key))
}

fn require_coercible_obj(v: &Value) -> Result<(), String> {
    if v.is_null() || crate::js::is_undefined(v) {
        return Err("TypeError: Cannot destructure property of null or undefined".to_string());
    }
    Ok(())
}

fn opt_defined<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    Ok(js_prop(v, key)?.filter(|x| !crate::js::is_undefined(x)))
}

fn opt_non_nullish<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    Ok(js_prop(v, key)?.filter(|x| !crate::js::is_undefined(x) && !x.is_null()))
}

fn expect_str_val(v: Option<&Value>) -> Result<&str, String> {
    v.and_then(Value::as_str)
        .ok_or_else(|| "TypeError: The \"path\" argument must be of type string".to_string())
}

fn parse_roots_val(v: Option<&Value>) -> Result<Option<Vec<String>>, String> {
    let Some(v) = v else {
        return Ok(None);
    };
    if crate::js::is_undefined(v) {
        return Ok(None);
    }
    let Some(arr) = v.as_array() else {
        return Err("TypeError: roots must be an array".to_string());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(expect_str_val(Some(item))?.to_string());
    }
    Ok(Some(out))
}

fn parse_env(env: Option<&Value>) -> Result<Option<(String, String)>, String> {
    let Some(v) = env else {
        return Ok(None);
    };
    if crate::js::is_undefined(v) {
        return Ok(None);
    }
    let name = js_to_string(js_prop(v, "name")?);
    let directory = js_to_string(js_prop(v, "directory")?);
    Ok(Some((name, directory)))
}

fn build_display_reason(mode: &str, justification: &str, env: Option<(&str, &str)>) -> Value {
    let (en, zh, ja, es, fr, de, ru, pt) = match env {
        None => (
            format!("Allow this operation with {mode} permissions: {justification}"),
            format!("允许本次操作使用 {mode} 权限：{justification}"),
            format!("{mode} 権限でこの操作を許可します：{justification}"),
            format!("Permitir esta operación con permisos {mode}: {justification}"),
            format!("Autoriser cette opération avec les permissions {mode} : {justification}"),
            format!("Diesen Vorgang mit {mode}-Berechtigungen zulassen: {justification}"),
            format!("Разрешить эту операцию с правами {mode}: {justification}"),
            format!("Permitir esta operação com permissões {mode}: {justification}"),
        ),
        Some((host, dir)) => (
            format!(
                "Allow this operation on {host} in {dir} with {mode} permissions: {justification}"
            ),
            format!("允许本次操作在 {host} 的 {dir} 中使用 {mode} 权限：{justification}"),
            format!("{mode} 権限で {host} の {dir} におけるこの操作を許可します：{justification}"),
            format!(
                "Permitir esta operación en {host} dentro de {dir} con permisos {mode}: {justification}"
            ),
            format!(
                "Autoriser cette opération sur {host} dans {dir} avec les permissions {mode} : {justification}"
            ),
            format!(
                "Diesen Vorgang auf {host} in {dir} mit {mode}-Berechtigungen zulassen: {justification}"
            ),
            format!("Разрешить эту операцию на {host} в {dir} с правами {mode}: {justification}"),
            format!(
                "Permitir esta operação em {host} dentro de {dir} com permissões {mode}: {justification}"
            ),
        ),
    };
    json!({
        "en": en,
        "zh": zh,
        "ja": ja,
        "es": es,
        "fr": fr,
        "de": de,
        "ru": ru,
        "pt": pt,
    })
}

/// Port of `formatEscalationDisplayReason` (`src/sandbox-policy.ts:96`).
pub fn format_escalation_display_reason(
    mode: String,
    justification: String,
    environment: Value,
) -> Result<Value, String> {
    let env = parse_env(Some(&environment))?;
    let env_ref = env.as_ref().map(|(n, d)| (n.as_str(), d.as_str()));
    Ok(build_display_reason(&mode, &justification, env_ref))
}

/// Port of `isExecutionWorldPath` (`src/sandbox-policy.ts:108`).
pub fn is_execution_world_path(path: String) -> Result<bool, String> {
    Ok(is_exec_world_path(&path))
}

/// Port of `resolveAdditionalWritableRoots` (`src/sandbox-policy.ts:116`).
pub fn resolve_additional_writable_roots(
    roots: Option<Vec<String>>,
) -> Result<Option<Vec<String>>, String> {
    let Some(roots) = roots else {
        return Ok(None);
    };
    if roots.is_empty() {
        return Ok(None);
    }
    let mut seen = HashSet::with_capacity(roots.len());
    let mut out = Vec::with_capacity(roots.len());
    for root in roots {
        if !is_exec_world_path(&root) {
            return Err(
                "sandbox-policy: writable directories must be absolute execution-world paths without NUL bytes"
                    .to_string(),
            );
        }
        if seen.insert(root.clone()) {
            out.push(root);
        }
    }
    Ok(Some(out))
}

/// Port of `renderPolicyContext` (`src/sandbox-policy.ts:129`).
pub fn render_policy_context(
    mode: String,
    workspace_root: String,
    additional_writable_roots: Option<Vec<String>>,
) -> Result<String, String> {
    match mode.as_str() {
        "read-only" => Ok(
            "Current DSH file policy: read-only. Any available operation enforced by the DSH file sandbox cannot modify files in the standing mode. Do not refuse a required modification from this policy alone: try an available tool normally and follow any denial and escalation guidance it returns."
                .to_string(),
        ),
        "workspace-write" => {
            let ws_json = serde_json::to_string(&workspace_root).map_err(|e| e.to_string())?;
            let extra = match additional_writable_roots {
                None => String::new(),
                Some(roots) => {
                    let roots_json = serde_json::to_string(&roots).map_err(|e| e.to_string())?;
                    format!(
                        " Additional writable directories: {roots_json}. On Windows, these additional grants apply to file tools only, not sandboxed processes."
                    )
                }
            };
            Ok(format!(
                "Current DSH file policy: workspace-write. Any available operation enforced by the DSH file sandbox may modify files under the session workspace: {ws_json}.{extra} Some platform temporary areas may also be writable."
            ))
        }
        "danger-full-access" => Ok(
            "Current DSH file policy: danger-full-access. The DSH file sandbox does not restrict file modifications by available operations."
                .to_string(),
        ),
        _ => Err(format!("unreachable sandbox mode: {mode}")),
    }
}

/// Port of `resolveSandboxPolicy` (`src/sandbox-policy.ts:154`).
pub fn resolve_sandbox_policy(input: Value) -> Result<Value, String> {
    require_coercible_obj(&input)?;
    let default_ws = expect_str_val(js_prop(&input, "defaultWorkspaceRoot")?)?;
    if !is_exec_world_path(default_ws) {
        return Err(
            "sandbox-policy: workspace root must be an absolute execution-world path without NUL bytes"
                .to_string(),
        );
    }
    let configured = parse_roots_val(js_prop(&input, "configuredAdditionalRoots")?)?;
    let base_additional = resolve_additional_writable_roots(configured)?;
    let session_id = opt_defined(&input, "sessionId")?;
    let registered = if session_id.is_some() {
        parse_roots_val(js_prop(&input, "registeredWritableRoots")?)?
    } else {
        None
    };
    let additional = match (session_id, registered) {
        (Some(_), Some(reg)) => {
            let mut merged = base_additional.unwrap_or_default();
            merged.extend(reg);
            resolve_additional_writable_roots(Some(merged))?
        }
        _ => base_additional,
    };

    let mut workspace_root = default_ws.to_string();
    if session_id.is_some()
        && let Some(cwd_val) = match opt_non_nullish(&input, "workingDirectoryCwd")? {
            Some(v) => Some(v),
            None => opt_non_nullish(&input, "sessionHeaderCwd")?,
        }
    {
        let cwd = expect_str_val(Some(cwd_val))?;
        if !is_exec_world_path(cwd) {
            let quoted = serde_json::to_string(cwd).map_err(|e| e.to_string())?;
            return Err(format!(
                "Invalid sandbox workspace root {quoted}: the Session working directory must be an absolute execution-world path without NUL bytes"
            ));
        }
        workspace_root = cwd.to_string();
    }

    let mode_val = match opt_non_nullish(&input, "requestMode")? {
        Some(v) => v.clone(),
        None => match session_id
            .is_some()
            .then(|| opt_non_nullish(&input, "sessionOverrideMode"))
            .transpose()?
            .flatten()
        {
            Some(v) => v.clone(),
            None => js_prop(&input, "defaultMode")?
                .cloned()
                .unwrap_or_else(crate::js::undefined),
        },
    };
    let is_known = mode_val
        .as_str()
        .is_some_and(|m| matches!(m, "read-only" | "workspace-write" | "danger-full-access"));

    let mut out = Map::new();
    out.insert("mode".into(), mode_val);
    out.insert("workspaceRoot".into(), Value::String(workspace_root));
    if let Some(roots) = additional {
        out.insert(
            "additionalWritableRoots".into(),
            Value::Array(roots.into_iter().map(Value::String).collect()),
        );
    }
    if let Some(sid) = session_id {
        out.insert("sessionId".into(), sid.clone());
    }
    out.insert("isKnownMode".into(), Value::Bool(is_known));
    Ok(Value::Object(out))
}

/// Port of `validateEscalationPairing` (`src/sandbox-policy.ts:190`).
pub fn validate_escalation_pairing(
    sandbox_permissions: Option<String>,
    justification: Option<String>,
) -> Result<Value, String> {
    if sandbox_permissions.is_some() && justification.is_none() {
        return Ok(json!({
            "ok": false,
            "code": "SANDBOX_ESCALATION_INVALID_ARGUMENT",
            "message": "invalid escalation: sandbox_permissions requires a justification",
        }));
    }
    if justification.is_some() && sandbox_permissions.is_none() {
        return Ok(json!({
            "ok": false,
            "code": "SANDBOX_ESCALATION_INVALID_ARGUMENT",
            "message": "invalid escalation: justification is only valid together with sandbox_permissions",
        }));
    }
    if let Some(j) = justification
        && j.trim_matches(is_js_trim_ws).is_empty()
    {
        return Ok(json!({
            "ok": false,
            "code": "SANDBOX_ESCALATION_INVALID_ARGUMENT",
            "message": "invalid justification: expected a non-empty sentence",
        }));
    }
    Ok(json!({ "ok": true }))
}

/// Port of `evaluateEscalationDecision` (`src/sandbox-policy.ts:222`).
pub fn evaluate_escalation_decision(input: Value) -> Result<Value, String> {
    require_coercible_obj(&input)?;
    let req_val = js_prop(&input, "requestedMode")?
        .cloned()
        .unwrap_or_else(crate::js::undefined);
    let eff_val = js_prop(&input, "effectiveMode")?
        .cloned()
        .unwrap_or_else(crate::js::undefined);
    let requested_str = js_to_string(Some(&req_val));
    let effective_str = js_to_string(Some(&eff_val));
    let eff_is_str = eff_val.as_str();

    if req_val == eff_val
        || eff_is_str.is_some_and(|e| {
            wider_modes(&requested_str)
                .map(|w| w.contains(&e))
                .unwrap_or(false)
        })
    {
        if req_val != eff_val {
            let _ = wider_modes(&requested_str)?;
        }
        return Ok(json!({
            "ok": true,
            "grantedMode": eff_val,
            "askedApproval": false,
        }));
    }
    if req_val != eff_val {
        let _ = wider_modes(&requested_str)?;
    }
    let req_in_wider = req_val.as_str().is_some_and(|r| {
        wider_modes(&effective_str)
            .map(|w| w.contains(&r))
            .unwrap_or(false)
    });
    let _ = wider_modes(&effective_str)?;
    if !req_in_wider {
        return Ok(json!({
            "ok": false,
            "askedApproval": false,
            "code": "SANDBOX_ESCALATION_INVALID_ARGUMENT",
            "message": format!("unsupported sandbox escalation from \"{effective_str}\" to \"{requested_str}\""),
        }));
    }
    if !js_truthy(js_prop(&input, "hasApprover")?) {
        return Ok(json!({
            "ok": false,
            "askedApproval": false,
            "code": "SANDBOX_ESCALATION_UNAVAILABLE",
            "message": format!("sandbox escalation to \"{requested_str}\" requires approval, but no approval service is composed"),
        }));
    }
    if !js_truthy(js_prop(&input, "hasAgent")?) {
        return Ok(json!({
            "ok": false,
            "askedApproval": false,
            "code": "SANDBOX_ESCALATION_UNAVAILABLE",
            "message": format!("sandbox escalation to \"{requested_str}\" requires approval, but the call has no agent to route it through"),
        }));
    }
    let justification = js_to_string(js_prop(&input, "justification")?);
    let subject = js_to_string(js_prop(&input, "subject")?);
    let env = parse_env(js_prop(&input, "environment")?)?;
    let env_ref = env.as_ref().map(|(n, d)| (n.as_str(), d.as_str()));
    let reason = match env_ref {
        None => format!("escalate sandbox to {requested_str}: {justification}"),
        Some((name, dir)) => {
            format!("escalate sandbox to {requested_str} on {name} in {dir}: {justification}")
        }
    };
    let display_reason = build_display_reason(&requested_str, &justification, env_ref);
    let outcome = js_prop(&input, "approverOutcome")?;
    match outcome.and_then(Value::as_str) {
        Some("allowed-once") => Ok(json!({
            "ok": true,
            "grantedMode": req_val,
            "askedApproval": true,
            "reason": reason,
            "displayReason": display_reason,
        })),
        Some("rejected") => Ok(json!({
            "ok": false,
            "askedApproval": true,
            "reason": reason,
            "displayReason": display_reason,
            "code": "SANDBOX_ESCALATION_REJECTED",
            "message": format!("the user rejected escalating this {subject} to \"{requested_str}\"; it stays denied, so stop and explain instead of working around it"),
        })),
        Some("cancelled") => Ok(json!({
            "ok": false,
            "askedApproval": true,
            "reason": reason,
            "displayReason": display_reason,
            "code": "SANDBOX_ESCALATION_CANCELLED",
            "message": format!("approval for escalating to \"{requested_str}\" was cancelled"),
        })),
        Some("unavailable") => Ok(json!({
            "ok": false,
            "askedApproval": true,
            "reason": reason,
            "displayReason": display_reason,
            "code": "SANDBOX_ESCALATION_UNAVAILABLE",
            "message": format!("sandbox escalation to \"{requested_str}\" requires approval, but no approval channel is available"),
        })),
        _ => {
            let rendered = match outcome {
                None => "undefined".to_string(),
                Some(v) if crate::js::is_undefined(v) => "undefined".to_string(),
                Some(v) => serde_json::to_string(v).map_err(|e| e.to_string())?,
            };
            Err(format!(
                "unreachable variant in EscalationOutcome: {rendered}"
            ))
        }
    }
}

/// Port of `deriveRemoteSandboxPolicy` (`src/sandbox-policy.ts:294`).
pub fn derive_remote_sandbox_policy(
    has_policy: bool,
    mode: String,
    directory: Option<String>,
    default_directory: String,
) -> Result<Value, String> {
    if !has_policy {
        return Ok(json!({
            "policy": crate::js::undefined(),
            "usedDefaultDirectory": false,
        }));
    }
    if let Some(dir) = directory {
        return Ok(json!({
            "policy": { "mode": mode, "workspaceRoot": dir },
            "usedDefaultDirectory": false,
        }));
    }
    if mode == "danger-full-access" {
        return Ok(json!({
            "policy": crate::js::undefined(),
            "usedDefaultDirectory": false,
        }));
    }
    Ok(json!({
        "policy": { "mode": mode, "workspaceRoot": default_directory },
        "usedDefaultDirectory": true,
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn execution_world_paths_and_writable_roots() {
        assert_eq!(is_execution_world_path("/ws/sub".into()), Ok(true));
        assert_eq!(is_execution_world_path("relative/ws".into()), Ok(false));
        assert_eq!(is_execution_world_path("/ws\0bad".into()), Ok(false));
        assert_eq!(resolve_additional_writable_roots(None), Ok(None));
        assert_eq!(resolve_additional_writable_roots(Some(vec![])), Ok(None));
        assert_eq!(
            resolve_additional_writable_roots(Some(vec!["/a".into(), "/b".into(), "/a".into()])),
            Ok(Some(vec!["/a".into(), "/b".into()]))
        );
        assert!(resolve_additional_writable_roots(Some(vec!["rel".into()])).is_err());
    }

    #[test]
    fn policy_context_and_resolution_precedence() {
        let ctx = render_policy_context(
            "workspace-write".into(),
            "/ws".into(),
            Some(vec!["/extra".into()]),
        )
        .unwrap();
        assert!(ctx.contains("\"/ws\""));
        assert!(ctx.contains("[\"/extra\"]"));
        assert!(render_policy_context("unknown".into(), "/ws".into(), None).is_err());

        let pol = resolve_sandbox_policy(json!({
            "defaultMode": "read-only",
            "defaultWorkspaceRoot": "/fallback",
            "configuredAdditionalRoots": ["/cfg"],
            "sessionOverrideMode": "workspace-write",
            "requestMode": "danger-full-access",
            "sessionId": "sess-1",
            "workingDirectoryCwd": "/wd",
            "sessionHeaderCwd": "/hdr",
            "registeredWritableRoots": ["/reg", "/cfg"],
        }))
        .unwrap();
        assert_eq!(pol["mode"], json!("danger-full-access"));
        assert_eq!(pol["workspaceRoot"], json!("/wd"));
        assert_eq!(pol["additionalWritableRoots"], json!(["/cfg", "/reg"]));
        assert_eq!(pol["sessionId"], json!("sess-1"));
        assert_eq!(pol["isKnownMode"], json!(true));
    }

    #[test]
    fn escalation_pairing_decision_locales_and_remote_policy() {
        assert_eq!(
            validate_escalation_pairing(None, None).unwrap()["ok"],
            json!(true)
        );
        assert_eq!(
            validate_escalation_pairing(Some("workspace-write".into()), Some(" \u{FEFF} ".into()))
                .unwrap()["code"],
            json!("SANDBOX_ESCALATION_INVALID_ARGUMENT")
        );

        let granted = evaluate_escalation_decision(json!({
            "requestedMode": "workspace-write",
            "effectiveMode": "read-only",
            "justification": "edit file",
            "subject": "operation",
            "hasApprover": true,
            "hasAgent": true,
            "approverOutcome": "allowed-once",
            "environment": { "name": "Build host", "directory": "/srv/build" },
        }))
        .unwrap();
        assert_eq!(granted["ok"], json!(true));
        assert_eq!(granted["grantedMode"], json!("workspace-write"));
        assert_eq!(granted["askedApproval"], json!(true));
        assert_eq!(
            granted["displayReason"]["zh"],
            json!("允许本次操作在 Build host 的 /srv/build 中使用 workspace-write 权限：edit file")
        );

        let noop = evaluate_escalation_decision(json!({
            "requestedMode": "read-only",
            "effectiveMode": "workspace-write",
            "justification": "weaker",
            "subject": "command",
            "hasApprover": false,
            "hasAgent": false,
            "approverOutcome": "rejected",
        }))
        .unwrap();
        assert_eq!(noop["grantedMode"], json!("workspace-write"));
        assert_eq!(noop["askedApproval"], json!(false));

        let rem = derive_remote_sandbox_policy(
            true,
            "danger-full-access".into(),
            None,
            "/default".into(),
        )
        .unwrap();
        assert_eq!(rem["policy"], crate::js::undefined());
        assert_eq!(rem["usedDefaultDirectory"], json!(false));
    }
}
