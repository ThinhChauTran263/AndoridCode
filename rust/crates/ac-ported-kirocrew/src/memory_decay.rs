//! Episodic memory decay scoring, fade-line classification, incarnation-verified
//! pinned memory compaction selection, and session privacy mode matrix.
//!
//! Differential-test gated (`rust-anything gate` PASS) port of KiroCrew's
//! `memory_decay.py`, `pinned_memory.py`, and `messaging/privacy_mode.py`.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

// ── Episodic decay constants ─────────────────────────────────────────────────

pub const EPISODIC_RELEVANCE_THRESHOLD: f64 = 0.55;
pub const EPISODIC_LONG_TEXT_CHARS: usize = 300;
pub const EPISODIC_LONG_TEXT_THRESHOLD: f64 = 0.42;
pub const EPISODIC_INSTRUCTED_RELEVANCE_THRESHOLD: f64 = 0.515;
pub const EPISODIC_INSTRUCTED_LONG_TEXT_THRESHOLD: f64 = 0.375;

pub const DEFAULT_IMPORTANCE: f64 = 0.5;
pub const SOON_DAYS: i64 = 7;

pub const BAND_STRONG: &str = "strong";
pub const BAND_FADING: &str = "fading";
pub const BAND_FADED: &str = "faded";

/// Strength band for an episodic memory relative to the fade line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecayBand {
    Strong,
    Fading,
    Faded,
}

impl DecayBand {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Strong => BAND_STRONG,
            Self::Fading => BAND_FADING,
            Self::Faded => BAND_FADED,
        }
    }
}

/// Core V1 episodic recall formula: `cosine * (0.7 + 0.3 * importance) * exp(-decay_rate * days_old)`.
#[must_use]
pub fn recall_score(cosine: f64, importance: f64, decay_rate: f64, days_old: i64) -> f64 {
    cosine * (0.7 + 0.3 * importance) * (-decay_rate * (days_old as f64)).exp()
}

/// Minimum raw cosine gate for V1 episodic admission, relaxing for texts > 300 chars.
#[must_use]
pub fn episodic_relevance_threshold(text: &str, instructed: bool) -> f64 {
    let long_text = text.chars().count() > EPISODIC_LONG_TEXT_CHARS;
    if instructed {
        if long_text {
            EPISODIC_INSTRUCTED_LONG_TEXT_THRESHOLD
        } else {
            EPISODIC_INSTRUCTED_RELEVANCE_THRESHOLD
        }
    } else if long_text {
        EPISODIC_LONG_TEXT_THRESHOLD
    } else {
        EPISODIC_RELEVANCE_THRESHOLD
    }
}

/// The fade line: recall score of a memory written today at importance 0 matching the lowest V1 gate.
#[must_use]
pub fn fade_line() -> f64 {
    let gate = EPISODIC_RELEVANCE_THRESHOLD
        .min(EPISODIC_LONG_TEXT_THRESHOLD)
        .min(EPISODIC_INSTRUCTED_RELEVANCE_THRESHOLD)
        .min(EPISODIC_INSTRUCTED_LONG_TEXT_THRESHOLD);
    recall_score(gate, 0.0, 0.0, 0)
}

/// Default importance when a row records none (`0.5`).
#[must_use]
pub const fn row_importance(importance: Option<f64>) -> f64 {
    match importance {
        Some(v) => v,
        None => DEFAULT_IMPORTANCE,
    }
}

/// Days from now until a row with day-0 strength `start` fading at `rate` falls below `fade_line()`.
/// Returns `Some(0)` if already below the line, `None` if it never crosses (`rate <= 0` or overflow).
#[must_use]
pub fn days_to_line(start: f64, rate: f64, days_old: i64) -> Option<i64> {
    let fl = fade_line();
    if start < fl {
        return Some(0);
    }
    if rate <= 0.0 {
        return None;
    }
    let reach = (start / fl).ln() / rate;
    if !reach.is_finite() {
        return None;
    }
    let crossing = (reach.floor() as i128).saturating_add(1);
    let remaining = (crossing - i128::from(days_old)).max(0);
    i64::try_from(remaining).ok()
}

/// Map `days_to_line` into its strength band (`faded`, `fading`, `strong`).
#[must_use]
pub const fn decay_band(until: Option<i64>) -> DecayBand {
    match until {
        Some(0) => DecayBand::Faded,
        Some(u) if u <= SOON_DAYS => DecayBand::Fading,
        _ => DecayBand::Strong,
    }
}

