//! Pure-Rust port of DeepSeek Harness bounded output retention
//! (`packages/util/output-retention/src/index.ts`) and replay-safe deterministic
//! tool-result middle pruner (`packages/compaction/compaction-tool-result-pruner`).
//!
//! Covers:
//! - [`ItemRetainer`]: head-bounded ordered unit retention with exact omission counts
//! - [`TextRetainer`]: streaming UTF-8-boundary-safe `Head`, `Tail`, and `HeadTail`
//!   byte retention with exact omitted-byte accounting and bounded rolling memory
//! - [`describe_omitted`] and [`truncate_without_splitting_surrogate_pair`]
//! - [`prune_tool_result_blocks`]: deterministic Unicode-codepoint head/middle/tail
//!   pruning preserving non-text rich blocks (`image`, etc.)

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Fixed marker substituted for every removed middle span by tool-result pruning.
pub const PRUNE_MARKER: &str = "\n\n[... tool result middle pruned ...]\n\n";
pub const DEFAULT_PRUNE_THRESHOLD_CHARS: usize = 8_192;
pub const DEFAULT_PRUNE_HEAD_CHARS: usize = 4_096;
pub const DEFAULT_PRUNE_TAIL_CHARS: usize = 1_024;

/// How much content a retainer omitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Omitted {
    None,
    Exact { count: usize },
    Unknown,
}

/// Decision returned after each `push()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushDecision {
    pub kept: bool,
    pub truncated: bool,
}

/// Finalized result for [`ItemRetainer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedItems<T> {
    pub items: Vec<T>,
    pub truncated: bool,
    pub seen: usize,
    pub kept: usize,
    pub omitted: Omitted,
}

/// Finalized result for [`TextRetainer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedText {
    pub text: String,
    pub truncated: bool,
    pub omitted_bytes: Omitted,
}

/// Strategy for [`TextRetainer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRetentionStrategy {
    Head { max_bytes: usize },
    Tail { max_bytes: usize },
    HeadTail { head_bytes: usize, tail_bytes: usize },
}

/// Bounds an ordered stream of logical units, keeping the first `max_items`.
#[derive(Debug, Clone)]
pub struct ItemRetainer<T> {
    max_items: usize,
    items: Vec<T>,
    seen: usize,
    omitted_count: usize,
}

impl<T> ItemRetainer<T> {
    pub fn head(max_items: usize) -> Self {
        Self {
            max_items,
            items: Vec::with_capacity(max_items.min(256)),
            seen: 0,
            omitted_count: 0,
        }
    }

    pub fn push(&mut self, item: T) -> PushDecision {
        self.seen += 1;
        if self.items.len() < self.max_items {
            self.items.push(item);
            PushDecision {
                kept: true,
                truncated: false,
            }
        } else {
            self.omitted_count += 1;
            PushDecision {
                kept: false,
                truncated: true,
            }
        }
    }

    pub fn finish(self) -> RetainedItems<T> {
        let truncated = self.omitted_count > 0;
        let kept = self.items.len();
        RetainedItems {
            items: self.items,
            truncated,
            seen: self.seen,
            kept,
            omitted: if truncated {
                Omitted::Exact {
                    count: self.omitted_count,
                }
            } else {
                Omitted::None
            },
        }
    }
}

fn trim_trailing_partial_utf8(bytes: &[u8]) -> &[u8] {
    if bytes.is_empty() {
        return bytes;
    }
    let mut i = bytes.len() - 1;
    let mut walked = 0usize;
    while walked < 3 && (bytes[i] & 0xc0) == 0x80 {
        if i == 0 {
            return bytes;
        }
        i -= 1;
        walked += 1;
    }
    let lead = bytes[i];
    let expected = if lead < 0x80 {
        1
    } else if lead < 0xe0 {
        2
    } else if lead < 0xf0 {
        3
    } else if lead < 0xf8 {
        4
    } else {
        0
    };
    if expected == 0 {
        return bytes;
    }
    if bytes.len() - i < expected {
        &bytes[..i]
    } else {
        bytes
    }
}

fn trim_leading_continuation_utf8(bytes: &[u8]) -> &[u8] {
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] & 0xc0) == 0x80 {
        i += 1;
    }
    &bytes[i..]
}

/// Bounds a byte-oriented text stream keeping a prefix, suffix, or both,
/// preserving UTF-8 boundaries at any budget cut with bounded memory.
#[derive(Debug, Clone)]
pub struct TextRetainer {
    prefix_cap: usize,
    suffix_cap: usize,
    prefix: Vec<u8>,
    suffix_chunks: VecDeque<Vec<u8>>,
    suffix_held: usize,
    total: usize,
}

