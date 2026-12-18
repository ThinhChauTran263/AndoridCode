//! Pure-Rust Universal File Inspector & Multimodal Attachment Extractor for AndroidCode Bots.
//!
//! Zero external crates beyond `flate2` + `base64` already in `ac-daemon`:
//! - **Images** (PNG, JPEG, WebP, GIF, BMP, SVG): returns format + dimensions + base64 Vision block
//! - **Word (`.docx`)**, **Excel (`.xlsx`)**, **PowerPoint (`.pptx`)**, **OpenDocument (`.odt`/`.ods`/`.odp`)**,
//!   **EPUB (`.epub`)**, **ZIP / APK / JAR**: native ZIP central-directory parser (Stored + Deflate via `flate2`)
//!   with structured XML text/table/slide extraction
//! - **PDF (`.pdf`)**: pure-Rust text & `FlateDecode` stream extractor
//! - **HTML, Markdown, Code, JSON, CSV, XML, YAML, Logs, Text**: clean UTF-8 read
//! - **Audio, Video & arbitrary binary**: magic-byte identification + size + MIME metadata

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use base64::Engine;
use flate2::read::{DeflateDecoder, ZlibDecoder};

const MAX_READ_BYTES: usize = 12 * 1024 * 1024; // 12 MB safety ceiling on mobile RAM
const MAX_VISION_IMAGE_BYTES: usize = 4 * 1024 * 1024; // 4 MB vision inline ceiling
const MAX_TEXT_CHARS: usize = 16_000;

#[derive(Debug, Clone)]
pub struct InspectedBotFile {
    pub kind: String,
    pub mime_type: String,
    pub size_bytes: usize,
    pub extracted_text: String,
    /// When the file is a raster image within size limits, provides `(media_type, raw_base64)`
    /// so Claude / OpenAI / Gemini Vision models can literally SEE the image!
    pub vision_image: Option<(String, String)>,
}

pub fn infer_mime_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Some("odt") => "application/vnd.oasis.opendocument.text",
        Some("ods") => "application/vnd.oasis.opendocument.spreadsheet",
        Some("odp") => "application/vnd.oasis.opendocument.presentation",
        Some("epub") => "application/epub+zip",
        Some("zip") | Some("jar") | Some("apk") => "application/zip",
        Some("html") | Some("htm") => "text/html",
        Some("md") | Some("mdx") => "text/markdown",
        Some("json") => "application/json",
        Some("csv") => "text/csv",
        Some("tsv") => "text/tab-separated-values",
        Some("xml") => "application/xml",
        Some("yaml") | Some("yml") => "text/yaml",
        Some("css") => "text/css",
        Some("js") | Some("mjs") | Some("cjs") => "text/javascript",
        Some("ts") | Some("tsx") => "text/typescript",
        Some("rs") | Some("py") | Some("kt") | Some("java") | Some("go") | Some("c") | Some("cpp")
        | Some("h") | Some("sh") | Some("sql") | Some("toml") | Some("txt") | Some("log") => {
            "text/plain"
        }
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") | Some("opus") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        _ => "application/octet-stream",
    }
}

/// Parses a `data:<mime>;base64,<payload>` URL into `(media_type, clean_base64)`.
pub fn parse_data_url_image(data_url: &str) -> Option<(String, String)> {
    let rest = data_url.trim().strip_prefix("data:")?;
    let (meta, b64) = rest.split_once(',')?;
    let mime = meta.split(';').next()?.trim().to_ascii_lowercase();
    if !mime.starts_with("image/") || mime == "image/svg+xml" {
        return None;
    }
    if !meta.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() || clean.len() > (MAX_VISION_IMAGE_BYTES * 4 / 3) + 64 {
        return None;
    }
    Some((mime, clean))
}

