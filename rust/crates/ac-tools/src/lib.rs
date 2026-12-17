#![forbid(unsafe_code)]

pub mod checkpoint;
pub mod connectors;
pub mod connectors_executors;
pub mod document;
pub mod formatters;
pub mod git;
pub mod jobs;
pub mod lsp;
pub mod patch;
pub mod preview;
pub mod repo_map;
pub mod search;
pub mod spill;
pub mod web_fetch;

pub use ac_ported_opencode::latex_render::{
    render_latex_inline, render_latex_svg, render_latex_svg_with, render_latex_unicode,
    SvgOptions as LatexSvgOptions,
};
pub use ac_ported_opencode::mermaid_layout::{
    detect as detect_mermaid_kind, render_mermaid_svg, render_mermaid_svg_with,
    render_mermaid_unicode, Kind as MermaidKind, Palette as MermaidPalette,
    SvgOptions as MermaidSvgOptions,
};
pub use ac_ported_opencode::patchmark::{
    compute_tail_heal, create_markdown_stream, heal_streaming_inline, heal_streaming_markdown,
    split_pending_marker, PatchmarkStream, PendingMarkerSplit, StreamFrame as PatchmarkStreamFrame,
    StreamOptions as PatchmarkStreamOptions, TailHeal,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use checkpoint::{CheckpointDiffReport, CheckpointManifest, CheckpointStore, FileDiffStat};
pub use connectors::{
    builtin_connector_catalog, classify_connector_tool_risk,
    connector_tool_definitions_for_enabled, contains_otp_or_verification_code,
    evaluate_connector_policy, execute_microsoft_graph_tool, redact_audit_args, sha256_args_hex,
    tool_produces_untrusted_content, ConnectorAuthMode, ConnectorCatalogEntry, ConnectorCategory,
    ConnectorKind, ConnectorPolicyDecision, ConnectorRisk, DeviceBridge, DeviceBridgeError,
    TurnTaintTracker, UnavailableDeviceBridge,
};
pub use connectors_executors::{execute_google_rest_tool, execute_social_api_tool};
pub use document::{
    document_kind_of, format_office_anchor, format_office_locator, office_column_name,
    open_document_anchor, open_document_bytes, parse_office_anchor, parse_office_locator,
    search_document_bytes, search_document_content,
    split_office_anchor, DocumentSearchHit, DocumentSearchResult, DocumentSection,
    OpenedDocumentView,
};
pub use formatters::{
    build_probe_env_for_workspace, builtin_formatter_catalog, formatters_for_extension,
    match_formatters, match_formatters_for_file, match_formatters_for_file_with_layers,
    substitute_file_placeholder, BuiltinDescriptor, CommandProbeResult, FormatterConfigEntry,
    FormatterConfigLayer, MatchedFormatter, ProbeEnv,
};
pub use git::{
    git_commit, git_diff, git_status, git_worktree_create, git_worktree_create_remote,
    git_worktree_list, git_worktree_remove, git_worktree_remove_remote,
    is_git_missing_error, probe_git_available, GitFileStatus, GitStatusSummary,
    WorktreeCreateOptions, WorktreeCreateResult, WorktreeEntry, WorktreeRemovalGate,
    WorktreeRemoveOptions, WorktreeRemoveResult,
};
pub use git::{git_diff_args, git_status_args, parse_git_status_porcelain_v2};
pub use jobs::{
    BackgroundJobInfo, JobOutputChunk, JobRegistry, JobStatus, DEFAULT_JOB_RING_BYTES,
    DEFAULT_MAX_RETAINED_JOBS,
};
pub use lsp::{
    default_language_server_configs, encode_lsp_frame, execute_lsp_on_session,
    find_server_for_path, format_lsp_summary, path_to_file_uri, read_lsp_frame, run_lsp_operation,
    LspClient, LspError, LspOperation, LspRequest, LspResult, LspServerConfig, LspSession,
    DEFAULT_LSP_TIMEOUT_MS, MAX_LSP_FRAME_BYTES,
};
pub use patch::{
    apply_multi_edit, apply_search_replace, seek_sequence_4pass, seek_sequence_8stage,
    MatchLocation, MatchStage, MultiEditOutcome, PatchError, PatchOutcome, SearchReplaceEdit,
};
pub use preview::{PreviewConsoleEntry, PreviewFeedbackStore};
pub use repo_map::{
    build_repo_map, build_repo_map_from_sources, is_repo_map_candidate, FileSymbolSummary,
    RepoMapReport, SymbolEntry, REPO_MAP_MAX_SCANNED_FILES,
};
pub use search::{
    glob_files, glob_match_paths, grep_workspace, list_workspace_tree, FileTreeEntry, GrepMatch,
};
pub use spill::{
    prune_historical_tool_result, retain_or_spill, SpillOutcome, DEFAULT_MAX_INLINE_CHARS,
};
pub use web_fetch::{
    html_to_markdown, validate_web_fetch_url, web_fetch, web_search, web_search_with_config,
    WebFetchError, WebFetchRequest, WebFetchResponse, WebSearchConfig, WebSearchError,
    WebSearchProvider, WebSearchRequest, WebSearchResponse, WebSearchResultItem,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub concurrency_safe: bool,
    /// True when the tool is safe to expose and execute on a remote workspace
    /// whose `ExecutionBackend` does not advertise `Capabilities::LOCAL_FS`
    /// (Design Doc §0.3, §0.7 — P1-05).
    #[serde(default)]
    pub remote_safe: bool,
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
            remote_safe: true,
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
            remote_safe: true,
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
            // P2-03 lát 6: reads/writes through WorkspaceFs on remote workspaces (D-013).
            remote_safe: true,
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
            // P2-03 lát 6: reads/writes through WorkspaceFs on remote workspaces (D-013).
            remote_safe: true,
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
            remote_safe: true,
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
            // P2-03 lát 3: remote path lists/reads via WorkspaceFs (live test on SftpFs, D-010).
            remote_safe: true,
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
            remote_safe: true,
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
            remote_safe: true,
        },
        ToolDefinition {
            name: "shell_exec".into(),
            description: "Execute a shell command inside the active ExecutionBackend workspace (subject to ApprovalPolicy). Supports optional workdir and run_in_background.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "workdir": { "type": "string", "description": "Optional workspace-relative working directory (defaults to session cwd)" },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 600 },
                    "run_in_background": { "type": "boolean", "description": "Run command asynchronously in background and return a job_id" }
                },
                "required": ["command"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "git_status".into(),
            description: "Inspect Git branch and modified/untracked files in the active workspace.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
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
            remote_safe: true,
        },
        ToolDefinition {
            name: "preview".into(),
            description: "Inspect or launch Tier 0 Instant Web Preview for a SPA/static project in the active workspace, or return backend tier suggestions for SSR projects (Next.js/Nuxt/etc.).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional workspace-relative subdirectory or entry file path" },
                    "network_blocked": { "type": "boolean", "description": "Restrict preview CSP connect-src to same-origin loopback only" }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "get_preview_errors".into(),
            description: "Retrieve recent deduplicated, secret-redacted runtime/console/build errors from the live Tier 0 preview optionally filtered by since_ms.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "since_ms": { "type": "integer", "minimum": 0, "description": "Optional Unix epoch milliseconds lower bound" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 20 }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "runtime_status".into(),
            description: "Report detected project kinds (monorepo-aware), active ExecutionBackend, capabilities, status, preferred runtime tiers, and .androidcode/runtime.toml limits.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "cwd": { "type": "string", "description": "Optional workspace-relative directory to inspect" }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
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
            remote_safe: true,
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
            remote_safe: true,
        },
        ToolDefinition {
            name: "todowrite".into(),
            description: "Create or update the live task checklist displayed to the user ('In progress X/Y'). \
Use proactively at the start of any multi-step task (3+ steps, complex builds, features, or debugging) to \
break work into concrete steps, keeping the active step `in_progress` and updating completed steps to \
`completed` immediately as you finish them. Skip for trivial 1-step requests."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "description": "Ordered full checklist of task steps.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "content": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "completed", "cancelled"] },
                                "priority": { "type": "string", "enum": ["low", "medium", "high"] }
                            },
                            "required": ["id", "content", "status"]
                        }
                    }
                },
                "required": ["items"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "todoread".into(),
            description: "Read the structured task checklist persisted for the active coding session.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "ask_user".into(),
            description: "Ask the user one or more questions and wait for the answers. Use it to clarify \
ambiguous requirements, get a decision between implementation options, or confirm a direction before \
large changes. The user can always type their own answer, so do not add an 'Other' option. If you \
recommend an option, list it first and end its label with '(Recommended)'. Do not use it for questions \
you can answer by reading the workspace."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "questions": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 4,
                        "items": {
                            "type": "object",
                            "properties": {
                                "question": { "type": "string", "description": "The full question" },
                                "header": { "type": "string", "description": "Short label, max 12 chars" },
                                "options": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "maxItems": 6,
                                    "description": "2-6 short choices"
                                },
                                "multiple": { "type": "boolean", "description": "Allow several choices" }
                            },
                            "required": ["question"]
                        }
                    }
                },
                "required": ["questions"]
            }),
            concurrency_safe: false,
            remote_safe: true,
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
            remote_safe: true,
        },
        ToolDefinition {
            name: "memory_save".into(),
            description: "Persist a durable workspace lesson, fact, pitfall, or preference (screened through credential & prompt-injection gates).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["fact", "lesson", "pitfall", "preference"] },
                    "title": { "type": "string", "description": "Short descriptive title" },
                    "content": { "type": "string", "description": "Concise actionable memory content (never store secrets or tokens)" }
                },
                "required": ["title", "content"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "memory_forget".into(),
            description: "Forget and delete a persisted workspace memory entry by exact ID or matching query.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Exact memory entry ID to remove" },
                    "query": { "type": "string", "description": "Optional search query if ID is unknown" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "list_mcp_resources".into(),
            description: "List available MCP resources (and optionally resource URI templates) across connected MCP servers.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "server_id": { "type": "string", "description": "Optional specific MCP server ID to query" },
                    "include_templates": { "type": "boolean", "description": "Include URI templates from resources/templates/list" }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "read_mcp_resource".into(),
            description: "Read the contents of a specific MCP resource URI from a connected MCP server.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "server_id": { "type": "string", "description": "MCP server ID hosting the resource" },
                    "uri": { "type": "string", "description": "Resource URI to read via resources/read" }
                },
                "required": ["server_id", "uri"]
            }),
            concurrency_safe: true,
            remote_safe: true,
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
            remote_safe: true,
        },
        ToolDefinition {
            name: "delegate_subagent".into(),
            description: "Delegate a focused subtask to a specialized subagent ('explore', 'plan', 'review', 'code', or a custom '.androidcode/agents/<name>.md' profile). Multiple delegate_subagent calls in one turn run in parallel. Read-only roles cannot mutate files.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "role": { "type": "string", "description": "Subagent role or custom agent profile name (explore, plan, review, code, or custom)" },
                    "description": { "type": "string", "description": "Short 3-8 word title describing this subagent task" },
                    "task": { "type": "string", "description": "Clear objective and expected deliverable for the subagent" },
                    "max_steps": { "type": "integer", "minimum": 1, "maximum": 16 }
                },
                "required": ["role", "task"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "web_fetch".into(),
            description: "Fetch a public HTTP/HTTPS web page with SSRF/private-IP protection and extract clean Markdown or plain text.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Public HTTP or HTTPS URL to fetch" },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 60 },
                    "max_bytes": { "type": "integer", "minimum": 1024, "maximum": 2097152 },
                    "format": { "type": "string", "enum": ["markdown", "text", "raw"] }
                },
                "required": ["url"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "web_search".into(),
            description: "Search the web using a configured BYOK search provider (Tavily, Brave, Exa, or SearXNG).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query" },
                    "max_results": { "type": "integer", "minimum": 1, "maximum": 20 },
                    "provider": { "type": "string", "enum": ["tavily", "brave", "exa", "searxng"] }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "job_output".into(),
            description: "Read incremental stdout/stderr output and status from a background shell job using monotonic cursors.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Background job ID returned by shell_exec(run_in_background=true)" },
                    "stdout_cursor": { "type": "integer", "minimum": 0 },
                    "stderr_cursor": { "type": "integer", "minimum": 0 },
                    "max_chars": { "type": "integer", "minimum": 64, "maximum": 262144 }
                },
                "required": ["job_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "job_list".into(),
            description: "List all active and recently finished background shell jobs for this session.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "job_kill".into(),
            description: "Terminate a running background shell job by job_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Background job ID to terminate" }
                },
                "required": ["job_id"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "cd".into(),
            description: "Change the per-session working directory inside the jailed workspace root.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path inside the workspace (relative to current cwd or workspace root)" }
                },
                "required": ["path"]
            }),
            concurrency_safe: false,
            // P2-03 lát 6b: validated on the host via WorkspaceFs::stat (D-013).
            remote_safe: true,
        },
        ToolDefinition {
            name: "cancel".into(),
            description: "Cancel a specific background job or abort running background work in the active session.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Optional specific background job_id to cancel" },
                    "reason": { "type": "string", "description": "Optional reason for cancellation" },
                    "cancel_all_jobs": { "type": "boolean", "description": "Kill all running background jobs in this session" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "enter_plan_mode".into(),
            description: "Switch the active session into plan mode, restricting edits exclusively to '.androidcode/plans/*' while allowing codebase inspection.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "reason": { "type": "string", "description": "Optional reason for entering plan mode" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "exit_plan_mode".into(),
            description: "Submit the completed plan from '.androidcode/plans/*' for user review and exit plan mode.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "plan_title": { "type": "string", "description": "Concise plan title" },
                    "plan_path": { "type": "string", "description": "Optional '.androidcode/plans/<name>.md' path" },
                    "plan_content": { "type": "string", "description": "Optional Markdown plan body to write inside '.androidcode/plans/*'" },
                    "summary": { "type": "string", "description": "Short summary of the proposed plan" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "tool_search".into(),
            description: "Search and hydrate deferred MCP or extended tools by keyword query or 'select:tool_a,tool_b' syntax.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query (supports '+required' terms, 'mcp__server__', or 'select:name1,name2')" },
                    "max_results": { "type": "integer", "minimum": 1, "maximum": 25 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "present".into(),
            description: "Present finished workspace deliverables (files, artifacts, reports) to the user cleanly.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Deliverables heading" },
                    "summary": { "type": "string", "description": "Concise summary of what was delivered" },
                    "deliverables": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "label": { "type": "string" },
                                "description": { "type": "string" }
                            }
                        }
                    }
                },
                "required": ["title"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "read_image".into(),
            description: "Read a workspace image file safely inside the jail, verify raster magic bytes, and return an inline ImageBase64 block for vision models.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative image file path" },
                    "max_bytes": { "type": "integer", "minimum": 1024, "maximum": 10485760 }
                },
                "required": ["path"]
            }),
            concurrency_safe: true,
            // P2-03 lát 5: reads through WorkspaceFs on remote workspaces (D-012).
            remote_safe: true,
        },
        ToolDefinition {
            name: "session_search".into(),
            description: "Full-text search (SQLite FTS5) across past coding sessions and transcripts.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "FTS5 search query" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                },
                "required": ["query"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "session_read".into(),
            description: "Read the stored transcript of a past session by session_id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string", "description": "Target session ID" },
                    "after_seq": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "required": ["session_id"]
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "revert_stage".into(),
            description: "Stage a reversible undo back to a prior turn/message boundary using shadow snapshots (reversible with revert_redo).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "message_id": { "type": "string", "description": "Boundary turn or message ID to revert back to (defaults to previous turn)" },
                    "files": { "type": "boolean", "description": "Whether to restore workspace files (default: true)" }
                }
            }),
            concurrency_safe: false,
            // P2-03 lát 4: restore via CheckpointStore::restore_file_fs (D-011).
            remote_safe: true,
        },
        ToolDefinition {
            name: "revert_redo".into(),
            description: "Clear an active staged undo and restore the pre-undo workspace snapshot.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: false,
            // P2-03 lát 4: restore via CheckpointStore::restore_file_fs (D-011).
            remote_safe: true,
        },
        // ── Wave C/D Built-In Tools (16 new tools) ─────────────────────────
        ToolDefinition {
            name: "lsp".into(),
            description: "Query a configured or available stdio Language Server Protocol (LSP) server for goToDefinition, findReferences, hover, or diagnostics on a workspace source file.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "operation": { "type": "string", "enum": ["goToDefinition", "findReferences", "hover", "diagnostics"] },
                    "path": { "type": "string", "description": "Workspace-relative file path" },
                    "line": { "type": "integer", "minimum": 1, "description": "1-based line number (optional for diagnostics)" },
                    "character": { "type": "integer", "minimum": 1, "description": "1-based column number (optional for diagnostics)" },
                    "timeout_ms": { "type": "integer", "minimum": 500, "maximum": 60000 }
                },
                "required": ["operation", "path"]
            }),
            concurrency_safe: true,
            remote_safe: false,
        },
        ToolDefinition {
            name: "open_document".into(),
            description: "Open and read a workspace document (.docx, .xlsx, .pptx, .pdf, or text) by canonical office anchor (e.g., 'report.docx#p:1-5', 'sheet.xlsx#Sales!A1:D10', 'deck.pptx#slide:2', 'spec.pdf#page:3').".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "anchor": { "type": "string", "description": "Document path optionally followed by #<locator>" },
                    "max_chars": { "type": "integer", "minimum": 256, "maximum": 65536 }
                },
                "required": ["anchor"]
            }),
            concurrency_safe: true,
            // P2-03 lát 5: reads through WorkspaceFs on remote workspaces (D-012).
            remote_safe: true,
        },
        ToolDefinition {
            name: "search_document".into(),
            description: "Search inside a workspace document (.docx, .xlsx, .pptx, .pdf, or text) and return matching excerpts with canonical office anchors.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace-relative document path" },
                    "query": { "type": "string", "description": "Substring or regex search query" },
                    "max_matches": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "required": ["path", "query"]
            }),
            concurrency_safe: true,
            // P2-03 lát 5: reads through WorkspaceFs on remote workspaces (D-012).
            remote_safe: true,
        },
        ToolDefinition {
            name: "propose_change".into(),
            description: "Validate, preview, apply, or undo a structured KiroCrew change card (setting, schedule, crewmate, hook, MCP server, denied_command, workflow, etc.) with risk tier and undo plan.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["propose", "apply", "undo", "list_kinds"] },
                    "kind": { "type": "string", "description": "Change card kind (e.g. 'setting.change', 'hook.create', 'denied_command')" },
                    "card_id": { "type": "string", "description": "Card ID for apply/undo actions" },
                    "params": { "type": "object", "description": "Kind-specific parameters validated by change_cards" },
                    "snapshot": { "type": "object", "description": "Current target state snapshot for preview/stale-revision check" },
                    "context": { "type": "object", "description": "Optional context object for preview builder" }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "work_brief".into(),
            description: "Conductor-side work ledger tool: create, bind, decide, verdict, close, or update goal items with disjoint Conductor vs Worker ownership.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "bind", "decide", "verdict", "close", "goal", "list", "snapshot"] },
                    "item_id": { "type": "string" },
                    "title": { "type": "string" },
                    "goal": { "type": "string" },
                    "acceptance": { "type": "object" },
                    "worker_slot": { "type": "string" },
                    "decision": { "type": "string" },
                    "verdict": { "type": "string", "enum": ["pass", "fail", "pending", "refused", "error"] },
                    "state": { "type": "string", "enum": ["open", "accepted", "rejected", "abandoned"] },
                    "summary": { "type": "string" }
                },
                "required": ["action"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "work_report".into(),
            description: "Worker-side work ledger & session ledger tool: report progress, done, blocked, question, or reply with artifacts and compaction-surviving ledger steps.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "item_id": { "type": "string" },
                    "status": { "type": "string", "enum": ["progress", "done", "blocked", "question", "reply"] },
                    "summary": { "type": "string" },
                    "artifacts": { "type": "object" },
                    "phase": { "type": "string" },
                    "goal": { "type": "string" },
                    "next_step": { "type": "string" },
                    "tried": { "type": "string" },
                    "event_kind": { "type": "string" }
                },
                "required": ["status", "summary"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "team_task_create".into(),
            description: "Create a DAG task on the CAS Agent Team task board with dependency cycle validation and write-scope overlap detection.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "subject": { "type": "string" },
                    "description": { "type": "string" },
                    "blocked_by": { "type": "array", "items": { "type": "string" } },
                    "write_scopes": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["subject", "description"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "team_task_list".into(),
            description: "List all tasks on the Agent Team DAG task board with ready status, blockers, and write-scope overlap warnings.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": { "type": "string", "description": "Optional single task ID to inspect" }
                }
            }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "team_task_update".into(),
            description: "Update an Agent Team DAG task using Compare-And-Swap (CAS) expected_revision and action (claim, release, edit, set_dependencies, complete, reopen, reassign, delete).".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": { "type": "string" },
                    "expected_revision": { "type": "integer", "minimum": 1 },
                    "action": { "type": "string", "enum": ["claim", "release", "edit", "set_dependencies", "complete", "reopen", "reassign", "delete"] },
                    "status": { "type": "string", "enum": ["pending", "in_progress", "completed", "deleted"] },
                    "owner": { "type": "string" },
                    "subject": { "type": "string" },
                    "description": { "type": "string" },
                    "blocked_by": { "type": "array", "items": { "type": "string" } },
                    "write_scopes": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["task_id", "expected_revision"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "timeline_tasks".into(),
            description: "Patch, measure weighted progress, prioritize (P0-P3), or inspect 15m/1h/4h rollup intervals on the hierarchical Timeline Task Tree.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["patch", "measure", "prioritize", "history", "periods"] },
                    "patches": { "type": "array", "items": { "type": "object" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "required": ["action"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "cron_create".into(),
            description: "Create a validated recurring automation schedule using 5-field Cron (with IANA timezone) or RFC 5545 RRULE and persist it for the workspace.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Short human-readable schedule label" },
                    "schedule": { "type": "string", "description": "5-field Cron expression (e.g. '0 9 * * 1-5') or RFC 5545 RRULE (e.g. 'FREQ=DAILY;BYHOUR=9;BYMINUTE=0')" },
                    "time_zone": { "type": "string", "description": "IANA timezone (default: 'UTC')" },
                    "prompt": { "type": "string", "description": "Task or prompt to run when triggered" }
                },
                "required": ["name", "schedule", "prompt"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "cron_list".into(),
            description: "List persisted workspace cron/RRULE automation schedules with next computed UTC occurrence timestamps.".into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            concurrency_safe: true,
            remote_safe: true,
        },
        ToolDefinition {
            name: "cron_delete".into(),
            description: "Delete a persisted workspace cron/RRULE automation schedule by id.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Schedule ID returned by cron_create/cron_list" }
                },
                "required": ["id"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "enter_worktree".into(),
            description: "Create (or enter) an isolated Git worktree inside the workspace respecting .worktreeinclude copy rules and switch session cwd into it.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Short worktree directory name under .androidcode/worktrees/" },
                    "branch": { "type": "string", "description": "Optional branch name to create or checkout" },
                    "create_branch": { "type": "boolean", "description": "Create new branch (-b) if true (default: true when branch provided)" },
                    "start_ref": { "type": "string", "description": "Optional start ref (default: HEAD)" }
                },
                "required": ["name"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "exit_worktree".into(),
            description: "Exit the active Git worktree back to the main workspace root and optionally remove it using ZCode worktree removal-gate policy checks.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "remove": { "type": "boolean", "description": "Remove the worktree after exiting (default: false)" },
                    "force": { "type": "boolean", "description": "Force removal even if dirty (still gated by active task/terminal checks)" },
                    "confirmed_task_ids": { "type": "array", "items": { "type": "string" } }
                }
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
        ToolDefinition {
            name: "ralph".into(),
            description: "Autonomous verify-fix loop controller (Ralph loop): start, verify, advance, inspect status, or stop a deterministic verification-command loop with bounded max iterations.".into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["start", "verify", "status", "stop"] },
                    "objective": { "type": "string", "description": "Goal objective for the Ralph loop" },
                    "verify_commands": { "type": "array", "items": { "type": "string" }, "description": "Shell commands that must exit 0 to complete the loop" },
                    "max_iterations": { "type": "integer", "minimum": 1, "maximum": 50 },
                    "completion_promise": { "type": "string", "description": "Optional completion promise marker" },
                    "note": { "type": "string", "description": "Optional progress note for current iteration" }
                },
                "required": ["action"]
            }),
            concurrency_safe: false,
            remote_safe: true,
        },
    ]
}

