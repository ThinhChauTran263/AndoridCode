#![forbid(unsafe_code)]
//! Office document anchor parsing/formatting (`ac_ported_zcode::gated::office_anchor`)
//! and pure-Rust on-device document open/search helpers for `.docx`, `.xlsx`, `.pptx`,
//! `.pdf`, and structured text documents.

use std::path::Path;

use ac_ported_kirocrew::zip_vet::{
    parse_central_directory, vet_zip_inventory_bytes, DEFAULT_MAX_CDIR_ENTRY_BYTES,
    WORKBOOK_MAX_MEMBERS,
};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Parses an office document anchor (`path.docx#p:14`, `book.xlsx#Sheet1!A1:D10`,
/// `deck.pptx#s:2`, `report.pdf#page:3`) via `ac_ported_zcode::gated::office_anchor::parse_anchor`.
pub fn parse_office_anchor(anchor: &str) -> Result<Value, String> {
    ac_ported_zcode::gated::office_anchor::parse_anchor(anchor.to_string())
}

/// Formats an office document path and optional canonical locator into `<path>#<at>` via
/// `ac_ported_zcode::gated::office_anchor::format_anchor`.
pub fn format_office_anchor(path: &str, at: Option<&str>) -> Result<String, String> {
    ac_ported_zcode::gated::office_anchor::format_anchor(path.to_string(), at.map(str::to_string))
}

/// Splits an anchor into `{ path, at }` without locator parsing.
pub fn split_office_anchor(anchor: &str) -> Result<Value, String> {
    ac_ported_zcode::gated::office_anchor::split_anchor(anchor.to_string())
}

/// Resolves document kind (`"docx" | "xlsx" | "pptx" | "pdf" | null`) for a path.
pub fn document_kind_of(path: &str) -> Result<Option<String>, String> {
    let val = ac_ported_zcode::gated::office_anchor::kind_of(path.to_string())?;
    Ok(val.as_str().map(str::to_string))
}

/// Parses a single locator string for `kind` (`"docx" | "xlsx" | "pptx" | "pdf"`).
pub fn parse_office_locator(kind: &str, raw: &str) -> Result<Value, String> {
    ac_ported_zcode::gated::office_anchor::parse_locator(kind.to_string(), raw.to_string())
}

/// Formats a parsed locator JSON value back to canonical anchor syntax.
pub fn format_office_locator(locator: Value) -> Result<Value, String> {
    ac_ported_zcode::gated::office_anchor::format_locator(locator)
}

/// Converts a 1-based Excel column number to column letters (`1 -> "A"`, `27 -> "AA"`).
pub fn office_column_name(col: u32) -> Result<String, String> {
    ac_ported_zcode::gated::office_anchor::column_name(f64::from(col))
}

/// Output returned by [`open_document_anchor`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenedDocumentView {
    pub anchor: String,
    pub path: String,
    pub kind: String,
    pub locator: Option<Value>,
    pub file_bytes: usize,
    pub sections: Vec<DocumentSection>,
    pub archive_entries: Vec<String>,
    pub truncated: bool,
}

/// One extracted section (paragraph, slide, sheet row, page, or line block).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSection {
    pub locator: String,
    pub anchor: String,
    pub text: String,
}

/// One search match returned by [`search_document_content`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSearchHit {
    pub anchor: String,
    pub locator: String,
    pub snippet: String,
}

/// Output returned by [`search_document_content`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSearchResult {
    pub path: String,
    pub kind: String,
    pub query: String,
    pub hits: Vec<DocumentSearchHit>,
}