/// Inspects ANY file on disk for a Bot (text, code, HTML, PDF, DOCX, XLSX, PPTX, ODT, ZIP,
/// images, audio, video, binary). Never fails simply because a file isn't UTF-8!
pub fn inspect_any_file(path: &Path) -> Result<InspectedBotFile, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("Cannot access '{}': {e}", path.display()))?;
    let size_bytes = meta.len() as usize;
    if size_bytes > MAX_READ_BYTES {
        let mime = infer_mime_type(path).to_string();
        return Ok(InspectedBotFile {
            kind: "large_file".into(),
            mime_type: mime.clone(),
            size_bytes,
            extracted_text: format!(
                "[File '{}' is {} bytes ({mime}) — exceeds 12 MB direct-read cap. Use `bot_open_file_viewer` to open it directly on screen or inspect with a targeted command.]",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
                size_bytes
            ),
            vision_image: None,
        });
    }

    let bytes = std::fs::read(path)
        .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mime = infer_mime_type(path).to_string();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    // 1. Raster Images -> return dimensions + Vision ImageBase64 block!
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp")
        || (mime.starts_with("image/") && mime != "image/svg+xml")
    {
        let dims = detect_image_dimensions(&bytes)
            .map(|(w, h)| format!("{w}x{h}px"))
            .unwrap_or_else(|| "unknown dimensions".into());
        let vision_image = if bytes.len() <= MAX_VISION_IMAGE_BYTES {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            Some((mime.clone(), b64))
        } else {
            None
        };
        return Ok(InspectedBotFile {
            kind: "image".into(),
            mime_type: mime.clone(),
            size_bytes: bytes.len(),
            extracted_text: format!(
                "[Image '{}' · {} · {} · {} bytes{}]",
                name,
                mime,
                dims,
                bytes.len(),
                if vision_image.is_some() {
                    " — attached inline for visual inspection"
                } else {
                    " — image >4MB, open via bot_open_file_viewer"
                }
            ),
            vision_image,
        });
    }

    // 2. Office OpenXML & ZIP-based formats (DOCX, XLSX, PPTX, ODT, ODS, ODP, EPUB, ZIP, APK)
    if bytes.starts_with(b"PK\x03\x04")
        || matches!(
            ext.as_str(),
            "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "epub" | "zip" | "jar" | "apk"
        )
    {
        if let Ok(entries) = parse_zip_entries(&bytes) {
            let extracted = match ext.as_str() {
                "docx" => extract_docx_text(&entries),
                "xlsx" => extract_xlsx_text(&entries),
                "pptx" => extract_pptx_text(&entries),
                "odt" | "ods" | "odp" => extract_odf_text(&entries),
                "epub" => extract_epub_text(&entries),
                _ => summarize_zip_archive(&name, &entries),
            };
            return Ok(InspectedBotFile {
                kind: if ext.is_empty() { "archive".into() } else { ext },
                mime_type: mime,
                size_bytes: bytes.len(),
                extracted_text: clip_chars(&extracted, MAX_TEXT_CHARS),
                vision_image: None,
            });
        }
    }

    // 3. PDF files
    if ext == "pdf" || bytes.starts_with(b"%PDF-") {
        let extracted = extract_pdf_text(&bytes);
        let body = if extracted.trim().is_empty() {
            format!(
                "[PDF '{}' ({} bytes) appears to be scanned/image-only with no embedded text layer. You can open it on screen with `bot_open_file_viewer` so the user can view or screenshot pages.]",
                name,
                bytes.len()
            )
        } else {
            extracted
        };
        return Ok(InspectedBotFile {
            kind: "pdf".into(),
            mime_type: "application/pdf".into(),
            size_bytes: bytes.len(),
            extracted_text: clip_chars(&body, MAX_TEXT_CHARS),
            vision_image: None,
        });
    }

    // 4. Audio / Video binary formats
    if mime.starts_with("audio/") || mime.starts_with("video/") {
        return Ok(InspectedBotFile {
            kind: if mime.starts_with("video/") { "video" } else { "audio" }.into(),
            mime_type: mime.clone(),
            size_bytes: bytes.len(),
            extracted_text: format!(
                "[Media file '{}' · {} · {} bytes. Call `bot_open_file_viewer` with path '{}' to play it in AndroidCode's built-in media player.]",
                name,
                mime,
                bytes.len(),
                name
            ),
            vision_image: None,
        });
    }

    // 5. UTF-8 / Text / Code / HTML / SVG / JSON / CSV / XML / YAML
    if let Ok(text) = String::from_utf8(bytes.clone()) {
        return Ok(InspectedBotFile {
            kind: if ext.is_empty() { "text".into() } else { ext },
            mime_type: mime,
            size_bytes: bytes.len(),
            extracted_text: clip_chars(&text, MAX_TEXT_CHARS),
            vision_image: None,
        });
    }

    // 6. Check if mostly printable text (e.g. Latin-1 / Windows-1252) vs binary
    let printable = bytes
        .iter()
        .take(2048)
        .filter(|&&b| b == b'\n' || b == b'\r' || b == b'\t' || (0x20..=0x7e).contains(&b))
        .count();
    let sample_len = bytes.len().min(2048).max(1);
    if printable * 100 / sample_len >= 85 {
        let lossy = String::from_utf8_lossy(&bytes);
        return Ok(InspectedBotFile {
            kind: if ext.is_empty() { "text".into() } else { ext },
            mime_type: mime,
            size_bytes: bytes.len(),
            extracted_text: clip_chars(&lossy, MAX_TEXT_CHARS),
            vision_image: None,
        });
    }

    let magic = identify_binary_magic(&bytes);
    Ok(InspectedBotFile {
        kind: "binary".into(),
        mime_type: mime.clone(),
        size_bytes: bytes.len(),
        extracted_text: format!(
            "[Binary file '{}' · {} · {} · {} bytes. Use `bot_open_file_viewer` to preview or `bot_run_terminal` for specialized binary inspection.]",
            name,
            magic,
            mime,
            bytes.len()
        ),
        vision_image: None,
    })
}

