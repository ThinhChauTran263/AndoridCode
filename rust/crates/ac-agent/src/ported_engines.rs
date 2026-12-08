//! Unified runtime bridge exposing the `rust-anything`-gated pure-Rust core engines
//! ported from all 5 analyzed ADE harnesses to `ac-agent`:
//!
//! 1. `ac-ported-economizer::gated` — cache-aware token pricing, LoopGuard, MicroSkills, ToolPrune,
//!    and session ledger accounting (`accounting::fmt_tokens`, `effective`, `summarize`)
//! 2. `ac-ported-zcode::gated` — ordered JSON merge-patch, tool call summary, streaming preview,
//!    subagent profile frontmatter, fuzzy workspace file search, message projection policy,
//!    8-strategy edit matchers, 22-command bash read-only safety policy, `compact_policy`,
//!    `hook_config`, and `skill_scan_policy`
//! 3. `ac-ported-deepseek` — UTF-8/ANSI session title normalizer, remote stream protocol parser,
//!    sandbox runner failure diagnostics, canonical path-boundary checker, `hook_matcher`, and
//!    `output_retention`
//! 4. `ac-ported-opencode` — POSIX/Windows path engine, UTF-16 boundary clipper, URL-safe base64
//!    & sampled checksum, 44-extension artifact MIME/kind classifier, session title fallback,
//!    `permission_policy`, and `context_usage`
//! 5. `ac-ported-kirocrew` — steering ack parser/stripper, slash command matcher/help builder,
//!    raster magic-byte MIME sniffer, table renderer, fold delta, MCP diagnostics, `pem_scan`,
//!    `secret_entropy`, and `security_diagnostics`

use ac_ported_deepseek::output_retention::{TextRetainer, TextRetentionStrategy};
pub use ac_ported_economizer::gated::accounting::{LedgerSummary, PricedBy};
pub use ac_ported_opencode::context_usage::{
    BucketId, GlobalPaths, SyntheticUsageEntry, SystemUpdateUsageEntry, ToolCallClassification,
};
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

/// Formats a token count for HUD/status reporting via `ac_ported_economizer::gated::accounting::fmt_tokens`
/// (`"1.2M"`, `"340.0k"`, `"512"`, `"n/a"`, rolling `999,950 -> "1.0M"`).
pub fn format_tokens_hud(tokens: Option<u64>) -> String {
    ac_ported_economizer::gated::accounting::fmt_tokens(tokens.map(|t| t as f64))
}

/// Prices a usage payload with model-or-fallback labeling via `ac_ported_economizer::gated::accounting::effective`.
pub fn gated_accounting_effective(usage: Option<&Value>) -> Result<(Option<f64>, PricedBy), String> {
    ac_ported_economizer::gated::accounting::effective(usage)
}

/// Aggregates session ledger records via `ac_ported_economizer::gated::accounting::summarize`.
pub fn gated_accounting_summarize(records: &[Value]) -> Result<LedgerSummary, String> {
    ac_ported_economizer::gated::accounting::summarize(records)
}

/// Classifies a tool invocation into an OpenCode `context_usage` bucket and compact display label.
pub fn classify_tool_for_context_usage(
    name: &str,
    input: Option<&Value>,
    metadata: Option<&Value>,
) -> ToolCallClassification {
    let normalized = match name {
        "read_file" | "list_dir" | "repo_map" => "read",
        "write_file" | "file_write" => "write",
        "file_edit" | "edit_file" | "apply_patch" | "multi_edit" => "edit",
        "shell_exec" => "shell",
        "use_skill" => "skill",
        "delegate_subagent" => "subagent",
        other => other,
    };
    ac_ported_opencode::context_usage::classify_tool_call(normalized, input, metadata)
}

/// Retains a UTF-8-safe head+tail excerpt of `text` within `head_bytes + tail_bytes` via
/// `ac_ported_deepseek::output_retention::TextRetainer`.
pub fn retain_head_tail_utf8(text: &str, head_bytes: usize, tail_bytes: usize) -> String {
    if text.len() <= head_bytes.saturating_add(tail_bytes) {
        return text.to_string();
    }
    let mut head_r = TextRetainer::new(TextRetentionStrategy::Head {
        max_bytes: head_bytes,
    });
    head_r.push_str(text);
    let head = head_r.finish();

    let mut tail_r = TextRetainer::new(TextRetentionStrategy::Tail {
        max_bytes: tail_bytes,
    });
    tail_r.push_str(text);
    let tail = tail_r.finish();

    let omitted = text
        .len()
        .saturating_sub(head.text.len().saturating_add(tail.text.len()));
    format!(
        "{}\n[... {} bytes omitted ...]\n{}",
        head.text, omitted, tail.text
    )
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

/// Streaming filter that strips `[STEERING steer-...]` ack markers across arbitrary chunk
/// boundaries using `ac_ported_kirocrew::steer_ack::strip_steering_acks` without delaying normal prose.
#[derive(Debug, Default)]
pub struct SteerAckStreamFilter {
    pending: String,
}

impl SteerAckStreamFilter {
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn push(&mut self, chunk: &str) -> String {
        if chunk.is_empty() {
            return String::new();
        }
        self.pending.push_str(chunk);
        let stripped = strip_steering_acks(&self.pending).unwrap_or_else(|_| self.pending.clone());
        if let Some(hold_from) = find_potential_incomplete_steer_prefix(&stripped) {
            let emit = stripped[..hold_from].to_string();
            self.pending = stripped[hold_from..].to_string();
            emit
        } else {
            self.pending.clear();
            stripped
        }
    }

    pub fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            return String::new();
        }
        let tail = std::mem::take(&mut self.pending);
        strip_steering_acks(&tail).unwrap_or(tail)
    }
}

