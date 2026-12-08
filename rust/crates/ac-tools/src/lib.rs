pub mod checkpoint;
pub mod git;
pub mod patch;
pub mod preview;
pub mod repo_map;
pub mod search;
pub mod spill;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use checkpoint::{CheckpointDiffReport, CheckpointManifest, CheckpointStore, FileDiffStat};
pub use git::{git_commit, git_diff, git_status, GitFileStatus, GitStatusSummary};
pub use patch::{
    apply_multi_edit, apply_search_replace, seek_sequence_4pass, seek_sequence_8stage,
    MatchLocation, MatchStage, MultiEditOutcome, PatchError, PatchOutcome, SearchReplaceEdit,
};
pub use preview::{PreviewConsoleEntry, PreviewFeedbackStore};
pub use repo_map::{build_repo_map, FileSymbolSummary, RepoMapReport, SymbolEntry};
pub use search::{glob_files, grep_workspace, list_workspace_tree, FileTreeEntry, GrepMatch};
pub use spill::{prune_historical_tool_result, retain_or_spill, SpillOutcome, DEFAULT_MAX_INLINE_CHARS};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub concurrency_safe: bool,
}

/// Complete built-in ADE tool definitions exposed to LLM providers.
pub fn builtin_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "read_file".into(),
            description: "Read a file inside the active workspace with optional 1-based start_line and limit_lines.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative file path" },
                    "start_line": { "type": "integer", "minimum": 1 },
                    "limit_lines": { "type": "integer", "minimum": 1, "maximum": 1000 }
                },
                "required": ["path"]
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "write_file".into(),
            description: "Create or overwrite a file inside the active workspace.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
            concurrency_safe: false,
        },
        ToolDefinition {
            name: "apply_patch".into(),
            description: "Apply either a unified multi-file patch (`patch` starting with '*** Begin Patch' and ending with '*** End Patch' supporting Add/Update/Delete/Move File) OR a targeted single-file search-and-replace edit (`path`, `search`, `replace`) using 8-stage fuzzy line matching.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "patch": { "type": "string", "description": "Unified OpenCode/Codex patch ('*** Begin Patch\\n...\\n*** End Patch')" },
                    "path": { "type": "string", "description": "Workspace-relative file path (for single-file search/replace mode)" },
                    "search": { "type": "string", "description": "Exact or near-exact existing lines to replace" },
                    "replace": { "type": "string", "description": "Replacement lines" }
                }
            }),
            concurrency_safe: false,
        },
        ToolDefinition {
            name: "multi_edit".into(),
            description: "Atomically apply multiple ordered search-and-replace edits to a single workspace file (all-or-nothing; leaves file untouched if any edit fails).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative file path" },
                    "edits": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "search": { "type": "string" },
                                "replace": { "type": "string" }
                            },
                            "required": ["search", "replace"]
                        }
                    }
                },
                "required": ["path", "edits"]
            }),
            concurrency_safe: false,
        },
        ToolDefinition {
            name: "list_dir".into(),
            description: "List directory entries inside the active workspace (respecting .gitignore).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative directory path (default: root)" },
                    "max_depth": { "type": "integer", "minimum": 1, "maximum": 6 }
                }
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "repo_map".into(),
            description: "Generate a cross-file ranked structural symbol map of the workspace (functions, classes, structs, traits, exports) within a token budget.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "max_tokens": { "type": "integer", "minimum": 200, "maximum": 4000 },
                    "max_files": { "type": "integer", "minimum": 5, "maximum": 120 }
                }
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "glob".into(),
            description: "Find files matching a glob pattern inside the workspace (respecting .gitignore).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "max_results": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "required": ["pattern"]
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "grep".into(),
            description: "Search file contents in the workspace using regex (ripgrep engine, respects .gitignore).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "case_insensitive": { "type": "boolean" },
                    "max_matches": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "required": ["pattern"]
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "shell_exec".into(),
            description: "Execute a shell command inside the active ExecutionBackend workspace (subject to ApprovalPolicy).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 600 }
                },
                "required": ["command"]
            }),
            concurrency_safe: false,
        },
        ToolDefinition {
            name: "git_status".into(),
            description: "Inspect Git branch and modified/untracked files in the active workspace.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "git_diff".into(),
            description: "Inspect unified Git diff for the workspace or a specific path.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "staged": { "type": "boolean" }
                }
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "preview_console_logs".into(),
            description: "Retrieve recent JavaScript console errors, warnings, and HTTP failures captured from the live in-app WebView preview.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                }
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "preview_screenshot".into(),
            description: "Capture a live downscaled JPEG screenshot from the in-app WebView preview so vision-capable models can inspect rendered UI layout and visual bugs.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "max_width_px": { "type": "integer", "minimum": 240, "maximum": 1280 }
                }
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "todowrite".into(),
            description: "Update the structured task checklist for the active coding session.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "content": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "completed"] }
                            },
                            "required": ["id", "content", "status"]
                        }
                    }
                },
                "required": ["items"]
            }),
            concurrency_safe: false,
        },
        ToolDefinition {
            name: "memory_query".into(),
            description: "Search persisted workspace lessons, facts, and project preferences.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "use_skill".into(),
            description: "Activate and load a workspace SKILL.md by name from <available_skills> into the active turn context.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Skill name listed in <available_skills>" }
                },
                "required": ["name"]
            }),
            concurrency_safe: true,
        },
        ToolDefinition {
            name: "delegate_subagent".into(),
            description: "Delegate a focused subtask to a specialized subagent ('explore', 'plan', 'review', 'code', or a custom '.androidcode/agents/<name>.md' profile). Read-only roles cannot mutate files.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "role": { "type": "string", "description": "Subagent role or custom agent profile name (explore, plan, review, code, or custom)" },
                    "task": { "type": "string", "description": "Clear objective and expected deliverable for the subagent" },
                    "max_steps": { "type": "integer", "minimum": 1, "maximum": 16 }
                },
                "required": ["role", "task"]
            }),
            concurrency_safe: false,
        },
    ]
}

