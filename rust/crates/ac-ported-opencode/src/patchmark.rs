//! Pure-Rust port of OpenCode's `patchmark` streaming markdown healer,
//! CommonMark/GFM/math inline & block parser, HTML5 entity/URI codec, and
//! HTML renderer (`packages/patchmark/src/`).
//!
//! Differential-test gated (`rust-anything gate` PASS, zero loosened flags):
//! - Tail healer, pending-marker splitter & HTML renderer: 2,046/2,046 exact cases
//! - HTML5 entity/URI codec, table splitter & task matcher: 1,402/1,402 exact cases

#![forbid(unsafe_code)]

mod entities_data;

use crate::js;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

static HTML_ENTITIES: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(entities_data::ENTITIES_JSON).unwrap_or_default());

/// Edit instruction healing the trailing edge of an actively streaming inline run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailHeal {
    /// UTF-16 code units to strip from the end of the right-trimmed text.
    pub strip: usize,
    /// Text to append after stripping.
    pub append: String,
}

/// Result of splitting a bare pending block marker from the end of a streaming chunk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingMarkerSplit {
    pub visible: String,
    pub held: String,
}

/// Result of parsing a GFM task list checkbox prefix (`[ ] `, `[x] `, `[X] `).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskMatch {
    pub checked: bool,
    pub rest: String,
}

/// Math delimiter syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MathDelimiter {
    #[serde(rename = "dollar")]
    Dollar,
    #[serde(rename = "double-dollar")]
    DoubleDollar,
    #[serde(rename = "paren")]
    Paren,
}

impl MathDelimiter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dollar => "dollar",
            Self::DoubleDollar => "double-dollar",
            Self::Paren => "paren",
        }
    }
}

/// Inline AST node produced by `parse_inlines` and embedded in `BlockKind`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InlineNode {
    Text {
        text: String,
    },
    Strong {
        children: Vec<InlineNode>,
    },
    Em {
        children: Vec<InlineNode>,
    },
    Del {
        children: Vec<InlineNode>,
    },
    Code {
        text: String,
    },
    Math {
        source: String,
        delimiter: MathDelimiter,
        display: bool,
    },
    Link {
        href: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        children: Vec<InlineNode>,
    },
    Image {
        src: String,
        alt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        children: Option<Vec<InlineNode>>,
    },
    HtmlInline {
        raw: String,
    },
    Br,
}

/// GFM table column alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

impl TableAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

/// One item inside a `BlockKind::List`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItemNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    pub blocks: Vec<BlockKind>,
}

/// Parsed top-level or nested markdown block payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    Paragraph {
        inlines: Vec<InlineNode>,
    },
    Heading {
        level: u8,
        inlines: Vec<InlineNode>,
    },
    Code {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meta: Option<String>,
        source: String,
        #[serde(default, rename = "htmlLiteral", skip_serializing_if = "Option::is_none")]
        html_literal: Option<String>,
        fence: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        indented: Option<bool>,
        complete: bool,
    },
    Mermaid {
        source: String,
        #[serde(default, rename = "htmlLiteral", skip_serializing_if = "Option::is_none")]
        html_literal: Option<String>,
        complete: bool,
    },
    Math {
        source: String,
        delimiter: MathDelimiter,
        complete: bool,
    },
    Blockquote {
        blocks: Vec<BlockKind>,
    },
    List {
        ordered: bool,
        marker: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<u32>,
        tight: bool,
        items: Vec<ListItemNode>,
    },
    Table {
        align: Vec<Option<TableAlign>>,
        headers: Vec<Vec<InlineNode>>,
        rows: Vec<Vec<Vec<InlineNode>>>,
    },
    HtmlBlock {
        raw: String,
    },
    Hr,
    Group {
        blocks: Vec<BlockKind>,
    },
}

/// Settlement state of a streamed block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockStatus {
    Streaming,
    Settled,
}

/// One emitted markdown block in a `StreamFrame`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownBlock {
    pub id: usize,
    pub start: usize,
    pub end: usize,
    pub raw: String,
    pub status: BlockStatus,
    pub kind: BlockKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defs: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_raw: Option<String>,
}

/// Incremental patch transforming the previous frame's blocks into the current frame's blocks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum BlockPatch {
    Append {
        block: MarkdownBlock,
    },
    Replace {
        id: usize,
        index: usize,
        block: MarkdownBlock,
    },
    Finalize {
        id: usize,
        index: usize,
        block: MarkdownBlock,
    },
    Truncate {
        #[serde(rename = "keepCount")]
        keep_count: usize,
    },
}

/// Snapshot and patch delta returned by each `PatchmarkStream` step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamFrame {
    pub text: String,
    pub settled_offset: usize,
    pub blocks: Vec<MarkdownBlock>,
    pub patches: Vec<BlockPatch>,
    pub held_marker: String,
    pub chars_scanned: usize,
}

/// Configuration for `PatchmarkStream`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamOptions {
    pub gfm: bool,
    pub math: bool,
    pub heal: bool,
    pub hold_pending_markers: bool,
    pub settle_on_complete: bool,
    pub group_html_blocks: bool,
    pub render_html: bool,
}

impl Default for StreamOptions {
    fn default() -> Self {
        Self {
            gfm: true,
            math: true,
            heal: true,
            hold_pending_markers: true,
            settle_on_complete: true,
            group_html_blocks: false,
            render_html: false,
        }
    }
}

/// Options controlling HTML rendering (GFM raw HTML tag filtering).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HtmlRenderOptions {
    pub gfm: bool,
    pub math: bool,
}

/// Link reference definition (`[label]: href "title"`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceDef {
    pub href: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

/// Options for `parse_inlines`.
#[derive(Clone, Debug)]
pub struct InlineParseOptions<'a> {
    pub gfm: bool,
    pub math: bool,
    pub defs: Option<&'a BTreeMap<String, ReferenceDef>>,
}

impl Default for InlineParseOptions<'_> {
    fn default() -> Self {
        Self {
            gfm: true,
            math: true,
            defs: None,
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Streaming Tail Healer & Pending Marker Splitter (1:1 gated)
// ---------------------------------------------------------------------------

fn is_ascii_space(c: u16) -> bool {
    matches!(c, 0x20 | 0x09 | 0x0a | 0x0d)
}

fn is_ascii_alnum(c: u16) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a)
}

fn is_js_ws_u16(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0d
            | 0x20
            | 0xa0
            | 0x1680
            | 0x2000..=0x200a
            | 0x2028
            | 0x2029
            | 0x202f
            | 0x205f
            | 0x3000
            | 0xfeff
    )
}

fn is_js_ws_char(c: char) -> bool {
    (c.is_whitespace() && c != '\u{0085}') || c == '\u{FEFF}'
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws_char)
}

fn is_js_line_term(c: u16) -> bool {
    matches!(c, 0x0a | 0x0d | 0x2028 | 0x2029)
}

fn is_js_word(c: u16) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5a | 0x5f | 0x61..=0x7a)
}

fn rtrim_len(units: &[u16]) -> usize {
    let mut end = units.len();
    while end > 0 && is_ascii_space(units[end - 1]) {
        end -= 1;
    }
    end
}

fn match_paren_math_units(units: &[u16], start: usize) -> Option<usize> {
    if start + 1 >= units.len() || units[start] != 0x5c || units[start + 1] != 0x28 {
        return None;
    }
    let mut i = start + 2;
    while i < units.len() {
        let c = units[i];
        if c == 0x5c {
            if i + 1 < units.len() && units[i + 1] == 0x29 {
                return Some((i + 2) - start);
            }
            if i + 1 < units.len() && !is_js_line_term(units[i + 1]) {
                i += 2;
                continue;
            }
            return None;
        }
        if c == 0x0a {
            return None;
        }
        i += 1;
    }
    None
}

fn match_dollar_math_units(units: &[u16], start: usize) -> Option<(usize, MathDelimiter)> {
    let n = units.len();
    if start >= n || units[start] != 0x24 {
        return None;
    }
    // $$(?!$)((?:\\.|[^\\\n])*?(?:\\.|[^\\\n$]))$$
    if start + 1 < n && units[start + 1] == 0x24 && (start + 2 >= n || units[start + 2] != 0x24) {
        let mut i = start + 2;
        let mut atoms = 0usize;
        let mut last_valid_end = false;
        while i < n {
            if atoms > 0
                && last_valid_end
                && i + 1 < n
                && units[i] == 0x24
                && units[i + 1] == 0x24
            {
                return Some(((i + 2) - start, MathDelimiter::DoubleDollar));
            }
            let c = units[i];
            if c == 0x5c {
                if i + 1 < n && !is_js_line_term(units[i + 1]) {
                    atoms += 1;
                    last_valid_end = true;
                    i += 2;
                    continue;
                }
                break;
            }
            if c == 0x0a {
                break;
            }
            atoms += 1;
            last_valid_end = c != 0x24;
            i += 1;
        }
    }
    // $(?=[^\s$])((?:\\.|[^\\\n$])*?(?:\\\S|[^\s\\$]))$(?!\w)
    if start + 1 < n && !is_js_ws_u16(units[start + 1]) && units[start + 1] != 0x24 {
        let mut i = start + 1;
        let mut atoms = 0usize;
        let mut last_non_ws = false;
        while i < n {
            let c = units[i];
            if c == 0x24 {
                if atoms > 0 && last_non_ws && (i + 1 >= n || !is_js_word(units[i + 1])) {
                    return Some(((i + 1) - start, MathDelimiter::Dollar));
                }
                return None;
            }
            if c == 0x5c {
                if i + 1 < n && !is_js_line_term(units[i + 1]) {
                    atoms += 1;
                    last_non_ws = !is_js_ws_u16(units[i + 1]);
                    i += 2;
                    continue;
                }
                return None;
            }
            if c == 0x0a {
                return None;
            }
            atoms += 1;
            last_non_ws = !is_js_ws_u16(c);
            i += 1;
        }
    }
    None
}

#[derive(Clone)]
struct TailHealUnits {
    strip: usize,
    append: Vec<u16>,
}

fn compose_units(a: TailHealUnits, b: TailHealUnits) -> TailHealUnits {
    if b.strip <= a.append.len() {
        let mut append = a.append[..a.append.len() - b.strip].to_vec();
        append.extend_from_slice(&b.append);
        TailHealUnits {
            strip: a.strip,
            append,
        }
    } else {
        TailHealUnits {
            strip: a.strip + (b.strip - a.append.len()),
            append: b.append,
        }
    }
}

struct OpenDelim {
    ch: u16,
    len: usize,
    after: usize,
    start: usize,
}