/// Resolve the slowest configured per-day decay rate across a row's tags (case-insensitive).
#[must_use]
pub fn decay_rule_for_tags<'a>(
    default_rate: f64,
    by_tag: &HashMap<String, f64>,
    tags: &'a [String],
) -> (f64, Option<&'a str>) {
    if by_tag.is_empty() {
        return (default_rate, None);
    }
    let lower_map: HashMap<String, f64> = by_tag
        .iter()
        .map(|(k, &v)| (k.to_lowercase(), v))
        .collect();
    let mut best: Option<(f64, &'a str)> = None;
    for tag in tags {
        if let Some(&rate) = lower_map.get(&tag.to_lowercase())
            && best.as_ref().is_none_or(|(cur, _)| rate < *cur)
        {
            best = Some((rate, tag.as_str()));
        }
    }
    match best {
        Some((r, t)) => (r, Some(t)),
        None => (default_rate, None),
    }
}

/// Round to 4 decimal places using Python's round-half-to-even semantics.
#[must_use]
pub fn round4_even(v: f64) -> f64 {
    (v * 10_000.0).round_ties_even() / 10_000.0
}

/// Detail snapshot for one episodic memory's strength today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordDecaySnapshot {
    pub strength: f64,
    pub start: f64,
    pub rate: f64,
    pub rate_tag: Option<String>,
    pub days_old: i64,
    pub days_to_line: Option<i64>,
    pub state: DecayBand,
}

/// Compute one episodic row's full decay snapshot at whole age `days_old`.
#[must_use]
pub fn record_decay_snapshot(
    default_rate: f64,
    by_tag: &HashMap<String, f64>,
    tags: &[String],
    importance: Option<f64>,
    days_old: i64,
) -> RecordDecaySnapshot {
    let (rate, rate_tag) = decay_rule_for_tags(default_rate, by_tag, tags);
    let imp = row_importance(importance);
    let age = days_old.max(0);
    let start = recall_score(1.0, imp, rate, 0);
    let strength = recall_score(1.0, imp, rate, age);
    let until = days_to_line(start, rate, age);
    RecordDecaySnapshot {
        strength: round4_even(strength),
        start: round4_even(start),
        rate,
        rate_tag: rate_tag.map(str::to_string),
        days_old: age,
        days_to_line: until,
        state: decay_band(until),
    }
}

// ── Incarnation-verified pinned memory compaction selection ──────────────────

pub const PINNED_MEMORY_PREFIX: &str = "[Kiro Crew pinned memory]";
pub const PINNED_MEMORY_END: &str = "[End of pinned memory]";
pub const PINNED_HARD_CHARS: usize = 30_000;
pub const PINNED_HEADER_MAX_BYTES: usize = 56 * 1024;
pub const SAID_DELETED: &str = "deleted";
pub const SAID_REPLACED: &str = "replaced";
pub const SAID_EXPIRED: &str = "expired";

const BLOCK_INTRO: &str =
    "Memories this chat pinned, as they read now. Each applies until it is unpinned.\n";
const BLOCK_INTRO_WITH_STARTER: &str =
    "Memories pinned for this chat, as they read now. Each applies until it is unpinned.\n";
const STARTER_TAG: &str = ", from your starter";
const LEFT_OUT_QUOTE: usize = 40;
const LEFT_OUT_NAMED: usize = 10;

/// Kind of a semantic key: `lesson.*` is a `directive`, everything else is a `fact`.
#[must_use]
pub fn kind_of_key(key: &str) -> &'static str {
    if key.starts_with("lesson.") {
        "directive"
    } else {
        "fact"
    }
}

/// Strip leading `<id>: ` from a fact's sent text for human display.
#[must_use]
pub fn row_text(kind: &str, record_id: &str, sent: &str) -> String {
    if kind == "fact"
        && let Some(rest) = sent.strip_prefix(&format!("{record_id}: "))
    {
        return rest.to_string();
    }
    sent.to_string()
}

/// One pinned memory reference stored in a chat transcript's metadata line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryPin {
    pub kind: String,
    pub id: String,
    pub incarnation: String,
    pub pinned_at: f64,
    #[serde(default)]
    pub said: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

impl MemoryPin {
    #[must_use]
    pub fn ref_key(&self) -> (String, String) {
        (self.kind.clone(), self.id.clone())
    }