impl TextRetainer {
    pub fn new(strategy: TextRetentionStrategy) -> Self {
        let (prefix_cap, suffix_cap) = match strategy {
            TextRetentionStrategy::Head { max_bytes } => (max_bytes, 0),
            TextRetentionStrategy::Tail { max_bytes } => (0, max_bytes),
            TextRetentionStrategy::HeadTail {
                head_bytes,
                tail_bytes,
            } => (head_bytes, tail_bytes),
        };
        Self {
            prefix_cap,
            suffix_cap,
            prefix: Vec::new(),
            suffix_chunks: VecDeque::new(),
            suffix_held: 0,
            total: 0,
        }
    }

    fn omitted_at(&self, total: usize) -> usize {
        let prefix_len = total.min(self.prefix_cap);
        let suffix_len = (total - prefix_len).min(self.suffix_cap);
        total - prefix_len - suffix_len
    }

    pub fn push_str(&mut self, chunk: &str) -> PushDecision {
        self.push_bytes(chunk.as_bytes())
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) -> PushDecision {
        let before = self.total;
        self.total = self.total.saturating_add(bytes.len());

        let room = self.prefix_cap.saturating_sub(self.prefix.len());
        let take = room.min(bytes.len());
        if take > 0 {
            self.prefix.extend_from_slice(&bytes[..take]);
        }

        if self.suffix_cap > 0 && !bytes.is_empty() {
            if bytes.len() >= self.suffix_cap {
                self.suffix_chunks.clear();
                let start = bytes.len() - self.suffix_cap;
                self.suffix_chunks.push_back(bytes[start..].to_vec());
                self.suffix_held = self.suffix_cap;
            } else {
                self.suffix_chunks.push_back(bytes.to_vec());
                self.suffix_held += bytes.len();
                while let Some(front) = self.suffix_chunks.front() {
                    if self.suffix_held - front.len() >= self.suffix_cap {
                        let len = front.len();
                        self.suffix_chunks.pop_front();
                        self.suffix_held -= len;
                    } else {
                        break;
                    }
                }
                if self.suffix_held > self.suffix_cap {
                    let excess = self.suffix_held - self.suffix_cap;
                    if let Some(front) = self.suffix_chunks.front_mut() {
                        *front = front[excess..].to_vec();
                        self.suffix_held -= excess;
                    }
                }
            }
        }

        let omitted_now = self.omitted_at(self.total);
        let dropped_this_chunk = omitted_now > self.omitted_at(before);
        PushDecision {
            kept: !dropped_this_chunk,
            truncated: omitted_now > 0,
        }
    }

    pub fn finish(self) -> RetainedText {
        let prefix_len = self.total.min(self.prefix_cap);
        let suffix_len = (self.total - prefix_len).min(self.suffix_cap);

        let mut suffix_all = Vec::with_capacity(self.suffix_held);
        for chunk in &self.suffix_chunks {
            suffix_all.extend_from_slice(chunk);
        }
        let suffix_start = suffix_all.len().saturating_sub(suffix_len);
        let suffix_slice = &suffix_all[suffix_start..];

        let budget_omitted = self.omitted_at(self.total);
        let (text, kept_len) = if budget_omitted > 0 {
            let kept_prefix = trim_trailing_partial_utf8(&self.prefix);
            let kept_suffix = trim_leading_continuation_utf8(suffix_slice);
            let mut combined = String::with_capacity(kept_prefix.len() + kept_suffix.len());
            combined.push_str(&String::from_utf8_lossy(kept_prefix));
            combined.push_str(&String::from_utf8_lossy(kept_suffix));
            (combined, kept_prefix.len() + kept_suffix.len())
        } else {
            let mut whole = Vec::with_capacity(self.prefix.len() + suffix_slice.len());
            whole.extend_from_slice(&self.prefix);
            whole.extend_from_slice(suffix_slice);
            let len = whole.len();
            (String::from_utf8_lossy(&whole).into_owned(), len)
        };

        let omitted = self.total.saturating_sub(kept_len);
        let truncated = omitted > 0;
        RetainedText {
            text,
            truncated,
            omitted_bytes: if truncated {
                Omitted::Exact { count: omitted }
            } else {
                Omitted::None
            },
        }
    }
}

