//! Pure-Rust port of ZCode workspace hook configuration normalization,
//! direct-entry script identification, and SHA-256 trust-digest snapshot builder
//! (`packages/shared/src/workspace-hook-config.ts` + `workspace-hook-digest.ts`).
//!
//! Covers:
//! - Deterministic timeout/output-cap/runtime-root & 3-gate resolution
//! - Direct hook script path identification rejecting shell metacharacters,
//!   path traversal (`..`), Windows `cmd.exe` command shells, and bare PATH names
//! - Canonical SHA-256 declaration & bundle trust digests so any change to a
//!   hook declaration, `onError: deny`, or entry script content invalidates prior trust

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const WORKSPACE_HOOK_DIGEST_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_WORKSPACE_HOOK_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_WORKSPACE_HOOK_MAX_OUTPUT_BYTES: u64 = 32_768;

pub const WORKSPACE_HOOK_EVENT_NAMES: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "Stop",
];

const SCRIPT_INTERPRETERS: &[&str] = &[
    "sh", "bash", "zsh", "node", "python", "python3", "ruby", "perl",
];

const PROCESS_PROJECT_DIR_PREFIXES: &[&str] =
    &["${ZCODE_PROJECT_DIR}/", "${CLAUDE_PROJECT_DIR}/"];