/// Runs the `rust-anything`-gated ZCode 8-strategy edit matcher (exact, quote-normalized,
/// line-number-prefix-stripped, escape-normalized, unicode-escape, line-trimmed,
/// indentation-flexible, block-anchor with Levenshtein) on `content` and `old_str`.
pub fn gated_find_edit_match(
    content: &str,
    old_str: &str,
    replace_all: bool,
) -> Result<Value, String> {
    ac_ported_zcode::gated::edit_matchers::find_edit_match(json!({
        "content": content,
        "search": old_str,
        "replaceAll": replace_all,
    }))
}

/// Scores and filters workspace file search candidates using the `rust-anything`-gated
/// ZCode fuzzy workspace file search engine.
pub fn gated_rank_workspace_files(
    paths: &[String],
    query: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let entries: Vec<Value> = paths
        .iter()
        .map(|p| {
            json!({
                "path": p,
                "relativePath": p,
                "name": p.rsplit('/').next().unwrap_or(p),
                "isDirectory": false
            })
        })
        .collect();
    let candidates =
        ac_ported_zcode::gated::workspace_file_search::map_workspace_file_entries_to_search_candidates(
            entries,
        )?;
    ac_ported_zcode::gated::workspace_file_search::filter_workspace_file_search_candidates(
        candidates,
        query.to_string(),
        Some(json!(limit)),
    )
}

/// Classifies a workspace artifact path into its OpenCode MIME type and artifact kind
/// via the `rust-anything`-gated `ac-ported-opencode::artifact` engine.
pub fn gated_classify_artifact(path: &str) -> Result<(Option<String>, String), String> {
    let mime = ac_ported_opencode::artifact::artifact_mime(path.to_string())?
        .as_str()
        .map(str::to_string);
    let kind = ac_ported_opencode::artifact::artifact_kind(path.to_string())?;
    Ok((mime, kind))
}

/// Normalizes a path into its canonical comparable key via the `rust-anything`-gated
/// `ac-ported-opencode::path` engine.
pub fn gated_comparable_path(path: &str) -> Result<String, String> {
    let v = ac_ported_opencode::path::comparable_path(path.to_string())?;
    Ok(v.as_str().unwrap_or(path).to_string())
}

/// Parses an OpenCode/Codex `*** Begin Patch` unified patch via the `rust-anything`-gated
/// `ac-ported-opencode::patch` engine.
pub fn gated_parse_apply_patch(
    patch_text: &str,
) -> Result<Vec<ac_ported_opencode::patch::Hunk>, String> {
    ac_ported_opencode::patch::parse(patch_text).map_err(|e| e.to_string())
}

/// Resolves a source path's canonical code language & short read hint via the
/// `rust-anything`-gated `ac-ported-deepseek::code_language` engine.
pub fn gated_language_for_path(path: &str) -> Result<(Option<String>, Option<String>), String> {
    let lang = ac_ported_deepseek::code_language::language_for_path(path.to_string())?;
    let hint = ac_ported_deepseek::code_language::read_lang_hint_for_path(path.to_string())?;
    Ok((lang, hint))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod ported_integration_tests {
    use super::*;

    #[test]
    fn zcode_edit_matcher_and_file_search_work_through_ac_tools() {
        let m = gated_find_edit_match("fn main() {\n    println!(\"hi\");\n}\n", "println!(\"hi\");", false)
            .unwrap();
        assert_eq!(m["strategy"], json!("exact"));

        let ranked = gated_rank_workspace_files(
            &[
                "src/main.rs".into(),
                "src/agent/session.rs".into(),
                "README.md".into(),
            ],
            "sess",
            5,
        )
        .unwrap();
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0]["relativePath"], json!("src/agent/session.rs"));
    }

    #[test]
    fn opencode_artifact_path_patch_and_deepseek_language_work_through_ac_tools() {
        let (mime, kind) = gated_classify_artifact("diagram.svg").unwrap();
        assert_eq!(mime.as_deref(), Some("image/svg+xml"));
        assert_eq!(kind, "svg");
        assert_eq!(gated_comparable_path("src/app/").unwrap(), "src/app");

        let hunks = gated_parse_apply_patch(
            "*** Begin Patch\n*** Add File: hello.rs\n+fn main() {}\n*** End Patch",
        )
        .unwrap();
        assert_eq!(hunks.len(), 1);

        let (lang, hint) = gated_language_for_path("src/main.kt").unwrap();
        assert_eq!(lang.as_deref(), Some("kotlin"));
        assert_eq!(hint.as_deref(), Some("kotlin"));
    }
}