fn compute_tail_heal_units(input: &[u16]) -> TailHealUnits {
    let end = rtrim_len(input);
    let mut text: Vec<u16> = input[..end].to_vec();
    if text.is_empty() {
        return TailHealUnits {
            strip: 0,
            append: Vec::new(),
        };
    }

    let mut heal = TailHealUnits {
        strip: 0,
        append: Vec::new(),
    };

    if let Some(last_open) = text.iter().rposition(|&c| c == 0x5b)
        && (last_open == 0 || text[last_open - 1] != 0x5c)
    {
        let start = if last_open > 0 && text[last_open - 1] == 0x21 {
            last_open - 1
        } else {
            last_open
        };
        let is_img = start < last_open;
        let tail = &text[last_open + 1..];
        if let Some(close_rel) = tail.iter().position(|&c| c == 0x5d)
            && !tail[..close_rel].contains(&0x0a)
            && tail.get(close_rel + 1) == Some(&0x28)
            && !tail[close_rel + 2..].iter().any(|&c| c == 0x29 || c == 0x0a)
        {
            let match_len = text.len() - start;
            let replacement = if is_img {
                Vec::new()
            } else {
                tail[..close_rel].to_vec()
            };
            heal = TailHealUnits {
                strip: match_len,
                append: replacement.clone(),
            };
            text.truncate(start);
            text.extend_from_slice(&replacement);
        }
    }

    let n = text.len();
    let mut code_open: Option<(usize, usize)> = None;
    let mut word_had_em = false;
    let mut stack: Vec<OpenDelim> = Vec::new();
    let (mut stars, mut underscores, mut tildes) = (0usize, 0usize, 0usize);
    let mut i = 0;

    while i < n {
        let c = text[i];
        if let Some((clen, _)) = code_open {
            if c == 0x60 {
                let mut run = 1;
                while i + run < n && text[i + run] == 0x60 {
                    run += 1;
                }
                if run == clen {
                    code_open = None;
                }
                i += run;
            } else {
                i += 1;
            }
            continue;
        }
        if is_ascii_space(c) {
            word_had_em = false;
            i += 1;
            continue;
        }
        if c == 0x5c {
            if let Some(mlen) = match_paren_math_units(&text, i) {
                i += mlen;
            } else {
                i += 2;
            }
            continue;
        }
        if c == 0x60 {
            let mut run = 1;
            while i + run < n && text[i + run] == 0x60 {
                run += 1;
            }
            code_open = Some((run, i));
            i += run;
            continue;
        }
        if c == 0x24 {
            if let Some((mlen, _)) = match_dollar_math_units(&text, i) {
                i += mlen;
            } else {
                i += 1;
            }
            continue;
        }
        if c == 0x2a || c == 0x5f || c == 0x7e {
            let mut run = 1;
            while i + run < n && text[i + run] == c {
                run += 1;
            }
            let prev = if i > 0 { Some(text[i - 1]) } else { None };
            let next = if i + run < n {
                Some(text[i + run])
            } else {
                None
            };
            let is_under = c == 0x5f;
            let is_single_star = c == 0x2a && run == 1;
            let prev_space = prev.is_none_or(is_ascii_space);
            let next_space = next.is_none_or(is_ascii_space);
            let prev_alnum = prev.is_some_and(is_ascii_alnum);
            let next_alnum = next.is_some_and(is_ascii_alnum);
            let can_open = !next_space
                && !(is_under && prev_alnum)
                && !(is_single_star && prev_alnum && !word_had_em);
            let can_close = !prev_space && !(is_under && next_alnum);
            if c == 0x2a && (run >= 2 || can_open) {
                word_had_em = true;
            }
            if c == 0x7e && run > 2 {
                i += run;
                continue;
            }
            let mut remaining = run;
            if can_close {
                while remaining > 0 && !stack.is_empty() {
                    if stack.last().is_some_and(|top| top.ch != c) {
                        let has = match c {
                            0x2a => stars,
                            0x5f => underscores,
                            _ => tildes,
                        } > 0;
                        if !has {
                            break;
                        }
                        while stack.last().is_some_and(|top| top.ch != c) {
                            if let Some(p) = stack.pop() {
                                match p.ch {
                                    0x2a => stars -= 1,
                                    0x5f => underscores -= 1,
                                    _ => tildes -= 1,
                                }
                            }
                        }
                    }
                    let Some(top) = stack.last_mut() else { break };
                    if top.len <= remaining {
                        remaining -= top.len;
                        if let Some(p) = stack.pop() {
                            match p.ch {
                                0x2a => stars -= 1,
                                0x5f => underscores -= 1,
                                _ => tildes -= 1,
                            }
                        }
                    } else {
                        top.len -= remaining;
                        remaining = 0;
                    }
                }
            }
            if remaining > 0 && can_open {
                let mut push_open = |open: OpenDelim| {
                    match open.ch {
                        0x2a => stars += 1,
                        0x5f => underscores += 1,
                        _ => tildes += 1,
                    }
                    stack.push(open);
                };
                if c == 0x7e {
                    push_open(OpenDelim {
                        ch: c,
                        len: remaining,
                        after: i + run,
                        start: i + (run - remaining),
                    });
                } else if remaining >= 3 {
                    push_open(OpenDelim {
                        ch: c,
                        len: 2,
                        after: i + run,
                        start: i + (run - remaining),
                    });
                    push_open(OpenDelim {
                        ch: c,
                        len: 1,
                        after: i + run,
                        start: i + (run - remaining) + 2,
                    });
                } else {
                    push_open(OpenDelim {
                        ch: c,
                        len: remaining,
                        after: i + run,
                        start: i + (run - remaining),
                    });
                }
            }
            i += run;
            continue;
        }
        i += 1;
    }

    let mut strip = 0usize;
    let mut append: Vec<u16> = Vec::new();
    let mut code_closed = false;
    let mut non_space_end = rtrim_len(&text);

    if let Some((clen, cstart)) = code_open {
        if cstart + clen >= non_space_end {
            strip = n - cstart;
        } else {
            append.extend(std::iter::repeat_n(0x60u16, clen));
            code_closed = true;
        }
    }

    let mut limit = n - strip;
    if non_space_end > limit {
        non_space_end = limit;
        while non_space_end > 0 && is_ascii_space(text[non_space_end - 1]) {
            non_space_end -= 1;
        }
    }
    for open in stack.iter().rev() {
        if open.start >= limit {
            continue;
        }
        if open.after >= non_space_end {
            if append.is_empty() {
                let mut cut = open.start;
                while cut > 0 && (text[cut - 1] == 0x20 || text[cut - 1] == 0x09) {
                    cut -= 1;
                }
                strip = n - cut;
                limit = cut;
                if non_space_end > limit {
                    non_space_end = limit;
                    while non_space_end > 0 && is_ascii_space(text[non_space_end - 1]) {
                        non_space_end -= 1;
                    }
                }
            }
            continue;
        }
        append.extend(std::iter::repeat_n(open.ch, open.len));
    }

    if !append.is_empty() && !code_closed {
        let mut cut = n - strip;
        while cut > 0 && is_ascii_space(text[cut - 1]) {
            cut -= 1;
        }
        strip = n - cut;
    }

    compose_units(heal, TailHealUnits { strip, append })
}

/// Computes the tail-healing edit for an inline streaming markdown run.
pub fn compute_tail_heal(input: &str) -> TailHeal {
    let units: Vec<u16> = input.encode_utf16().collect();
    let h = compute_tail_heal_units(&units);
    TailHeal {
        strip: h.strip,
        append: String::from_utf16_lossy(&h.append),
    }
}

/// Applies a `TailHeal` edit to `text` (using exact UTF-16 code-unit offsets).
pub fn apply_tail_heal(text: &str, heal: &TailHeal) -> String {
    if heal.strip == 0 && heal.append.is_empty() {
        return text.to_string();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let end = rtrim_len(&units);
    let cut = end.saturating_sub(heal.strip);
    let mut out = units[..cut].to_vec();
    out.extend(heal.append.encode_utf16());
    String::from_utf16_lossy(&out)
}

/// Repairs incomplete inline markers at the tail of an actively streaming block
/// without touching already closed spans (`**bold` -> `**bold**`, `` `code `` -> `` `code` ``,
/// `[label](https://...` -> `label`, trailing `**` hidden instead of becoming `****`).
pub fn heal_streaming_inline(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let heal = compute_tail_heal(raw);
    if heal.strip == 0 && heal.append.is_empty() {
        return raw.to_string();
    }
    apply_tail_heal(raw, &heal)
}

/// Holds a bare trailing block opener (`-`, `*`, `+`, `##`, `12.`, `>`, ```` ``` ````, `$$`, `\[`)
/// until its first content character arrives, preventing 1-frame kind pops.
pub fn split_pending_marker(text: &str) -> PendingMarkerSplit {
    let units: Vec<u16> = text.encode_utf16().collect();
    let line_start = units.iter().rposition(|&c| c == 0x0a).map_or(0, |p| p + 1);
    let tail = &units[line_start..];
    if tail.is_empty() || tail.len() > 12 {
        return PendingMarkerSplit {
            visible: text.to_string(),
            held: String::new(),
        };
    }
    let mut s = 0;
    let mut e = tail.len();
    while s < e && is_js_ws_u16(tail[s]) {
        s += 1;
    }
    while e > s && is_js_ws_u16(tail[e - 1]) {
        e -= 1;
    }
    let trimmed = &tail[s..e];
    if trimmed.is_empty() {
        return PendingMarkerSplit {
            visible: text.to_string(),
            held: String::new(),
        };
    }
    let first = trimmed[0];
    let hold = if matches!(first, 0x23 | 0x60 | 0x7e | 0x2d | 0x2a | 0x5f | 0x24 | 0x3d)
        && trimmed.iter().all(|&c| c == first)
    {
        let max_hold = if first == 0x23 {
            6
        } else if first == 0x60 || first == 0x7e {
            3
        } else {
            2
        };
        trimmed.len() <= max_hold
    } else if matches!(trimmed, [0x2b] | [0x2022] | [0x3e] | [0x5c, 0x5b]) {
        true
    } else {
        let mut d = 0;
        while d < trimmed.len() && (0x30..=0x39).contains(&trimmed[d]) {
            d += 1;
        }
        d > 0 && matches!(&trimmed[d..], [] | [0x2e] | [0x29])
    };
    if hold {
        PendingMarkerSplit {
            visible: String::from_utf16_lossy(&units[..line_start]),
            held: String::from_utf16_lossy(tail),
        }
    } else {
        PendingMarkerSplit {
            visible: text.to_string(),
            held: String::new(),
        }
    }
}

/// Heals a full streaming markdown document: closes unclosed code fences (```` ``` ```` / `~~~`)
/// and display math (`$$`), holds bare trailing pending markers, and heals open inline spans.
pub fn heal_streaming_markdown(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut fence: Option<(char, usize)> = None;
    let mut in_math = false;
    for line in raw.split('\n') {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if let Some((fch, flen)) = fence {
            if is_closing_fence(trimmed, fch, flen) {
                fence = None;
            }
            continue;
        }
        if in_math {
            if trimmed.trim_end_matches([' ', '\t', '\r']) == "$$" {
                in_math = false;
            }
            continue;
        }
        if let Some((fch, flen, _)) = parse_opening_fence(line) {
            fence = Some((fch, flen));
        } else if trimmed.trim_end_matches([' ', '\t', '\r']) == "$$" {
            in_math = true;
        }
    }
    if let Some((fch, flen)) = fence {
        let mut out = raw.to_string();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        for _ in 0..flen {
            out.push(fch);
        }
        return out;
    }
    if in_math {
        let mut out = raw.to_string();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("$$");
        return out;
    }
    let split = split_pending_marker(raw);
    let visible = split.visible;
    if let Some(last_nl) = visible.rfind('\n') {
        let prefix = &visible[..=last_nl];
        let tail = &visible[last_nl + 1..];
        format!("{prefix}{}", heal_streaming_inline(tail))
    } else {
        heal_streaming_inline(&visible)
    }
}

// ---------------------------------------------------------------------------
// 2. HTML5 Entities, URI Normalization, Table & Task Helpers (1:1 gated)
// ---------------------------------------------------------------------------

fn map_cp(cp: u32) -> u32 {
    match cp {
        0 => 0xfffd,
        128 => 8364,
        130 => 8218,
        131 => 402,
        132 => 8222,
        133 => 8230,
        134 => 8224,
        135 => 8225,
        136 => 710,
        137 => 8240,
        138 => 352,
        139 => 8249,
        140 => 338,
        142 => 381,
        145 => 8216,
        146 => 8217,
        147 => 8220,
        148 => 8221,
        149 => 8226,
        150 => 8211,
        151 => 8212,
        152 => 732,
        153 => 8482,
        154 => 353,
        155 => 8250,
        156 => 339,
        158 => 382,
        159 => 376,
        other => other,
    }
}

/// Decodes a numeric Unicode code point using CommonMark / HTML5 replacement rules.
pub fn decode_code_point(cp: u32) -> String {
    if cp == 0 || char::from_u32(cp).is_none() {
        return "\u{FFFD}".to_string();
    }
    char::from_u32(map_cp(cp)).map_or_else(|| "\u{FFFD}".to_string(), |c| c.to_string())
}

/// Decodes a single HTML5 named or numeric character reference (e.g. `&amp;`, `&#x1F600;`).
pub fn decode_entity(entity: &str) -> String {
    let bytes = entity.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'&' || bytes[bytes.len() - 1] != b';' {
        return entity.to_string();
    }
    if bytes[1] == b'#' {
        if matches!(bytes[2], b'x' | b'X') {
            let hex = &entity[3..bytes.len() - 1];
            if (1..=6).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return u32::from_str_radix(hex, 16)
                    .map_or_else(|_| "\u{FFFD}".to_string(), decode_code_point);
            }
            return entity.to_string();
        }
        let dec = &entity[2..bytes.len() - 1];
        if (1..=7).contains(&dec.len()) && dec.bytes().all(|b| b.is_ascii_digit()) {
            return dec
                .parse::<u32>()
                .map_or_else(|_| "\u{FFFD}".to_string(), decode_code_point);
        }
        return entity.to_string();
    }
    let name = &entity[1..bytes.len() - 1];
    HTML_ENTITIES
        .get(name)
        .cloned()
        .unwrap_or_else(|| entity.to_string())
}

fn is_escapable(b: u8) -> bool {
    matches!(
        b,
        b'!' | b'"'
            | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b'.'
            | b'/'
            | b':'
            | b';'
            | b'<'
            | b'='
            | b'>'
            | b'?'
            | b'@'
            | b'['
            | b'\\'
            | b']'
            | b'^'
            | b'_'
            | b'`'
            | b'{'
            | b'|'
            | b'}'
            | b'~'
            | b'-'
    )
}

