//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! DeepSeek Harness core modules:
//! - [`title_normalize`]: Session title UTF-8 truncation, ANSI/control stripping & fallback (`211/211`, 100% cov)
//! - [`stream_protocol`]: Remote stream client/server message parsing & event rejection projection (`124/124`)
//! - [`sandbox_diagnostics`]: Runner spawn failure detection & signature matching (`151/151`)
//! - [`path_boundary`]: Canonical path boundary containment checks (`64/64`)

#![forbid(unsafe_code)]

pub mod js;
pub mod path_boundary;
pub mod sandbox_diagnostics;
pub mod stream_protocol;
pub mod title_normalize;
pub mod utf16;