fn clip_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push_str("\n…[truncated]");
        out
    }
}

fn detect_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte sig + IHDR chunk (width at 16..20, height at 20..24 big-endian)
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    // GIF: width at 6..8, height at 8..10 little-endian
    if bytes.len() >= 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return Some((w, h));
    }
    // JPEG: scan SOF0/SOF2 markers
    if bytes.len() > 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xC0 || marker == 0xC2 {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if len < 2 {
                break;
            }
            i += 2 + len;
        }
    }
    None
}

fn identify_binary_magic(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"SQLite format 3\0") {
        "SQLite 3 database"
    } else if bytes.starts_with(b"\x7fELF") {
        "ELF executable/library"
    } else if bytes.starts_with(b"\x1f\x8b") {
        "GZIP archive"
    } else if bytes.starts_with(b"ID3") || bytes.starts_with(b"\xff\xfb") {
        "MP3 audio"
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        "MP4/ISO media container"
    } else if bytes.starts_with(b"RIFF") {
        "RIFF/WAV/WebP media"
    } else {
        "binary data"
    }
}

// ── Minimal Pure-Rust ZIP Reader (Stored + Deflate via flate2) ──────────────

struct ZipEntry {
    name: String,
    data: Vec<u8>,
}

fn parse_zip_entries(bytes: &[u8]) -> Result<Vec<ZipEntry>, String> {
    // Locate End of Central Directory (EOCD) signature `PK\x05\x06` from tail
    if bytes.len() < 22 {
        return Err("ZIP too short".into());
    }
    let search_start = bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for i in (search_start..=bytes.len() - 22).rev() {
        if &bytes[i..i + 4] == b"PK\x05\x06" {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| "ZIP EOCD not found".to_string())?;
    let total_entries = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd + 16],
        bytes[eocd + 17],
        bytes[eocd + 18],
        bytes[eocd + 19],
    ]) as usize;

    let mut out = Vec::new();
    let mut pos = cd_offset;
    for _ in 0..total_entries.min(400) {
        if pos + 46 > bytes.len() || &bytes[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            bytes[pos + 42],
            bytes[pos + 43],
            bytes[pos + 44],
            bytes[pos + 45],
        ]) as usize;
        if pos + 46 + name_len > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[pos + 46..pos + 46 + name_len]).to_string();
        pos += 46 + name_len + extra_len + comment_len;

        // Read compressed payload from Local File Header
        if local_offset + 30 > bytes.len() || &bytes[local_offset..local_offset + 4] != b"PK\x03\x04"
        {
            continue;
        }
        let lh_name_len =
            u16::from_le_bytes([bytes[local_offset + 26], bytes[local_offset + 27]]) as usize;
        let lh_extra_len =
            u16::from_le_bytes([bytes[local_offset + 28], bytes[local_offset + 29]]) as usize;
        let data_start = local_offset + 30 + lh_name_len + lh_extra_len;
        let data_end = data_start.saturating_add(comp_size);
        if data_end > bytes.len() || comp_size > 4 * 1024 * 1024 {
            continue;
        }
        let raw = &bytes[data_start..data_end];
        let decoded = match method {
            0 => raw.to_vec(),
            8 => {
                let dec = DeflateDecoder::new(raw);
                let mut buf = Vec::new();
                if dec.take(2 * 1024 * 1024).read_to_end(&mut buf).is_ok() {
                    buf
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        out.push(ZipEntry { name, data: decoded });
    }
    Ok(out)
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#10;", "\n")
        .replace("&#13;", "")
}

fn strip_xml_tags(xml: &str, block_breaks: &[&str]) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in xml.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else if ch == '>' {
            in_tag = false;
            let trimmed = tag_buf.trim();
            if block_breaks.iter().any(|b| trimmed.starts_with(b)) {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            } else if trimmed == "/w:tc" || trimmed == "/table:table-cell" {
                out.push_str(" | ");
            }
        } else if in_tag {
            tag_buf.push(ch);
        } else {
            out.push(ch);
        }
    }
    decode_xml_entities(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn extract_docx_text(entries: &[ZipEntry]) -> String {
    let mut sections = Vec::new();
    for e in entries {
        if e.name == "word/document.xml"
            || e.name.starts_with("word/header")
            || e.name.starts_with("word/footer")
        {
            let xml = String::from_utf8_lossy(&e.data);
            let txt = strip_xml_tags(&xml, &["/w:p", "/w:tr", "w:br"]);
            if !txt.is_empty() {
                sections.push(txt);
            }
        }
    }
    if sections.is_empty() {
        "[DOCX file contained no extractable text]".into()
    } else {
        sections.join("\n\n")
    }
}

fn extract_xlsx_text(entries: &[ZipEntry]) -> String {
    // 1. Parse xl/sharedStrings.xml into index table
    let mut shared_strings: Vec<String> = Vec::new();
    if let Some(ss) = entries.iter().find(|e| e.name == "xl/sharedStrings.xml") {
        let xml = String::from_utf8_lossy(&ss.data);
        for chunk in xml.split("<si").skip(1) {
            let end = chunk.find("</si>").unwrap_or(chunk.len());
            let body = &chunk[..end];
            let cell_txt = strip_xml_tags(body, &[]);
            shared_strings.push(cell_txt);
        }
    }

    // 2. Parse each worksheet in order
    let mut sheets: BTreeMap<String, &ZipEntry> = BTreeMap::new();
    for e in entries {
        if e.name.starts_with("xl/worksheets/sheet") && e.name.ends_with(".xml") {
            sheets.insert(e.name.clone(), e);
        }
    }
    let mut out = String::new();
    for (idx, (sname, entry)) in sheets.iter().enumerate() {
        let xml = String::from_utf8_lossy(&entry.data);
        out.push_str(&format!("## Sheet {} ({})\n", idx + 1, sname));
        let mut row_count = 0usize;
        for row_chunk in xml.split("<row ").skip(1) {
            if row_count >= 120 {
                out.push_str("…(more rows truncated)\n");
                break;
            }
            let row_end = row_chunk.find("</row>").unwrap_or(row_chunk.len());
            let row_xml = &row_chunk[..row_end];
            let mut cells: Vec<String> = Vec::new();
            for c_chunk in row_xml.split("<c ").skip(1) {
                let c_end = c_chunk.find("</c>").unwrap_or(c_chunk.len());
                let c_xml = &c_chunk[..c_end];
                let is_shared = c_xml.contains("t=\"s\"");
                let is_inline = c_xml.contains("t=\"inlineStr\"");
                let val = if is_inline {
                    strip_xml_tags(c_xml, &[])
                } else if let Some(v_start) = c_xml.find("<v>") {
                    let rest = &c_xml[v_start + 3..];
                    let v_end = rest.find("</v>").unwrap_or(rest.len());
                    let raw_v = rest[..v_end].trim();
                    if is_shared {
                        raw_v
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| shared_strings.get(i).cloned())
                            .unwrap_or_else(|| raw_v.to_string())
                    } else {
                        decode_xml_entities(raw_v)
                    }
                } else {
                    String::new()
                };
                if !val.is_empty() {
                    cells.push(val);
                }
            }
            if !cells.is_empty() {
                out.push_str("| ");
                out.push_str(&cells.join(" | "));
                out.push_str(" |\n");
                row_count += 1;
            }
        }
        out.push('\n');
    }
    if out.trim().is_empty() {
        "[XLSX workbook contained no extractable cells]".into()
    } else {
        out
    }
}

