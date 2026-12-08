//! Pure-Rust port of OpenCode context-usage token estimator & category classifier
//! (`session/context-usage-classify.ts`).
//!
//! Classifies system prompt sources, tool calls, synthetic injections, and
//! `<system-update>` notices into structured context-usage buckets for
//! token-budget observability and UI context breakdowns.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Context-usage accounting bucket matching OpenCode `BucketID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BucketId {
    Baseline,
    CmCatalog,
    Mcp,
    Skills,
    AgentsLocal,
    AgentsGlobal,
    Files,
    Shell,
    Agents,
    Codemode,
    Notices,
}

/// Global path roots used to distinguish global vs project-local agent instruction files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalPaths {
    pub home: String,
    pub config: String,
}

/// Classification of one tool call for context-usage breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallClassification {
    pub cat: BucketId,
    pub label: String,
    pub is_cm: bool,
}

/// Classification entry for a synthetic message or instruction injection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheticUsageEntry {
    pub cat: BucketId,
    pub label: String,
    pub chars: usize,
    pub est: usize,
}

/// Classification entry for a routed `<system-update>` message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemUpdateUsageEntry {
    pub source: String,
    pub cat: BucketId,
    pub chars: usize,
    pub est: usize,
}

const FILE_INNER: &[&str] = &["read", "edit", "write", "grep", "glob", "ls"];
const FILE_DIRECT: &[&str] = &["read", "edit", "write", "grep", "glob", "ls", "list"];
const SHELL_TOOLS: &[&str] = &["shell", "bash"];

