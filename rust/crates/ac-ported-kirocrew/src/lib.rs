//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! KiroCrew on-device core, security, crew orchestration, change-card, ledger,
//! timeline, packaging, memory, and adaptive concurrency modules:
//!
//! ### Wave A Core Modules (6 gated crates, `1,080/1,080` recorded + `1,532` held-out)
//! - [`steer_ack`]: steering ack parser & stripper (`181/181` + `263` held-out)
//! - [`command_table`]: slash command matcher & help builder (`77/77` + `196` held-out)
//! - [`raster`]: magic-byte raster image MIME sniffer (`33/33` + `49` held-out)
//! - [`fold_delta`]: incremental crew-log fold diff & apply (`203/203` + `292` held-out)
//! - [`mcp_problems`]: MCP server readiness & problem diagnostics (`240/240` + `290` held-out)
//! - [`tables`]: Unicode display-width & Markdown table renderer (`346/346` + `442` held-out)
//!
//! ### Wave B Security, Crew, Ledger, Packaging & Memory Modules (10 modules, 23 gated crates, `36,709/36,709` recorded + `14,530/14,530` held-out)
//! - [`shell_security`]: shell normalizer, 118 denied-command rules + ReDoS guard, non-bypassable `rm -rf` & argv safety floors, URL/OAuth/git exfiltration detector (13 crates: `17,168/17,168` + `5,853` held-out)
//! - [`safety_override`]: expiring YOLO grants, 5-min renew grace window, task-scoped sliding grants, approval-mode clamping, and person-only exemption checks (`1,629/1,629` + `517` held-out)
//! - [`tool_call_title`]: tool-call & shell command human-readable title classifier (`2,482/2,482` + `2,045` held-out; `231/231` golden fixtures)
//! - [`change_cards`]: pure validation, preview diff, risk tier, stale-revision, and undo-plan catalog for all 28 change-card kinds (`7,672/7,672` + `2,206` held-out)
//! - [`crew_timeline`]: per-session Gantt swimlane bars (`turn`, `tool`, `waiting`), `failed`/`refused` marks, handoffs & gaps (`2,031/2,031` + `594` held-out)
//! - [`crew_pause`]: durable pause state machine (`pause`, `release`, `owe_turn`, `resume_all`, `blocks_create`, `holds_turn`) (`676/676` + `256` held-out)
//! - [`work_ledger`]: disjoint Conductor vs Worker ownership rules & append-only Session Ledger fold (`1,675/1,675` + `1,276` held-out)
//! - [`zip_vet`]: fail-closed `.zip` / `.crewmate` EOCD, central-directory, zip-bomb & path-traversal vetting (`565/565` + `364` held-out)
//! - [`memory_decay`]: episodic decay scoring & fade line, incarnation-verified pinned memory selection across compaction, and `persistent|incognito|temporary` privacy matrix (`2,379/2,379` + `873` held-out)
//! - [`adaptive_concurrency`]: AIMD parallel subagent concurrency policy & smooth weighted round-robin lane scheduler (`432/432` + `546` held-out; direct `taskq/lanes` gate `377/377` + `306` held-out)

//! ### Wave C Bots Ecosystem Modules (`rust-anything gate` PASS: `1,873/1,873` recorded + `1,228/1,228` held-out)
//! - [`bot_avatar`]: UTF-16 DiceBear PRNG seeder (`crew_avatar_seed.py`) + 13 expressive mascot shapes × 12 colors
//! - [`bot_soul`]: Bot display-name validation, stable `bot_key` derivation, 4,000-char Soul/Rules/Briefing layers & prompt composition
//! - [`bot_proactive`]: Bot pause/skip (`PAUSED_SKIP`), DND timed/manual suppression, active hours, goal check-in undo, HEARTBEAT.md parser & backoff, worker concurrency cap, memory send action id, fail-closed sanitized Bot Template Blueprint export, and deterministic Memory Graph clustering

#![forbid(unsafe_code)]

pub mod adaptive_concurrency;
pub mod bot_avatar;
pub mod bot_extensions;
pub mod bot_proactive;
pub mod bot_soul;
pub mod bot_surpass;
pub mod change_cards;
pub mod command_table;
pub mod crew_pause;
pub mod crew_timeline;
pub mod fold_delta;
pub mod js;
pub mod mcp_problems;
pub mod memory_decay;
pub mod pem_scan;
pub mod pynum;
pub mod raster;
pub mod safety_override;
pub mod secret_entropy;
pub mod security_diagnostics;
pub mod shell_security;
pub mod skills_dedupe;
pub mod steer_ack;
pub mod tables;
pub mod tool_call_title;
pub mod work_ledger;
pub mod zip_vet;
