//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! DeepSeek Harness core, Wave B, and Wave C/D modules (23 gated modules + 3 policy engines):
//! - [`title_normalize`]: Session title UTF-8 truncation, ANSI/control stripping & fallback (`211/211`, 100% cov)
//! - [`stream_protocol`]: Remote stream client/server message parsing & event rejection projection (`124/124`)
//! - [`sandbox_diagnostics`]: Runner spawn failure detection & signature matching (`151/151`)
//! - [`path_boundary`]: Canonical path boundary containment checks (`64/64`)
//! - [`code_language`]: File extension & special filename code-language detector (`768/768`, 100% cov)
//! - [`partial_json`]: Lazy streaming UTF-16 partial JSON scanner for tool-call arguments (`1,560/1,560`, 99% cov)
//! - [`sandbox_policy`]: Sandbox policy resolution, escalation choreography & 8-locale prompts (`1,756/1,756`, 100% cov)
//! - [`escalation`]: Sandbox denial & escalation prompt markers (`644/644`)
//! - [`blast_radius`]: Destructive command classifier & dry-run output report parser (`1,051/1,051`, 100% cov)
//! - [`replay_theater`]: Line diff & step navigation state machine (`907/907`, 100% cov)
//! - [`token_weather`]: Forecast bands, 8-level sparkline, short formatter & trend delta (`913/913`, 100% cov)
//! - [`fs_observation`]: 3-state read-before-edit & stale-version optimistic concurrency guard (`840/840`, 100% cov)
//! - [`image_offload`]: Compaction image offload projection & oldest target selector (`650/650`, 100% cov)
//! - [`auto_resume`]: Crash interruption classifier & 60s crash-loop guard (`1,557/1,557`, 100% cov)
//! - [`read_aloud`]: Markdown-to-speech reducer & CJK/Latin sentence chunker (`725/725`, 100% cov)
//! - [`action_cards`]: Fenced `action-card` extractor & decision projection reducer (`872/872`, 100% cov)
//! - [`agent_team`]: Task DAG cycle/missing-dep validator, CAS revision board & write-scope overlap warnings (`2,356/2,356`, 100% cov)
//! - [`timeline_tree`]: Recursive weighted progress tree, subtask shares, P0 priority & 15m/1h/4h rollup periods (`2,496/2,496`, 100% cov)
//! - [`recurrence`]: 5-field Cron, RFC 5545 RRULE, IANA TZ/DST & instant/duration arithmetic (`3,871/3,871`, 97.5% cov)
//! - [`auto_review`]: Risk/allow verdict matrix & anti-injection review transcript projector (`2,490/2,490`, 100% cov)
//! - [`hook_codec`]: Exit-0 JSON stdout / exit-2 block stderr decoder & `deny > ask > allow` merge (`608/608`, 100% cov)
//! - [`session_stats`]: Parallel `toolSpanUnion`, TTFT, tok/s, cache-hit % & stats formatters (`5,327/5,327`, 100% cov)
//! - [`chat_import`]: Conversation export branch selection, message conversion & `CONTENT_FILTER` stripping (`836/836`, PASS)

#![forbid(unsafe_code)]

pub mod action_cards;
pub mod agent_team;
pub mod auto_resume;
pub mod auto_review;
pub mod blast_radius;
pub mod chat_import;
pub mod code_language;
pub mod escalation;
pub mod fs_observation;
pub mod hook_codec;
pub mod hook_matcher;
pub mod image_offload;
pub mod js;
pub mod output_retention;
pub mod partial_json;
pub mod path_boundary;
pub mod read_aloud;
pub mod recurrence;
pub mod repeat_guard;
pub mod replay_theater;
pub mod sandbox_diagnostics;
pub mod sandbox_policy;
pub mod session_stats;
pub mod stream_protocol;
pub mod timeline_tree;
pub mod title_normalize;
pub mod token_weather;
pub mod utf16;