    #[must_use]
    pub fn with_said(&self, reason: &str, on: bool) -> Self {
        let mut next = self.clone();
        next.said.retain(|s| s != reason);
        if on {
            next.said.push(reason.to_string());
        }
        next
    }
}

/// Current state of a memory record in the backing store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedRecordState {
    pub live: bool,
    pub incarnation: String,
    pub text: String,
    pub expired: bool,
    pub successor: String,
    #[serde(default)]
    pub minted_life: String,
}

/// Result of settling pins against live store records and fitting the compaction budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettledPins {
    pub after: Vec<MemoryPin>,
    pub said: Vec<(String, MemoryPin)>,
    pub entries: Vec<(MemoryPin, PinnedRecordState)>,
    pub left_out: Vec<(MemoryPin, PinnedRecordState)>,
    pub rendered: String,
}

fn live_successor(
    records: &HashMap<(String, String), PinnedRecordState>,
    start_key: &str,
    origin: &str,
) -> Option<(String, PinnedRecordState)> {
    let mut seen: HashSet<String> = HashSet::from([origin.to_string()]);
    let mut key = start_key.to_string();
    while !key.is_empty() && seen.insert(key.clone()) {
        if let Some(rec) = records.get(&("directive".to_string(), key.clone())) {
            if rec.live {
                return Some((key, rec.clone()));
            }
            key = rec.successor.clone();
        } else {
            break;
        }
    }
    None
}

fn quote_for_left_out(text: &str) -> String {
    if text.chars().count() <= LEFT_OUT_QUOTE {
        text.to_string()
    } else {
        format!(
            "{}…",
            text.chars().take(LEFT_OUT_QUOTE - 1).collect::<String>()
        )
    }
}

/// Render settled pinned memories (plus any own left-out overflow line) for post-compaction injection.
#[must_use]
pub fn render_pinned_block(
    entries: &[(MemoryPin, PinnedRecordState)],
    left_out: &[(MemoryPin, PinnedRecordState)],
) -> String {
    if entries.is_empty() && left_out.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> = entries
        .iter()
        .map(|(p, r)| {
            let tag = if p.by.is_empty() { "" } else { STARTER_TAG };
            format!("- [{} {}{tag}] {}\n", p.kind, p.id, r.text)
        })
        .collect();
    let own_left: Vec<&(MemoryPin, PinnedRecordState)> =
        left_out.iter().filter(|(p, _)| p.by.is_empty()).collect();
    if !own_left.is_empty() {
        let mut names: Vec<String> = own_left
            .iter()
            .take(LEFT_OUT_NAMED)
            .map(|(p, r)| {
                let shown = row_text(&p.kind, &p.id, &r.text);
                format!("[{} {}] “{}”", p.kind, p.id, quote_for_left_out(&shown))
            })
            .collect();
        if let Some(rest) = own_left.len().checked_sub(names.len()).filter(|&n| n > 0) {
            names.push(format!("and {rest} more"));
        }
        let line = format!(
            "Pinned but not sent, as together they are too long: {}. Unpin the ones this chat no longer needs (pinned_memory, op=unpin) so the rest fit; op=list shows their text.\n",
            names.join(", ")
        );
        lines.push(line);
    }
    if lines.is_empty() {
        return String::new();
    }
    let intro = if entries
        .iter()
        .chain(left_out.iter())
        .any(|(p, _)| !p.by.is_empty())
    {
        BLOCK_INTRO_WITH_STARTER
    } else {
        BLOCK_INTRO
    };
    format!(
        "{PINNED_MEMORY_PREFIX}\n{intro}{}{PINNED_MEMORY_END}\n",
        lines.concat()
    )
}