fn find_potential_incomplete_steer_prefix(text: &str) -> Option<usize> {
    let open = text.rfind('[')?;
    let tail = &text[open..];
    if tail.contains(']') {
        return None;
    }
    let lower = tail.to_ascii_lowercase();
    if "[steering".starts_with(&lower) || lower.starts_with("[steering") {
        Some(open)
    } else {
        None
    }
}

/// Sniffs raster image MIME type from raw magic bytes via the `rust-anything`-gated
/// `ac-ported-kirocrew::raster` engine.
pub fn sniff_attachment_raster_mime(header: &[u8]) -> Result<Option<String>, String> {
    ac_ported_kirocrew::raster::sniff_raster_mime(header.to_vec())
}

/// Media type for an image attachment sent to the provider. The magic bytes win over the declared
/// kind, because providers reject an image whose media type does not match its data.
pub fn resolve_image_media_type(declared_kind: &str, data: &[u8]) -> String {
    let declared = if declared_kind == "image_png" {
        "image/png"
    } else {
        "image/jpeg"
    };
    let head = &data[..data.len().min(16)];
    match sniff_attachment_raster_mime(head) {
        Ok(Some(mime))
            if matches!(
                mime.as_str(),
                "image/png" | "image/jpeg" | "image/gif" | "image/webp"
            ) =>
        {
            mime
        }
        _ => declared.to_string(),
    }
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
        // 1. TokenEconomizer gated pricing & accounting HUD formatting
        let eff = gated_effective_tokens("claude-sonnet-4-6", 1000, 5000, 200, 300).unwrap();
        assert!((eff - 3250.0).abs() < 1e-6);
        assert_eq!(format_tokens_hud(Some(512)), "512");
        assert_eq!(format_tokens_hud(Some(340_000)), "340.0k");
        assert_eq!(format_tokens_hud(Some(999_950)), "1.0M");
        assert_eq!(format_tokens_hud(None), "n/a");

        // 2. ZCode gated frontmatter & tool summary
        let fm = parse_subagent_profile_frontmatter(
            "---\nname: reviewer\ndescription: Code reviewer\n---\nPrompt body",
        )
        .unwrap();
        assert_eq!(fm["values"]["name"], json!("reviewer"));

        // 3. DeepSeek + OpenCode title normalization, output_retention, context_usage & partial JSON
        let title = normalize_session_title_with_fallback("\x1b[32m  Fix   parser  \x1b[0m", 64, 0);
        assert_eq!(title, "Fix parser");
        let fallback = normalize_session_title_with_fallback("   ", 64, 0);
        assert_eq!(fallback, "New session - 1970-01-01T00:00:00.000Z");
        let retained = retain_head_tail_utf8("Xin chào tiếng Việt 😀 — middle — kết thúc!", 12, 12);
        assert!(!retained.contains('\u{FFFD}'));
        assert!(retained.contains("bytes omitted"));
        let cls = classify_tool_for_context_usage("read_file", Some(&json!({"path": "src/lib.rs"})), None);
        assert_eq!(cls.cat, BucketId::Files);
        assert_eq!(cls.label, "src/lib.rs");

        let pj = inspect_streaming_tool_args(
            &[r#"{"path":"src/main.rs","content":"fn main() {"#],
            vec!["path".into(), "content".into()],
        )
        .unwrap();
        assert_eq!(pj["isSealed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["closed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["invalid"], json!(false));

        // Image media type follows the bytes, not the declared kind
        let png: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D];
        assert_eq!(resolve_image_media_type("image_jpeg", png), "image/png");
        assert_eq!(resolve_image_media_type("image_png", b"not an image"), "image/png");
        assert_eq!(resolve_image_media_type("image_jpeg", b""), "image/jpeg");

        // 4. OpenCode UTF-16 tail clipper
        assert_eq!(clip_utf16_tail("hello😀world", 5), "world");

        // 5. KiroCrew raster MIME sniffer, streaming steering ack stripper, & Markdown table renderer
        let png_sig: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(
            sniff_attachment_raster_mime(png_sig).unwrap().as_deref(),
            Some("image/png")
        );
        let mut filter = SteerAckStreamFilter::default();
        let mut streamed = String::new();
        streamed.push_str(&filter.push("[STEER"));
        streamed.push_str(&filter.push("ING steer-a1: got it] Continuing now."));
        streamed.push_str(&filter.finish());
        assert_eq!(streamed.trim(), "Continuing now.");

        let tbl =
            render_markdown_tables_for_mobile("| A | B |\n|---|---|\n| 1 | 2 |\n", "code").unwrap();
        assert!(tbl.contains("A") && tbl.contains("1"));
    }
}