/// Standardized omission wording matching DeepSeek `describeOmitted`.
pub fn describe_omitted(omitted: Omitted, unit: &str) -> String {
    match omitted {
        Omitted::None => String::new(),
        Omitted::Exact { count } => format!("Omitted {count} {unit}."),
        Omitted::Unknown => format!("More {unit} were omitted."),
    }
}

/// Caps `text` at `max_utf16_units` UTF-16 code units without ever splitting a
/// supplementary character (astral surrogate pair).
pub fn truncate_without_splitting_surrogate_pair(text: &str, max_utf16_units: usize) -> &str {
    let mut units = 0usize;
    let mut end_byte = 0usize;
    for (idx, ch) in text.char_indices() {
        let len_utf16 = ch.len_utf16();
        if units + len_utf16 > max_utf16_units {
            return &text[..idx];
        }
        units += len_utf16;
        end_byte = idx + ch.len_utf8();
    }
    &text[..end_byte]
}

// ---------------------------------------------------------------------------
// Deterministic tool-result middle pruner (`compaction-tool-result-pruner`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResultPruneConfig {
    pub threshold_chars: usize,
    pub head_chars: usize,
    pub tail_chars: usize,
}

impl Default for ToolResultPruneConfig {
    fn default() -> Self {
        Self {
            threshold_chars: DEFAULT_PRUNE_THRESHOLD_CHARS,
            head_chars: DEFAULT_PRUNE_HEAD_CHARS,
            tail_chars: DEFAULT_PRUNE_TAIL_CHARS,
        }
    }
}

/// Counts Unicode code points (matching JS `Array.from(text).length`).
pub fn code_point_length(text: &str) -> usize {
    text.chars().count()
}

/// Validates and resolves tool-result pruning budgets.
pub fn resolve_prune_config(
    threshold_chars: Option<usize>,
    head_chars: Option<usize>,
    tail_chars: Option<usize>,
) -> Result<ToolResultPruneConfig, String> {
    let cfg = ToolResultPruneConfig {
        threshold_chars: threshold_chars.unwrap_or(DEFAULT_PRUNE_THRESHOLD_CHARS),
        head_chars: head_chars.unwrap_or(DEFAULT_PRUNE_HEAD_CHARS),
        tail_chars: tail_chars.unwrap_or(DEFAULT_PRUNE_TAIL_CHARS),
    };
    if cfg.threshold_chars == 0 {
        return Err("ToolResultPruneConfig: thresholdChars (0) must be a positive integer".into());
    }
    let emitted = cfg
        .head_chars
        .saturating_add(code_point_length(PRUNE_MARKER))
        .saturating_add(cfg.tail_chars);
    if emitted > cfg.threshold_chars {
        return Err(format!(
            "ToolResultPruneConfig: headChars + marker + tailChars ({emitted}) must be at most thresholdChars ({})",
            cfg.threshold_chars
        ));
    }
    Ok(cfg)
}

/// Measures total Unicode code points across all `{"type": "text", "text": ...}` blocks.
pub fn measure_tool_result_blocks(blocks: &[Value]) -> usize {
    blocks
        .iter()
        .filter_map(|b| {
            let obj = b.as_object()?;
            if obj.get("type").and_then(Value::as_str) != Some("text") {
                return None;
            }
            obj.get("text").and_then(Value::as_str).map(code_point_length)
        })
        .sum()
}