/// Settle pins against incarnation-checked store records, follow superseded lessons,
/// hand over starter marks, and select the highest-priority pins fitting `hard_chars`.
#[must_use]
pub fn settle_and_select_pins(
    pins: &[MemoryPin],
    records: &HashMap<(String, String), PinnedRecordState>,
    now: f64,
    allowed_kinds: &HashSet<&str>,
    hard_chars: usize,
) -> SettledPins {
    let mut after = Vec::new();
    let mut said: Vec<(String, MemoryPin)> = Vec::new();
    let mut entries: Vec<(MemoryPin, PinnedRecordState)> = Vec::new();
    let mut taken: HashSet<(String, String)> = pins.iter().map(MemoryPin::ref_key).collect();
    let mut handed: HashMap<(String, String), String> = HashMap::new();

    for pin in pins {
        if !allowed_kinds.contains(pin.kind.as_str()) {
            after.push(pin.clone());
            continue;
        }
        let rec = records.get(&pin.ref_key()).cloned().unwrap_or_default();
        let same_life = !pin.incarnation.is_empty() && rec.incarnation == pin.incarnation;
        if rec.live && same_life {
            let kept = pin.with_said(SAID_EXPIRED, rec.expired);
            if kept.said.iter().any(|s| s == SAID_EXPIRED)
                && !pin.said.iter().any(|s| s == SAID_EXPIRED)
            {
                said.push((SAID_EXPIRED.into(), kept.clone()));
            }
            after.push(kept.clone());
            entries.push((kept, rec));
            continue;
        }
        let live = if !rec.successor.is_empty()
            && same_life
            && allowed_kinds.contains("directive")
        {
            live_successor(records, &rec.successor, &pin.id)
        } else {
            None
        };
        if let Some((ref skey, ref srec)) = live {
            let sref = ("directive".to_string(), skey.clone());
            if !taken.contains(&sref) {
                let life = if !srec.incarnation.is_empty() {
                    srec.incarnation.clone()
                } else {
                    srec.minted_life.clone()
                };
                if life.is_empty() {
                    after.push(pin.clone());
                    continue;
                }
                let moved = MemoryPin {
                    kind: "directive".into(),
                    id: skey.clone(),
                    incarnation: life,
                    pinned_at: now,
                    said: Vec::new(),
                    by: pin.by.clone(),
                };
                taken.insert(moved.ref_key());
                after.push(moved.clone());
                said.push((SAID_REPLACED.into(), moved.clone()));
                entries.push((moved, srec.clone()));
                continue;
            }
            if !pin.by.is_empty() {
                handed.insert(sref.clone(), pin.by.clone());
            }
            if pins.iter().any(|p| {
                p.ref_key() == sref
                    && !p.incarnation.is_empty()
                    && p.incarnation == srec.incarnation
            }) {
                continue;
            }
        }
        said.push((SAID_DELETED.into(), pin.clone()));
    }

    if !handed.is_empty() {
        for p in &mut after {
            if p.by.is_empty()
                && let Some(by) = handed.get(&p.ref_key())
            {
                p.by = by.clone();
            }
        }
        for (p, _) in &mut entries {
            if p.by.is_empty()
                && let Some(by) = handed.get(&p.ref_key())
            {
                p.by = by.clone();
            }
        }
    }

    let mut order: Vec<usize> = (0..entries.len()).rev().collect();
    order.sort_by(|&a, &b| {
        (!entries[b].0.by.is_empty())
            .cmp(&(!entries[a].0.by.is_empty()))
            .then_with(|| entries[b].0.pinned_at.total_cmp(&entries[a].0.pinned_at))
    });
    let mut chars = 0usize;
    let mut kept_refs: HashSet<(String, String)> = HashSet::new();
    for idx in order {
        let len = entries[idx].1.text.chars().count();
        if chars.saturating_add(len) <= hard_chars {
            chars += len;
            kept_refs.insert(entries[idx].0.ref_key());
        }
    }
    let (kept_entries, left_out): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .partition(|(p, _)| kept_refs.contains(&p.ref_key()));
    let rendered = render_pinned_block(&kept_entries, &left_out);

    SettledPins {
        after,
        said,
        entries: kept_entries,
        left_out,
        rendered,
    }
}

// ── Session privacy mode read/write matrix ───────────────────────────────────

pub const MODE_PERSISTENT: &str = "persistent";
pub const MODE_INCOGNITO: &str = "incognito";
pub const MODE_TEMPORARY: &str = "temporary";

pub const NOTICE_TEMPORARY: &str =
    "🔒 Temporary mode ON — this thread won't read or save memory.";
pub const NOTICE_INCOGNITO: &str =
    "🕶️ Incognito mode ON — this thread can read memory but won't save anything.";

/// Session memory privacy mode, ordered from least strict to strictest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPrivacyMode {
    Persistent = 0,
    Incognito = 1,
    Temporary = 2,
}

/// Capabilities permitted for a `MemoryPrivacyMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyPermissions {
    pub mode: MemoryPrivacyMode,
    pub can_read_memory: bool,
    pub can_write_memory: bool,
    pub can_persist_transcript: bool,
    pub can_pin_existing: bool,
    pub can_save_new_memory: bool,
}