/// Returns true iff `name` is safe to expose and execute on workspaces whose backend does NOT
/// advertise `Capabilities::LOCAL_FS` (T1-Termux SSH, T2B AVF, T3 Remote SSH / Cloud Sandbox).
///
/// Built-in tools that still touch local disk (`std::fs`/`WalkBuilder`/`Command::new`) stay
/// `false` until migrated to `WorkspaceFs` / `ExecutionBackend::spawn()` (Đợt 2 `P2-03`).
/// Migrated in P2-03 (remote path verified against a real SSH host): `list_dir`, `glob`, `grep`
/// (`WorkspaceFs::list` / `search_text`), `git_status`, `git_diff` (`WorkspaceFs::git_exec`),
/// `job_output`, `job_list`, `job_kill` (remote jobs on the workspace host, `ac-agent::remote_jobs`),
/// `repo_map` (`WorkspaceFs::list` + `read`, pure core `build_repo_map_from_sources`),
/// `revert_stage`, `revert_redo` (checkpoint restore through `WorkspaceFs`),
/// `read_image`, `open_document`, `search_document` (bytes via `WorkspaceFs::read`, pure cores),
/// `apply_patch`, `multi_edit` (read + `write_atomic` via `WorkspaceFs`),
/// `cd` (`WorkspaceFs::stat`), `enter_worktree`/`exit_worktree` (git on the host via
/// `WorkspaceFs::git_exec`, `.worktreeinclude` via `WorkspaceFs`).
pub fn is_remote_safe_tool(name: &str) -> bool {
    !matches!(name, "lsp")
}