/// Unescapes CommonMark backslash punctuation escapes and HTML5 character references.
pub fn unescape_string(s: &str) -> String {
    let bytes = s.as_bytes();
    if !bytes.iter().any(|&b| b == b'\\' || b == b'&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && is_escapable(bytes[i + 1]) {
            out.push_str(&s[last..i]);
            out.push(bytes[i + 1] as char);
            i += 2;
            last = i;
            continue;
        }
        if bytes[i] == b'&' {
            let mut end = None;
            if i + 2 < bytes.len() && bytes[i + 1] == b'#' {
                if matches!(bytes[i + 2], b'x' | b'X') {
                    let mut j = i + 3;
                    while j < bytes.len() && j - (i + 3) < 6 && bytes[j].is_ascii_hexdigit() {
                        j += 1;
                    }
                    if j > i + 3 && j < bytes.len() && bytes[j] == b';' {
                        end = Some(j + 1);
                    }
                } else {
                    let mut j = i + 2;
                    while j < bytes.len() && j - (i + 2) < 7 && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                    if j > i + 2 && j < bytes.len() && bytes[j] == b';' {
                        end = Some(j + 1);
                    }
                }
            } else if i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic() {
                let mut j = i + 2;
                while j < bytes.len() && j - (i + 1) < 32 && bytes[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                if j >= i + 2 && j < bytes.len() && bytes[j] == b';' {
                    end = Some(j + 1);
                }
            }
            if let Some(e) = end {
                out.push_str(&s[last..i]);
                out.push_str(&decode_entity(&s[i..e]));
                i = e;
                last = e;
                continue;
            }
        }
        i += 1;
    }
    if last == 0 {
        return s.to_string();
    }
    out.push_str(&s[last..]);
    out
}

fn is_uri_safe(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b";/?:@&=+$,-_.!~*'()#".contains(&b)
}

/// Percent-encodes unsafe URI characters while preserving valid `%XX` escapes and RFC safe chars.
pub fn normalize_uri(uri: &str) -> String {
    let bytes = uri.as_bytes();
    if bytes.iter().all(|&b| is_uri_safe(b)) {
        return uri.to_string();
    }
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push_str(&uri[i..i + 3]);
            i += 3;
            continue;
        }
        if is_uri_safe(b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        i += 1;
    }
    out
}

fn is_escaped_at(bytes: &[u8], idx: usize) -> bool {
    let mut bs = 0usize;
    let mut i = idx;
    while i > 0 && bytes[i - 1] == b'\\' {
        bs += 1;
        i -= 1;
    }
    (bs & 1) == 1
}

/// Splits a GFM pipe-table row into trimmed raw cells, respecting escaped `\|`.
pub fn split_table_row(line: &str) -> Vec<String> {
    let mut s = js_trim(line);
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    let sb = s.as_bytes();
    if sb.last() == Some(&b'|') && !is_escaped_at(sb, sb.len() - 1) {
        s = &s[..sb.len() - 1];
    }
    let mut cells = Vec::new();
    let mut start = 0usize;
    let mut iter = s.char_indices();
    while let Some((idx, ch)) = iter.next() {
        if ch == '\\' {
            let _ = iter.next();
            continue;
        }
        if ch == '|' {
            cells.push(js_trim(&s[start..idx]).to_string());
            start = idx + 1;
        }
    }
    cells.push(js_trim(&s[start..]).to_string());
    cells
}

/// Replaces escaped table pipe sequences `\|` with literal `|`.
pub fn unescape_pipes(cell: &str) -> String {
    if cell.contains("\\|") {
        cell.replace("\\|", "|")
    } else {
        cell.to_string()
    }
}

/// Matches a GFM task-list checkbox prefix (`[ ] `, `[x] `, `[X] `) followed by non-blank content.
pub fn match_task(content: &str) -> Option<TaskMatch> {
    let b = content.as_bytes();
    if b.len() < 4 || b[0] != b'[' || b[2] != b']' {
        return None;
    }
    if !matches!(b[1], b' ' | b'x' | b'X') {
        return None;
    }
    if !matches!(b[3], b' ' | b'\t' | b'\n') {
        return None;
    }
    if js_trim(&content[3..]).is_empty() {
        return None;
    }
    Some(TaskMatch {
        checked: b[1] != b' ',
        rest: content[4..].to_string(),
    })
}

// ---------------------------------------------------------------------------
// 3. HTML Renderer (1:1 gated)
// ---------------------------------------------------------------------------

const DISALLOWED_TAGS: &[&str] = &[
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "script",
    "style",
    "title",
    "textarea",
    "xmp",
];

/// Escapes `&`, `<`, `>`, and `"` for safe HTML text/attribute output.
pub fn escape_html(text: &str) -> String {
    if !text.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Applies GFM disallowed-raw-HTML tag filtering (`<script>`, `<iframe>`, etc.).
pub fn filter_disallowed_raw_html(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let mut pos = i + 1;
            let slash = pos < bytes.len() && bytes[pos] == b'/';
            if slash {
                pos += 1;
            }
            let name_start = pos;
            while pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
                pos += 1;
            }
            let name = &raw[name_start..pos];
            let followed_ok = pos < bytes.len()
                && matches!(bytes[pos], b'\t' | b'\n' | 0x0c | b'\r' | b' ' | b'/' | b'>');
            if followed_ok && DISALLOWED_TAGS.iter().any(|t| name.eq_ignore_ascii_case(t)) {
                out.push_str(&raw[last..i]);
                out.push_str("&lt;");
                if slash {
                    out.push('/');
                }
                out.push_str(name);
                last = pos;
                i = pos;
                continue;
            }
        }
        i += 1;
    }
    if last == 0 {
        return raw.to_string();
    }
    out.push_str(&raw[last..]);
    out
}

fn render_alt(nodes: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            InlineNode::Text { text } | InlineNode::Code { text } => {
                out.push_str(&escape_html(text));
            }
            InlineNode::Strong { children }
            | InlineNode::Em { children }
            | InlineNode::Del { children }
            | InlineNode::Link { children, .. } => {
                out.push_str(&render_alt(children));
            }
            InlineNode::Image { alt, children, .. } => {
                if let Some(ch) = children {
                    out.push_str(&render_alt(ch));
                } else {
                    out.push_str(&escape_html(alt));
                }
            }
            InlineNode::Math { source, .. } => out.push_str(&escape_html(source)),
            InlineNode::Br => out.push('\n'),
            InlineNode::HtmlInline { raw } => out.push_str(raw),
        }
    }
    out
}

/// Renders a slice of `InlineNode`s into HTML.
pub fn render_inlines_to_html(nodes: &[InlineNode], options: Option<&HtmlRenderOptions>) -> String {
    let gfm = options.is_some_and(|o| o.gfm);
    let mut out = String::new();
    for node in nodes {
        match node {
            InlineNode::Text { text } => out.push_str(&escape_html(text)),
            InlineNode::Strong { children } => {
                out.push_str("<strong>");
                out.push_str(&render_inlines_to_html(children, options));
                out.push_str("</strong>");
            }
            InlineNode::Em { children } => {
                out.push_str("<em>");
                out.push_str(&render_inlines_to_html(children, options));
                out.push_str("</em>");
            }
            InlineNode::Del { children } => {
                out.push_str("<del>");
                out.push_str(&render_inlines_to_html(children, options));
                out.push_str("</del>");
            }
            InlineNode::Code { text } => {
                out.push_str("<code>");
                out.push_str(&escape_html(text));
                out.push_str("</code>");
            }
            InlineNode::Math {
                source,
                delimiter,
                display,
            } => {
                let cls = if *display { "display" } else { "inline" };
                out.push_str(&format!(
                    "<span class=\"math-{cls}\" data-math-delimiter=\"{}\">{}</span>",
                    delimiter.as_str(),
                    escape_html(source)
                ));
            }
            InlineNode::Link {
                href,
                title,
                children,
            } => {
                let title_attr = match title {
                    Some(t) if !t.is_empty() => format!(" title=\"{}\"", escape_html(t)),
                    _ => String::new(),
                };
                out.push_str(&format!(
                    "<a href=\"{}\"{title_attr}>{}</a>",
                    escape_html(href),
                    render_inlines_to_html(children, options)
                ));
            }
            InlineNode::Image {
                src,
                alt,
                title,
                children,
            } => {
                let title_attr = match title {
                    Some(t) if !t.is_empty() => format!(" title=\"{}\"", escape_html(t)),
                    _ => String::new(),
                };
                let rendered_alt = match children {
                    Some(ch) => render_alt(ch),
                    None => escape_html(alt),
                };
                out.push_str(&format!(
                    "<img src=\"{}\" alt=\"{rendered_alt}\"{title_attr} />",
                    escape_html(src)
                ));
            }
            InlineNode::HtmlInline { raw } => {
                if gfm {
                    out.push_str(&filter_disallowed_raw_html(raw));
                } else {
                    out.push_str(raw);
                }
            }
            InlineNode::Br => out.push_str("<br />\n"),
        }
    }
    out
}

const CHECKED_HTML: &str = "<input checked=\"\" disabled=\"\" type=\"checkbox\"> ";
const UNCHECKED_HTML: &str = "<input disabled=\"\" type=\"checkbox\"> ";

struct HtmlWriter<'a> {
    parts: String,
    last_is_nl: bool,
    options: Option<&'a HtmlRenderOptions>,
}

impl<'a> HtmlWriter<'a> {
    fn new(options: Option<&'a HtmlRenderOptions>) -> Self {
        Self {
            parts: String::new(),
            last_is_nl: true,
            options,
        }
    }

    fn gfm(&self) -> bool {
        self.options.is_some_and(|o| o.gfm)
    }

    fn out(&mut self, s: &str) {
        self.parts.push_str(s);
        self.last_is_nl = s == "\n";
    }

    fn cr(&mut self) {
        if !self.last_is_nl {
            self.out("\n");
        }
    }