impl MemoryPrivacyMode {
    /// Canonicalize a stored mode string (unknown values fall back safely to `Persistent`).
    #[must_use]
    pub fn from_str_canonical(raw: &str) -> Self {
        match raw.to_lowercase().as_str() {
            MODE_TEMPORARY => Self::Temporary,
            MODE_INCOGNITO => Self::Incognito,
            _ => Self::Persistent,
        }
    }

    /// Strict parse (returns `None` on unknown values).
    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw {
            MODE_PERSISTENT => Some(Self::Persistent),
            MODE_INCOGNITO => Some(Self::Incognito),
            MODE_TEMPORARY => Some(Self::Temporary),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Persistent => MODE_PERSISTENT,
            Self::Incognito => MODE_INCOGNITO,
            Self::Temporary => MODE_TEMPORARY,
        }
    }

    /// Exact read/write/persistence/pin matrix for `persistent | incognito | temporary`.
    #[must_use]
    pub const fn permissions(self) -> PrivacyPermissions {
        match self {
            Self::Persistent => PrivacyPermissions {
                mode: self,
                can_read_memory: true,
                can_write_memory: true,
                can_persist_transcript: true,
                can_pin_existing: true,
                can_save_new_memory: true,
            },
            Self::Incognito => PrivacyPermissions {
                mode: self,
                can_read_memory: true,
                can_write_memory: false,
                can_persist_transcript: false,
                can_pin_existing: true,
                can_save_new_memory: false,
            },
            Self::Temporary => PrivacyPermissions {
                mode: self,
                can_read_memory: false,
                can_write_memory: false,
                can_persist_transcript: false,
                can_pin_existing: false,
                can_save_new_memory: false,
            },
        }
    }

    #[must_use]
    pub const fn notice(self) -> &'static str {
        match self {
            Self::Persistent => "",
            Self::Incognito => NOTICE_INCOGNITO,
            Self::Temporary => NOTICE_TEMPORARY,
        }
    }

    /// Tighten-only ratchet check: true iff `target` is strictly stricter than `self`.
    #[must_use]
    pub const fn needs_tightening_to(self, target: Self) -> bool {
        (target as u8) > (self as u8)
    }

    /// Strictest mode across a non-empty slice (fails closed if empty).
    #[must_use]
    pub fn strictest_of(modes: &[Self]) -> Option<Self> {
        modes.iter().copied().max()
    }
}

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn strip_single_modifier(text: &str, needle: &str) -> (String, bool) {
    let mut found = false;
    let mut kept: Vec<&str> = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_py_space(ch) {
            if let Some(s) = start.take() {
                if text[s..idx].eq_ignore_ascii_case(needle) {
                    found = true;
                } else {
                    kept.push(&text[s..idx]);
                }
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        if text[s..].eq_ignore_ascii_case(needle) {
            found = true;
        } else {
            kept.push(&text[s..]);
        }
    }
    if !found {
        (text.to_string(), false)
    } else {
        (kept.join(" "), true)
    }
}

/// Strip standalone `!temporary` / `!incognito` tokens (case-insensitive) from user text.
/// Preserves original whitespace untouched when no modifier token is present.
#[must_use]
pub fn strip_privacy_tokens(text: &str) -> (String, Vec<MemoryPrivacyMode>) {
    let mut cur = text.to_string();
    let mut found = Vec::new();
    for (mode, tok) in [
        (MemoryPrivacyMode::Temporary, "!temporary"),
        (MemoryPrivacyMode::Incognito, "!incognito"),
    ] {
        let (next, had) = strip_single_modifier(&cur, tok);
        cur = next;
        if had {
            found.push(mode);
        }
    }
    (cur, found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn episodic_decay_formula_and_fade_line_match_python() {
        assert!((fade_line() - 0.2625).abs() < 1e-12);
        let s = recall_score(0.8, 1.0, 0.03, 10);
        let expected = 0.8 * 1.0 * (-0.3_f64).exp();
        assert!((s - expected).abs() < 1e-12);
        // At default importance 0.5 (start=0.85) and rate 0.03, crosses on day 40
        assert_eq!(days_to_line(0.85, 0.03, 0), Some(40));
        assert_eq!(decay_band(days_to_line(0.85, 0.03, 0)), DecayBand::Strong);
        assert_eq!(decay_band(days_to_line(0.85, 0.03, 33)), DecayBand::Fading);
        assert_eq!(decay_band(days_to_line(0.85, 0.03, 40)), DecayBand::Faded);
        assert_eq!(days_to_line(0.85, 0.0, 10), None);
        assert_eq!(days_to_line(0.20, 0.03, 0), Some(0));

        let mut rates = HashMap::new();
        rates.insert("long".into(), 0.0);
        rates.insert("general".into(), 0.05);
        let tags = vec!["General".into(), "LONG".into()];
        assert_eq!(decay_rule_for_tags(0.03, &rates, &tags), (0.0, Some("LONG")));
    }

    #[test]
    fn incarnation_verified_pinned_memory_selection_and_successor_follow() {
        let pins = vec![
            MemoryPin {
                kind: "fact".into(),
                id: "f1".into(),
                incarnation: "life-1".into(),
                pinned_at: 10.0,
                said: vec![],
                by: String::new(),
            },
            MemoryPin {
                kind: "fact".into(),
                id: "f2".into(),
                incarnation: "stale-life".into(),
                pinned_at: 20.0,
                said: vec![],
                by: String::new(),
            },
            MemoryPin {
                kind: "directive".into(),
                id: "lesson.old".into(),
                incarnation: "l1".into(),
                pinned_at: 5.0,
                said: vec![],
                by: "starter-slot".into(),
            },
        ];
        let mut recs = HashMap::new();
        recs.insert(
            ("fact".into(), "f1".into()),
            PinnedRecordState {
                live: true,
                incarnation: "life-1".into(),
                text: "f1: remember this".into(),
                ..Default::default()
            },
        );
        recs.insert(
            ("fact".into(), "f2".into()),
            PinnedRecordState {
                live: true,
                incarnation: "new-life".into(), // recreated key -> treated as deleted!
                text: "f2: unrelated value".into(),
                ..Default::default()
            },
        );
        recs.insert(
            ("directive".into(), "lesson.old".into()),
            PinnedRecordState {
                live: false,
                incarnation: "l1".into(),
                successor: "lesson.new".into(),
                ..Default::default()
            },
        );
        recs.insert(
            ("directive".into(), "lesson.new".into()),
            PinnedRecordState {
                live: true,
                incarnation: "l2".into(),
                text: "always verify".into(),
                ..Default::default()
            },
        );

        let kinds = HashSet::from(["fact", "directive", "episode"]);
        let settled = settle_and_select_pins(&pins, &recs, 100.0, &kinds, PINNED_HARD_CHARS);
        assert_eq!(settled.entries.len(), 2);
        assert_eq!(settled.entries[0].0.id, "f1");
        assert_eq!(settled.entries[1].0.id, "lesson.new");
        assert_eq!(settled.entries[1].0.by, "starter-slot");
        assert!(settled.said.iter().any(|(r, p)| r == SAID_DELETED && p.id == "f2"));
        assert!(
            settled
                .said
                .iter()
                .any(|(r, p)| r == SAID_REPLACED && p.id == "lesson.new")
        );
        assert!(settled.rendered.contains(PINNED_MEMORY_PREFIX));
        assert!(settled.rendered.contains(", from your starter"));
    }

    #[test]
    fn privacy_mode_matrix_and_token_stripping() {
        let p = MemoryPrivacyMode::Persistent.permissions();
        assert!(p.can_read_memory && p.can_write_memory && p.can_persist_transcript && p.can_pin_existing);
        let inc = MemoryPrivacyMode::Incognito.permissions();
        assert!(inc.can_read_memory && !inc.can_write_memory && !inc.can_persist_transcript && inc.can_pin_existing);
        let tmp = MemoryPrivacyMode::Temporary.permissions();
        assert!(!tmp.can_read_memory && !tmp.can_write_memory && !tmp.can_persist_transcript && !tmp.can_pin_existing);

        assert!(MemoryPrivacyMode::Persistent.needs_tightening_to(MemoryPrivacyMode::Incognito));
        assert!(MemoryPrivacyMode::Incognito.needs_tightening_to(MemoryPrivacyMode::Temporary));
        assert!(!MemoryPrivacyMode::Temporary.needs_tightening_to(MemoryPrivacyMode::Incognito));

        assert_eq!(
            strip_privacy_tokens("hello !INCOGNITO   world"),
            ("hello world".into(), vec![MemoryPrivacyMode::Incognito])
        );
        assert_eq!(
            strip_privacy_tokens("path/!temporary/file   keep"),
            ("path/!temporary/file   keep".into(), vec![])
        );
    }
}
