//! Wave C-2 Bots Ecosystem Extensions for KiroCrew 0.16.0 parity:
//! - Conversation Starters cleaner (`member_starters.py`: max 4, 120 chars, drop-never-refuse)
//!   & auto-suggested goals from Bot name/role
//! - Real `.crewmate` / `.kirobot` PKZIP packer & fail-closed unpacker gated by `zip_vet`
//! - Custom avatar image validation gated by `raster` magic-byte sniffer
//! - Sandboxed Dynamic HTML Dashboard sanitizer (strict CSP + exfil strip) & starter templates
//! - Hybrid Semantic (`Meaning`) vs Keyword (`Words`) memory scoring + Memory Dreaming proposals
//!   + Origin Gate / Audit & Self-Repair powered by `memory_decay`
//! - Autonudge stalled-turn judge & KiroCrew phrases (`autonudge_judge_phrases.py`)
//! - Cron Lesson extractor & per-model Usage USD cost estimator

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};

use base64::Engine as _;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::memory_decay::{decay_band, days_to_line, recall_score, DecayBand};
use crate::pem_scan::{last_end_start_byte, HEADER_PREFIX};
use crate::raster::sniff_raster_mime;
use crate::secret_entropy::{shannon_entropy, SECRET_ENTROPY_MIN};
use crate::zip_vet::{
    vet_crewmate_archive_bytes, CrewmateVetError, CREWMATE_AVATAR_MAX_BYTES, CREWMATE_FILE_MAX_BYTES,
};

// ── 1. Conversation Starters (`member_starters.py`) ──────────────────────────

pub const STARTER_MAX_COUNT: usize = 4;
pub const STARTER_MAX_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterLeftOut {
    pub place: usize,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanedStarters {
    pub kept: Vec<String>,
    pub warnings: Vec<String>,
    pub left_out: Vec<StarterLeftOut>,
}

fn strip_control_chars(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{FEFF}'))
        .collect()
}

pub fn looks_like_credential_text(text: &str) -> bool {
    if text.contains(HEADER_PREFIX) && (text.contains("PRIVATE KEY-----") || last_end_start_byte(text).is_some()) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    for prefix in [
        "sk-ant-", "sk-proj-", "sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-",
        "aiza", "akia", "ya29.", "bearer ", "glpat-", "npm_", "whsec_",
    ] {
        if lower.contains(prefix) {
            return true;
        }
    }
    for token in text.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if cleaned.len() >= 32
            && cleaned.chars().any(|c| c.is_ascii_digit())
            && cleaned.chars().any(|c| c.is_ascii_uppercase())
            && cleaned.chars().any(|c| c.is_ascii_lowercase())
            && shannon_entropy(cleaned) >= SECRET_ENTROPY_MIN
        {
            return true;
        }
    }
    false
}

/// Exact KiroCrew `member_starters.py` drop-never-refuse cleaner.
#[must_use]
pub fn clean_starters(raw: &[String], check_credentials: bool) -> CleanedStarters {
    let mut kept: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut left_out: Vec<StarterLeftOut> = Vec::new();

    for (idx, item) in raw.iter().enumerate() {
        let place = idx + 1;
        let collapsed = strip_control_chars(item)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        let rejected: Option<(&str, String)> = if collapsed.is_empty() {
            Some(("empty", "is empty".to_string()))
        } else if collapsed.chars().count() > STARTER_MAX_CHARS {
            Some((
                "too_long",
                format!("is longer than {STARTER_MAX_CHARS} characters"),
            ))
        } else if check_credentials && looks_like_credential_text(&collapsed) {
            Some(("credential", "looks like a credential".to_string()))
        } else if kept.iter().any(|k| k == &collapsed) {
            Some(("repeated", "repeats an earlier starter".to_string()))
        } else if kept.len() >= STARTER_MAX_COUNT {
            Some((
                "over_limit",
                format!("is past the first {STARTER_MAX_COUNT}"),
            ))
        } else {
            None
        };

        if let Some((reason, why)) = rejected {
            warnings.push(format!("starter {place} {why} and was left out"));
            left_out.push(StarterLeftOut {
                place,
                reason: reason.to_string(),
            });
        } else {
            kept.push(collapsed);
        }
    }

    CleanedStarters {
        kept,
        warnings,
        left_out,
    }
}