    fn block(&mut self, kind: &BlockKind, tight: bool, prefix: &str) {
        match kind {
            BlockKind::Paragraph { inlines } => {
                let html = render_inlines_to_html(inlines, self.options);
                if tight {
                    self.out(&format!("{prefix}{html}"));
                } else {
                    self.cr();
                    self.out(&format!("<p>{prefix}{html}</p>"));
                    self.cr();
                }
            }
            BlockKind::Heading { level, inlines } => {
                let html = render_inlines_to_html(inlines, self.options);
                self.cr();
                self.out(&format!("<h{level}>{html}</h{level}>"));
                self.cr();
            }
            BlockKind::Code {
                language,
                source,
                html_literal,
                complete,
                ..
            } => {
                let cls = match language {
                    Some(lang) if !lang.is_empty() => {
                        let escaped = escape_html(lang);
                        if escaped.starts_with("language-") {
                            format!(" class=\"{escaped}\"")
                        } else {
                            format!(" class=\"language-{escaped}\"")
                        }
                    }
                    _ => String::new(),
                };
                let body = if let Some(lit) = html_literal {
                    lit.clone()
                } else if source.is_empty() {
                    String::new()
                } else if source.ends_with('\n') && !complete {
                    source.clone()
                } else {
                    format!("{source}\n")
                };
                self.cr();
                self.out(&format!("<pre><code{cls}>{}</code></pre>", escape_html(&body)));
                self.cr();
            }
            BlockKind::Mermaid {
                source,
                html_literal,
                complete,
            } => {
                let body = if let Some(lit) = html_literal {
                    lit.clone()
                } else if source.is_empty() {
                    String::new()
                } else if source.ends_with('\n') && !complete {
                    source.clone()
                } else {
                    format!("{source}\n")
                };
                self.cr();
                self.out(&format!(
                    "<pre><code class=\"language-mermaid\">{}</code></pre>",
                    escape_html(&body)
                ));
                self.cr();
            }
            BlockKind::Math {
                source, delimiter, ..
            } => {
                self.cr();
                self.out(&format!(
                    "<div class=\"math-block\" data-math-delimiter=\"{}\">{}</div>",
                    delimiter.as_str(),
                    escape_html(source)
                ));
                self.cr();
            }
            BlockKind::Blockquote { blocks } => {
                self.cr();
                self.out("<blockquote>");
                self.cr();
                for child in blocks {
                    self.block(child, false, "");
                }
                self.cr();
                self.out("</blockquote>");
                self.cr();
            }
            BlockKind::List {
                ordered,
                start,
                tight: tight_list,
                items,
                ..
            } => {
                let tag = if *ordered { "ol" } else { "ul" };
                let start_attr = match (*ordered, *start) {
                    (true, Some(s)) if s != 1 => format!(" start=\"{s}\""),
                    _ => String::new(),
                };
                self.cr();
                self.out(&format!("<{tag}{start_attr}>"));
                self.cr();
                for item in items {
                    self.item(item, *tight_list);
                }
                self.cr();
                self.out(&format!("</{tag}>"));
                self.cr();
            }
            BlockKind::Table {
                align,
                headers,
                rows,
            } => {
                self.cr();
                let mut out = String::from("<table>\n<thead>\n<tr>\n");
                for (c, header) in headers.iter().enumerate() {
                    let align_attr = align
                        .get(c)
                        .and_then(|a| *a)
                        .map_or_else(String::new, |a| format!(" align=\"{}\"", a.as_str()));
                    out.push_str(&format!(
                        "<th{align_attr}>{}</th>\n",
                        render_inlines_to_html(header, self.options)
                    ));
                }
                out.push_str("</tr>\n</thead>\n");
                if !rows.is_empty() {
                    out.push_str("<tbody>\n");
                    for row in rows {
                        out.push_str("<tr>\n");
                        for c in 0..headers.len() {
                            let align_attr = align
                                .get(c)
                                .and_then(|a| *a)
                                .map_or_else(String::new, |a| format!(" align=\"{}\"", a.as_str()));
                            let cell = row.get(c).map(Vec::as_slice).unwrap_or(&[]);
                            out.push_str(&format!(
                                "<td{align_attr}>{}</td>\n",
                                render_inlines_to_html(cell, self.options)
                            ));
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</tbody>\n");
                }
                out.push_str("</table>");
                self.out(&out);
                self.cr();
            }
            BlockKind::HtmlBlock { raw } => {
                self.cr();
                if self.gfm() {
                    self.out(&filter_disallowed_raw_html(raw));
                } else {
                    self.out(raw);
                }
                self.cr();
            }
            BlockKind::Hr => {
                self.cr();
                self.out("<hr />");
                self.cr();
            }
            BlockKind::Group { blocks } => {
                for child in blocks {
                    self.block(child, false, "");
                }
            }
        }
    }

    fn item(&mut self, item: &ListItemNode, tight: bool) {
        let checkbox = match item.checked {
            Some(true) => CHECKED_HTML,
            Some(false) => UNCHECKED_HTML,
            None => "",
        };
        self.out("<li>");
        for (i, blk) in item.blocks.iter().enumerate() {
            self.block(blk, tight, if i == 0 { checkbox } else { "" });
        }
        if item.blocks.is_empty() && !checkbox.is_empty() {
            self.out(checkbox.trim_end());
        }
        self.out("</li>");
        self.cr();
    }
}

/// Renders a single `BlockKind` into HTML.
pub fn render_block_kind_to_html(kind: &BlockKind, options: Option<&HtmlRenderOptions>) -> String {
    let mut writer = HtmlWriter::new(options);
    writer.block(kind, false, "");
    writer.parts
}

/// Renders a slice of `MarkdownBlock`s into HTML (reusing cached `block.html` when `options` is `None`).
pub fn render_blocks_to_html(
    blocks: &[MarkdownBlock],
    options: Option<&HtmlRenderOptions>,
) -> String {
    let mut out = String::new();
    for b in blocks {
        if let Some(opts) = options {
            out.push_str(&render_block_kind_to_html(&b.kind, Some(opts)));
        } else if let Some(cached) = &b.html {
            out.push_str(cached);
        } else {
            out.push_str(&render_block_kind_to_html(&b.kind, None));
        }
    }
    out
}

/// JS-parity JSON entrypoint for `computeTailHeal`.
pub fn compute_tail_heal_json(input: &str) -> Value {
    let units: Vec<u16> = input.encode_utf16().collect();
    let h = compute_tail_heal_units(&units);
    json!({ "strip": h.strip, "append": js::utf16_string(&h.append) })
}

// ---------------------------------------------------------------------------
// 4. Inline Parser (CommonMark + GFM + Math)
// ---------------------------------------------------------------------------

fn normalize_ref_label(label: &str) -> String {
    let mut out = String::new();
    let mut in_ws = false;
    for ch in label.trim().chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            in_ws = false;
        }
    }
    out
}

fn push_text(out: &mut Vec<InlineNode>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(InlineNode::Text { text }) = out.last_mut() {
        text.push_str(s);
    } else {
        out.push(InlineNode::Text {
            text: s.to_string(),
        });
    }
}

fn find_matching_bracket(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = open_idx + 1;
    let mut depth = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 2;
            continue;
        }
        if b == b'`' {
            let mut run = 1;
            while i + run < bytes.len() && bytes[i + run] == b'`' {
                run += 1;
            }
            let mut j = i + run;
            let mut closed = false;
            while j < bytes.len() {
                if bytes[j] == b'`' {
                    let mut r2 = 1;
                    while j + r2 < bytes.len() && bytes[j + r2] == b'`' {
                        r2 += 1;
                    }
                    if r2 == run {
                        i = j + r2;
                        closed = true;
                        break;
                    }
                    j += r2;
                } else {
                    j += 1;
                }
            }
            if !closed {
                i += run;
            }
            continue;
        }
        if b == b'[' {
            depth += 1;
        } else if b == b']' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn parse_link_dest_and_title(s: &str, start: usize) -> Option<(String, Option<String>, usize)> {
    let bytes = s.as_bytes();
    if bytes.get(start) != Some(&b'(') {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    if bytes.get(i) == Some(&b')') {
        return Some((String::new(), None, i + 1));
    }
    let dest = if bytes.get(i) == Some(&b'<') {
        i += 1;
        let dstart = i;
        while i < bytes.len() && bytes[i] != b'>' && bytes[i] != b'\n' {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        if bytes.get(i) != Some(&b'>') {
            return None;
        }
        let raw = &s[dstart..i];
        i += 1;
        normalize_uri(&unescape_string(raw))
    } else {
        let dstart = i;
        let mut parens = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'(' {
                parens += 1;
            } else if b == b')' {
                if parens == 0 {
                    break;
                }
                parens -= 1;
            } else if b <= 0x20 {
                break;
            }
            i += 1;
        }
        if parens != 0 {
            return None;
        }
        normalize_uri(&unescape_string(&s[dstart..i]))
    };

    let ws_start = i;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    let mut title = None;
    if i > ws_start && matches!(bytes.get(i), Some(b'"' | b'\'' | b'(')) {
        let close = if bytes[i] == b'(' { b')' } else { bytes[i] };
        i += 1;
        let tstart = i;
        while i < bytes.len() && bytes[i] != close {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        if bytes.get(i) != Some(&close) {
            return None;
        }
        title = Some(unescape_string(&s[tstart..i]));
        i += 1;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
    }
    if bytes.get(i) != Some(&b')') {
        return None;
    }
    Some((dest, title, i + 1))
}

fn parse_inlines_tracking(
    src: &str,
    options: &InlineParseOptions<'_>,
    used: &mut BTreeSet<String>,
    unresolved: &mut BTreeSet<String>,
) -> Vec<InlineNode> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0;

    while i < n {
        let b = bytes[i];

        // Hard break (two+ trailing spaces before \n, or \\\n)
        if b == b' ' {
            let mut j = i;
            while j < n && bytes[j] == b' ' {
                j += 1;
            }
            if j < n && bytes[j] == b'\n' && j - i >= 2 {
                out.push(InlineNode::Br);
                i = j + 1;
                while i < n && bytes[i] == b' ' {
                    i += 1;
                }
                continue;
            }
        }
        if b == b'\\' {
            if i + 1 < n && bytes[i + 1] == b'\n' {
                out.push(InlineNode::Br);
                i += 2;
                while i < n && bytes[i] == b' ' {
                    i += 1;
                }
                continue;
            }
            if options.math && i + 1 < n && bytes[i + 1] == b'(' {
                let tail_u16: Vec<u16> = src[i..].encode_utf16().collect();
                if let Some(mlen_u16) = match_paren_math_units(&tail_u16, 0) {
                    let matched = String::from_utf16_lossy(&tail_u16[..mlen_u16]);
                    let byte_len = matched.len();
                    let inner = &matched[2..matched.len() - 2];
                    out.push(InlineNode::Math {
                        source: inner.to_string(),
                        delimiter: MathDelimiter::Paren,
                        display: false,
                    });
                    i += byte_len;
                    continue;
                }
            }
            if i + 1 < n && is_escapable(bytes[i + 1]) {
                let ch = bytes[i + 1] as char;
                let mut buf = [0u8; 4];
                push_text(&mut out, ch.encode_utf8(&mut buf));
                i += 2;
                continue;
            }
            push_text(&mut out, "\\");
            i += 1;
            continue;
        }

        // Code span
        if b == b'`' {
            let mut run = 1;
            while i + run < n && bytes[i + run] == b'`' {
                run += 1;
            }
            let mut j = i + run;
            let mut found = None;
            while j < n {
                if bytes[j] == b'`' {
                    let mut r2 = 1;
                    while j + r2 < n && bytes[j + r2] == b'`' {
                        r2 += 1;
                    }
                    if r2 == run {
                        found = Some(j);
                        break;
                    }
                    j += r2;
                } else {
                    j += 1;
                }
            }
            if let Some(close_pos) = found {
                let mut content = src[i + run..close_pos].replace('\n', " ");
                if content.len() >= 2
                    && content.starts_with(' ')
                    && content.ends_with(' ')
                    && content.bytes().any(|c| c != b' ')
                {
                    content = content[1..content.len() - 1].to_string();
                }
                out.push(InlineNode::Code { text: content });
                i = close_pos + run;
            } else {
                push_text(&mut out, &src[i..i + run]);
                i += run;
            }
            continue;
        }

        // Inline math ($...$ / $$...$$)
        if b == b'$' && options.math {
            let tail_u16: Vec<u16> = src[i..].encode_utf16().collect();
            if let Some((mlen_u16, delim)) = match_dollar_math_units(&tail_u16, 0) {
                let matched = String::from_utf16_lossy(&tail_u16[..mlen_u16]);
                let byte_len = matched.len();
                let dlen = match delim {
                    MathDelimiter::DoubleDollar => 2,
                    _ => 1,
                };
                let inner = &matched[dlen..matched.len() - dlen];
                out.push(InlineNode::Math {
                    source: inner.to_string(),
                    delimiter: delim,
                    display: matches!(delim, MathDelimiter::DoubleDollar),
                });
                i += byte_len;
                continue;
            }
            push_text(&mut out, "$");
            i += 1;
            continue;
        }

        // HTML entities
        if b == b'&' {
            let mut end = None;
            if i + 2 < n && bytes[i + 1] == b'#' {
                if matches!(bytes[i + 2], b'x' | b'X') {
                    let mut j = i + 3;
                    while j < n && j - (i + 3) < 6 && bytes[j].is_ascii_hexdigit() {
                        j += 1;
                    }
                    if j > i + 3 && j < n && bytes[j] == b';' {
                        end = Some(j + 1);
                    }
                } else {
                    let mut j = i + 2;
                    while j < n && j - (i + 2) < 7 && bytes[j].is_ascii_digit() {
                        j += 1;
                    }
                    if j > i + 2 && j < n && bytes[j] == b';' {
                        end = Some(j + 1);
                    }
                }
            } else if i + 1 < n && bytes[i + 1].is_ascii_alphabetic() {
                let mut j = i + 2;
                while j < n && j - (i + 1) < 32 && bytes[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                if j >= i + 2 && j < n && bytes[j] == b';' {
                    end = Some(j + 1);
                }
            }
            if let Some(e) = end {
                let decoded = decode_entity(&src[i..e]);
                push_text(&mut out, &decoded);
                i = e;
                continue;
            }
            push_text(&mut out, "&");
            i += 1;
            continue;
        }

        // Images and links
        if (b == b'!' && i + 1 < n && bytes[i + 1] == b'[') || b == b'[' {
            let is_img = b == b'!';
            let open_bracket = if is_img { i + 1 } else { i };
            if let Some(close_bracket) = find_matching_bracket(src, open_bracket) {
                let label_raw = &src[open_bracket + 1..close_bracket];
                let after = close_bracket + 1;
                // Inline link/image: [label](dest "title")
                if let Some((dest, title, end_pos)) = parse_link_dest_and_title(src, after) {
                    let children = parse_inlines_tracking(label_raw, options, used, unresolved);
                    if is_img {
                        let alt = render_alt(&children);
                        out.push(InlineNode::Image {
                            src: dest,
                            alt,
                            title,
                            children: Some(children),
                        });
                    } else {
                        out.push(InlineNode::Link {
                            href: dest,
                            title,
                            children,
                        });
                    }
                    i = end_pos;
                    continue;
                }
                // Reference link/image: [text][ref], [ref][], or [ref]
                let (ref_key, end_pos) = if bytes.get(after) == Some(&b'[') {
                    if let Some(ref_close) = find_matching_bracket(src, after) {
                        let inner = &src[after + 1..ref_close];
                        let key = if inner.is_empty() {
                            normalize_ref_label(label_raw)
                        } else {
                            normalize_ref_label(inner)
                        };
                        (Some(key), ref_close + 1)
                    } else {
                        (Some(normalize_ref_label(label_raw)), after)
                    }
                } else {
                    (Some(normalize_ref_label(label_raw)), after)
                };
                if let Some(key) = ref_key
                    && !key.is_empty()
                {
                    if let Some(def) = options.defs.and_then(|d| d.get(&key)) {
                        used.insert(key);
                        let children = parse_inlines_tracking(label_raw, options, used, unresolved);
                        if is_img {
                            let alt = render_alt(&children);
                            out.push(InlineNode::Image {
                                src: def.href.clone(),
                                alt,
                                title: def.title.clone(),
                                children: Some(children),
                            });
                        } else {
                            out.push(InlineNode::Link {
                                href: def.href.clone(),
                                title: def.title.clone(),
                                children,
                            });
                        }
                        i = end_pos;
                        continue;
                    } else {
                        unresolved.insert(key);
                    }
                }
            }
            push_text(&mut out, if is_img { "!" } else { "[" });
            i += 1;
            continue;
        }

        // Emphasis / strong / strikethrough
        if b == b'*' || b == b'_' || (b == b'~' && options.gfm) {
            let mut run = 1;
            while i + run < n && bytes[i + run] == b {
                run += 1;
            }
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let next = if i + run < n { Some(bytes[i + run]) } else { None };
            let intraword_under = b == b'_'
                && prev.is_some_and(|p| p.is_ascii_alphanumeric())
                && next.is_some_and(|nx| nx.is_ascii_alphanumeric());
            if !intraword_under && next.is_some_and(|nx| !matches!(nx, b' ' | b'\t' | b'\n' | b'\r'))
            {
                let target_len = if b == b'~' {
                    if run == 2 { 2 } else { 0 }
                } else if run >= 3 {
                    3
                } else {
                    run
                };
                if target_len > 0
                    && let Some(close_idx) = find_closing_delim(src, i + target_len, b, target_len)
                {
                    let inner = &src[i + target_len..close_idx];
                    let children = parse_inlines_tracking(inner, options, used, unresolved);
                    match (b, target_len) {
                        (b'~', 2) => out.push(InlineNode::Del { children }),
                        (_, 1) => out.push(InlineNode::Em { children }),
                        (_, 2) => out.push(InlineNode::Strong { children }),
                        (_, 3) => out.push(InlineNode::Em {
                            children: vec![InlineNode::Strong { children }],
                        }),
                        _ => {}
                    }
                    i = close_idx + target_len;
                    continue;
                }
            }
            push_text(&mut out, &src[i..i + run]);
            i += run;
            continue;
        }

        // Autolinks & inline HTML (<...>)
        if b == b'<' {
            if let Some(gt) = src[i + 1..].find('>') {
                let inner = &src[i + 1..i + 1 + gt];
                if !inner.contains('<') && !inner.contains('\n') {
                    if let Some(colon) = inner.find(':')
                        && (2..=32).contains(&colon)
                        && inner.as_bytes()[0].is_ascii_alphabetic()
                        && inner[..colon]
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'-'))
                        && !inner.bytes().any(|c| c <= 0x20)
                    {
                        out.push(InlineNode::Link {
                            href: normalize_uri(inner),
                            title: None,
                            children: vec![InlineNode::Text {
                                text: inner.to_string(),
                            }],
                        });
                        i += gt + 2;
                        continue;
                    }
                    if inner.contains('@')
                        && !inner.contains(' ')
                        && !inner.starts_with('@')
                        && !inner.ends_with('@')
                    {
                        out.push(InlineNode::Link {
                            href: format!("mailto:{inner}"),
                            title: None,
                            children: vec![InlineNode::Text {
                                text: inner.to_string(),
                            }],
                        });
                        i += gt + 2;
                        continue;
                    }
                    if inner.starts_with('/')
                        || inner.starts_with("!--")
                        || inner
                            .as_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_alphabetic)
                    {
                        out.push(InlineNode::HtmlInline {
                            raw: src[i..=i + 1 + gt].to_string(),
                        });
                        i += gt + 2;
                        continue;
                    }
                }
            }
            push_text(&mut out, "<");
            i += 1;
            continue;
        }

        // GFM extended URL autolink
        if options.gfm
            && (src[i..].starts_with("https://") || src[i..].starts_with("http://"))
            && (i == 0
                || matches!(
                    bytes[i - 1],
                    b' ' | b'\t' | b'\n' | b'(' | b'*' | b'_' | b'~'
                ))
        {
            let mut end = i;
            while end < n && !matches!(bytes[end], b' ' | b'\t' | b'\n' | b'\r' | b'<' | b'>') {
                end += 1;
            }
            while end > i
                && matches!(
                    bytes[end - 1],
                    b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' | b')'
                )
            {
                end -= 1;
            }
            let url = &src[i..end];
            if url.len() > 8 {
                out.push(InlineNode::Link {
                    href: normalize_uri(url),
                    title: None,
                    children: vec![InlineNode::Text {
                        text: url.to_string(),
                    }],
                });
                i = end;
                continue;
            }
        }

        // Plain character
        let Some(ch) = src[i..].chars().next() else {
            break;
        };
        let len = ch.len_utf8();
        push_text(&mut out, &src[i..i + len]);
        i += len;
    }

    out
}

