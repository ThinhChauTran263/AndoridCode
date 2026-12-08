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
            description: "Apply a targeted search-and-replace edit to an existing workspace file using 8-stage fuzzy line matching (exact, indent-flexible, whitespace, escape, unicode, block-anchor).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "search": { "type": "string", "description": "Exact or near-exact existing lines to replace" },
                    "replace": { "type": "string", "description": "Replacement lines" }
                },
                "required": ["path", "search", "replace"]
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
    ]
}
