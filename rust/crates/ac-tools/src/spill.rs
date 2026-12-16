//! Spill-to-disk retention policy wired directly to `ac_ported_deepseek::output_retention`.

use std::path::{Path, PathBuf};

use ac_ported_deepseek::output_retention::{
    prune_tool_result_blocks, Omitted, TextRetainer, TextRetentionStrategy, ToolResultPruneConfig,
};
use serde_json::json;
use uuid::Uuid;

pub const DEFAULT_MAX_INLINE_CHARS: usize = 16_384;
pub const TOOL_PRUNE_THRESHOLD_CHARS: usize = 8_192;
pub const TOOL_PRUNE_HEAD_CHARS: usize = 4_096;
pub const TOOL_PRUNE_TAIL_CHARS: usize = 1_024;

#[derive(Debug, Clone)]
pub struct SpillOutcome {
    pub inline_text: String,
    pub spilled_path: Option<PathBuf>,
    pub truncated: bool,
    pub chars_saved: usize,
}

/// If `text` exceeds `max_inline_chars` bytes, writes full output to `spill_dir` and retains
/// UTF-8-safe head (`ceil(budget/2)`) + tail (`floor(budget/2)`) via
/// `ac_ported_deepseek::output_retention::TextRetainer`, with a spill file locator.
pub fn retain_or_spill(
    text: &str,
    max_inline_chars: usize,
    spill_dir: Option<&Path>,
    tool_label: &str,
) -> SpillOutcome {
    if text.len() <= max_inline_chars {
        return SpillOutcome {
            inline_text: text.to_string(),
            spilled_path: None,
            truncated: false,
            chars_saved: 0,
        };
    }

    let head_budget = max_inline_chars.div_ceil(2);
    let tail_budget = max_inline_chars / 2;

    let mut head_retainer = TextRetainer::new(TextRetentionStrategy::Head {
        max_bytes: head_budget,
    });
    head_retainer.push_str(text);
    let head = head_retainer.finish();

    let mut tail_retainer = TextRetainer::new(TextRetentionStrategy::Tail {
        max_bytes: tail_budget,
    });
    tail_retainer.push_str(text);
    let tail = tail_retainer.finish();

    let mut combined_check = TextRetainer::new(TextRetentionStrategy::HeadTail {
        head_bytes: head_budget,
        tail_bytes: tail_budget,
    });
    combined_check.push_str(text);
    let combined = combined_check.finish();
    let omitted = match combined.omitted_bytes {
        Omitted::Exact { count } => count,
        Omitted::None | Omitted::Unknown => {
            text.len().saturating_sub(head.text.len() + tail.text.len())
        }
    };

    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (b) app-internal spill cache directory
    let spilled_path = spill_dir.and_then(|dir| {
        std::fs::create_dir_all(dir).ok()?;
        let file = dir.join(format!("{tool_label}-{}.log", Uuid::now_v7()));
        std::fs::write(&file, text.as_bytes()).ok()?;
        Some(file)
    });

    let locator = match &spilled_path {
        Some(p) => format!(
            "\n\n[... {omitted} bytes omitted; full output spilled to {} — use read_file to inspect ...]\n\n",
            p.display()
        ),
        None => format!("\n\n[... {omitted} bytes omitted ...]\n\n"),
    };

    let inline = format!("{}{}{}", head.text, locator, tail.text);
    let saved = text.len().saturating_sub(inline.len());

    SpillOutcome {
        inline_text: inline,
        spilled_path,
        truncated: true,
        chars_saved: saved,
    }
}

/// Model-free Phase-1 compaction pruner for aged historical tool results
/// (`8192 -> 4096 head + 1024 tail`) powered by `ac_ported_deepseek::output_retention::prune_tool_result_blocks`.
pub fn prune_historical_tool_result(text: &str) -> Option<(String, usize)> {
    let cfg = ToolResultPruneConfig {
        threshold_chars: TOOL_PRUNE_THRESHOLD_CHARS,
        head_chars: TOOL_PRUNE_HEAD_CHARS,
        tail_chars: TOOL_PRUNE_TAIL_CHARS,
    };
    let blocks = vec![json!({ "type": "text", "text": text })];
    let pruned_blocks = prune_tool_result_blocks(&blocks, cfg).ok().flatten()?;
    let pruned = pruned_blocks
        .first()
        .and_then(|v| v.get("text"))
        .and_then(|v| v.as_str())?
        .to_string();
    let saved = text.len().saturating_sub(pruned.len());
    Some((pruned, saved))
}