fn norm_path(s: &str) -> String {
    s.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn compact_label(s: &str, max_chars: usize) -> String {
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

/// Estimates tokens from character count (`4.0` prose default; pass `3.5` for
/// dense code, schemas, or tool I/O).
pub fn estimate_tokens(chars: usize, cpt: f64) -> usize {
    if chars == 0 || !cpt.is_finite() || cpt <= 0.0 {
        return 0;
    }
    ((chars as f64) / cpt).round().max(0.0) as usize
}

/// Returns the chars-per-token divisor for a prompt source key (`3.5` for code
/// mode / tool / API specs, `4.0` for prose).
pub fn prompt_chars_per_token(source: &str) -> f64 {
    if source == "core/codemode" || source.starts_with("tool/") || source.starts_with("api/") {
        3.5
    } else {
        4.0
    }
}

/// True when `raw_path` resides under the user's global config directory or a
/// dot-directory inside `paths.home`.
pub fn is_global_agents_path(raw_path: &str, paths: &GlobalPaths) -> bool {
    let n = norm_path(raw_path);
    let cfg = norm_path(&paths.config);
    if !cfg.is_empty() && n.starts_with(&format!("{cfg}/")) {
        return true;
    }
    let home = norm_path(&paths.home);
    !home.is_empty() && n.starts_with(&format!("{home}/."))
}

/// Maps a prompt source key to its context-usage bucket.
pub fn bucket_for_source(key: &str) -> BucketId {
    match key {
        "core/codemode" | "core/codemode-agents" => BucketId::CmCatalog,
        "core/mcp-guidance" => BucketId::Mcp,
        "core/skill-guidance" => BucketId::Skills,
        "core/instructions" | "core/cwd-instructions" => BucketId::AgentsLocal,
        _ => BucketId::Baseline,
    }
}

/// Classifies a tool invocation into its context-usage bucket and compact display label.
pub fn classify_tool_call(
    name: &str,
    input: Option<&Value>,
    metadata: Option<&Value>,
) -> ToolCallClassification {
    let inp = input.and_then(Value::as_object);
    if name == "execute" {
        let calls = metadata
            .and_then(Value::as_object)
            .and_then(|m| m.get("toolCalls"))
            .and_then(Value::as_array);
        let mut saw_files = false;
        let mut saw_shell = false;
        let mut saw_other = false;
        let mut path = String::new();
        let mut cmd = String::new();
        let mut tool = String::new();
        if let Some(calls) = calls {
            for c in calls {
                let Some(obj) = c.as_object() else {
                    continue;
                };
                let inner = obj.get("tool").and_then(Value::as_str).unwrap_or("");
                if tool.is_empty() && !inner.is_empty() {
                    tool = inner.to_string();
                }
                if let Some(ci) = obj.get("input").and_then(Value::as_object) {
                    if path.is_empty()
                        && let Some(p) = ci.get("path").and_then(Value::as_str)
                    {
                        path = p.to_string();
                    }
                    if cmd.is_empty()
                        && let Some(cm) = ci.get("command").and_then(Value::as_str)
                    {
                        cmd = cm.to_string();
                    }
                }
                if FILE_INNER.contains(&inner) {
                    saw_files = true;
                } else if SHELL_TOOLS.contains(&inner) {
                    saw_shell = true;
                } else {
                    saw_other = true;
                }
            }
        }
        let kind_count = usize::from(saw_files) + usize::from(saw_shell) + usize::from(saw_other);
        if kind_count == 1 && saw_files {
            return ToolCallClassification {
                cat: BucketId::Files,
                label: if path.is_empty() {
                    "execute".into()
                } else {
                    path
                },
                is_cm: false,
            };
        }
        if kind_count == 1 && saw_shell {
            let label = compact_label(&cmd, 48);
            return ToolCallClassification {
                cat: BucketId::Shell,
                label: if label.is_empty() {
                    "shell".into()
                } else {
                    label
                },
                is_cm: false,
            };
        }
        return ToolCallClassification {
            cat: BucketId::Codemode,
            label: if tool.is_empty() {
                "execute".into()
            } else {
                format!("execute ({tool})")
            },
            is_cm: true,
        };
    }

    if name == "skill" {
        let id = inp
            .and_then(|o| o.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("");
        return ToolCallClassification {
            cat: BucketId::Skills,
            label: if id.is_empty() { "skill".into() } else { id.into() },
            is_cm: false,
        };
    }

    if name == "subagent" || name == "task" {
        let desc = inp
            .and_then(|o| o.get("description"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let label = compact_label(desc, 48);
        return ToolCallClassification {
            cat: BucketId::Agents,
            label: if label.is_empty() { name.into() } else { label },
            is_cm: false,
        };
    }

    if FILE_DIRECT.contains(&name) {
        let label = inp
            .and_then(|o| {
                o.get("path")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| o.get("filePath").and_then(Value::as_str).filter(|s| !s.is_empty()))
                    .or_else(|| o.get("pattern").and_then(Value::as_str).filter(|s| !s.is_empty()))
            })
            .unwrap_or(name);
        return ToolCallClassification {
            cat: BucketId::Files,
            label: label.into(),
            is_cm: false,
        };
    }

    if SHELL_TOOLS.contains(&name) {
        let cmd = inp
            .and_then(|o| o.get("command"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let label = compact_label(cmd, 48);
        return ToolCallClassification {
            cat: BucketId::Shell,
            label: if label.is_empty() {
                "shell".into()
            } else {
                label
            },
            is_cm: false,
        };
    }

    ToolCallClassification {
        cat: BucketId::Codemode,
        label: name.into(),
        is_cm: true,
    }
}

/// Classifies a synthetic context message (instruction files, subagent/codemode/shell
/// summaries, or generic notices).
pub fn classify_synthetic(
    text: &str,
    description: Option<&str>,
    metadata: Option<&Value>,
    paths: &GlobalPaths,
) -> Vec<SyntheticUsageEntry> {
    let files: Vec<&str> = metadata
        .and_then(Value::as_object)
        .and_then(|m| m.get("instruction"))
        .and_then(Value::as_object)
        .and_then(|i| i.get("paths"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let text_len = text.chars().count();
    if !files.is_empty() {
        let blocks: Vec<&str> = if files.len() > 1 {
            let mut parts = Vec::new();
            let mut start = 0usize;
            let delim = "\n\nInstructions from: ";
            while let Some(pos) = text[start..].find(delim) {
                let split_at = start + pos;
                parts.push(&text[start..split_at]);
                start = split_at + 2; // keep "Instructions from: " on next block
            }
            parts.push(&text[start..]);
            parts
        } else {
            vec![text]
        };
        let share = ((text_len as f64) / (files.len() as f64)).round().max(1.0) as usize;
        return files
            .iter()
            .enumerate()
            .map(|(i, file)| {
                let cat = if is_global_agents_path(file, paths) {
                    BucketId::AgentsGlobal
                } else {
                    BucketId::AgentsLocal
                };
                let chars = if blocks.len() == files.len() {
                    blocks[i].chars().count()
                } else {
                    share
                };
                SyntheticUsageEntry {
                    cat,
                    label: (*file).to_string(),
                    chars,
                    est: estimate_tokens(chars, 4.0).max(1),
                }
            })
            .collect();
    }

    let src = metadata
        .and_then(Value::as_object)
        .and_then(|m| m.get("source"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let (cat, cpt, known) = match src {
        "subagent" => (BucketId::Agents, 4.0, true),
        "codemode" => (BucketId::Codemode, 3.5, true),
        "shell" => (BucketId::Shell, 3.5, true),
        _ => (BucketId::Notices, 4.0, false),
    };
    let label = match description.filter(|d| !d.is_empty()) {
        Some(d) => d.to_string(),
        None if known => src.to_string(),
        None if !src.is_empty() => format!("{src} notice"),
        None => "notice".to_string(),
    };
    vec![SyntheticUsageEntry {
        cat,
        label,
        chars: text_len,
        est: estimate_tokens(text_len, cpt),
    }]
}

/// Routes a durable `<system-update>` message using `metadata.instructionSources`.
pub fn route_system_update(text: &str, metadata: Option<&Value>) -> Vec<SystemUpdateUsageEntry> {
    if text.is_empty() {
        return Vec::new();
    }
    let source = metadata
        .and_then(Value::as_object)
        .and_then(|m| m.get("instructionSources"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().filter_map(Value::as_str).find(|s| !s.is_empty()))
        .unwrap_or("");
    let cat = if source.is_empty() {
        BucketId::Notices
    } else {
        bucket_for_source(source)
    };
    let chars = text.chars().count();
    vec![SystemUpdateUsageEntry {
        source: source.to_string(),
        cat,
        chars,
        est: estimate_tokens(chars, prompt_chars_per_token(source)).max(1),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn token_estimation_and_source_bucketing() {
        assert_eq!(estimate_tokens(0, 4.0), 0);
        assert_eq!(estimate_tokens(400, 4.0), 100);
        assert_eq!(estimate_tokens(350, 3.5), 100);
        assert_eq!(prompt_chars_per_token("tool/read"), 3.5);
        assert_eq!(prompt_chars_per_token("core/instructions"), 4.0);
        assert_eq!(bucket_for_source("core/mcp-guidance"), BucketId::Mcp);
        assert_eq!(bucket_for_source("core/skill-guidance"), BucketId::Skills);
        assert_eq!(bucket_for_source("other"), BucketId::Baseline);
    }

    #[test]
    fn classifies_direct_and_codemode_execute_tool_calls() {
        let r = classify_tool_call("read", Some(&json!({"path": "src/lib.rs"})), None);
        assert_eq!(r.cat, BucketId::Files);
        assert_eq!(r.label, "src/lib.rs");
        assert!(!r.is_cm);

        let ex_files = classify_tool_call(
            "execute",
            None,
            Some(&json!({"toolCalls": [{"tool": "read", "input": {"path": "a.rs"}}]})),
        );
        assert_eq!(ex_files.cat, BucketId::Files);
        assert_eq!(ex_files.label, "a.rs");

        let ex_mixed = classify_tool_call(
            "execute",
            None,
            Some(&json!({"toolCalls": [{"tool": "read"}, {"tool": "shell", "input": {"command": "ls"}}]})),
        );
        assert_eq!(ex_mixed.cat, BucketId::Codemode);
        assert!(ex_mixed.is_cm);

        let sk = classify_tool_call("skill", Some(&json!({"id": "rust-patterns"})), None);
        assert_eq!(sk.cat, BucketId::Skills);
        assert_eq!(sk.label, "rust-patterns");
    }

    #[test]
    fn classifies_synthetic_instructions_and_system_updates() {
        let paths = GlobalPaths {
            home: "/home/dev".into(),
            config: "/home/dev/.config/androidcode".into(),
        };
        assert!(is_global_agents_path("/home/dev/.claude/CLAUDE.md", &paths));
        assert!(!is_global_agents_path("/workspace/AGENTS.md", &paths));

        let entries = classify_synthetic(
            "Instructions from: /home/dev/.claude/CLAUDE.md\nglobal\n\nInstructions from: /workspace/AGENTS.md\nlocal",
            None,
            Some(&json!({"instruction": {"paths": ["/home/dev/.claude/CLAUDE.md", "/workspace/AGENTS.md"]}})),
            &paths,
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].cat, BucketId::AgentsGlobal);
        assert_eq!(entries[1].cat, BucketId::AgentsLocal);

        let routed = route_system_update(
            "Updated skill catalog",
            Some(&json!({"instructionSources": ["core/skill-guidance"]})),
        );
        assert_eq!(routed.len(), 1);
        assert_eq!(routed[0].cat, BucketId::Skills);
    }
}
