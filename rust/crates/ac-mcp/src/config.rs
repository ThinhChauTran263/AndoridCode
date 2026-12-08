//! Workspace-jailed MCP configuration interpolation (`{env:VAR}` and `{file:path}`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use ac_sandbox::WorkspaceJail;
use regex::Regex;

use crate::{McpError, McpServerSpec};

fn placeholder_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\{(env|file):([^{}]+)\}").unwrap_or_else(|_| unreachable!("static regex"))
    })
}

/// Interpolates `{env:VAR}` and `{file:path}` tokens inside a configuration string.
///
/// - `{env:VAR}` resolves via `env_lookup` and errors if missing.
/// - `{file:path}` resolves strictly inside `workspace_root` using `WorkspaceJail`,
///   blocking `..` traversal, external absolute paths, and symlink escapes.
pub fn interpolate_config_value<F>(
    raw: &str,
    workspace_root: &Path,
    env_lookup: F,
) -> Result<String, McpError>
where
    F: Fn(&str) -> Option<String>,
{
    let re = placeholder_regex();
    if !re.is_match(raw) {
        return Ok(raw.to_string());
    }

    let jail = WorkspaceJail::new(workspace_root.to_path_buf(), Vec::new())
        .map_err(|e| McpError::ConfigInterpolation(format!("workspace jail init failed: {e}")))?;

    let mut out = String::with_capacity(raw.len());
    let mut last_end = 0usize;

    for cap in re.captures_iter(raw) {
        let Some(full) = cap.get(0) else { continue };
        let Some(kind_m) = cap.get(1) else { continue };
        let Some(arg_m) = cap.get(2) else { continue };

        out.push_str(&raw[last_end..full.start()]);
        let kind = kind_m.as_str();
        let key = arg_m.as_str().trim();

        match kind {
            "env" => {
                if key.is_empty() {
                    return Err(McpError::ConfigInterpolation(
                        "empty environment variable name in {env:...}".into(),
                    ));
                }
                let val = env_lookup(key)
                    .ok_or_else(|| McpError::MissingEnvVar(key.to_string()))?;
                out.push_str(&val);
            }
            "file" => {
                if key.is_empty() {
                    return Err(McpError::ConfigInterpolation(
                        "empty file path in {file:...}".into(),
                    ));
                }
                let resolved = jail.resolve_in_workspace(Path::new(key)).map_err(|e| {
                    McpError::WorkspaceEscape(format!("{{file:{key}}} rejected by workspace jail: {e}"))
                })?;
                let content = std::fs::read_to_string(&resolved).map_err(|e| {
                    McpError::ConfigInterpolation(format!(
                        "failed to read {{file:{key}}} ({}): {e}",
                        resolved.display()
                    ))
                })?;
                out.push_str(content.trim_end_matches(['\r', '\n']));
            }
            other => {
                return Err(McpError::ConfigInterpolation(format!(
                    "unsupported interpolation scheme '{other}'"
                )));
            }
        }

        last_end = full.end();
    }

    out.push_str(&raw[last_end..]);
    Ok(out)
}

/// Interpolates every string field (`command_or_url`, `args`, `env`, `headers`) in an `McpServerSpec`.
pub fn interpolate_server_spec<F>(
    spec: &McpServerSpec,
    workspace_root: &Path,
    env_lookup: F,
) -> Result<McpServerSpec, McpError>
where
    F: Fn(&str) -> Option<String>,
{
    let command_or_url =
        interpolate_config_value(&spec.command_or_url, workspace_root, &env_lookup)?;

    let mut args = Vec::with_capacity(spec.args.len());
    for a in &spec.args {
        args.push(interpolate_config_value(a, workspace_root, &env_lookup)?);
    }

    let mut env = BTreeMap::new();
    for (k, v) in &spec.env {
        env.insert(
            k.clone(),
            interpolate_config_value(v, workspace_root, &env_lookup)?,
        );
    }

    let mut headers = BTreeMap::new();
    for (k, v) in &spec.headers {
        headers.insert(
            k.clone(),
            interpolate_config_value(v, workspace_root, &env_lookup)?,
        );
    }

    Ok(McpServerSpec {
        id: spec.id.clone(),
        name: spec.name.clone(),
        transport: spec.transport,
        command_or_url,
        args,
        env,
        headers,
        enabled: spec.enabled,
    })
}