/// Prunes the middle of over-budget text blocks while preserving rich non-text
/// blocks in order. Returns `Ok(None)` when content is already within budget.
pub fn prune_tool_result_blocks(
    blocks: &[Value],
    config: ToolResultPruneConfig,
) -> Result<Option<Vec<Value>>, String> {
    let _ = resolve_prune_config(
        Some(config.threshold_chars),
        Some(config.head_chars),
        Some(config.tail_chars),
    )?;
    let total_chars = measure_tool_result_blocks(blocks);
    if total_chars <= config.threshold_chars {
        return Ok(None);
    }

    let removed_start = config.head_chars;
    let removed_end = total_chars.saturating_sub(config.tail_chars);
    let mut pruned: Vec<Value> = Vec::with_capacity(blocks.len());
    let mut consumed = 0usize;
    let mut marker_inserted = false;

    for block in blocks {
        let is_text = block
            .as_object()
            .and_then(|o| o.get("type"))
            .and_then(Value::as_str)
            == Some("text");
        if !is_text {
            pruned.push(block.clone());
            continue;
        }
        let text_str = block
            .as_object()
            .and_then(|o| o.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let points: Vec<char> = text_str.chars().collect();
        let block_start = consumed;
        let block_end = block_start + points.len();
        let head_end = points
            .len()
            .min(removed_start.saturating_sub(block_start));
        let tail_start = points
            .len()
            .min(removed_end.saturating_sub(block_start));
        let intersects_removed = block_start < removed_end && block_end > removed_start;
        let marker = if intersects_removed && !marker_inserted {
            marker_inserted = true;
            PRUNE_MARKER
        } else {
            ""
        };
        let mut rebuilt = String::new();
        for &ch in &points[..head_end] {
            rebuilt.push(ch);
        }
        rebuilt.push_str(marker);
        for &ch in &points[tail_start..] {
            rebuilt.push(ch);
        }
        if !rebuilt.is_empty() {
            let mut next_block = block.clone();
            if let Some(obj) = next_block.as_object_mut() {
                obj.insert("text".into(), Value::String(rebuilt));
            }
            pruned.push(next_block);
        }
        consumed = block_end;
    }

    if !marker_inserted {
        return Err("tool-result prune: failed to locate the removed text span".into());
    }
    let chars_after = measure_tool_result_blocks(&pruned);
    if chars_after > config.threshold_chars || chars_after >= total_chars {
        return Err("tool-result prune: replacement must be smaller and within threshold".into());
    }
    Ok(Some(pruned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn item_retainer_counts_exact_omissions() {
        let mut r = ItemRetainer::head(2);
        assert_eq!(r.push("a"), PushDecision { kept: true, truncated: false });
        assert_eq!(r.push("b"), PushDecision { kept: true, truncated: false });
        assert_eq!(r.push("c"), PushDecision { kept: false, truncated: true });
        let out = r.finish();
        assert_eq!(out.items, vec!["a", "b"]);
        assert_eq!(out.seen, 3);
        assert_eq!(out.kept, 2);
        assert_eq!(out.omitted, Omitted::Exact { count: 1 });
        assert_eq!(describe_omitted(out.omitted, "items"), "Omitted 1 items.");
    }

    #[test]
    fn text_retainer_preserves_utf8_boundaries_across_head_tail_and_vietnamese() {
        // Non-truncated headTail preserves multibyte character straddling the split
        let mut exact = TextRetainer::new(TextRetentionStrategy::HeadTail {
            head_bytes: 2,
            tail_bytes: 10,
        });
        exact.push_str("a😀b");
        let res = exact.finish();
        assert_eq!(res.text, "a😀b");
        assert!(!res.truncated);
        assert_eq!(res.omitted_bytes, Omitted::None);

        // Truncated headTail trims partial UTF-8 bytes cleanly (zero U+FFFD)
        let mut cut = TextRetainer::new(TextRetentionStrategy::HeadTail {
            head_bytes: 3, // cuts inside 4-byte emoji
            tail_bytes: 3, // cuts inside Vietnamese multibyte
        });
        cut.push_str("a😀middle-content-tiếng");
        let res_cut = cut.finish();
        assert!(res_cut.truncated);
        assert!(!res_cut.text.contains('\u{FFFD}'));
        assert!(res_cut.text.starts_with('a'));
    }

    #[test]
    fn surrogate_safe_truncation_and_tool_result_pruner() {
        // "hi😀!" is 2 + 2 + 1 = 5 UTF-16 units; capping at 3 must drop the emoji cleanly
        assert_eq!(truncate_without_splitting_surrogate_pair("hi😀!", 3), "hi");
        assert_eq!(truncate_without_splitting_surrogate_pair("hi😀!", 4), "hi😀");

        let Ok(cfg) = resolve_prune_config(Some(100), Some(20), Some(10)) else {
            panic!("valid cfg");
        };
        let blocks = vec![
            json!({"type": "text", "text": format!("{}{}", "A".repeat(80), "B".repeat(80))}),
            json!({"type": "image", "mime": "image/png"}),
        ];
        let Ok(Some(pruned)) = prune_tool_result_blocks(&blocks, cfg) else {
            panic!("should prune");
        };
        assert_eq!(pruned.len(), 2);
        assert_eq!(pruned[1]["type"], json!("image"));
        let txt = pruned[0]["text"].as_str().unwrap_or("");
        assert!(txt.starts_with(&"A".repeat(20)));
        assert!(txt.contains(PRUNE_MARKER));
        assert!(txt.ends_with(&"B".repeat(10)));
        assert!(code_point_length(txt) <= 100);
    }
}