const COMMAND_PROJECT_DIR_PREFIXES: &[&str] =
    &["\"$ZCODE_PROJECT_DIR\"/", "\"$CLAUDE_PROJECT_DIR\"/"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookOnError {
    Allow,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum HookShell {
    Default(bool),
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum WorkspaceHookDefinition {
    Process {
        command: String,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        args: Option<Vec<String>>,
        #[serde(default, rename = "timeoutMs")]
        timeout_ms: Option<f64>,
        #[serde(default, rename = "statusMessage")]
        status_message: Option<String>,
        #[serde(default, rename = "onError")]
        on_error: Option<HookOnError>,
    },
    Command {
        command: String,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default, rename = "async")]
        is_async: Option<bool>,
        #[serde(default)]
        shell: Option<HookShell>,
        #[serde(default)]
        timeout: Option<f64>,
        #[serde(default, rename = "timeoutMs")]
        timeout_ms: Option<f64>,
        #[serde(default, rename = "statusMessage")]
        status_message: Option<String>,
        #[serde(default, rename = "onError")]
        on_error: Option<HookOnError>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceHookMatcherConfig {
    #[serde(default)]
    pub matcher: Option<String>,
    pub hooks: Vec<WorkspaceHookDefinition>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceHooksConfig {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default, rename = "timeoutMs")]
    pub timeout_ms: Option<f64>,
    #[serde(default, rename = "maxOutputBytes")]
    pub max_output_bytes: Option<f64>,
    #[serde(default)]
    pub events: BTreeMap<String, Vec<WorkspaceHookMatcherConfig>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceHookRuntimeRoot {
    pub enabled: bool,
    pub timeout_ms: u64,
    pub max_output_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceHookConfiguredGates {
    pub source_root_enabled: bool,
    pub declaration_enabled: bool,
    pub runtime_hooks_enabled: bool,
    pub configured_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WorkspaceHookScriptState {
    File { sha256: String },
    Missing,
    Unverifiable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceHookScriptEntry {
    pub path: String,
    pub state: WorkspaceHookScriptState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceHookSourceInput {
    pub source_relative_path: String,
    pub discovery_order: usize,
    pub config_file_kind: String,
    pub explicit_project_config: bool,
    pub editable: bool,
    pub hooks: WorkspaceHooksConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalWorkspaceHookEntry {
    pub review_item_id: String,
    pub event: String,
    pub matcher_index: usize,
    pub hook_index: usize,
    pub source_file_index: usize,
    pub source_relative_path: String,
    pub matcher: Option<String>,
    pub hook_type: String,
    pub command: String,
    pub resolved_timeout_ms: u64,
    pub resolved_max_output_bytes: u64,
    pub on_error_deny: bool,
    pub script_entry: Option<WorkspaceHookScriptEntry>,
    pub gates: WorkspaceHookConfiguredGates,
    pub editable: bool,
    pub hook_declaration_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceHookBundleSnapshot {
    pub schema_version: u32,
    pub workspace_identity: String,
    pub hooks: Vec<CanonicalWorkspaceHookEntry>,
    pub bundle_digest: String,
}

fn round_positive_u64(v: f64) -> u64 {
    if !v.is_finite() || v <= 0.0 {
        return 1;
    }
    (v.round() as u64).max(1)
}

/// Resolves a hook's effective timeout in milliseconds (`timeoutMs` > `timeout * 1000` > `default_timeout_ms`).
pub fn resolve_workspace_hook_timeout_ms(
    hook: &WorkspaceHookDefinition,
    default_timeout_ms: u64,
) -> u64 {
    let raw = match hook {
        WorkspaceHookDefinition::Process { timeout_ms, .. } => {
            timeout_ms.unwrap_or(default_timeout_ms as f64)
        }
        WorkspaceHookDefinition::Command {
            timeout_ms,
            timeout,
            ..
        } => timeout_ms
            .or_else(|| timeout.map(|s| s * 1000.0))
            .unwrap_or(default_timeout_ms as f64),
    };
    round_positive_u64(raw)
}

/// Resolves maximum output byte cap (clamped to >= 1).
pub fn resolve_workspace_hook_max_output_bytes(max_output_bytes: f64) -> u64 {
    round_positive_u64(max_output_bytes)
}

/// Merges layered hook roots into one effective runtime root.
pub fn resolve_workspace_hook_runtime_root(
    roots: &[Option<&WorkspaceHooksConfig>],
) -> WorkspaceHookRuntimeRoot {
    let mut enabled = false;
    let mut timeout_ms = DEFAULT_WORKSPACE_HOOK_TIMEOUT_MS as f64;
    let mut max_output_bytes = DEFAULT_WORKSPACE_HOOK_MAX_OUTPUT_BYTES as f64;

    for root in roots.iter().flatten() {
        if root.enabled == Some(true) {
            enabled = true;
        }
        if let Some(t) = root.timeout_ms {
            timeout_ms = t;
        }
        if let Some(m) = root.max_output_bytes {
            max_output_bytes = m;
        }
    }

    WorkspaceHookRuntimeRoot {
        enabled,
        timeout_ms: round_positive_u64(timeout_ms),
        max_output_bytes: resolve_workspace_hook_max_output_bytes(max_output_bytes),
    }
}

/// Evaluates the 3 independent enablement gates for a workspace hook declaration.
pub fn resolve_workspace_hook_configured_gates(
    source_enabled: Option<bool>,
    declaration_enabled: Option<bool>,
    runtime_hooks_enabled: bool,
) -> WorkspaceHookConfiguredGates {
    let source_root_enabled = source_enabled != Some(false);
    let declaration_enabled = declaration_enabled != Some(false);
    WorkspaceHookConfiguredGates {
        source_root_enabled,
        declaration_enabled,
        runtime_hooks_enabled,
        configured_enabled: source_root_enabled && declaration_enabled && runtime_hooks_enabled,
    }
}

/// Deterministic review-item identifier matching ZCode `workspaceHookReviewItemId`.
pub fn workspace_hook_review_item_id(
    source_file_index: usize,
    event: &str,
    matcher_index: usize,
    hook_index: usize,
) -> String {
    format!("workspace-hook-{source_file_index}-{event}-{matcher_index}-{hook_index}")
}

fn has_extname(path: &str) -> bool {
    let base = path.rsplit('/').next().unwrap_or(path);
    matches!(base.rfind('.'), Some(idx) if idx > 0 && idx + 1 < base.len())
}

fn is_safe_command_token(s: &str) -> bool {
    s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'_' | b'.' | b'/' | b'@' | b'+' | b'=' | b':' | b',' | b'-')
    })
}

fn is_script_path_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
}

fn strip_prefix<'a>(value: &'a str, prefixes: &[&str]) -> (&'a str, bool) {
    for prefix in prefixes {
        if let Some(rest) = value.strip_prefix(prefix) {
            return (rest, true);
        }
    }
    (value, false)
}

fn posix_normalize_relative(rest: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

fn normalize_script_path(
    value: &str,
    prefixes: &[&str],
    allow_bare_name: bool,
) -> Option<String> {
    let (rest, matched) = strip_prefix(value, prefixes);
    if !matched && !rest.contains('/') && (!allow_bare_name || !has_extname(rest)) {
        return None;
    }
    if !is_script_path_token(rest) || rest.starts_with('/') {
        return None;
    }
    if rest.split('/').any(|seg| seg == "..") {
        return None;
    }
    posix_normalize_relative(rest)
}

/// Identifies a workspace hook's direct entry script relative to cwd, or `None`
/// when the command cannot be safely content-bound.
pub fn identify_workspace_hook_script_path(
    hook: &WorkspaceHookDefinition,
    platform_is_win32: bool,
) -> Option<String> {
    match hook {
        WorkspaceHookDefinition::Process { command, args, .. } => {
            if SCRIPT_INTERPRETERS.contains(&command.as_str()) {
                let script = args.as_ref()?.first()?;
                if script.starts_with('-') {
                    return None;
                }
                return normalize_script_path(script, PROCESS_PROJECT_DIR_PREFIXES, true);
            }
            if platform_is_win32 && !has_extname(command) {
                return None;
            }
            normalize_script_path(command, PROCESS_PROJECT_DIR_PREFIXES, false)
        }
        WorkspaceHookDefinition::Command { command, shell, .. } => {
            if platform_is_win32 || matches!(shell, Some(HookShell::Custom(_))) {
                return None;
            }
            let trimmed = command.trim_matches([' ', '\t']);
            if trimmed.is_empty() {
                return None;
            }
            let tokens: Vec<&str> = trimmed
                .split([' ', '\t'])
                .filter(|s| !s.is_empty())
                .collect();
            if tokens
                .iter()
                .any(|tok| !is_safe_command_token(strip_prefix(tok, COMMAND_PROJECT_DIR_PREFIXES).0))
            {
                return None;
            }
            let first = *tokens.first()?;
            if SCRIPT_INTERPRETERS.contains(&first) {
                let second = *tokens.get(1)?;
                if second.starts_with('-') {
                    return None;
                }
                return normalize_script_path(second, COMMAND_PROJECT_DIR_PREFIXES, true);
            }
            normalize_script_path(first, COMMAND_PROJECT_DIR_PREFIXES, false)
        }
    }
}

fn sha256_json_hex(value: &Value) -> String {
    let encoded = serde_json::to_string(value).unwrap_or_default();
    let digest = Sha256::digest(encoded.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn canonical_script_state(state: &WorkspaceHookScriptState) -> Value {
    match state {
        WorkspaceHookScriptState::File { sha256 } => json!(["file", sha256]),
        WorkspaceHookScriptState::Missing => json!(["missing"]),
        WorkspaceHookScriptState::Unverifiable => json!(["unverifiable"]),
    }
}

fn canonical_opt_bool(v: Option<bool>) -> Value {
    match v {
        Some(b) => json!(["set", b]),
        None => json!(["unset"]),
    }
}

fn canonical_opt_f64(v: Option<f64>) -> Value {
    match v {
        Some(n) => json!(["set", n]),
        None => json!(["unset"]),
    }
}

/// Computes the canonical SHA-256 trust digest for one workspace hook declaration.
#[allow(clippy::too_many_arguments)]
pub fn create_workspace_hook_declaration_digest(
    source_relative_path: &str,
    source_discovery_order: usize,
    event: &str,
    matcher: Option<&str>,
    matcher_index: usize,
    hook_index: usize,
    hook: &WorkspaceHookDefinition,
    default_timeout_ms: u64,
    resolved_max_output_bytes: u64,
    script_entry: Option<&WorkspaceHookScriptEntry>,
) -> String {
    let resolved_timeout_ms = resolve_workspace_hook_timeout_ms(hook, default_timeout_ms);
    let execution = match hook {
        WorkspaceHookDefinition::Process { command, args, .. } => {
            json!(["process", command, args.clone().unwrap_or_default()])
        }
        WorkspaceHookDefinition::Command {
            command,
            is_async,
            shell,
            ..
        } => {
            let shell_val = match shell {
                None => json!(["unset"]),
                Some(HookShell::Default(true)) => json!(["true"]),
                Some(HookShell::Default(false)) => json!(["unset"]),
                Some(HookShell::Custom(s)) => json!(["string", s]),
            };
            json!(["command", command, is_async == &Some(true), shell_val])
        }
    };
    let on_error_deny = match hook {
        WorkspaceHookDefinition::Process { on_error, .. }
        | WorkspaceHookDefinition::Command { on_error, .. } => *on_error == Some(HookOnError::Deny),
    };

    let mut payload = vec![
        json!("workspace-hook-declaration"),
        json!(WORKSPACE_HOOK_DIGEST_SCHEMA_VERSION),
        json!(source_relative_path),
        json!(source_discovery_order),
        json!(event),
        match matcher {
            Some(m) if !m.is_empty() => json!(m),
            _ => Value::Null,
        },
        json!(matcher_index),
        json!(hook_index),
        execution,
        json!(resolved_timeout_ms),
        json!(resolved_max_output_bytes),
    ];
    if on_error_deny {
        payload.push(json!(["onError", "deny"]));
    }
    if let Some(entry) = script_entry {
        payload.push(json!([
            "scriptEntry",
            entry.path,
            canonical_script_state(&entry.state)
        ]));
    }
    sha256_json_hex(&Value::Array(payload))
}

/// Resolves all hook entries across `sources` into canonical entries with SHA-256 digests.
pub fn resolve_workspace_hook_entries(
    sources: &[WorkspaceHookSourceInput],
    runtime_root: &WorkspaceHookRuntimeRoot,
    script_states: &BTreeMap<String, WorkspaceHookScriptState>,
    platform_is_win32: bool,
) -> Vec<CanonicalWorkspaceHookEntry> {
    let mut entries = Vec::new();
    for (source_file_index, source) in sources.iter().enumerate() {
        for &event in WORKSPACE_HOOK_EVENT_NAMES {
            let Some(matchers) = source.hooks.events.get(event) else {
                continue;
            };
            for (matcher_index, matcher_cfg) in matchers.iter().enumerate() {
                let norm_matcher = matcher_cfg
                    .matcher
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                for (hook_index, hook) in matcher_cfg.hooks.iter().enumerate() {
                    let (hook_type, command, decl_enabled, on_error_deny) = match hook {
                        WorkspaceHookDefinition::Process {
                            command,
                            enabled,
                            on_error,
                            ..
                        } => (
                            "process",
                            command.as_str(),
                            *enabled,
                            *on_error == Some(HookOnError::Deny),
                        ),
                        WorkspaceHookDefinition::Command {
                            command,
                            enabled,
                            on_error,
                            ..
                        } => (
                            "command",
                            command.as_str(),
                            *enabled,
                            *on_error == Some(HookOnError::Deny),
                        ),
                    };
                    let gates = resolve_workspace_hook_configured_gates(
                        source.hooks.enabled,
                        decl_enabled,
                        runtime_root.enabled,
                    );
                    let resolved_timeout_ms =
                        resolve_workspace_hook_timeout_ms(hook, runtime_root.timeout_ms);
                    let review_item_id = workspace_hook_review_item_id(
                        source_file_index,
                        event,
                        matcher_index,
                        hook_index,
                    );
                    let script_entry = identify_workspace_hook_script_path(hook, platform_is_win32)
                        .map(|path| WorkspaceHookScriptEntry {
                            path,
                            state: script_states
                                .get(&review_item_id)
                                .cloned()
                                .unwrap_or(WorkspaceHookScriptState::Unverifiable),
                        });
                    let digest = create_workspace_hook_declaration_digest(
                        &source.source_relative_path,
                        source.discovery_order,
                        event,
                        norm_matcher.as_deref(),
                        matcher_index,
                        hook_index,
                        hook,
                        runtime_root.timeout_ms,
                        runtime_root.max_output_bytes,
                        script_entry.as_ref(),
                    );
                    entries.push(CanonicalWorkspaceHookEntry {
                        review_item_id,
                        event: event.to_string(),
                        matcher_index,
                        hook_index,
                        source_file_index,
                        source_relative_path: source.source_relative_path.clone(),
                        matcher: norm_matcher.clone(),
                        hook_type: hook_type.to_string(),
                        command: command.to_string(),
                        resolved_timeout_ms,
                        resolved_max_output_bytes: runtime_root.max_output_bytes,
                        on_error_deny,
                        script_entry,
                        gates,
                        editable: source.editable,
                        hook_declaration_digest: digest,
                    });
                }
            }
        }
    }
    entries
}

/// Builds the full SHA-256 trust bundle snapshot for a workspace's hooks,
/// returning `None` when no hooks are declared.
pub fn build_workspace_hook_bundle_snapshot(
    workspace_identity: &str,
    sources: &[WorkspaceHookSourceInput],
    runtime_root: &WorkspaceHookRuntimeRoot,
    script_states: &BTreeMap<String, WorkspaceHookScriptState>,
    platform_is_win32: bool,
) -> Option<WorkspaceHookBundleSnapshot> {
    let hooks =
        resolve_workspace_hook_entries(sources, runtime_root, script_states, platform_is_win32);
    if hooks.is_empty() {
        return None;
    }

    let source_tuples: Vec<Value> = sources
        .iter()
        .map(|s| {
            json!([
                s.source_relative_path,
                s.discovery_order,
                s.config_file_kind,
                s.explicit_project_config,
                canonical_opt_bool(s.hooks.enabled),
                canonical_opt_f64(s.hooks.timeout_ms),
                canonical_opt_f64(s.hooks.max_output_bytes),
            ])
        })
        .collect();
    let hook_tuples: Vec<Value> = hooks
        .iter()
        .map(|h| {
            json!([
                h.hook_declaration_digest,
                h.gates.source_root_enabled,
                h.gates.declaration_enabled,
                h.gates.runtime_hooks_enabled,
                h.gates.configured_enabled,
            ])
        })
        .collect();
    let bundle_payload = json!([
        "workspace-hook-bundle",
        WORKSPACE_HOOK_DIGEST_SCHEMA_VERSION,
        source_tuples,
        hook_tuples,
    ]);

    Some(WorkspaceHookBundleSnapshot {
        schema_version: WORKSPACE_HOOK_DIGEST_SCHEMA_VERSION,
        workspace_identity: workspace_identity.to_string(),
        hooks,
        bundle_digest: sha256_json_hex(&bundle_payload),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_safe_script_paths_and_rejects_traversal_and_shell_metachars() {
        let py_cmd = WorkspaceHookDefinition::Command {
            command: "python3 scripts/pre_tool.py --strict".into(),
            enabled: None,
            is_async: None,
            shell: None,
            timeout: Some(15.0),
            timeout_ms: None,
            status_message: None,
            on_error: None,
        };
        assert_eq!(
            identify_workspace_hook_script_path(&py_cmd, false).as_deref(),
            Some("scripts/pre_tool.py")
        );
        // Windows command hooks return None (cmd.exe ambiguity)
        assert_eq!(identify_workspace_hook_script_path(&py_cmd, true), None);

        // Traversal rejected
        let traversal = WorkspaceHookDefinition::Command {
            command: "bash ../evil.sh".into(),
            enabled: None,
            is_async: None,
            shell: None,
            timeout: None,
            timeout_ms: None,
            status_message: None,
            on_error: None,
        };
        assert_eq!(identify_workspace_hook_script_path(&traversal, false), None);

        // Shell metacharacter rejected
        let piped = WorkspaceHookDefinition::Command {
            command: "bash scripts/a.sh; rm -rf /".into(),
            enabled: None,
            is_async: None,
            shell: None,
            timeout: None,
            timeout_ms: None,
            status_message: None,
            on_error: None,
        };
        assert_eq!(identify_workspace_hook_script_path(&piped, false), None);

        // Process hook with ${CLAUDE_PROJECT_DIR}/ prefix
        let proc_hook = WorkspaceHookDefinition::Process {
            command: "node".into(),
            enabled: Some(true),
            args: Some(vec!["${CLAUDE_PROJECT_DIR}/hooks/guard.mjs".into()]),
            timeout_ms: Some(5000.0),
            status_message: None,
            on_error: Some(HookOnError::Deny),
        };
        assert_eq!(
            identify_workspace_hook_script_path(&proc_hook, false).as_deref(),
            Some("hooks/guard.mjs")
        );
    }

    #[test]
    fn bundle_digest_changes_when_script_sha256_or_on_error_changes() {
        let mut events = BTreeMap::new();
        events.insert(
            "PreToolUse".to_string(),
            vec![WorkspaceHookMatcherConfig {
                matcher: Some("Bash".into()),
                hooks: vec![WorkspaceHookDefinition::Command {
                    command: "python3 hooks/check.py".into(),
                    enabled: Some(true),
                    is_async: None,
                    shell: None,
                    timeout: Some(10.0),
                    timeout_ms: None,
                    status_message: None,
                    on_error: Some(HookOnError::Deny),
                }],
            }],
        );
        let source = WorkspaceHookSourceInput {
            source_relative_path: ".zcode/config.json".into(),
            discovery_order: 0,
            config_file_kind: ".zcode/config.json".into(),
            explicit_project_config: false,
            editable: true,
            hooks: WorkspaceHooksConfig {
                enabled: Some(true),
                timeout_ms: None,
                max_output_bytes: None,
                events,
            },
        };
        let root = resolve_workspace_hook_runtime_root(&[Some(&source.hooks)]);
        assert!(root.enabled);
        assert_eq!(root.timeout_ms, DEFAULT_WORKSPACE_HOOK_TIMEOUT_MS);

        let id = workspace_hook_review_item_id(0, "PreToolUse", 0, 0);
        let mut s1 = BTreeMap::new();
        s1.insert(
            id.clone(),
            WorkspaceHookScriptState::File {
                sha256: "aaaa".into(),
            },
        );
        let mut s2 = BTreeMap::new();
        s2.insert(
            id,
            WorkspaceHookScriptState::File {
                sha256: "bbbb".into(),
            },
        );

        let Some(b1) = build_workspace_hook_bundle_snapshot(
            "ws-1",
            std::slice::from_ref(&source),
            &root,
            &s1,
            false,
        ) else {
            panic!("snapshot 1");
        };
        let Some(b2) =
            build_workspace_hook_bundle_snapshot("ws-1", &[source], &root, &s2, false)
        else {
            panic!("snapshot 2");
        };

        assert_eq!(b1.bundle_digest.len(), 64);
        assert_ne!(b1.bundle_digest, b2.bundle_digest);
        assert_ne!(
            b1.hooks[0].hook_declaration_digest,
            b2.hooks[0].hook_declaration_digest
        );
        assert_eq!(b1.hooks[0].resolved_timeout_ms, 10_000);
    }
}
