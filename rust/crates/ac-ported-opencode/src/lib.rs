//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! OpenCode core utilities and protocol modules (7 crates, 2,116/2,116 exact cases),
//! plus pure-Rust safe utility modules (`native_path`, `text_boundary`).

#![forbid(unsafe_code)]

pub mod artifact;
pub mod context_usage;
pub mod encode;
pub mod js;
pub mod native_path;
pub mod patch;
pub mod path;
pub mod permission_policy;
pub mod pty_protocol;
pub mod session_mention;
pub mod session_title_fallback;
pub mod text_boundary;
pub mod utf16;