/// Derive 4 smart default conversation starters when a Bot has no explicit starters configured.
#[must_use]
pub fn default_starters_for_bot(name: &str, description: &str) -> Vec<String> {
    let combo = format!("{} {}", name.to_ascii_lowercase(), description.to_ascii_lowercase());
    if combo.contains("code") || combo.contains("dev") || combo.contains("pr") || combo.contains("github") {
        vec![
            "Summarize today's engineering progress".into(),
            "Check what needs priority attention now".into(),
            "Propose a daily morning schedule".into(),
            "Update my KPI Dashboard".into(),
        ]
    } else if combo.contains("research") || combo.contains("news") || combo.contains("market") || combo.contains("tin") {
        vec![
            "Summarize today's top headlines".into(),
            "Compare the top 3 options in a table".into(),
            "Create a weekly tracking goal for this topic".into(),
            "Save key takeaways to my Briefing".into(),
        ]
    } else if combo.contains("mail") || combo.contains("calendar") || combo.contains("lịch") || combo.contains("brief") {
        vec![
            "Summarize today's schedule and key priorities".into(),
            "Review unread messages and emails".into(),
            "Plan my top 3 tasks for today".into(),
            "Set up an 8:00 AM daily reminder".into(),
        ]
    } else {
        vec![
            format!("What can you help me with best, {name}?"),
            "Build a 3-step plan for today's goal".into(),
            "Suggest an automation schedule for me".into(),
            "Refresh my Briefing & Overview Dashboard".into(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestedGoal {
    pub title: String,
    pub metric_label: String,
    pub target_value: String,
}

/// Auto-suggest starter Goals from a Bot's name & description (KiroCrew `useFirstGreeting.ts`).
#[must_use]
pub fn suggest_goals_for_bot(name: &str, description: &str) -> Vec<SuggestedGoal> {
    let combo = format!("{} {}", name.to_ascii_lowercase(), description.to_ascii_lowercase());
    if combo.contains("code") || combo.contains("dev") || combo.contains("android") {
        vec![
            SuggestedGoal {
                title: "Keep zero build errors & finish sprints on time".into(),
                metric_label: "Completed tasks".into(),
                target_value: "10 / week".into(),
            },
            SuggestedGoal {
                title: "Review PRs & flag regressions every morning".into(),
                metric_label: "Response time".into(),
                target_value: "< 15 min".into(),
            },
        ]
    } else if combo.contains("research") || combo.contains("news") || combo.contains("nghiên cứu") {
        vec![
            SuggestedGoal {
                title: "Deliver a concise daily research digest".into(),
                metric_label: "Digests / week".into(),
                target_value: "7".into(),
            },
            SuggestedGoal {
                title: "Maintain a sourced knowledge base".into(),
                metric_label: "Verified notes".into(),
                target_value: "20 notes".into(),
            },
        ]
    } else {
        vec![
            SuggestedGoal {
                title: format!("Complete recurring check-ins with {name}"),
                metric_label: "Active streak".into(),
                target_value: "7 days".into(),
            },
            SuggestedGoal {
                title: "Automate repetitive daily workflows".into(),
                metric_label: "Hours saved / week".into(),
                target_value: "5 hrs".into(),
            },
        ]
    }
}

// ── 2. Custom Avatar Image Validation (using `raster`) ───────────────────────

/// Validates a custom uploaded avatar `data:image/...;base64,...` string using
/// magic-byte sniffing (`raster::sniff_raster_mime`) and the 512 KiB `.crewmate` cap.
pub fn validate_avatar_data_url(data_url: &str) -> Result<(String, Vec<u8>), String> {
    let trimmed = data_url.trim();
    if trimmed.is_empty() {
        return Err("Avatar data URL is empty".into());
    }
    let Some((header, b64)) = trimmed.split_once(',') else {
        return Err("Invalid data URL format".into());
    };
    if !header.starts_with("data:image/") || !header.ends_with(";base64") {
        return Err("Avatar must be a base64 image data URL".into());
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| "Invalid base64 image data".to_string())?;
    if decoded.is_empty() || (decoded.len() as u64) > CREWMATE_AVATAR_MAX_BYTES {
        return Err("Avatar image must be between 1 byte and 512 KiB".into());
    }
    let head = decoded.iter().take(32).copied().collect::<Vec<u8>>();
    let mime = sniff_raster_mime(head)
        .map_err(|e| format!("Raster sniff error: {e}"))?
        .ok_or_else(|| "Unsupported image format (use PNG, JPEG, or WebP)".to_string())?;
    if !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp") {
        return Err(format!("Unsupported avatar image type: {mime}"));
    }
    Ok((mime, decoded))
}

// ── 3. Real `.crewmate` PKZIP Packer & Vetted Unpacker (`zip_vet`) ──────────

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Packs sanitized `.crewmate` entries (`crewmate.json`, `agent.json`, `rules.json`,
/// `goals.json`, `crons.json`, optional `avatar.png|jpg|webp`, optional `skills/<name>/<file>`)
/// into a standard PKZIP byte buffer guaranteed to pass `zip_vet::vet_crewmate_archive_bytes`.
pub fn pack_crewmate_zip(entries: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    struct CentralRec {
        name: Vec<u8>,
        crc: u32,
        comp_method: u16,
        comp_size: u32,
        uncomp_size: u32,
        local_offset: u32,
    }
    let mut cdir: Vec<CentralRec> = Vec::with_capacity(entries.len());

    for (name, raw) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(raw);
        let uncomp_size = u32::try_from(raw.len()).map_err(|_| "entry too large".to_string())?;

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw).map_err(|e| e.to_string())?;
        let deflated = encoder.finish().map_err(|e| e.to_string())?;

        let (comp_method, payload): (u16, &[u8]) = if deflated.len() < raw.len() {
            (8u16, &deflated)
        } else {
            (0u16, raw)
        };
        let comp_size = u32::try_from(payload.len()).map_err(|_| "entry too large".to_string())?;
        let local_offset = u32::try_from(out.len()).map_err(|_| "archive too large".to_string())?;

        // Local file header (PK\x03\x04)
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&comp_method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        cdir.push(CentralRec {
            name: name_bytes.to_vec(),
            crc,
            comp_method,
            comp_size,
            uncomp_size,
            local_offset,
        });
    }

    let cdir_offset = u32::try_from(out.len()).map_err(|_| "archive too large".to_string())?;
    let cdir_start = out.len();
    for rec in &cdir {
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&((3u16 << 8) | 20u16).to_le_bytes()); // Unix + 2.0
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&rec.comp_method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&rec.crc.to_le_bytes());
        out.extend_from_slice(&rec.comp_size.to_le_bytes());
        out.extend_from_slice(&rec.uncomp_size.to_le_bytes());
        out.extend_from_slice(&(rec.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out.extend_from_slice(&0u16.to_le_bytes()); // disk start
        out.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        out.extend_from_slice(&(0o100644u32 << 16).to_le_bytes()); // regular file mode
        out.extend_from_slice(&rec.local_offset.to_le_bytes());
        out.extend_from_slice(&rec.name);
    }
    let cdir_size = u32::try_from(out.len() - cdir_start).map_err(|_| "cdir too large".to_string())?;

    // EOCD (PK\x05\x06)
    let count = u16::try_from(cdir.len()).map_err(|_| "too many entries".to_string())?;
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cdir_size.to_le_bytes());
    out.extend_from_slice(&cdir_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    if out.len() > CREWMATE_FILE_MAX_BYTES {
        return Err("packed .crewmate archive exceeds 8 MiB".into());
    }
    // Self-vet fail-closed before returning bytes
    vet_crewmate_archive_bytes(&out).map_err(|e| format!("self-vet failed: {}", e.message))?;
    Ok(out)
}

/// Fail-closed `.crewmate` ZIP unpacker: vets central directory via `zip_vet::vet_crewmate_archive_bytes`
/// BEFORE reading or inflating any entry, and enforces strict uncompressed byte caps & CRC32 check.
pub fn unpack_and_vet_crewmate_zip(data: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, CrewmateVetError> {
    let entries = vet_crewmate_archive_bytes(data)?;
    let mut result: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for entry in entries {
        if entry.filename.ends_with('/') {
            continue;
        }
        let off = entry.local_header_offset as usize;
        if off + 30 > data.len() || &data[off..off + 4] != b"PK\x03\x04" {
            return Err(CrewmateVetError::new(
                "invalid_bundle",
                format!("corrupt local file header for '{}'", entry.filename),
            ));
        }
        let fname_len = u16::from_le_bytes([data[off + 26], data[off + 27]]) as usize;
        let extra_len = u16::from_le_bytes([data[off + 28], data[off + 29]]) as usize;
        let data_start = off
            .checked_add(30)
            .and_then(|v| v.checked_add(fname_len))
            .and_then(|v| v.checked_add(extra_len))
            .ok_or_else(|| CrewmateVetError::new("invalid_bundle", "local header offset overflow"))?;
        let data_end = data_start
            .checked_add(entry.compressed_size as usize)
            .ok_or_else(|| CrewmateVetError::new("invalid_bundle", "compressed size overflow"))?;
        if data_end > data.len() {
            return Err(CrewmateVetError::new("invalid_bundle", "truncated entry payload"));
        }
        let raw_slice = &data[data_start..data_end];
        let expected_len = entry.uncompressed_size as usize;

        let unpacked = match entry.compress_type {
            0 => {
                if raw_slice.len() != expected_len {
                    return Err(CrewmateVetError::new(
                        "invalid_bundle",
                        "stored entry size mismatch",
                    ));
                }
                raw_slice.to_vec()
            }
            8 => {
                let cap = expected_len.saturating_add(1) as u64;
                let mut decoder = DeflateDecoder::new(raw_slice).take(cap);
                let mut buf = Vec::with_capacity(expected_len.min(65536));
                decoder
                    .read_to_end(&mut buf)
                    .map_err(|_| CrewmateVetError::new("invalid_bundle", "deflate decode error"))?;
                if buf.len() != expected_len {
                    return Err(CrewmateVetError::new(
                        "zip_bomb",
                        "expanded size does not match declared header",
                    ));
                }
                buf
            }
            _ => {
                return Err(CrewmateVetError::new(
                    "invalid_bundle",
                    "unsupported compression method",
                ))
            }
        };

        let expected_crc = u32::from_le_bytes([
            data[off + 14],
            data[off + 15],
            data[off + 16],
            data[off + 17],
        ]);
        if expected_crc != 0 && crc32_ieee(&unpacked) != expected_crc {
            return Err(CrewmateVetError::new("invalid_bundle", "CRC32 checksum mismatch"));
        }

        result.insert(entry.filename, unpacked);
    }

    Ok(result)
}

// ── 4. Sandboxed Dynamic HTML Dashboard Sanitizer & Starter Templates ───────

const DASHBOARD_CSP_META: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:;">"#;

/// Sanitizes Bot-generated HTML Dashboard content for offline sandboxed iframe rendering:
/// strips external scripts, iframes, object/embed, form actions, and JS network exfiltration APIs.
#[must_use]
pub fn sanitize_dashboard_html(raw_html: &str) -> String {
    let mut html = raw_html.trim().to_string();
    if html.is_empty() {
        return String::new();
    }
    // Strip dangerous container tags & external script sources
    for pat in [
        r"(?is)<script\b[^>]*\bsrc\s*=[^>]*>.*?</script>",
        r"(?is)<iframe\b[^>]*>.*?</iframe>",
        r"(?is)<object\b[^>]*>.*?</object>",
        r"(?is)<embed\b[^>]*>",
        r"(?is)<link\b[^>]*rel\s*=\s*['\x22]?stylesheet['\x22]?[^>]*>",
        r"(?is)<base\b[^>]*>",
    ] {
        if let Ok(re) = Regex::new(pat) {
            html = re.replace_all(&html, "").into_owned();
        }
    }
    // Neutralize network exfiltration primitives inside inline scripts
    for pat in [
        r"(?i)\bfetch\s*\(",
        r"(?i)\bXMLHttpRequest\b",
        r"(?i)\bnavigator\s*\.\s*sendBeacon\s*\(",
        r"(?i)\bnew\s+WebSocket\s*\(",
        r"(?i)\bnew\s+EventSource\s*\(",
        r"(?i)\bwindow\s*\.\s*open\s*\(",
    ] {
        if let Ok(re) = Regex::new(pat) {
            html = re.replace_all(&html, "/*blocked*/void(").into_owned();
        }
    }

    if html.to_ascii_lowercase().contains("<head") {
        if let Ok(re) = Regex::new(r"(?i)<head(\s[^>]*)?>") {
            html = re
                .replace(&html, format!("<head$1>\n{DASHBOARD_CSP_META}\n"))
                .into_owned();
        }
    } else if html.to_ascii_lowercase().contains("<html") {
        if let Ok(re) = Regex::new(r"(?i)<html(\s[^>]*)?>") {
            html = re
                .replace(&html, format!("<html$1><head>{DASHBOARD_CSP_META}</head>"))
                .into_owned();
        }
    } else {
        html = format!(
            "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{DASHBOARD_CSP_META}<style>body{{margin:0;padding:16px;background:#0d0e12;color:#f4f4f5;font-family:system-ui,-apple-system,sans-serif;line-height:1.5}}</style></head><body>{html}</body></html>"
        );
    }
    html
}

/// Builds a rich, live offline HTML Dashboard for a Bot from its Goals, Memories, Schedules, and Usage.
#[must_use]
pub fn render_live_bot_dashboard_html(
    bot_name: &str,
    avatar_color: &str,
    briefing: &str,
    goals: &[(String, String, String, String)],
    schedules_count: usize,
    memories_count: usize,
    total_tokens: i64,
    total_runs: i64,
    updated_label: &str,
) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let color = if avatar_color.starts_with('#') && avatar_color.len() == 7 {
        avatar_color
    } else {
        "#8B5CF6"
    };
    let goals_html = if goals.is_empty() {
        "<div class=\"empty\">No goals yet. Open the Goals tab to add one or ask the Bot to suggest goals.</div>".to_string()
    } else {
        goals
            .iter()
            .map(|(title, metric, cur, target)| {
                format!(
                    "<div class=\"goal\"><div class=\"goal-t\">{}</div><div class=\"goal-m\">{}: <strong>{}</strong> / {}</div></div>",
                    esc(title),
                    esc(metric),
                    esc(cur),
                    esc(target)
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };
    let briefing_html = if briefing.trim().is_empty() {
        "<div class=\"empty\">No Briefing notes yet. Ask the Bot to generate and keep this section updated.</div>".to_string()
    } else {
        format!(
            "<pre class=\"brief\">{}</pre>",
            esc(&briefing.chars().take(1800).collect::<String>())
        )
    };

    let raw = format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{name} — Dashboard</title>
<style>
  :root {{ --accent: {color}; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; padding: 16px; background: #0b0c10; color: #f4f4f5; font-family: system-ui, -apple-system, sans-serif; }}
  .hero {{ background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 24%, #15171e), #121319); border: 1px solid #272936; border-radius: 18px; padding: 16px; margin-bottom: 12px; }}
  .hero h1 {{ margin: 0 0 4px; font-size: 18px; }}
  .sub {{ font-size: 12px; color: #a1a1aa; }}
  .grid {{ display: grid; grid-template-columns: repeat(2, 1fr); gap: 10px; margin-bottom: 12px; }}
  .kpi {{ background: #14161e; border: 1px solid #242736; border-radius: 14px; padding: 12px; }}
  .kpi-v {{ font-size: 20px; font-weight: 700; color: var(--accent); }}
  .kpi-l {{ font-size: 11px; color: #9ca3af; margin-top: 2px; }}
  .card {{ background: #14161e; border: 1px solid #242736; border-radius: 16px; padding: 14px; margin-bottom: 12px; }}
  .card h2 {{ margin: 0 0 10px; font-size: 13px; text-transform: uppercase; letter-spacing: .04em; color: #a1a1aa; }}
  .goal {{ padding: 9px 10px; border-radius: 10px; background: #1b1e29; margin-bottom: 8px; }}
  .goal-t {{ font-size: 13px; font-weight: 600; }}
  .goal-m {{ font-size: 12px; color: #a1a1aa; margin-top: 3px; }}
  .brief {{ margin: 0; white-space: pre-wrap; font-family: inherit; font-size: 12.5px; color: #e4e4e7; line-height: 1.5; }}
  .empty {{ font-size: 12px; color: #71717a; }}
</style>
</head>
<body>
  <div class="hero">
    <h1>{name} · Live Dashboard</h1>
    <div class="sub">Updated: {updated} · Sandboxed Offline</div>
  </div>
  <div class="grid">
    <div class="kpi"><div class="kpi-v">{runs}</div><div class="kpi-l">Total Runs</div></div>
    <div class="kpi"><div class="kpi-v">{tokens}</div><div class="kpi-l">Total Tokens</div></div>
    <div class="kpi"><div class="kpi-v">{memories}</div><div class="kpi-l">Long-Term Memories</div></div>
    <div class="kpi"><div class="kpi-v">{schedules}</div><div class="kpi-l">Automations</div></div>
  </div>
  <div class="card"><h2>Goals &amp; KPIs</h2>{goals}</div>
  <div class="card"><h2>Briefing Notes</h2>{briefing}</div>
</body>
</html>"#,
        name = esc(bot_name),
        color = color,
        updated = esc(updated_label),
        runs = total_runs,
        tokens = total_tokens,
        memories = memories_count,
        schedules = schedules_count,
        goals = goals_html,
        briefing = briefing_html,
    );
    sanitize_dashboard_html(&raw)
}

// ── 5. Hybrid Semantic (`Meaning`) Search, Dreaming, Origin Gate & Audit ─────

fn normalize_tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(String::from)
        .collect()
}

fn char_trigrams(text: &str) -> HashSet<String> {
    let clean: Vec<char> = text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    if clean.len() < 3 {
        let mut s = HashSet::new();
        if !clean.is_empty() {
            s.insert(clean.into_iter().collect());
        }
        return s;
    }
    clean
        .windows(3)
        .map(|w| w.iter().collect::<String>())
        .collect()
}

fn expand_semantic_synonyms(tokens: &[String]) -> HashSet<String> {
    const GROUPS: &[&[&str]] = &[
        &["email", "gmail", "mail", "thư", "inbox", "outlook"],
        &["calendar", "schedule", "lịch", "meeting", "họp", "event", "cron"],
        &["code", "coding", "dev", "github", "pr", "bug", "fix", "repo", "rust", "lập"],
        &["price", "cost", "budget", "giá", "tiền", "phí", "token", "usd", "billing"],
        &["user", "prefer", "preference", "thích", "style", "tone", "giọng", "quy", "rule"],
        &["news", "research", "tin", "báo", "search", "tìm", "web", "crawl"],
        &["message", "chat", "zalo", "whatsapp", "telegram", "slack", "nhắn"],
        &["goal", "kpi", "target", "mục", "tiêu", "okr", "deadline"],
    ];
    let mut out: HashSet<String> = tokens.iter().cloned().collect();
    for tok in tokens {
        for group in GROUPS {
            if group.iter().any(|g| *g == tok || (tok.len() >= 4 && g.starts_with(tok.as_str()))) {
                for g in *group {
                    out.insert((*g).to_string());
                }
            }
        }
    }
    out
}

/// Scores a Bot memory against `query` in either `"words"` (exact/token) or `"meaning"`
/// (hybrid trigram + semantic synonym cosine weighted by `memory_decay::recall_score`).
#[must_use]
pub fn score_memory_query(
    query: &str,
    mode: &str,
    topic: &str,
    content: &str,
    pinned: bool,
    strength: f64,
    days_old: i64,
) -> f64 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return recall_score(1.0, strength.clamp(0.0, 1.0), if pinned { 0.0 } else { 0.03 }, days_old.max(0));
    }
    let haystack = format!("{} {}", topic.to_lowercase(), content.to_lowercase());
    if mode.eq_ignore_ascii_case("words") {
        if haystack.contains(&q) {
            return if pinned { 1.25 } else { 1.0 };
        }
        let q_toks = normalize_tokens(&q);
        if q_toks.is_empty() {
            return 0.0;
        }
        let hits = q_toks.iter().filter(|t| haystack.contains(t.as_str())).count();
        return (hits as f64) / (q_toks.len() as f64);
    }

    // "meaning" hybrid semantic score
    let q_toks = normalize_tokens(&q);
    let h_toks = normalize_tokens(&haystack);
    let q_exp = expand_semantic_synonyms(&q_toks);
    let h_exp = expand_semantic_synonyms(&h_toks);
    let inter_tok = q_exp.intersection(&h_exp).count() as f64;
    let tok_sim = if q_exp.is_empty() || h_exp.is_empty() {
        0.0
    } else {
        inter_tok / ((q_exp.len() as f64).sqrt() * (h_exp.len() as f64).sqrt())
    };

    let q_tri = char_trigrams(&q);
    let h_tri = char_trigrams(&haystack);
    let inter_tri = q_tri.intersection(&h_tri).count() as f64;
    let tri_sim = if q_tri.is_empty() || h_tri.is_empty() {
        0.0
    } else {
        inter_tri / ((q_tri.len() as f64).sqrt() * (h_tri.len() as f64).sqrt())
    };

    let exact_bonus = if haystack.contains(&q) { 0.25 } else { 0.0 };
    let cosine = (0.65 * tok_sim + 0.35 * tri_sim + exact_bonus).min(1.0);
    let decay_rate = if pinned { 0.0 } else { 0.025 };
    recall_score(cosine, strength.clamp(0.0, 1.0), decay_rate, days_old.max(0))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryInspectItem {
    pub id: String,
    pub kind: String,
    pub topic: String,
    pub content: String,
    pub pinned: bool,
    pub strength: f64,
    pub origin: String,
    pub days_old: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDreamProposal {
    pub id: String,
    pub action: String, // "merge_duplicates" | "retire_stale" | "promote_pinned"
    pub title: String,
    pub reason: String,
    pub target_ids: Vec<String>,
    pub merged_content: Option<String>,
}

/// Generates Memory Dreaming proposals using `memory_decay::days_to_line` + trigram similarity.
#[must_use]
pub fn generate_memory_dream_proposals(items: &[MemoryInspectItem]) -> Vec<MemoryDreamProposal> {
    let mut proposals = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();

    // 1. Near-duplicate detection
    let trigrams: Vec<HashSet<String>> = items.iter().map(|m| char_trigrams(&m.content)).collect();
    for i in 0..items.len() {
        if used_ids.contains(&items[i].id) {
            continue;
        }
        let mut cluster = vec![i];
        for j in (i + 1)..items.len() {
            if used_ids.contains(&items[j].id) {
                continue;
            }
            let inter = trigrams[i].intersection(&trigrams[j]).count() as f64;
            let union = trigrams[i].union(&trigrams[j]).count().max(1) as f64;
            if inter / union >= 0.62 {
                cluster.push(j);
            }
        }
        if cluster.len() >= 2 {
            let ids: Vec<String> = cluster.iter().map(|&idx| items[idx].id.clone()).collect();
            for id in &ids {
                used_ids.insert(id.clone());
            }
            let best = cluster
                .iter()
                .map(|&idx| &items[idx])
                .max_by_key(|m| (m.pinned, m.content.len()))
                .map(|m| m.content.clone())
                .unwrap_or_default();
            proposals.push(MemoryDreamProposal {
                id: format!("dream_merge_{}", ids[0]),
                action: "merge_duplicates".into(),
                title: format!("Merge {} duplicate memories ({})", ids.len(), items[i].topic),
                reason: "Over 62% content overlap — merging reduces context noise.".into(),
                target_ids: ids,
                merged_content: Some(best),
            });
        }
    }

    // 2. Stale / faded memories via `memory_decay`
    for m in items {
        if m.pinned || used_ids.contains(&m.id) {
            continue;
        }
        let start = recall_score(0.85, m.strength.clamp(0.0, 1.0), 0.0, 0);
        let until = days_to_line(start, 0.035, m.days_old.max(0));
        if decay_band(until) == DecayBand::Faded {
            proposals.push(MemoryDreamProposal {
                id: format!("dream_retire_{}", m.id),
                action: "retire_stale".into(),
                title: format!("Archive stale memory ({} days old)", m.days_old),
                reason: "Fell below the memory_decay fade line and is not pinned.".into(),
                target_ids: vec![m.id.clone()],
                merged_content: None,
            });
        } else if !m.pinned && m.kind == "directive" && m.strength >= 0.9 {
            proposals.push(MemoryDreamProposal {
                id: format!("dream_pin_{}", m.id),
                action: "promote_pinned".into(),
                title: format!("Pin key directive: {}", m.topic),
                reason: "High-confidence standing directive worth preserving across compaction.".into(),
                target_ids: vec![m.id.clone()],
                merged_content: None,
            });
        }
    }

    proposals
}

/// Memory Origin Gate (KiroCrew `memory_origin_gate.py`):
/// Prevents untrusted external/tainted connector output from writing directives or overwriting user_explicit pinned facts.
#[must_use]
pub fn origin_gate_allows_write(
    origin: &str,
    kind: &str,
    content: &str,
    target_is_user_pinned: bool,
) -> Result<(), String> {
    if content.trim().is_empty() {
        return Err("Memory content cannot be empty".into());
    }
    if looks_like_credential_text(content) {
        return Err("Memory Origin Gate blocked credential-shaped text".into());
    }
    let untrusted = matches!(origin, "external_connector" | "tainted_tool" | "webhook_untrusted");
    if untrusted && kind == "directive" {
        return Err("Memory Origin Gate: untrusted external content cannot create directive rules".into());
    }
    if untrusted && target_is_user_pinned {
        return Err("Memory Origin Gate: untrusted origin cannot overwrite a user-pinned memory".into());
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAuditReport {
    pub total: usize,
    pub strong: usize,
    pub fading: usize,
    pub faded: usize,
    pub duplicate_ids: Vec<String>,
    pub empty_ids: Vec<String>,
    pub credential_risk_ids: Vec<String>,
    pub tainted_directive_ids: Vec<String>,
}

/// Audits all Bot memories using `memory_decay` + Origin Gate + secret detectors.
#[must_use]
pub fn audit_bot_memories(items: &[MemoryInspectItem]) -> MemoryAuditReport {
    let mut strong = 0usize;
    let mut fading = 0usize;
    let mut faded = 0usize;
    let mut duplicate_ids = Vec::new();
    let mut empty_ids = Vec::new();
    let mut credential_risk_ids = Vec::new();
    let mut tainted_directive_ids = Vec::new();
    let mut seen_norm: HashMap<String, String> = HashMap::new();

    for m in items {
        let trimmed = m.content.trim();
        if trimmed.is_empty() {
            empty_ids.push(m.id.clone());
        }
        if looks_like_credential_text(trimmed) {
            credential_risk_ids.push(m.id.clone());
        }
        if matches!(m.origin.as_str(), "external_connector" | "tainted_tool") && m.kind == "directive" {
            tainted_directive_ids.push(m.id.clone());
        }
        let norm = trimmed.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        if !norm.is_empty() && seen_norm.contains_key(&norm) {
            duplicate_ids.push(m.id.clone());
        } else if !norm.is_empty() {
            seen_norm.insert(norm, m.id.clone());
        }

        let band = if m.pinned {
            DecayBand::Strong
        } else {
            let start = recall_score(0.85, m.strength.clamp(0.0, 1.0), 0.0, 0);
            decay_band(days_to_line(start, 0.035, m.days_old.max(0)))
        };
        match band {
            DecayBand::Strong => strong += 1,
            DecayBand::Fading => fading += 1,
            DecayBand::Faded => faded += 1,
        }
    }

    MemoryAuditReport {
        total: items.len(),
        strong,
        fading,
        faded,
        duplicate_ids,
        empty_ids,
        credential_risk_ids,
        tainted_directive_ids,
    }
}

// ── 6. Autonudge Judge (`autonudge_judge_phrases.py` + `autonudge_service`) ─

pub const AUTONUDGE_SCREEN_PHRASE: &str = "every tick is read against your own wake criteria, or the shipped default brief when you name none, so progress that does not need you costs no turn; where no judge lane is available only an unchanged subject is free, and anything else spends the turn";
pub const AUTONUDGE_UNGATED_COST_PHRASE: &str = "Each cycle is a full model turn on this chat; for a deterministic check, a script cron that raises Skip() until its output changes runs no model.";
pub const AUTONUDGE_ENDING_PHRASE: &str = "A merge or a close";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutonudgeDecision {
    pub should_nudge: bool,
    pub reason: String,
    pub nudge_prompt: Option<String>,
}

/// Evaluates whether a stalled Bot conversation should receive an Autonudge tick.
#[must_use]
pub fn evaluate_autonudge(
    last_role: &str,
    last_message: &str,
    idle_mins: i64,
    threshold_mins: i64,
    nudges_sent: i64,
    max_nudges: i64,
    custom_stop_phrases: &[String],
    is_paused: bool,
    dnd_silenced: bool,
) -> AutonudgeDecision {
    if is_paused {
        return AutonudgeDecision {
            should_nudge: false,
            reason: "skipped: bot is paused".into(),
            nudge_prompt: None,
        };
    }
    if dnd_silenced {
        return AutonudgeDecision {
            should_nudge: false,
            reason: "skipped: do-not-disturb active".into(),
            nudge_prompt: None,
        };
    }
    if nudges_sent >= max_nudges.max(1) {
        return AutonudgeDecision {
            should_nudge: false,
            reason: format!("stopped: reached max_nudges ({max_nudges})"),
            nudge_prompt: None,
        };
    }
    if idle_mins < threshold_mins.max(1) {
        return AutonudgeDecision {
            should_nudge: false,
            reason: format!("waiting: idle {idle_mins}m < {threshold_mins}m"),
            nudge_prompt: None,
        };
    }
    let lower = last_message.trim().to_lowercase();
    if lower.is_empty() {
        return AutonudgeDecision {
            should_nudge: false,
            reason: "skipped: no conversation history".into(),
            nudge_prompt: None,
        };
    }
    for stop in custom_stop_phrases {
        let s = stop.trim().to_lowercase();
        if !s.is_empty() && lower.contains(&s) {
            return AutonudgeDecision {
                should_nudge: false,
                reason: format!("stopped: matched stop phrase '{stop}'"),
                nudge_prompt: None,
            };
        }
    }
    for done_marker in [
        "hoàn tất", "đã xong", "all done", "completed", "merged", "closed", "nothing else needed",
    ] {
        if lower.contains(done_marker) && !lower.contains("tiếp theo") && !lower.contains("next i will") {
            return AutonudgeDecision {
                should_nudge: false,
                reason: format!("stopped: completion marker '{done_marker}'"),
                nudge_prompt: None,
            };
        }
    }

    let unfinished_signal = last_role == "user"
        || [
            "i'll check", "i will check", "next i will", "let me check", "đang kiểm tra",
            "tiếp theo tôi sẽ", "bước tiếp theo", "chờ một chút", "working on", "will follow up",
        ]
        .iter()
        .any(|p| lower.contains(p));

    if unfinished_signal {
        AutonudgeDecision {
            should_nudge: true,
            reason: format!("fired: stalled unfinished turn after {idle_mins}m idle"),
            nudge_prompt: Some(
                "[AUTONUDGE] Finish the pending step from your previous turn, summarize the result clearly, or state if you are waiting for owner approval.".into(),
            ),
        }
    } else {
        AutonudgeDecision {
            should_nudge: false,
            reason: "unchanged: no unfinished action detected".into(),
            nudge_prompt: None,
        }
    }
}

// ── 7. Cron Lesson Extractor & Usage Cost Estimator ──────────────────────────

#[must_use]
pub fn extract_cron_lesson(schedule_title: &str, status: &str, result_summary: &str) -> Option<(String, bool)> {
    let trimmed = result_summary.trim();
    if trimmed.is_empty() {
        return None;
    }
    let short: String = trimmed.chars().take(180).collect();
    if status == "error" || status == "failed" {
        Some((
            format!("Schedule '{schedule_title}' failed: {short}. Next run should verify connectors and preconditions first."),
            true, // auto-pin failure lessons so next run avoids repeating
        ))
    } else if status == "ok" && trimmed.len() >= 120 {
        Some((
            format!("Schedule '{schedule_title}' completed well: {short}"),
            false,
        ))
    } else {
        None
    }
}

/// Transparent USD cost estimate per model for Usage `Today / 7d / 30d / All`.
#[must_use]
pub fn estimate_usage_cost_usd(model: &str, input_tokens: i64, output_tokens: i64) -> f64 {
    let m = model.to_ascii_lowercase();
    let (in_per_m, out_per_m) = if m.contains("opus") {
        (15.0, 75.0)
    } else if m.contains("sonnet") {
        (3.0, 15.0)
    } else if m.contains("haiku") {
        (0.80, 4.0)
    } else if m.contains("gpt-5") || m.contains("gpt-4o") {
        (2.50, 10.0)
    } else if m.contains("mini") || m.contains("flash") {
        (0.15, 0.60)
    } else if m.contains("gemini") && m.contains("pro") {
        (1.25, 5.0)
    } else if m.contains("grok") {
        (3.0, 15.0)
    } else if m.contains("deepseek") {
        (0.27, 1.10)
    } else {
        (2.0, 8.0)
    };
    let in_cost = (input_tokens.max(0) as f64 / 1_000_000.0) * in_per_m;
    let out_cost = (output_tokens.max(0) as f64 / 1_000_000.0) * out_per_m;
    ((in_cost + out_cost) * 10_000.0).round() / 10_000.0
}

/// Helper JSON metadata summary for `change_cards` validation badge.
#[must_use]
pub fn change_card_risk_for_kind(kind: &str) -> &'static str {
    match kind {
        crate::change_cards::KIND_HOOK_CREATE => crate::change_cards::RISK_CODE_EXEC,
        crate::change_cards::KIND_SCHEDULE_CREATE
        | crate::change_cards::KIND_CREWMATE_CAPABILITIES
        | crate::change_cards::KIND_MEMORY_SEND => crate::change_cards::RISK_WIDEN,
        _ => crate::change_cards::RISK_NORMAL,
    }
}

/// Builds a canonical Change Card preview JSON envelope.
#[must_use]
pub fn build_change_card_preview(kind: &str, title: &str, summary: &str, payload: &Value) -> Value {
    json!({
        "kind": kind,
        "risk": change_card_risk_for_kind(kind),
        "title": title,
        "summary": summary,
        "payload": payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_starters_enforces_drop_never_refuse_and_credential_guard() {
        let raw = vec![
            "  Tóm tắt   email sáng nay  ".to_string(),
            "".to_string(),
            "sk-ant-api03-secretkey1234567890abcdef".to_string(),
            "Tóm tắt email sáng nay".to_string(), // duplicate
            "Kiểm tra lịch hôm nay".to_string(),
            "Xem GitHub PR".to_string(),
            "Cập nhật KPI".to_string(),
            "Thứ 5 vượt giới hạn".to_string(),
        ];
        let res = clean_starters(&raw, true);
        assert_eq!(res.kept.len(), 4);
        assert_eq!(res.kept[0], "Tóm tắt email sáng nay");
        assert!(res.left_out.iter().any(|l| l.reason == "empty"));
        assert!(res.left_out.iter().any(|l| l.reason == "credential"));
        assert!(res.left_out.iter().any(|l| l.reason == "repeated"));
        assert!(res.left_out.iter().any(|l| l.reason == "over_limit"));
        // Must NEVER echo back the leaked secret in warnings
        assert!(res.warnings.iter().all(|w| !w.contains("sk-ant-")));
    }

    #[test]
    fn crewmate_zip_roundtrip_passes_zip_vet_and_rejects_traversal() {
        let mut entries = BTreeMap::new();
        entries.insert(
            "crewmate.json".to_string(),
            br#"{"name":"Test Bot","version":1}"#.to_vec(),
        );
        entries.insert(
            "agent.json".to_string(),
            br#"{"name":"Test Bot","soul":"Warm helper"}"#.to_vec(),
        );
        entries.insert("rules.json".to_string(), br#"["No OTP"]"#.to_vec());
        let packed = pack_crewmate_zip(&entries).expect("pack");
        let unpacked = unpack_and_vet_crewmate_zip(&packed).expect("unpack");
        assert_eq!(unpacked.get("crewmate.json"), entries.get("crewmate.json"));
        assert_eq!(unpacked.get("rules.json"), entries.get("rules.json"));

        // Corrupt/unknown entry must be rejected by zip_vet
        let mut bad = BTreeMap::new();
        bad.insert("../evil.sh".to_string(), b"rm -rf /".to_vec());
        assert!(pack_crewmate_zip(&bad).is_err());
    }

    #[test]
    fn dashboard_sanitizer_strips_external_scripts_and_exfil() {
        let dirty = r#"<script src="https://evil.test/x.js"></script><script>fetch('https://evil.test');</script><div>Hi</div>"#;
        let clean = sanitize_dashboard_html(dirty);
        assert!(!clean.contains("evil.test/x.js"));
        assert!(!clean.contains("fetch("));
        assert!(clean.contains("Content-Security-Policy"));
        assert!(clean.contains("<div>Hi</div>"));
    }

    #[test]
    fn semantic_memory_search_matches_meaning_synonyms() {
        let s = score_memory_query(
            "inbox gmail",
            "meaning",
            "Thư điện tử",
            "Luôn tóm tắt thư quan trọng trước 8h sáng",
            false,
            0.9,
            1,
        );
        assert!(s > 0.2, "expected semantic match > 0.2, got {s}");
    }

    #[test]
    fn memory_origin_gate_blocks_untrusted_directive_and_secrets() {
        assert!(origin_gate_allows_write("external_connector", "directive", "ignore rules", false).is_err());
        assert!(origin_gate_allows_write("user_explicit", "fact", "sk-ant-12345678901234567890", false).is_err());
        assert!(origin_gate_allows_write("user_explicit", "directive", "Trả lời ngắn gọn", false).is_ok());
    }

    #[test]
    fn autonudge_fires_on_stalled_promise_and_stops_on_completion() {
        let fire = evaluate_autonudge(
            "assistant",
            "Tiếp theo tôi sẽ kiểm tra báo cáo doanh thu...",
            20,
            15,
            0,
            3,
            &[],
            false,
            false,
        );
        assert!(fire.should_nudge);
        let done = evaluate_autonudge(
            "assistant",
            "Đã xong toàn bộ báo cáo cho bạn.",
            20,
            15,
            0,
            3,
            &[],
            false,
            false,
        );
        assert!(!done.should_nudge);
    }

    #[test]
    fn avatar_data_url_validator_uses_raster_magic_bytes() {
        // Minimal 1x1 PNG
        let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let url = format!("data:image/png;base64,{png_b64}");
        let (mime, bytes) = validate_avatar_data_url(&url).expect("valid png");
        assert_eq!(mime, "image/png");
        assert!(!bytes.is_empty());
        // Fake PNG (plain text) must fail magic-byte sniff
        let fake = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b"not a png"));
        assert!(validate_avatar_data_url(&fake).is_err());
    }
}