fn extract_pptx_text(entries: &[ZipEntry]) -> String {
    let mut slides: BTreeMap<usize, &ZipEntry> = BTreeMap::new();
    for e in entries {
        if let Some(rest) = e.name.strip_prefix("ppt/slides/slide") {
            if let Some(num_str) = rest.strip_suffix(".xml") {
                if let Ok(n) = num_str.parse::<usize>() {
                    slides.insert(n, e);
                }
            }
        }
    }
    let mut out = String::new();
    for (num, entry) in slides {
        let xml = String::from_utf8_lossy(&entry.data);
        let txt = strip_xml_tags(&xml, &["/a:p", "a:br"]);
        if !txt.is_empty() {
            out.push_str(&format!("### Slide {num}\n{txt}\n\n"));
        }
    }
    if out.trim().is_empty() {
        "[PPTX deck contained no extractable slide text]".into()
    } else {
        out
    }
}

fn extract_odf_text(entries: &[ZipEntry]) -> String {
    if let Some(e) = entries.iter().find(|e| e.name == "content.xml") {
        let xml = String::from_utf8_lossy(&e.data);
        return strip_xml_tags(&xml, &["/text:p", "/table:table-row"]);
    }
    "[OpenDocument file contained no content.xml]".into()
}

fn extract_epub_text(entries: &[ZipEntry]) -> String {
    let mut out = String::new();
    for e in entries {
        if e.name.ends_with(".xhtml") || e.name.ends_with(".html") || e.name.ends_with(".htm") {
            let html = String::from_utf8_lossy(&e.data);
            let txt = strip_xml_tags(&html, &["/p", "/div", "/h1", "/h2", "/h3", "br"]);
            if !txt.is_empty() {
                out.push_str(&txt);
                out.push_str("\n\n");
            }
            if out.len() >= MAX_TEXT_CHARS {
                break;
            }
        }
    }
    out
}