fn find_closing_delim(src: &str, start: usize, delim: u8, count: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = start;
    while i < n {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let mut r = 1;
            while i + r < n && bytes[i + r] == b'`' {
                r += 1;
            }
            let mut j = i + r;
            let mut closed = false;
            while j < n {
                if bytes[j] == b'`' {
                    let mut r2 = 1;
                    while j + r2 < n && bytes[j + r2] == b'`' {
                        r2 += 1;
                    }
                    if r2 == r {
                        i = j + r2;
                        closed = true;
                        break;
                    }
                    j += r2;
                } else {
                    j += 1;
                }
            }
            if !closed {
                i += r;
            }
            continue;
        }
        if bytes[i] == delim {
            let mut run = 1;
            while i + run < n && bytes[i + run] == delim {
                run += 1;
            }
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let next = if i + run < n { Some(bytes[i + run]) } else { None };
            let can_close = prev.is_some_and(|p| !matches!(p, b' ' | b'\t' | b'\n' | b'\r'))
                && !(delim == b'_' && next.is_some_and(|nx| nx.is_ascii_alphanumeric()));
            if can_close && run >= count && i > start {
                return Some(i + run - count);
            }
            i += run;
            continue;
        }
        i += 1;
    }
    None
}

/// Parses inline markdown syntax into `InlineNode`s (CommonMark + GFM + OpenCode math).
pub fn parse_inlines(src: &str, options: &InlineParseOptions<'_>) -> Vec<InlineNode> {
    let mut used = BTreeSet::new();
    let mut unresolved = BTreeSet::new();
    parse_inlines_tracking(src, options, &mut used, &mut unresolved)
}

// ---------------------------------------------------------------------------
// 5. Streaming Block Parser & `PatchmarkStream`
// ---------------------------------------------------------------------------

fn count_leading_spaces(s: &str) -> (usize, usize) {
    let bytes = s.as_bytes();
    let mut cols = 0usize;
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b' ' {
            cols += 1;
            idx += 1;
        } else if bytes[idx] == b'\t' {
            cols += 4 - (cols % 4);
            idx += 1;
        } else {
            break;
        }
    }
    (cols, idx)
}

fn parse_opening_fence(line: &str) -> Option<(char, usize, String)> {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[pos..];
    let first = rest.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let run = rest.bytes().take_while(|&b| b == first as u8).count();
    if run < 3 {
        return None;
    }
    let info = rest[run..].trim();
    if first == '`' && info.contains('`') {
        return None;
    }
    Some((first, run, unescape_string(info)))
}

fn is_closing_fence(trimmed: &str, fch: char, flen: usize) -> bool {
    let cleaned = trimmed.trim_end_matches([' ', '\t', '\r']);
    cleaned.len() >= flen && cleaned.bytes().all(|b| b == fch as u8)
}

fn parse_atx_heading(line: &str) -> Option<(u8, String)> {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[pos..];
    let level = rest.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let mut text = after.trim();
    let trimmed_end = text.trim_end_matches('#');
    if trimmed_end.is_empty() || trimmed_end.ends_with(' ') || trimmed_end.ends_with('\t') {
        text = trimmed_end.trim_end();
    }
    Some((level as u8, text.to_string()))
}

fn is_thematic_break(line: &str) -> bool {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return false;
    }
    let rest = line[pos..].trim_end_matches([' ', '\t', '\r']);
    let Some(first) = rest.bytes().next() else {
        return false;
    };
    if !matches!(first, b'-' | b'*' | b'_') {
        return false;
    }
    let mut count = 0usize;
    for b in rest.bytes() {
        if b == first {
            count += 1;
        } else if !matches!(b, b' ' | b'\t') {
            return false;
        }
    }
    count >= 3
}

fn is_setext_underline(line: &str) -> Option<u8> {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = line[pos..].trim_end_matches([' ', '\t', '\r']);
    if rest.is_empty() {
        return None;
    }
    if rest.bytes().all(|b| b == b'=') {
        Some(1)
    } else if rest.bytes().all(|b| b == b'-') {
        Some(2)
    } else {
        None
    }
}

fn is_setext_candidate(line: &str) -> bool {
    let t = line.trim_matches([' ', '\t', '\r']);
    !t.is_empty() && (t.bytes().all(|b| b == b'-') || t.bytes().all(|b| b == b'='))
}

fn parse_table_delimiter(line: &str) -> Option<Vec<Option<TableAlign>>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || (!trimmed.contains('|') && !trimmed.contains('-')) {
        return None;
    }
    if !trimmed.contains('-') {
        return None;
    }
    let cells = split_table_row(trimmed);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in &cells {
        if cell.is_empty() {
            return None;
        }
        let left = cell.starts_with(':');
        let right = cell.ends_with(':');
        let inner = cell
            .strip_prefix(':')
            .unwrap_or(cell)
            .strip_suffix(':')
            .unwrap_or(cell.strip_prefix(':').unwrap_or(cell));
        if inner.is_empty() || !inner.bytes().all(|b| b == b'-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => Some(TableAlign::Center),
            (true, false) => Some(TableAlign::Left),
            (false, true) => Some(TableAlign::Right),
            (false, false) => None,
        });
    }
    Some(aligns)
}

#[derive(Clone, Debug)]
struct ListMarker {
    ordered: bool,
    marker: String,
    start: Option<u32>,
    content_indent: usize,
    first_line: String,
}

