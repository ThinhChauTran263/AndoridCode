//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! DeepSeek Harness core modules (8 gated crates, 5,278/5,278 exact cases):
//! - [`title_normalize`]: Session title UTF-8 truncation, ANSI/control stripping & fallback (`211/211`, 100% cov)
//! - [`stream_protocol`]: Remote stream client/server message parsing & event rejection projection (`124/124`)
//! - [`sandbox_diagnostics`]: Runner spawn failure detection & signature matching (`151/151`)
//! - [`path_boundary`]: Canonical path boundary containment checks (`64/64`)
//! - [`code_language`]: File extension & special filename code-language detector (`768/768`, 100% cov)
//! - [`partial_json`]: Lazy streaming UTF-16 partial JSON scanner for tool-call arguments (`1,560/1,560`, 99% cov)
//! - [`sandbox_policy`]: Sandbox policy resolution, escalation choreography & 8-locale prompts (`1,756/1,756`, 100% cov)
//! - [`escalation`]: Sandbox denial & escalation prompt markers (`644/644`)

#![forbid(unsafe_code)]

pub mod code_language;
pub mod escalation;
pub mod hook_matcher;
pub mod js;
pub mod output_retention;
pub mod partial_json;
pub mod path_boundary;
pub mod repeat_guard;
pub mod sandbox_diagnostics;
pub mod sandbox_policy;
pub mod stream_protocol;
pub mod title_normalize;
pub mod utf16;