fn summarize_zip_archive(name: &str, entries: &[ZipEntry]) -> String {
    let mut out = format!("Archive '{}' ({} entries):\n", name, entries.len());
    for e in entries.iter().take(60) {
        out.push_str(&format!("- {} ({} bytes)\n", e.name, e.data.len()));
    }
    if entries.len() > 60 {
        out.push_str(&format!("… and {} more entries\n", entries.len() - 60));
    }
    out
}

// ── Minimal Pure-Rust PDF Text Extractor (Plain + FlateDecode Streams) ──────

fn extract_pdf_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    // 1. Scan uncompressed text operators in PDF body
    let raw_lossy = String::from_utf8_lossy(bytes);
    collect_pdf_text_ops(&raw_lossy, &mut out);

    // 2. Scan `stream ... endstream` blocks and inflate Zlib/FlateDecode streams
    let mut pos = 0usize;
    while let Some(idx) = find_subslice(&bytes[pos..], b"stream") {
        let s_pos = pos + idx + 6;
        let data_start = if bytes.get(s_pos) == Some(&b'\r') && bytes.get(s_pos + 1) == Some(&b'\n')
        {
            s_pos + 2
        } else if bytes.get(s_pos) == Some(&b'\n') || bytes.get(s_pos) == Some(&b'\r') {
            s_pos + 1
        } else {
            pos = s_pos;
            continue;
        };
        let Some(end_rel) = find_subslice(&bytes[data_start..], b"endstream") else {
            break;
        };
        let stream_slice = &bytes[data_start..data_start + end_rel];
        let zdec = ZlibDecoder::new(stream_slice);
        let mut inflated = Vec::new();
        if zdec
            .take(1024 * 1024)
            .read_to_end(&mut inflated)
            .is_ok()
            && !inflated.is_empty()
        {
            let text_stream = String::from_utf8_lossy(&inflated);
            collect_pdf_text_ops(&text_stream, &mut out);
            if out.len() >= MAX_TEXT_CHARS {
                break;
            }
        }
        pos = data_start + end_rel + 9;
    }

    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn collect_pdf_text_ops(stream: &str, out: &mut String) {
    // Extract literal strings `(...)` inside BT..ET text blocks
    let mut remaining = stream;
    while let Some(bt) = remaining.find("BT") {
        let after_bt = &remaining[bt + 2..];
        let et = after_bt.find("ET").unwrap_or(after_bt.len());
        let block = &after_bt[..et];
        let mut line = String::new();
        let mut chars = block.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '(' {
                let mut depth = 1i32;
                let mut escaped = false;
                while let Some(c) = chars.next() {
                    if escaped {
                        match c {
                            'n' => line.push('\n'),
                            'r' => {}
                            't' => line.push('\t'),
                            _ => line.push(c),
                        }
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '(' {
                        depth += 1;
                        line.push(c);
                    } else if c == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        line.push(c);
                    } else if !c.is_control() || c == ' ' {
                        line.push(c);
                    }
                }
                if !line.ends_with(' ') && !line.is_empty() {
                    line.push(' ');
                }
            }
        }
        let cleaned = line.trim();
        if !cleaned.is_empty() {
            out.push_str(cleaned);
            out.push('\n');
        }
        remaining = &after_bt[et..];
        if out.len() >= MAX_TEXT_CHARS {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_png_dimensions_and_vision_payload() {
        // Minimal valid 1x1 PNG
        let png: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        assert_eq!(detect_image_dimensions(&png), Some((1, 1)));
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("dot.png");
        std::fs::write(&p, png).unwrap();
        let res = inspect_any_file(&p).unwrap();
        assert_eq!(res.kind, "image");
        assert!(res.extracted_text.contains("1x1px"));
        assert!(res.vision_image.is_some());
    }

    #[test]
    fn extracts_pdf_text_operators() {
        let fake_pdf = b"%PDF-1.4\n1 0 obj <<>> stream\nBT /F1 12 Tf (Hello AndroidCode PDF) Tj ET\nendstream\n";
        let txt = extract_pdf_text(fake_pdf);
        assert!(txt.contains("Hello AndroidCode PDF"), "got: {txt}");
    }
}
