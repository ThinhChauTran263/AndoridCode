//! Unified runtime bridge exposing the `rust-anything`-gated pure-Rust core engines
//! ported from all 5 analyzed ADE harnesses to `ac-agent`:
//!
//! 1. `ac-ported-economizer::gated` — cache-aware token pricing, LoopGuard, MicroSkills, ToolPrune
//! 2. `ac-ported-zcode::gated` — ordered JSON merge-patch, tool call summary, streaming preview,
//!    subagent profile frontmatter, fuzzy workspace file search, message projection policy,
//!    8-strategy edit matchers, and 22-command bash read-only safety policy
//! 3. `ac-ported-deepseek` — UTF-8/ANSI session title normalizer, remote stream protocol parser,
//!    sandbox runner failure diagnostics, and canonical path-boundary checker
//! 4. `ac-ported-opencode` — POSIX/Windows path engine, UTF-16 boundary clipper, URL-safe base64
//!    & sampled checksum, 44-extension artifact MIME/kind classifier, session title fallback
//! 5. `ac-ported-kirocrew` — steering ack parser/stripper, slash command matcher/help builder,
//!    and raster magic-byte MIME sniffer (plus table renderer, fold delta, MCP diagnostics)

use serde_json::{json, Value};

/// Computes cache-aware effective token count using the `rust-anything`-gated
/// TokenEconomizer pricing engine.
pub fn gated_effective_tokens(
    model: &str,
    input_tokens: u64,
    cache_read_tokens: u64,
    cache_creation_tokens: u64,
    output_tokens: u64,
) -> Result<f64, String> {
    let val = ac_ported_economizer::gated::core::effective_tokens(
        json!({
            "model": model,
            "input_tokens": input_tokens,
            "cache_read_input_tokens": cache_read_tokens,
            "cache_creation_input_tokens": cache_creation_tokens,
            "output_tokens": output_tokens,
        }),
        None,
    )?;
    val.as_f64()
        .ok_or_else(|| "effective_tokens returned non-numeric value".to_string())
}

