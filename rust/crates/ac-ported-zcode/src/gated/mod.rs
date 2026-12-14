//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! ZCode core modules (19 crates, 24,698/24,698 exact differential cases).

pub mod automation_cron;
pub mod bash_readonly_policy;
pub mod compact_policy;
pub mod crash_diagnostic;
pub mod edit_matchers;
pub mod gen_ui_directives;
pub mod hook_config;
pub mod js;
pub mod log_redaction;
pub mod memory_automation;
pub mod merge_patch;
pub mod message_projection_policy;
pub mod office_anchor;
pub mod plan_mode_policy;
pub mod session_rewind;
pub mod skill_scan_policy;
pub mod streaming_tool_input_preview;
pub mod subagent_frontmatter;
pub mod tool_call_summary;
pub mod tool_search;
pub mod usage_rollup;
pub mod utf16;
pub mod webfetch_guard;
pub mod workspace_file_search;
pub mod worktree_policy;
