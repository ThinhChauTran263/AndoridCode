//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! KiroCrew on-device core modules (6 crates, 1,080/1,080 recorded + 1,532 held-out):
//! - [`steer_ack`]: steering ack parser & stripper (`181/181` + `263` held-out)
//! - [`command_table`]: slash command matcher & help builder (`77/77` + `196` held-out)
//! - [`raster`]: magic-byte raster image MIME sniffer (`33/33` + `49` held-out)
//! - [`fold_delta`]: incremental crew-log fold diff & apply (`203/203` + `292` held-out)
//! - [`mcp_problems`]: MCP server readiness & problem diagnostics (`240/240` + `290` held-out)
//! - [`tables`]: Unicode display-width & Markdown table renderer (`346/346` + `442` held-out)

#![forbid(unsafe_code)]

pub mod command_table;
pub mod fold_delta;
pub mod js;
pub mod mcp_problems;
pub mod pem_scan;
pub mod pynum;
pub mod raster;
pub mod secret_entropy;
pub mod security_diagnostics;
pub mod skills_dedupe;
pub mod steer_ack;
pub mod tables;