/// Evaluates whether a shell tool invocation indicates an edit or revert via the
/// `rust-anything`-gated TokenEconomizer LoopGuard shell-edit analyzer.
pub fn gated_loopguard_shell_targets(cmd: &str) -> Result<Vec<String>, String> {
    let val =
        ac_ported_economizer::gated::loopguard::shell_edit_targets(Value::String(cmd.to_string()))?;
    Ok(val
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// Normalizes a session title using the `rust-anything`-gated DeepSeek UTF-8 & ANSI-stripping
/// normalizer, falling back cleanly via the gated OpenCode title fallback engine.
pub fn normalize_session_title_with_fallback(
    raw_title: &str,
    max_bytes: usize,
    created_ms: i64,
) -> String {
    if let Ok(clean) = ac_ported_deepseek::title_normalize::normalize_session_title(
        raw_title.to_string(),
        max_bytes as f64,
    ) {
        if !clean.is_empty() {
            return clean;
        }
    }
    ac_ported_opencode::session_title_fallback::with_timestamped_fallback(json!({
        "time": { "created": created_ms }
    }))
    .ok()
    .and_then(|v| v.as_str().map(str::to_string))
    .unwrap_or_else(|| "New session".to_string())
}

/// Summarizes a compact tool call status via the `rust-anything`-gated ZCode tool-call summary engine.
pub fn summarize_tool_call(tool_name: &str, status: &str, input: Value) -> Result<Value, String> {
    ac_ported_zcode::gated::tool_call_summary::get_compact_tool_call_summary(json!({
        "toolName": tool_name,
        "status": status,
        "input": input,
    }))
}

/// Parses a Markdown agent profile's YAML frontmatter via the `rust-anything`-gated ZCode parser.
pub fn parse_subagent_profile_frontmatter(markdown: &str) -> Result<Value, String> {
    let split = ac_ported_zcode::gated::subagent_frontmatter::split_markdown_frontmatter(
        markdown.to_string(),
    )?;
    let fm = split["frontmatter"].as_str().unwrap_or(markdown).to_string();
    ac_ported_zcode::gated::subagent_frontmatter::parse_agent_frontmatter(fm)
}

/// Strips KiroCrew steering acknowledgment markers from an assistant response via the
/// `rust-anything`-gated `ac-ported-kirocrew::steer_ack` engine.
pub fn strip_steering_acks(text: &str) -> Result<String, String> {
    ac_ported_kirocrew::steer_ack::strip_steering_acks(text.to_string())
}

/// Sniffs raster image MIME type from raw magic bytes via the `rust-anything`-gated
/// `ac-ported-kirocrew::raster` engine.
pub fn sniff_attachment_raster_mime(header: &[u8]) -> Result<Option<String>, String> {
    ac_ported_kirocrew::raster::sniff_raster_mime(header.to_vec())
}

/// Renders Markdown tables for mobile/narrow viewports via the `rust-anything`-gated
/// `ac-ported-kirocrew::tables` Unicode-width table renderer.
pub fn render_markdown_tables_for_mobile(markdown: &str, policy: &str) -> Result<String, String> {
    ac_ported_kirocrew::tables::render_tables(
        markdown.to_string(),
        policy.to_string(),
        false,
        true,
    )
}

/// Clips streaming terminal/output text to a UTF-16 budget using OpenCode's safe boundary clipper.
pub fn clip_utf16_tail(text: &str, max_utf16_units: usize) -> &str {
    ac_ported_opencode::text_boundary::tail(text, max_utf16_units)
}

/// Inspects streaming partial JSON tool-call arguments via the `rust-anything`-gated
/// `ac-ported-deepseek::partial_json` UTF-16 incremental scanner.
pub fn inspect_streaming_tool_args(
    chunks: &[&str],
    watch_keys: Vec<String>,
) -> Result<Value, String> {
    ac_ported_deepseek::partial_json::inspect_partial_json_stream(
        chunks.iter().map(|s| (*s).to_string()).collect(),
        watch_keys,
        128.0,
        4096.0,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn all_five_ported_crates_interoperate_cleanly_in_ac_agent() {
        // 1. TokenEconomizer gated pricing
        let eff = gated_effective_tokens("claude-sonnet-4-6", 1000, 5000, 200, 300).unwrap();
        assert!((eff - 3250.0).abs() < 1e-6);

        // 2. ZCode gated frontmatter & tool summary
        let fm = parse_subagent_profile_frontmatter(
            "---\nname: reviewer\ndescription: Code reviewer\n---\nPrompt body",
        )
        .unwrap();
        assert_eq!(fm["values"]["name"], json!("reviewer"));

        // 3. DeepSeek + OpenCode title normalization, fallback & streaming partial-JSON inspection
        let title = normalize_session_title_with_fallback("\x1b[32m  Fix   parser  \x1b[0m", 64, 0);
        assert_eq!(title, "Fix parser");
        let fallback = normalize_session_title_with_fallback("   ", 64, 0);
        assert_eq!(fallback, "New session - 1970-01-01T00:00:00.000Z");
        let pj = inspect_streaming_tool_args(
            &[r#"{"path":"src/main.rs","content":"fn main() {"#],
            vec!["path".into(), "content".into()],
        )
        .unwrap();
        assert_eq!(pj["isSealed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["closed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["invalid"], json!(false));

        // 4. OpenCode UTF-16 tail clipper
        assert_eq!(clip_utf16_tail("hello😀world", 5), "world");

        // 5. KiroCrew raster MIME sniffer, steering ack stripper, & Markdown table renderer
        let png_sig: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(
            sniff_attachment_raster_mime(png_sig).unwrap().as_deref(),
            Some("image/png")
        );
        let stripped = strip_steering_acks("[steering ack: got it]\nContinuing now.").unwrap();
        assert!(stripped.contains("Continuing now."));
        let tbl =
            render_markdown_tables_for_mobile("| A | B |\n|---|---|\n| 1 | 2 |\n", "code").unwrap();
        assert!(tbl.contains("A") && tbl.contains("1"));
    }
}