fn strip_xml_tags(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 2);
    let mut in_tag = false;
    let mut prev_ws = false;
    for ch in xml.chars() {
        match ch {
            '<' => {
                in_tag = true;
                if !prev_ws && !out.is_empty() {
                    out.push(' ');
                    prev_ws = true;
                }
            }
            '>' => in_tag = false,
            _ if !in_tag => {
                if ch.is_whitespace() {
                    if !prev_ws && !out.is_empty() {
                        out.push(' ');
                        prev_ws = true;
                    }
                } else {
                    out.push(ch);
                    prev_ws = false;
                }
            }
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .trim()
        .to_string()
}

/// Reads uncompressed (stored, method 0) XML entries directly from a vetted OOXML ZIP buffer.
fn extract_stored_zip_entries(bytes: &[u8]) -> (Vec<String>, Vec<(String, String)>) {
    let Ok(eocd) =
        vet_zip_inventory_bytes(bytes, WORKBOOK_MAX_MEMBERS, DEFAULT_MAX_CDIR_ENTRY_BYTES)
    else {
        return (Vec::new(), Vec::new());
    };
    let Ok(entries) = parse_central_directory(bytes, &eocd) else {
        return (Vec::new(), Vec::new());
    };
    let names: Vec<String> = entries.iter().map(|e| e.filename.clone()).collect();
    let mut texts = Vec::new();

    // Scan local file headers (`PK\x03\x04`) for stored XML entries (method == 0)
    let mut pos = 0usize;
    while pos + 30 <= bytes.len() {
        if &bytes[pos..pos + 4] != b"PK\x03\x04" {
            break;
        }
        let method = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 18],
            bytes[pos + 19],
            bytes[pos + 20],
            bytes[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let name_start = pos + 30;
        let data_start = name_start
            .saturating_add(name_len)
            .saturating_add(extra_len);
        let data_end = data_start.saturating_add(comp_size);
        if data_end > bytes.len() {
            break;
        }
        if let Ok(name) = std::str::from_utf8(&bytes[name_start..name_start + name_len]) {
            if method == 0 && (name.ends_with(".xml") || name.ends_with(".txt")) {
                if let Ok(raw_xml) = std::str::from_utf8(&bytes[data_start..data_end]) {
                    let clean = strip_xml_tags(raw_xml);
                    if !clean.is_empty() {
                        texts.push((name.to_string(), clean));
                    }
                }
            }
        }
        pos = data_end;
    }

    (names, texts)
}

/// Extracts literal parenthesized strings `(...)` from PDF text blocks as lightweight pages.
fn extract_pdf_text_pages(bytes: &[u8]) -> Vec<String> {
    let lossy = String::from_utf8_lossy(bytes);
    let mut pages = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = lossy.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '(' {
            let mut depth = 1usize;
            let mut literal = String::new();
            i += 1;
            while i < chars.len() && depth > 0 {
                let c = chars[i];
                if c == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    match next {
                        'n' => literal.push('\n'),
                        'r' => literal.push('\r'),
                        't' => literal.push('\t'),
                        _ => literal.push(next),
                    }
                    i += 2;
                    continue;
                }
                if c == '(' {
                    depth += 1;
                    literal.push(c);
                } else if c == ')' {
                    depth -= 1;
                    if depth > 0 {
                        literal.push(c);
                    }
                } else if !c.is_control() || matches!(c, '\n' | '\t' | ' ') {
                    literal.push(c);
                }
                i += 1;
            }
            let trimmed = literal.trim();
            if trimmed.len() >= 2 && trimmed.chars().any(char::is_alphanumeric) {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(trimmed);
            }
        } else {
            if lossy.as_bytes().get(i..i + 8) == Some(b"/Type /P") && !current.is_empty() {
                pages.push(std::mem::take(&mut current));
            }
            i += 1;
        }
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

fn extract_sections_for_file(
    rel_path: &str,
    kind: &str,
    bytes: &[u8],
) -> (Vec<String>, Vec<DocumentSection>) {
    match kind {
        "docx" | "xlsx" | "pptx" => {
            let (entries, xml_texts) = extract_stored_zip_entries(bytes);
            let mut sections = Vec::new();
            for (idx, (entry_name, text)) in xml_texts.iter().enumerate() {
                let loc = match kind {
                    "docx" => format!("p:{}", idx + 1),
                    "pptx" => format!("slide:{}", idx + 1),
                    "xlsx" => {
                        let sheet = entry_name
                            .rsplit('/')
                            .next()
                            .unwrap_or("Sheet1")
                            .trim_end_matches(".xml");
                        format!("{sheet}!A1")
                    }
                    _ => format!("p:{}", idx + 1),
                };
                let anchor = format_office_anchor(rel_path, Some(&loc))
                    .unwrap_or_else(|_| format!("{rel_path}#{loc}"));
                sections.push(DocumentSection {
                    locator: loc,
                    anchor,
                    text: text.clone(),
                });
            }
            if sections.is_empty() {
                if let Ok(utf8) = std::str::from_utf8(bytes) {
                    for (idx, para) in utf8
                        .split("\n\n")
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .enumerate()
                    {
                        let loc = match kind {
                            "pptx" => format!("slide:{}", idx + 1),
                            "xlsx" => format!("Sheet1!A{}", idx + 1),
                            _ => format!("p:{}", idx + 1),
                        };
                        let anchor = format_office_anchor(rel_path, Some(&loc))
                            .unwrap_or_else(|_| format!("{rel_path}#{loc}"));
                        sections.push(DocumentSection {
                            locator: loc,
                            anchor,
                            text: para.to_string(),
                        });
                    }
                }
            }
            (entries, sections)
        }
        "pdf" => {
            let pages = extract_pdf_text_pages(bytes);
            let sections = pages
                .into_iter()
                .enumerate()
                .map(|(idx, text)| {
                    let loc = format!("page:{}", idx + 1);
                    let anchor = format_office_anchor(rel_path, Some(&loc))
                        .unwrap_or_else(|_| format!("{rel_path}#{loc}"));
                    DocumentSection {
                        locator: loc,
                        anchor,
                        text,
                    }
                })
                .collect();
            (Vec::new(), sections)
        }
        _ => {
            let text = String::from_utf8_lossy(bytes);
            let sections = text
                .split("\n\n")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .enumerate()
                .map(|(idx, para)| {
                    let loc = format!("p:{}", idx + 1);
                    DocumentSection {
                        locator: loc.clone(),
                        anchor: format!("{rel_path}#{loc}"),
                        text: para.to_string(),
                    }
                })
                .collect();
            (Vec::new(), sections)
        }
    }
}

fn filter_sections_by_locator(
    sections: Vec<DocumentSection>,
    locator: Option<&Value>,
) -> Vec<DocumentSection> {
    let Some(loc) = locator.filter(|v| v.is_object()) else {
        return sections;
    };
    let start_1 = loc
        .get("start")
        .or_else(|| loc.get("index"))
        .or_else(|| loc.get("page"))
        .or_else(|| loc.get("slide"))
        .or_else(|| loc.get("paragraph"))
        .and_then(Value::as_u64)
        .map(|n| n.max(1) as usize);
    let end_1 = loc
        .get("end")
        .and_then(Value::as_u64)
        .map(|n| n.max(1) as usize);

    if let Some(s) = start_1 {
        let e = end_1.unwrap_or(s).max(s);
        let filtered: Vec<DocumentSection> = sections
            .iter()
            .enumerate()
            .filter(|(idx, _)| {
                let n = idx + 1;
                n >= s && n <= e
            })
            .map(|(_, sec)| sec.clone())
            .collect();
        if !filtered.is_empty() {
            return filtered;
        }
    }
    sections
}

/// Opens a document by office anchor (`report.docx#p:1-5`, `sheet.xlsx#Sales!A1:C5`,
/// `slides.pptx#s:2`, `manual.pdf#page:1`) or plain relative path inside `canonical_file_path`.
pub fn open_document_anchor(
    canonical_file_path: &Path,
    display_rel_path: &str,
    anchor: &str,
    max_chars: usize,
) -> Result<OpenedDocumentView, String> {
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
    let bytes = std::fs::read(canonical_file_path)
        .map_err(|e| format!("failed to read document '{display_rel_path}': {e}"))?;
    open_document_bytes(&bytes, display_rel_path, anchor, max_chars)
}

/// Pure core of [`open_document_anchor`]: renders an already-read document. Used by remote
/// workspaces, which read the bytes through `WorkspaceFs` (P2-03 lát 5, I-5).
pub fn open_document_bytes(
    bytes: &[u8],
    display_rel_path: &str,
    anchor: &str,
    max_chars: usize,
) -> Result<OpenedDocumentView, String> {
    let (kind, locator, canonical_anchor) = match parse_office_anchor(anchor) {
        Ok(parsed) => {
            let k = parsed
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("text")
                .to_string();
            let loc = parsed.get("locator").cloned().filter(|v| !v.is_null());
            let formatted_loc = loc
                .as_ref()
                .and_then(|l| format_office_locator(l.clone()).ok())
                .and_then(|v| v.as_str().map(str::to_string));
            let fmt_anchor = format_office_anchor(display_rel_path, formatted_loc.as_deref())
                .unwrap_or_else(|_| anchor.to_string());
            (k, loc, fmt_anchor)
        }
        Err(_) => {
            let (p_only, at_part) = match anchor.split_once('#') {
                Some((p, a)) => (p, Some(a)),
                None => (anchor, None),
            };
            let k = document_kind_of(p_only)
                .ok()
                .flatten()
                .unwrap_or_else(|| "text".to_string());
            let loc = at_part.map(|a| json!({ "raw": a }));
            let fmt = match at_part {
                Some(a) if !a.is_empty() => format!("{display_rel_path}#{a}"),
                _ => display_rel_path.to_string(),
            };
            (k, loc, fmt)
        }
    };

    let file_bytes = bytes.len();
    let (archive_entries, all_sections) =
        extract_sections_for_file(display_rel_path, &kind, bytes);
    let selected = filter_sections_by_locator(all_sections, locator.as_ref());

    let budget = max_chars.max(256);
    let mut used = 0usize;
    let mut out_sections = Vec::new();
    let mut truncated = false;
    for mut sec in selected {
        if used >= budget {
            truncated = true;
            break;
        }
        let remain = budget - used;
        if sec.text.len() > remain {
            let mut end = remain;
            while end > 0 && !sec.text.is_char_boundary(end) {
                end -= 1;
            }
            sec.text.truncate(end);
            truncated = true;
        }
        used += sec.text.len();
        out_sections.push(sec);
    }

    Ok(OpenedDocumentView {
        anchor: canonical_anchor,
        path: display_rel_path.to_string(),
        kind,
        locator,
        file_bytes,
        sections: out_sections,
        archive_entries,
        truncated,
    })
}

/// Searches a workspace document (`.docx`, `.xlsx`, `.pptx`, `.pdf`, or text/markdown)
/// for `query` (case-insensitive regex or literal substring) and returns hits with
/// canonical `office_anchor` locators.
pub fn search_document_content(
    canonical_file_path: &Path,
    display_rel_path: &str,
    query: &str,
    max_matches: usize,
) -> Result<DocumentSearchResult, String> {
    if query.trim().is_empty() {
        return Err("search_document query must not be empty".to_string());
    }
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
    let bytes = std::fs::read(canonical_file_path)
        .map_err(|e| format!("failed to read document '{display_rel_path}': {e}"))?;
    search_document_bytes(&bytes, display_rel_path, query, max_matches)
}

/// Pure core of [`search_document_content`] over already-read bytes (remote workspaces read them
/// through `WorkspaceFs`, P2-03 lát 5).
pub fn search_document_bytes(
    bytes: &[u8],
    display_rel_path: &str,
    query: &str,
    max_matches: usize,
) -> Result<DocumentSearchResult, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("search_document query must not be empty".to_string());
    }
    let kind = document_kind_of(display_rel_path)
        .ok()
        .flatten()
        .unwrap_or_else(|| "text".to_string());
    let (_, sections) = extract_sections_for_file(display_rel_path, &kind, bytes);

    let re = RegexBuilder::new(trimmed)
        .case_insensitive(true)
        .build()
        .or_else(|_| {
            RegexBuilder::new(&regex::escape(trimmed))
                .case_insensitive(true)
                .build()
        })
        .map_err(|e| format!("invalid search pattern: {e}"))?;

    let cap = max_matches.clamp(1, 100);
    let mut hits = Vec::new();
    for sec in sections {
        if let Some(m) = re.find(&sec.text) {
            let mut start = m.start().saturating_sub(60);
            while start > 0 && !sec.text.is_char_boundary(start) {
                start -= 1;
            }
            let mut end = (m.end() + 100).min(sec.text.len());
            while end < sec.text.len() && !sec.text.is_char_boundary(end) {
                end += 1;
            }
            hits.push(DocumentSearchHit {
                anchor: sec.anchor,
                locator: sec.locator,
                snippet: sec.text[start..end].to_string(),
            });
            if hits.len() >= cap {
                break;
            }
        }
    }

    Ok(DocumentSearchResult {
        path: display_rel_path.to_string(),
        kind,
        query: trimmed.to_string(),
        hits,
    })
}