/// Returns built-in tool definitions filtered by the active workspace backend's [`ac_backend::Capabilities`].
/// When `Capabilities::LOCAL_FS` is absent, tools with `remote_safe == false` are hidden from the agent.
pub fn builtin_tool_definitions_for_caps(caps: ac_backend::Capabilities) -> Vec<ToolDefinition> {
    let has_local_fs = caps.contains(ac_backend::Capabilities::LOCAL_FS);
    builtin_tool_definitions()
        .into_iter()
        .filter(|t| has_local_fs || t.remote_safe)
        .collect()
}

/// Enforces the Design Doc §0.3 / §0.7 runtime guard before invoking `tool_name`.
/// Returns `BackendErrorCode::UnsupportedOnRemoteWorkspace` (naming the tool) if the active
/// workspace backend lacks `Capabilities::LOCAL_FS` and `tool_name` is not `remote_safe`.
pub fn check_tool_remote_safety(
    tool_name: &str,
    caps: ac_backend::Capabilities,
) -> Result<(), ac_backend::BackendError> {
    if caps.contains(ac_backend::Capabilities::LOCAL_FS) || is_remote_safe_tool(tool_name) {
        return Ok(());
    }
    Err(ac_backend::BackendError::coded(
        ac_backend::BackendErrorCode::UnsupportedOnRemoteWorkspace,
        format!(
            "UnsupportedOnRemoteWorkspace: tool '{tool_name}' requires local workspace filesystem (Capabilities::LOCAL_FS) and is not supported on this remote workspace yet"
        ),
    ))
}

/// Returns true iff `name` is a built-in read-only tool safe for concurrent batch execution.
pub fn is_concurrency_safe_tool(name: &str) -> bool {
    matches!(
        name,
        "read_file"
            | "list_dir"
            | "repo_map"
            | "glob"
            | "grep"
            | "git_status"
            | "git_diff"
            | "preview"
            | "get_preview_errors"
            | "runtime_status"
            | "preview_console_logs"
            | "preview_screenshot"
            | "todoread"
            | "memory_query"
            | "list_mcp_resources"
            | "read_mcp_resource"
            | "web_fetch"
            | "web_search"
            | "delegate_subagent"
            | "job_output"
            | "job_list"
            | "tool_search"
            | "read_image"
            | "session_search"
            | "session_read"
            | "lsp"
            | "open_document"
            | "search_document"
            | "team_task_list"
            | "cron_list"
    )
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
        let m = gated_find_edit_match(
            "fn main() {\n    println!(\"hi\");\n}\n",
            "println!(\"hi\");",
            false,
        )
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
