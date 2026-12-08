//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! ZCode core modules (10 crates, 3,063/3,063 exact differential cases).

pub mod bash_readonly_policy;
pub mod compact_policy;
pub mod crash_diagnostic;
pub mod edit_matchers;
pub mod hook_config;
pub mod js;
pub mod log_redaction;
pub mod merge_patch;
pub mod message_projection_policy;
pub mod session_rewind;
pub mod skill_scan_policy;
pub mod streaming_tool_input_preview;
pub mod subagent_frontmatter;
pub mod tool_call_summary;
pub mod utf16;
pub mod workspace_file_search;