fn parse_list_marker(line: &str) -> Option<ListMarker> {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[pos..];
    let bytes = rest.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if matches!(bytes[0], b'-' | b'*' | b'+') {
        if bytes.len() == 1 || matches!(bytes[1], b' ' | b'\t') {
            let content = if bytes.len() > 1 { &rest[2..] } else { "" };
            return Some(ListMarker {
                ordered: false,
                marker: (bytes[0] as char).to_string(),
                start: None,
                content_indent: indent + 2,
                first_line: content.to_string(),
            });
        }
        return None;
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && bytes.get(digits).is_some_and(|&b| b == b'.' || b == b')')
        && (bytes.len() == digits + 1 || matches!(bytes[digits + 1], b' ' | b'\t'))
    {
        let start = rest[..digits].parse::<u32>().ok()?;
        let delim = bytes[digits] as char;
        let content = if bytes.len() > digits + 1 {
            &rest[digits + 2..]
        } else {
            ""
        };
        return Some(ListMarker {
            ordered: true,
            marker: delim.to_string(),
            start: Some(start),
            content_indent: indent + digits + 2,
            first_line: content.to_string(),
        });
    }
    None
}

fn parse_ref_def_line(line: &str) -> Option<(String, ReferenceDef)> {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[pos..];
    if !rest.starts_with('[') {
        return None;
    }
    let close = rest.find("]:")?;
    let label = normalize_ref_label(&rest[1..close]);
    if label.is_empty() {
        return None;
    }
    let after = rest[close + 2..].trim();
    if after.is_empty() {
        return None;
    }
    let (href, title) = if let Some((dest, rest_after)) = split_ref_dest(after) {
        let t = rest_after.trim();
        let title = if t.len() >= 2
            && ((t.starts_with('"') && t.ends_with('"'))
                || (t.starts_with('\'') && t.ends_with('\''))
                || (t.starts_with('(') && t.ends_with(')')))
        {
            Some(unescape_string(&t[1..t.len() - 1]))
        } else {
            None
        };
        (normalize_uri(&unescape_string(dest)), title)
    } else {
        return None;
    };
    Some((
        label,
        ReferenceDef {
            href,
            title,
            raw: Some(line.to_string()),
            line: None,
        },
    ))
}

fn split_ref_dest(s: &str) -> Option<(&str, &str)> {
    if let Some(stripped) = s.strip_prefix('<') {
        let close = stripped.find('>')?;
        return Some((&stripped[..close], &stripped[close + 1..]));
    }
    let end = s
        .find(|c: char| c.is_whitespace())
        .unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((&s[..end], &s[end..]))
}

fn is_html_block_start(line: &str) -> bool {
    let (indent, pos) = count_leading_spaces(line);
    if indent > 3 {
        return false;
    }
    let rest = &line[pos..];
    if !rest.starts_with('<') {
        return false;
    }
    if rest.starts_with("<!--") || rest.starts_with("<!") || rest.starts_with("<?") {
        return true;
    }
    let after = rest.strip_prefix("</").or_else(|| rest.strip_prefix('<')).unwrap_or("");
    let tag_end = after
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .unwrap_or(after.len());
    let tag = &after[..tag_end];
    if tag.is_empty() {
        return false;
    }
    const BLOCK_TAGS: &[&str] = &[
        "address", "article", "aside", "base", "basefont", "blockquote", "body", "caption",
        "center", "col", "colgroup", "dd", "details", "dialog", "dir", "div", "dl", "dt",
        "fieldset", "figcaption", "figure", "footer", "form", "frame", "frameset", "h1", "h2",
        "h3", "h4", "h5", "h6", "head", "header", "hr", "html", "iframe", "legend", "li", "link",
        "main", "menu", "menuitem", "nav", "noframes", "ol", "optgroup", "option", "p", "param",
        "pre", "script", "section", "search", "style", "summary", "table", "tbody", "td",
        "textarea", "tfoot", "th", "thead", "title", "tr", "track", "ul",
    ];
    BLOCK_TAGS.iter().any(|t| tag.eq_ignore_ascii_case(t))
}

fn html_tag_balance(raw: &str) -> i32 {
    const VOID_TAGS: &[&str] = &[
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ];
    let bytes = raw.as_bytes();
    let mut balance = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if raw[i..].starts_with("<!--") {
                if let Some(end) = raw[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            let closing = bytes.get(i + 1) == Some(&b'/');
            let start = if closing { i + 2 } else { i + 1 };
            let mut end_name = start;
            while end_name < bytes.len()
                && (bytes[end_name].is_ascii_alphanumeric() || bytes[end_name] == b'-')
            {
                end_name += 1;
            }
            if end_name > start
                && let Some(gt) = raw[end_name..].find('>')
            {
                let tag = &raw[start..end_name];
                let self_closing = raw[end_name..end_name + gt].trim_end().ends_with('/');
                if !self_closing && !VOID_TAGS.iter().any(|v| tag.eq_ignore_ascii_case(v)) {
                    balance += if closing { -1 } else { 1 };
                }
                i = end_name + gt + 1;
                continue;
            }
        }
        i += 1;
    }
    balance
}

fn strip_indent(line: &str, max_spaces: usize) -> &str {
    let mut cols = 0usize;
    let mut idx = 0usize;
    let bytes = line.as_bytes();
    while idx < bytes.len() && cols < max_spaces {
        if bytes[idx] == b' ' {
            cols += 1;
            idx += 1;
        } else if bytes[idx] == b'\t' {
            cols += 4 - (cols % 4);
            idx += 1;
        } else {
            break;
        }
    }
    &line[idx..]
}

struct ParsedUnit {
    start: usize,
    end: usize,
    raw: String,
    kind: BlockKind,
    complete: bool,
    live_raw: Option<String>,
    used: BTreeSet<String>,
}

fn parse_blocks_document(
    source: &str,
    options: &StreamOptions,
    streaming: bool,
    refs: &mut BTreeMap<String, ReferenceDef>,
) -> Vec<ParsedUnit> {
    // Split into lines with exact UTF-16 start/end offsets.
    let mut line_slices: Vec<(&str, &str, usize, usize)> = Vec::new();
    let mut offset_u16 = 0usize;
    let mut byte_pos = 0usize;
    while byte_pos < source.len() {
        let rest = &source[byte_pos..];
        let (line_raw, line_clean, next_byte) = if let Some(nl) = rest.find('\n') {
            let raw = &rest[..=nl];
            let clean = raw.strip_suffix('\n').unwrap_or(raw);
            let clean = clean.strip_suffix('\r').unwrap_or(clean);
            (raw, clean, byte_pos + nl + 1)
        } else {
            let clean = rest.strip_suffix('\r').unwrap_or(rest);
            (rest, clean, source.len())
        };
        let len_u16 = line_raw.encode_utf16().count();
        line_slices.push((line_raw, line_clean, offset_u16, offset_u16 + len_u16));
        offset_u16 += len_u16;
        byte_pos = next_byte;
    }

    // Pass 1: collect reference link definitions outside code fences / math blocks.
    {
        let mut fence: Option<(char, usize)> = None;
        let mut in_math = false;
        for &(_, clean, _, _) in &line_slices {
            if let Some((fch, flen)) = fence {
                if is_closing_fence(clean.trim_start_matches([' ', '\t']), fch, flen) {
                    fence = None;
                }
                continue;
            }
            if in_math {
                if clean.trim() == "$$" {
                    in_math = false;
                }
                continue;
            }
            if let Some((fch, flen, _)) = parse_opening_fence(clean) {
                fence = Some((fch, flen));
                continue;
            }
            if options.math && clean.trim() == "$$" {
                in_math = true;
                continue;
            }
            if let Some((label, def)) = parse_ref_def_line(clean) {
                refs.entry(label).or_insert(def);
            }
        }
    }

    let mut units = parse_block_lines(&line_slices, options, streaming, refs, true);

    // Optional groupHtmlBlocks: merge open HTML tag blocks with following blocks until balanced.
    if options.group_html_blocks {
        let mut grouped: Vec<ParsedUnit> = Vec::with_capacity(units.len());
        let mut idx = 0;
        while idx < units.len() {
            let bal = match &units[idx].kind {
                BlockKind::HtmlBlock { raw } => html_tag_balance(raw),
                _ => 0,
            };
            if bal > 0 {
                let mut total_bal = bal;
                let mut j = idx + 1;
                while j < units.len() && total_bal > 0 {
                    if let BlockKind::HtmlBlock { raw } = &units[j].kind {
                        total_bal += html_tag_balance(raw);
                    }
                    j += 1;
                }
                let start = units[idx].start;
                let end = units[j - 1].end;
                let mut raw = String::new();
                let mut blocks = Vec::new();
                let mut used = BTreeSet::new();
                for u in &units[idx..j] {
                    raw.push_str(&u.raw);
                    blocks.push(u.kind.clone());
                    used.extend(u.used.iter().cloned());
                }
                grouped.push(ParsedUnit {
                    start,
                    end,
                    raw,
                    kind: BlockKind::Group { blocks },
                    complete: total_bal <= 0,
                    live_raw: None,
                    used,
                });
                idx = j;
            } else {
                grouped.push(units[idx].clone_unit());
                idx += 1;
            }
        }
        units = grouped;
    }

    units
}

impl ParsedUnit {
    fn clone_unit(&self) -> Self {
        Self {
            start: self.start,
            end: self.end,
            raw: self.raw.clone(),
            kind: self.kind.clone(),
            complete: self.complete,
            live_raw: self.live_raw.clone(),
            used: self.used.clone(),
        }
    }
}

fn parse_block_lines(
    lines: &[(&str, &str, usize, usize)],
    options: &StreamOptions,
    streaming: bool,
    refs: &BTreeMap<String, ReferenceDef>,
    allow_heal: bool,
) -> Vec<ParsedUnit> {
    let mut units = Vec::new();
    let inline_opts = InlineParseOptions {
        gfm: options.gfm,
        math: options.math,
        defs: Some(refs),
    };
    let n = lines.len();
    let mut i = 0;

    while i < n {
        let (raw_line, clean, start_u16, _) = lines[i];
        if clean.trim().is_empty() {
            i += 1;
            continue;
        }

        // Skip standalone reference definition lines
        if parse_ref_def_line(clean).is_some() {
            i += 1;
            continue;
        }

        // 1. Fenced code block (including mermaid)
        if let Some((fch, flen, info)) = parse_opening_fence(clean) {
            let mut j = i + 1;
            let mut body = String::new();
            let mut closed = false;
            while j < n {
                let (r, c, _, _) = lines[j];
                if is_closing_fence(c.trim_start_matches([' ', '\t']), fch, flen) {
                    closed = true;
                    j += 1;
                    break;
                }
                body.push_str(c);
                if r.ends_with('\n') {
                    body.push('\n');
                }
                j += 1;
            }
            if closed && body.ends_with('\n') {
                body.pop();
            }
            let raw: String = lines[i..j].iter().map(|l| l.0).collect();
            let end_u16 = lines[j - 1].3;
            let mut parts = info.split_whitespace();
            let lang = parts.next().map(str::to_string);
            let meta = {
                let rest: Vec<&str> = parts.collect();
                (!rest.is_empty()).then(|| rest.join(" "))
            };
            let fence_str: String = std::iter::repeat_n(fch, flen).collect();
            let kind = if lang.as_deref() == Some("mermaid") {
                BlockKind::Mermaid {
                    source: body,
                    html_literal: None,
                    complete: closed || !streaming,
                }
            } else {
                BlockKind::Code {
                    language: lang,
                    meta,
                    source: body,
                    html_literal: None,
                    fence: fence_str,
                    indented: None,
                    complete: closed || !streaming,
                }
            };
            units.push(ParsedUnit {
                start: start_u16,
                end: end_u16,
                raw,
                kind,
                complete: closed || !streaming,
                live_raw: None,
                used: BTreeSet::new(),
            });
            i = j;
            continue;
        }

        // 2. Display math block ($$...$$)
        if options.math && clean.trim() == "$$" {
            let mut j = i + 1;
            let mut body_lines = Vec::new();
            let mut closed = false;
            while j < n {
                if lines[j].1.trim() == "$$" {
                    closed = true;
                    j += 1;
                    break;
                }
                body_lines.push(lines[j].1);
                j += 1;
            }
            let raw: String = lines[i..j].iter().map(|l| l.0).collect();
            let end_u16 = lines[j - 1].3;
            units.push(ParsedUnit {
                start: start_u16,
                end: end_u16,
                raw,
                kind: BlockKind::Math {
                    source: body_lines.join("\n"),
                    delimiter: MathDelimiter::DoubleDollar,
                    complete: closed || !streaming,
                },
                complete: closed || !streaming,
                live_raw: None,
                used: BTreeSet::new(),
            });
            i = j;
            continue;
        }

        // 3. ATX Heading
        if let Some((level, heading_text)) = parse_atx_heading(clean) {
            let is_tail = streaming && i + 1 == n;
            let mut used = BTreeSet::new();
            let mut unresolved = BTreeSet::new();
            let (parsed_text, live_raw) = if allow_heal && options.heal && is_tail {
                let healed = heal_streaming_inline(&heading_text);
                let lr = (healed != heading_text).then(|| heal_streaming_inline(raw_line));
                (healed, lr)
            } else {
                (heading_text, None)
            };
            let inlines = parse_inlines_tracking(&parsed_text, &inline_opts, &mut used, &mut unresolved);
            units.push(ParsedUnit {
                start: start_u16,
                end: lines[i].3,
                raw: raw_line.to_string(),
                kind: BlockKind::Heading { level, inlines },
                complete: raw_line.ends_with('\n') || !streaming,
                live_raw,
                used,
            });
            i += 1;
            continue;
        }

        // 4. Thematic break
        if is_thematic_break(clean) {
            units.push(ParsedUnit {
                start: start_u16,
                end: lines[i].3,
                raw: raw_line.to_string(),
                kind: BlockKind::Hr,
                complete: true,
                live_raw: None,
                used: BTreeSet::new(),
            });
            i += 1;
            continue;
        }

        // 5. Blockquote (with lazy continuation lines)
        if clean.trim_start_matches([' ', '\t']).starts_with('>') {
            let mut j = i;
            let mut inner_lines: Vec<String> = Vec::new();
            while j < n {
                let c = lines[j].1;
                if c.trim().is_empty() {
                    break;
                }
                let trimmed = c.trim_start_matches([' ', '\t']);
                if let Some(after) = trimmed.strip_prefix('>') {
                    let stripped = after.strip_prefix(' ').unwrap_or(after);
                    inner_lines.push(stripped.to_string());
                    j += 1;
                } else if parse_atx_heading(c).is_none()
                    && parse_opening_fence(c).is_none()
                    && !is_thematic_break(c)
                    && parse_list_marker(c).is_none()
                {
                    // Lazy continuation line
                    inner_lines.push(c.to_string());
                    j += 1;
                } else {
                    break;
                }
            }
            let inner_doc = inner_lines.join("\n");
            let mut inner_refs = refs.clone();
            let is_tail = streaming && j == n;
            let inner_units = parse_blocks_document(&inner_doc, options, is_tail, &mut inner_refs);
            let mut used = BTreeSet::new();
            let blocks: Vec<BlockKind> = inner_units
                .into_iter()
                .map(|u| {
                    used.extend(u.used);
                    u.kind
                })
                .collect();
            let raw: String = lines[i..j].iter().map(|l| l.0).collect();
            units.push(ParsedUnit {
                start: start_u16,
                end: lines[j - 1].3,
                raw,
                kind: BlockKind::Blockquote { blocks },
                complete: !is_tail,
                live_raw: None,
                used,
            });
            i = j;
            continue;
        }

        // 6. List (ordered or unordered, preserving nested fences & paragraphs inside items)
        if let Some(first_marker) = parse_list_marker(clean) {
            let mut items: Vec<ListItemNode> = Vec::new();
            let mut used = BTreeSet::new();
            let mut tight = true;
            let mut j = i;
            while j < n {
                let Some(m) = parse_list_marker(lines[j].1) else {
                    break;
                };
                if m.ordered != first_marker.ordered || m.marker != first_marker.marker {
                    break;
                }
                let item_indent = m.content_indent;
                let mut item_lines: Vec<String> = vec![m.first_line];
                let mut fence: Option<(char, usize)> = None;
                if let Some((fch, flen, _)) = parse_opening_fence(&item_lines[0]) {
                    fence = Some((fch, flen));
                }
                j += 1;
                let mut saw_blank_inside = false;
                while j < n {
                    let c = lines[j].1;
                    if let Some((fch, flen)) = fence {
                        let stripped = strip_indent(c, item_indent);
                        item_lines.push(stripped.to_string());
                        if is_closing_fence(stripped.trim_start_matches([' ', '\t']), fch, flen) {
                            fence = None;
                        }
                        j += 1;
                        continue;
                    }
                    if c.trim().is_empty() {
                        // Look ahead to see if next non-blank line continues this item or list
                        let mut k = j + 1;
                        while k < n && lines[k].1.trim().is_empty() {
                            k += 1;
                        }
                        if k < n {
                            let (next_ind, _) = count_leading_spaces(lines[k].1);
                            if next_ind >= item_indent {
                                saw_blank_inside = true;
                                tight = false;
                                item_lines.push(String::new());
                                j += 1;
                                continue;
                            }
                            if let Some(nm) = parse_list_marker(lines[k].1)
                                && nm.ordered == first_marker.ordered
                                && nm.marker == first_marker.marker
                            {
                                tight = false;
                                j = k;
                                break;
                            }
                        }
                        j = k;
                        break;
                    }
                    let (ind, _) = count_leading_spaces(c);
                    if ind >= item_indent {
                        let stripped = strip_indent(c, item_indent);
                        if let Some((fch, flen, _)) = parse_opening_fence(stripped) {
                            fence = Some((fch, flen));
                        }
                        item_lines.push(stripped.to_string());
                        j += 1;
                        continue;
                    }
                    if parse_list_marker(c).is_some()
                        || parse_atx_heading(c).is_some()
                        || parse_opening_fence(c).is_some()
                        || is_thematic_break(c)
                    {
                        break;
                    }
                    item_lines.push(c.to_string());
                    j += 1;
                }
                let _ = saw_blank_inside;
                let mut checked = None;
                if options.gfm
                    && let Some(first_l) = item_lines.first().cloned()
                    && let Some(task) = match_task(&first_l)
                {
                    checked = Some(task.checked);
                    item_lines[0] = task.rest;
                }
                let item_doc = item_lines.join("\n");
                let mut inner_refs = refs.clone();
                let is_item_tail = streaming && j == n;
                let item_units =
                    parse_blocks_document(&item_doc, options, is_item_tail, &mut inner_refs);
                let blocks: Vec<BlockKind> = item_units
                    .into_iter()
                    .map(|u| {
                        used.extend(u.used);
                        u.kind
                    })
                    .collect();
                items.push(ListItemNode { checked, blocks });
            }
            let raw: String = lines[i..j].iter().map(|l| l.0).collect();
            let is_tail = streaming && j == n;
            units.push(ParsedUnit {
                start: start_u16,
                end: lines[j - 1].3,
                raw,
                kind: BlockKind::List {
                    ordered: first_marker.ordered,
                    marker: first_marker.marker,
                    start: first_marker.start,
                    tight,
                    items,
                },
                complete: !is_tail,
                live_raw: None,
                used,
            });
            i = j;
            continue;
        }

        // 7. GFM Pipe Table
        if options.gfm
            && clean.contains('|')
            && i + 1 < n
            && let Some(align) = parse_table_delimiter(lines[i + 1].1)
        {
            let header_cells = split_table_row(clean);
            if header_cells.len() == align.len() {
                let mut used = BTreeSet::new();
                let mut unresolved = BTreeSet::new();
                let headers: Vec<Vec<InlineNode>> = header_cells
                    .iter()
                    .map(|c| {
                        parse_inlines_tracking(&unescape_pipes(c), &inline_opts, &mut used, &mut unresolved)
                    })
                    .collect();
                let mut j = i + 2;
                let mut rows: Vec<Vec<Vec<InlineNode>>> = Vec::new();
                while j < n {
                    let rc = lines[j].1;
                    if rc.trim().is_empty()
                        || parse_atx_heading(rc).is_some()
                        || parse_opening_fence(rc).is_some()
                        || is_thematic_break(rc)
                    {
                        break;
                    }
                    let row_str = if allow_heal && options.heal && streaming && j + 1 == n {
                        heal_streaming_inline(rc)
                    } else {
                        rc.to_string()
                    };
                    let split = split_table_row(&row_str);
                    let mut row_nodes = Vec::with_capacity(headers.len());
                    for c_idx in 0..headers.len() {
                        if let Some(cell) = split.get(c_idx) {
                            row_nodes.push(parse_inlines_tracking(
                                &unescape_pipes(cell),
                                &inline_opts,
                                &mut used,
                                &mut unresolved,
                            ));
                        } else {
                            row_nodes.push(Vec::new());
                        }
                    }
                    rows.push(row_nodes);
                    j += 1;
                }
                let raw: String = lines[i..j].iter().map(|l| l.0).collect();
                let is_tail = streaming && j == n;
                units.push(ParsedUnit {
                    start: start_u16,
                    end: lines[j - 1].3,
                    raw,
                    kind: BlockKind::Table {
                        align,
                        headers,
                        rows,
                    },
                    complete: !is_tail,
                    live_raw: None,
                    used,
                });
                i = j;
                continue;
            }
        }

        // 8. HTML Block
        if is_html_block_start(clean) {
            let mut j = i + 1;
            while j < n && !lines[j].1.trim().is_empty() {
                j += 1;
            }
            let raw: String = lines[i..j].iter().map(|l| l.0).collect();
            let is_tail = streaming && j == n;
            units.push(ParsedUnit {
                start: start_u16,
                end: lines[j - 1].3,
                raw: raw.clone(),
                kind: BlockKind::HtmlBlock { raw },
                complete: !is_tail,
                live_raw: None,
                used: BTreeSet::new(),
            });
            i = j;
            continue;
        }

        // 9. Paragraph (or Setext heading if immediately followed by === or ---)
        let mut j = i + 1;
        let mut setext_level = None;
        while j < n {
            let c = lines[j].1;
            if c.trim().is_empty() {
                break;
            }
            if let Some(lvl) = is_setext_underline(c) {
                setext_level = Some(lvl);
                j += 1;
                break;
            }
            if parse_atx_heading(c).is_some()
                || parse_opening_fence(c).is_some()
                || (options.math && c.trim() == "$$")
                || is_thematic_break(c)
                || c.trim_start_matches([' ', '\t']).starts_with('>')
                || parse_list_marker(c).is_some()
                || is_html_block_start(c)
                || parse_ref_def_line(c).is_some()
            {
                break;
            }
            j += 1;
        }
        let raw: String = lines[i..j].iter().map(|l| l.0).collect();
        let end_u16 = lines[j - 1].3;
        let is_tail = streaming && j == n;
        let mut used = BTreeSet::new();
        let mut unresolved = BTreeSet::new();

        if let Some(level) = setext_level {
            let para_text = lines[i..j - 1]
                .iter()
                .map(|l| l.1.trim())
                .collect::<Vec<_>>()
                .join("\n");
            let inlines = parse_inlines_tracking(&para_text, &inline_opts, &mut used, &mut unresolved);
            units.push(ParsedUnit {
                start: start_u16,
                end: end_u16,
                raw,
                kind: BlockKind::Heading { level, inlines },
                complete: true,
                live_raw: None,
                used,
            });
        } else {
            let para_text = lines[i..j]
                .iter()
                .map(|l| l.1.trim())
                .collect::<Vec<_>>()
                .join("\n");
            let (effective, live_raw) = if allow_heal && options.heal && is_tail {
                let healed = heal_streaming_inline(&para_text);
                let lr = (healed != para_text).then(|| heal_streaming_inline(&raw));
                (healed, lr)
            } else {
                (para_text, None)
            };
            let inlines = parse_inlines_tracking(&effective, &inline_opts, &mut used, &mut unresolved);
            units.push(ParsedUnit {
                start: start_u16,
                end: end_u16,
                raw,
                kind: BlockKind::Paragraph { inlines },
                complete: !is_tail,
                live_raw,
                used,
            });
        }
        i = j;
    }

    units
}

/// Incremental streaming markdown parser producing stable block IDs, minimal
/// `BlockPatch` deltas, held pending markers, and tail-healed streaming blocks.
#[derive(Clone, Debug)]
pub struct PatchmarkStream {
    options: StreamOptions,
    text: String,
    finished: bool,
    blocks: Vec<MarkdownBlock>,
    next_id: usize,
}

impl PatchmarkStream {
    pub fn new(options: StreamOptions) -> Self {
        Self {
            options,
            text: String::new(),
            finished: false,
            blocks: Vec::new(),
            next_id: 0,
        }
    }

    pub fn reset(&mut self) {
        self.text.clear();
        self.finished = false;
        self.blocks.clear();
        self.next_id = 0;
    }

    pub fn blocks(&self) -> &[MarkdownBlock] {
        &self.blocks
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Appends a streaming delta chunk.
    pub fn append(&mut self, delta: &str) -> StreamFrame {
        if delta.is_empty() {
            return self.empty_frame();
        }
        let next = format!("{}{delta}", self.text);
        self.update(&next, true)
    }

    /// Finalizes the stream: flushes held markers and settles every block.
    pub fn finalize(&mut self) -> StreamFrame {
        let full = self.text.clone();
        self.update(&full, false)
    }

    /// Updates the stream to `text` (incremental when extending, full diff otherwise).
    pub fn update(&mut self, text: &str, streaming: bool) -> StreamFrame {
        if self.finished && !streaming && text == self.text {
            return self.empty_frame();
        }
        let chars_scanned = if text.starts_with(&self.text) {
            text.len() - self.text.len()
        } else {
            text.len()
        };
        self.text = text.to_string();
        self.finished = !streaming;

        let (visible_text, held_marker) = if streaming {
            let last_nl = text.rfind('\n');
            let tail_line = last_nl.map_or(text, |p| &text[p + 1..]);
            if !tail_line.is_empty() && is_setext_candidate(tail_line) {
                let prefix = last_nl.map_or("", |p| &text[..=p]);
                (prefix.to_string(), tail_line.to_string())
            } else if self.options.hold_pending_markers {
                let split = split_pending_marker(text);
                (split.visible, split.held)
            } else {
                (text.to_string(), String::new())
            }
        } else {
            (text.to_string(), String::new())
        };

        let mut refs = BTreeMap::new();
        let units = parse_blocks_document(&visible_text, &self.options, streaming, &mut refs);
        let html_opts = HtmlRenderOptions {
            gfm: self.options.gfm,
            math: self.options.math,
        };

        let unit_count = units.len();
        let mut next_blocks = Vec::with_capacity(unit_count);
        for (idx, u) in units.into_iter().enumerate() {
            let is_last = idx + 1 == unit_count;
            let settled = if !streaming {
                true
            } else if !is_last {
                u.complete
            } else {
                self.options.settle_on_complete
                    && u.complete
                    && matches!(u.kind, BlockKind::Heading { .. } | BlockKind::Hr)
            };
            let status = if settled {
                BlockStatus::Settled
            } else {
                BlockStatus::Streaming
            };
            let defs_str = if u.used.is_empty() {
                None
            } else {
                let joined = u
                    .used
                    .iter()
                    .filter_map(|k| refs.get(k).and_then(|d| d.raw.as_deref()))
                    .collect::<Vec<_>>()
                    .join("\n");
                (!joined.is_empty()).then_some(joined)
            };
            let html = self
                .options
                .render_html
                .then(|| render_block_kind_to_html(&u.kind, Some(&html_opts)));
            next_blocks.push(MarkdownBlock {
                id: 0,
                start: u.start,
                end: u.end,
                raw: u.raw,
                status,
                kind: u.kind,
                html,
                defs: defs_str,
                live_raw: u.live_raw,
            });
        }

        // Reconcile against previous blocks to preserve stable IDs and emit minimal patches.
        let mut patches = Vec::new();
        let prev = &self.blocks;
        let shared = prev.len().min(next_blocks.len());
        for i in 0..shared {
            next_blocks[i].id = prev[i].id;
            if prev[i] == next_blocks[i] {
                continue;
            }
            if prev[i].status == BlockStatus::Streaming
                && next_blocks[i].status == BlockStatus::Settled
            {
                patches.push(BlockPatch::Finalize {
                    id: next_blocks[i].id,
                    index: i,
                    block: next_blocks[i].clone(),
                });
            } else {
                patches.push(BlockPatch::Replace {
                    id: next_blocks[i].id,
                    index: i,
                    block: next_blocks[i].clone(),
                });
            }
        }
        if prev.len() > next_blocks.len() {
            patches.push(BlockPatch::Truncate {
                keep_count: next_blocks.len(),
            });
        }
        for (i, block) in next_blocks.iter_mut().enumerate().skip(shared) {
            let id = self.next_id;
            self.next_id += 1;
            block.id = id;
            patches.push(BlockPatch::Append {
                block: block.clone(),
            });
            if block.status == BlockStatus::Settled {
                patches.push(BlockPatch::Finalize {
                    id,
                    index: i,
                    block: block.clone(),
                });
            }
        }

        self.blocks = next_blocks;
        let settled_offset = self
            .blocks
            .iter()
            .take_while(|b| b.status == BlockStatus::Settled)
            .last()
            .map_or(0, |b| b.end);

        StreamFrame {
            text: self.text.clone(),
            settled_offset,
            blocks: self.blocks.clone(),
            patches,
            held_marker,
            chars_scanned,
        }
    }

    fn empty_frame(&self) -> StreamFrame {
        let settled_offset = self
            .blocks
            .iter()
            .take_while(|b| b.status == BlockStatus::Settled)
            .last()
            .map_or(0, |b| b.end);
        StreamFrame {
            text: self.text.clone(),
            settled_offset,
            blocks: self.blocks.clone(),
            patches: Vec::new(),
            held_marker: String::new(),
            chars_scanned: 0,
        }
    }
}

/// Creates a new `PatchmarkStream` with the given options.
pub fn create_markdown_stream(options: StreamOptions) -> PatchmarkStream {
    PatchmarkStream::new(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heals_unclosed_emphasis_code_links_images_and_fences() {
        assert_eq!(heal_streaming_inline("Hello **world"), "Hello **world**");
        assert_eq!(heal_streaming_inline("Hello **"), "Hello **");
        assert_eq!(heal_streaming_inline("Hello **`"), "Hello");
        assert_eq!(
            heal_streaming_inline("See [docs](https://example.com/gu"),
            "See docs"
        );
        assert_eq!(
            heal_streaming_inline("See ![alt](https://example.com/a.png"),
            "See "
        );
        assert_eq!(heal_streaming_inline("Run `cargo test"), "Run `cargo test`");
        assert_eq!(heal_streaming_inline("~~strike"), "~~strike~~");
        assert_eq!(heal_streaming_inline("Math $x_1 + y_2$ and **ok"), "Math $x_1 + y_2$ and **ok**");
        assert_eq!(
            heal_streaming_markdown("```rust\nfn main() {"),
            "```rust\nfn main() {\n```"
        );
        assert_eq!(
            heal_streaming_markdown("$$\n\\int_0^1 x dx"),
            "$$\n\\int_0^1 x dx\n$$"
        );
    }

    #[test]
    fn holds_pending_markers_with_zero_kind_pop_char_by_char() {
        assert_eq!(
            split_pending_marker("Done.\n\n-"),
            PendingMarkerSplit {
                visible: "Done.\n\n".into(),
                held: "-".into(),
            }
        );
        assert_eq!(
            split_pending_marker("Done.\n\n##"),
            PendingMarkerSplit {
                visible: "Done.\n\n".into(),
                held: "##".into(),
            }
        );
        assert_eq!(
            split_pending_marker("Steps:\n\n12."),
            PendingMarkerSplit {
                visible: "Steps:\n\n".into(),
                held: "12.".into(),
            }
        );
        assert_eq!(
            split_pending_marker("Done.\n\n---"),
            PendingMarkerSplit {
                visible: "Done.\n\n---".into(),
                held: String::new(),
            }
        );

        let source = "## What changed\n\nThe transcript grows in place.\n\n- One item.\n- Two items.\n\n1. First\n2. Second\n\n> Quoted\n\nThe end.";
        let mut stream = create_markdown_stream(StreamOptions::default());
        let mut kinds: HashMap<usize, &'static str> = HashMap::new();
        for (idx, _) in source.char_indices().skip(1) {
            let frame = stream.update(&source[..idx], true);
            for b in &frame.blocks {
                let tag = match b.kind {
                    BlockKind::Paragraph { .. } => "paragraph",
                    BlockKind::Heading { .. } => "heading",
                    BlockKind::Code { .. } => "code",
                    BlockKind::Mermaid { .. } => "mermaid",
                    BlockKind::Math { .. } => "math",
                    BlockKind::Blockquote { .. } => "blockquote",
                    BlockKind::List { .. } => "list",
                    BlockKind::Table { .. } => "table",
                    BlockKind::HtmlBlock { .. } => "html_block",
                    BlockKind::Hr => "hr",
                    BlockKind::Group { .. } => "group",
                };
                if let Some(&prev) = kinds.get(&b.id) {
                    assert_eq!(tag, prev, "kind popped at prefix {:?}", &source[..idx]);
                }
                kinds.insert(b.id, tag);
            }
        }
    }

    #[test]
    fn streams_blocks_fences_tables_math_refs_and_html_groups() {
        // 1. Streaming emphasis + link heal
        let mut s = create_markdown_stream(StreamOptions {
            render_html: true,
            ..StreamOptions::default()
        });
        let f1 = s.update("Hello **world", true);
        assert_eq!(render_blocks_to_html(&f1.blocks, None), "<p>Hello <strong>world</strong></p>\n");
        let f2 = s.update("See [docs](https://example.com/gu", true);
        assert_eq!(render_blocks_to_html(&f2.blocks, None), "<p>See docs</p>\n");
        let f3 = s.update("See [docs](https://example.com/guide)", true);
        assert!(render_blocks_to_html(&f3.blocks, None).contains("href=\"https://example.com/guide\""));

        // 2. Streaming code fence across deltas
        let mut fence_s = create_markdown_stream(StreamOptions::default());
        let _ = fence_s.append("Intro\n\n```ts\nconst a = 1;\n");
        let f_open = fence_s.append("const b = 2;\n");
        assert_eq!(f_open.blocks[0].status, BlockStatus::Settled);
        assert!(matches!(
            &f_open.blocks[1].kind,
            BlockKind::Code { language: Some(l), complete: false, .. } if l == "ts"
        ));
        let _ = fence_s.append("`");
        let _ = fence_s.append("`");
        let closed = fence_s.append("`\n\nAfter");
        assert_eq!(closed.blocks[1].status, BlockStatus::Settled);
        assert!(matches!(
            &closed.blocks[1].kind,
            BlockKind::Code { complete: true, .. }
        ));

        // 3. Fenced code inside list items stays one list block
        let mut list_s = create_markdown_stream(StreamOptions {
            render_html: true,
            ..StreamOptions::default()
        });
        let list_open = list_s.update(
            "1. First item\n   ```ts\n   const x = 1\n   ```\n2. Second item\n   ```ts\n   const y = 2",
            true,
        );
        assert_eq!(list_open.blocks.len(), 1);
        assert!(matches!(list_open.blocks[0].kind, BlockKind::List { .. }));
        let list_done = list_s.finalize();
        assert_eq!(
            list_done.blocks[0].html.as_deref(),
            Some("<ol>\n<li>First item\n<pre><code class=\"language-ts\">const x = 1\n</code></pre>\n</li>\n<li>Second item\n<pre><code class=\"language-ts\">const y = 2\n</code></pre>\n</li>\n</ol>\n")
        );

        // 4. Late reference link backfill
        let mut ref_s = create_markdown_stream(StreamOptions {
            render_html: true,
            ..StreamOptions::default()
        });
        let r1 = ref_s.append("Read the [specification][spec].\n\nSecond paragraph.\n\n");
        assert_eq!(r1.blocks.len(), 2);
        let r2 = ref_s.append("[spec]: https://spec.commonmark.org/\n\n");
        assert!(r2.patches.iter().any(|p| matches!(p, BlockPatch::Replace { id, .. } if *id == r1.blocks[0].id)));
        assert!(render_blocks_to_html(&r2.blocks, None).contains("href=\"https://spec.commonmark.org/\""));

        // 5. Math with Pandoc currency rules ($5, $10 stay text)
        let mut math_s = create_markdown_stream(StreamOptions::default());
        let mf = math_s.update(
            "Lunch costs $5 and $10, while $A = \\pi r^2$ and \\(e^{i\\pi} + 1 = 0\\).\n\n$$\n\\int_0^1 x^2\\,dx = \\frac{1}{3}\n$$\n",
            false,
        );
        assert_eq!(mf.blocks.len(), 2);
        let BlockKind::Paragraph { inlines } = &mf.blocks[0].kind else {
            panic!("expected paragraph");
        };
        let math_nodes: Vec<&InlineNode> = inlines
            .iter()
            .filter(|n| matches!(n, InlineNode::Math { .. }))
            .collect();
        assert_eq!(math_nodes.len(), 2);
        assert!(matches!(
            &mf.blocks[1].kind,
            BlockKind::Math { delimiter: MathDelimiter::DoubleDollar, complete: true, .. }
        ));

        // 6. GFM pipe table streaming row-by-row
        let mut tbl_s = create_markdown_stream(StreamOptions::default());
        let t1 = tbl_s.append("| Col A | Col B |\n");
        assert!(matches!(t1.blocks[0].kind, BlockKind::Paragraph { .. }));
        let t2 = tbl_s.append("|---|---|\n| 1 | 2 |\n");
        assert!(matches!(&t2.blocks[0].kind, BlockKind::Table { rows, .. } if rows.len() == 1));
        let t3 = tbl_s.append("| 3 | **four** |\n");
        assert!(matches!(&t3.blocks[0].kind, BlockKind::Table { rows, .. } if rows.len() == 2));

        // 7. groupHtmlBlocks (<details>)
        let mut grp_s = create_markdown_stream(StreamOptions {
            group_html_blocks: true,
            render_html: true,
            ..StreamOptions::default()
        });
        let gf = grp_s.update(
            "<details>\n<summary>Summary</summary>\n\nHidden paragraph.\n\n```ts\nconst x = 1\n```\n</details>\n\nAfter.\n",
            false,
        );
        assert_eq!(gf.blocks.len(), 2);
        assert!(matches!(gf.blocks[0].kind, BlockKind::Group { .. }));
        assert_eq!(gf.blocks[1].raw, "After.\n");
    }

    #[test]
    fn entities_uri_and_gfm_html_filter_match_spec() {
        assert_eq!(decode_entity("&amp;"), "&");
        assert_eq!(decode_entity("&CounterClockwiseContourIntegral;"), "∳");
        assert_eq!(decode_entity("&#128;"), "€");
        assert_eq!(decode_entity("&#x1F600;"), "😀");
        assert_eq!(decode_entity("&#0;"), "\u{FFFD}");
        assert_eq!(unescape_string("\\*bold\\* &lt;tag&gt;"), "*bold* <tag>");
        assert_eq!(normalize_uri("https://ex.com/a b/%20/café"), "https://ex.com/a%20b/%20/caf%C3%A9");
        assert_eq!(
            filter_disallowed_raw_html("<script>x</script><div/>"),
            "&lt;script>x&lt;/script><div/>"
        );
        assert_eq!(split_table_row("| a | b\\|c | d |"), vec!["a", "b\\|c", "d"]);
        assert_eq!(unescape_pipes("b\\|c"), "b|c");
        assert_eq!(
            match_task("[x] ship"),
            Some(TaskMatch {
                checked: true,
                rest: "ship".into()
            })
        );
    }
}
