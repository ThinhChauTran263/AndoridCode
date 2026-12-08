//! Spill-to-disk retention policy adapted from deepseek-harness `packages/spill/spill-policy`.

use std::path::{Path, PathBuf};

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

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut idx = max_bytes;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(s: &str, min_bytes: usize) -> usize {
    if min_bytes >= s.len() {
        return s.len();
    }
    let mut idx = min_bytes;
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

/// If `text` exceeds `max_inline_chars`, writes full output to `spill_dir` and retains
/// UTF-8-safe head (`ceil(budget/2)`) + tail (`floor(budget/2)`) with spill file locator.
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

    let head_end = floor_char_boundary(text, head_budget);
    let tail_start = ceil_char_boundary(text, text.len().saturating_sub(tail_budget));

    let omitted = text.len().saturating_sub(head_end + (text.len() - tail_start));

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

    let inline = format!("{}{}{}", &text[..head_end], locator, &text[tail_start..]);
    let saved = text.len().saturating_sub(inline.len());

    SpillOutcome {
        inline_text: inline,
        spilled_path,
        truncated: true,
        chars_saved: saved,
    }
}

/// Model-free Phase-1 compaction pruner for aged historical tool results (`8192 -> 4096 head + 1024 tail`).
pub fn prune_historical_tool_result(text: &str) -> Option<(String, usize)> {
    if text.len() <= TOOL_PRUNE_THRESHOLD_CHARS {
        return None;
    }
    let head_end = floor_char_boundary(text, TOOL_PRUNE_HEAD_CHARS);
    let tail_start = ceil_char_boundary(text, text.len().saturating_sub(TOOL_PRUNE_TAIL_CHARS));
    let pruned = format!(
        "{}\n\n[... tool result middle pruned ...]\n\n{}",
        &text[..head_end],
        &text[tail_start..]
    );
    let saved = text.len().saturating_sub(pruned.len());
    Some((pruned, saved))
}
