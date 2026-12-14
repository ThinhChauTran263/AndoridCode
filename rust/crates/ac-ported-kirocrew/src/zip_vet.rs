//! Fail-closed `.zip` and `.crewmate` archive inventory, central-directory,
//! zip-bomb, and path-traversal vetting.
//!
//! Differential-test gated (`rust-anything gate` PASS) port of KiroCrew's
//! `zip_vet.py` and `.crewmate` central-directory entry guards.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// End-of-central-directory signature (`PK\x05\x06`).
pub const EOCD_SIG: &[u8; 4] = b"PK\x05\x06";
/// Central-directory file header signature (`PK\x01\x02`).
pub const CDIR_HEADER_SIG: &[u8; 4] = b"PK\x01\x02";
/// Fixed byte size of a classic ZIP EOCD record.
pub const EOCD_FIXED_SIZE: usize = 22;
/// Fixed byte size of a ZIP central-directory header.
pub const CDIR_FIXED_SIZE: usize = 46;
/// Maximum ZIP archive comment length.
pub const MAX_ARCHIVE_COMMENT: usize = 65_535;
/// Maximum tail window scanned for EOCD (22 + 65535 = 65557 bytes).
pub const TAIL_WINDOW: usize = EOCD_FIXED_SIZE + MAX_ARCHIVE_COMMENT;

const OFF_ENTRIES_TOTAL: usize = 10;
const OFF_CDIR_SIZE: usize = 12;
const OFF_CDIR_OFFSET: usize = 16;
const OFF_COMMENT_LEN: usize = 20;

const ENTRIES_SATURATED: u16 = 0xFFFF;
const CDIR_SIZE_SATURATED: u32 = 0xFFFF_FFFF;

/// Default per-member byte allowance when deriving central-directory byte cap.
pub const DEFAULT_MAX_CDIR_ENTRY_BYTES: u64 = 512;
/// Maximum members allowed in an untrusted workbook archive.
pub const WORKBOOK_MAX_MEMBERS: u64 = 4096;
/// Maximum expanded bytes allowed for an untrusted workbook archive.
pub const WORKBOOK_MAX_EXPANDED_BYTES: u64 = 200 * 1024 * 1024;

/// `.crewmate` bundle caps.
pub const CREWMATE_FILE_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const CREWMATE_ENTRY_MAX: usize = 64;
pub const CREWMATE_AVATAR_MAX_BYTES: u64 = 512 * 1024;
pub const CREWMATE_JSON_MAX_BYTES: u64 = 64 * 1024;
pub const CREWMATE_CARRIED_FILE_MAX_BYTES: u64 = 256 * 1024;
pub const CREWMATE_SKILL_FOLDER_MAX_BYTES: u64 = 1024 * 1024;

const ZIP_STORED: u16 = 0;
const ZIP_DEFLATED: u16 = 8;

/// Machine-readable discriminator for why a ZIP container's EOCD inventory was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZipRejectReason {
    MissingEocd,
    TruncatedEocd,
    Unreadable,
    Zip64Saturated,
    CdirTooLarge,
    TooManyMembers,
}

impl ZipRejectReason {
    /// Exact snake_case string emitted by KiroCrew's `ZipInventoryRejected.reason`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingEocd => "missing_eocd",
            Self::TruncatedEocd => "truncated_eocd",
            Self::Unreadable => "unreadable",
            Self::Zip64Saturated => "zip64_saturated",
            Self::CdirTooLarge => "cdir_too_large",
            Self::TooManyMembers => "too_many_members",
        }
    }
}

/// Error returned when a ZIP container's declared inventory fails fail-closed vetting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipInventoryRejected {
    pub reason: ZipRejectReason,
    pub message: String,
}

impl ZipInventoryRejected {
    #[must_use]
    pub fn new(reason: ZipRejectReason, message: impl Into<String>) -> Self {
        let msg = message.into();
        let message = if msg.is_empty() {
            reason.as_str().to_string()
        } else {
            msg
        };
        Self { reason, message }
    }
}

impl fmt::Display for ZipInventoryRejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ZipInventoryRejected {}

/// Parsed EOCD inventory summary returned after passing fail-closed EOCD vetting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EocdInfo {
    pub eocd_offset: usize,
    pub entries_total: u16,
    pub cdir_size: u32,
    pub cdir_offset: u32,
    pub comment_len: u16,
}

fn rfind_eocd(tail: &[u8]) -> Option<usize> {
    let start = tail.len().saturating_sub(TAIL_WINDOW);
    if tail.len() < start + EOCD_SIG.len() {
        return None;
    }
    (start..=tail.len() - EOCD_SIG.len())
        .rev()
        .find(|&i| &tail[i..i + EOCD_SIG.len()] == EOCD_SIG)
}

/// Vet an already-read archive tail (whole file or at least its last `TAIL_WINDOW` bytes).
///
/// Fails closed on missing/truncated EOCD, ZIP64 saturation sentinels (`0xFFFF` / `0xFFFFFFFF`),
/// binding central-directory byte size overflow (`cdir_size > max_members * max_cdir_entry_bytes`),
/// or declared member count exceeding `max_members`.
pub fn vet_zip_inventory_bytes(
    tail: &[u8],
    max_members: u64,
    max_cdir_entry_bytes: u64,
) -> Result<EocdInfo, ZipInventoryRejected> {
    let Some(idx) = rfind_eocd(tail) else {
        return Err(ZipInventoryRejected::new(
            ZipRejectReason::MissingEocd,
            "no end-of-central-directory record",
        ));
    };
    if tail.len() < idx + EOCD_FIXED_SIZE {
        return Err(ZipInventoryRejected::new(
            ZipRejectReason::TruncatedEocd,
            "end-of-central-directory record is truncated",
        ));
    }

    let entries_total =
        u16::from_le_bytes([tail[idx + OFF_ENTRIES_TOTAL], tail[idx + OFF_ENTRIES_TOTAL + 1]]);
    let cdir_size = u32::from_le_bytes([
        tail[idx + OFF_CDIR_SIZE],
        tail[idx + OFF_CDIR_SIZE + 1],
        tail[idx + OFF_CDIR_SIZE + 2],
        tail[idx + OFF_CDIR_SIZE + 3],
    ]);
    let cdir_offset = u32::from_le_bytes([
        tail[idx + OFF_CDIR_OFFSET],
        tail[idx + OFF_CDIR_OFFSET + 1],
        tail[idx + OFF_CDIR_OFFSET + 2],
        tail[idx + OFF_CDIR_OFFSET + 3],
    ]);
    let comment_len =
        u16::from_le_bytes([tail[idx + OFF_COMMENT_LEN], tail[idx + OFF_COMMENT_LEN + 1]]);

    if entries_total == ENTRIES_SATURATED || cdir_size == CDIR_SIZE_SATURATED {
        return Err(ZipInventoryRejected::new(
            ZipRejectReason::Zip64Saturated,
            "archive declares a ZIP64-scale inventory",
        ));
    }

    let cdir_cap = u128::from(max_members) * u128::from(max_cdir_entry_bytes);
    if u128::from(cdir_size) > cdir_cap {
        return Err(ZipInventoryRejected::new(
            ZipRejectReason::CdirTooLarge,
            format!("central directory declares {cdir_size} bytes"),
        ));
    }
    if u64::from(entries_total) > max_members {
        return Err(ZipInventoryRejected::new(
            ZipRejectReason::TooManyMembers,
            format!("archive declares {entries_total} members"),
        ));
    }

    Ok(EocdInfo {
        eocd_offset: idx,
        entries_total,
        cdir_size,
        cdir_offset,
        comment_len,
    })
}

/// Vet a ZIP file on disk by reading at most `TAIL_WINDOW` bytes from EOF.
pub fn vet_zip_inventory_file(
    path: &Path,
    max_members: u64,
    max_cdir_entry_bytes: u64,
) -> Result<EocdInfo, ZipInventoryRejected> {
    let mut file = File::open(path).map_err(|exc| {
        ZipInventoryRejected::new(
            ZipRejectReason::Unreadable,
            format!("cannot read archive tail: {exc}"),
        )
    })?;
    let meta = file.metadata().map_err(|exc| {
        ZipInventoryRejected::new(
            ZipRejectReason::Unreadable,
            format!("cannot read archive tail: {exc}"),
        )
    })?;
    let size = meta.len();
    let window = TAIL_WINDOW as u64;
    if size > window {
        file.seek(SeekFrom::Start(size - window)).map_err(|exc| {
            ZipInventoryRejected::new(
                ZipRejectReason::Unreadable,
                format!("cannot read archive tail: {exc}"),
            )
        })?;
    }
    let mut buf = Vec::with_capacity(usize::try_from(size.min(window)).unwrap_or(TAIL_WINDOW));
    file.take(window).read_to_end(&mut buf).map_err(|exc| {
        ZipInventoryRejected::new(
            ZipRejectReason::Unreadable,
            format!("cannot read archive tail: {exc}"),
        )
    })?;
    vet_zip_inventory_bytes(&buf, max_members, max_cdir_entry_bytes)
}

/// Error returned when a `.crewmate` / `.kirobot` archive or entry name fails vetting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewmateVetError {
    pub code: String,
    pub message: String,
}

impl CrewmateVetError {
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CrewmateVetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CrewmateVetError {}

/// Classification of an allowed `.crewmate` / `.kirobot` archive entry path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrewmateEntryKind {
    Json(String),
    Avatar(String),
    Skill { skill: String, file: String },
    Script(String),
}

fn is_windows_device(value: &str) -> bool {
    let stem = value.split('.').next().unwrap_or("");
    let lower = stem.to_ascii_lowercase();
    if matches!(lower.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let b = lower.as_bytes();
    b.len() == 4 && b[3].is_ascii_digit() && (&b[..3] == b"com" || &b[..3] == b"lpt")
}

fn is_part_re(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    let mut count = 1usize;
    for ch in chars {
        count += 1;
        if count > 64 || !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-')) {
            return false;
        }
    }
    true
}

fn prefix64(s: &str) -> String {
    s.chars().take(64).collect()
}

/// Validate a single `.crewmate` path component (no traversal, trailing dot, or Windows device name).
pub fn validate_crewmate_part_name(value: &str, what: &str) -> Result<String, CrewmateVetError> {
    if !is_part_re(value)
        || value.contains("..")
        || value.ends_with('.')
        || is_windows_device(value)
    {
        return Err(CrewmateVetError::new(
            "invalid_path",
            format!("{what} '{}' is not an allowed name", prefix64(value)),
        ));
    }
    Ok(value.to_string())
}

fn json_part_slot(entry_name: &str) -> Option<&'static str> {
    match entry_name {
        "kirobot.json" | "crewjam.json" | "crewmate.json" => Some("crewmate"),
        "agent.json" => Some("agent"),
        "rules.json" => Some("rules"),
        "goals.json" => Some("goals"),
        "crons.json" => Some("crons"),
        _ => None,
    }
}

fn is_avatar_entry(entry_name: &str) -> bool {
    matches!(entry_name, "avatar.png" | "avatar.jpg" | "avatar.webp")
}

/// Classify and path-traversal-vet a `.crewmate` / `.kirobot` archive entry path.
pub fn classify_crewmate_entry(name: &str) -> Result<CrewmateEntryKind, CrewmateVetError> {
    if name.contains('\\') || name.starts_with('/') || name.contains(':') {
        return Err(CrewmateVetError::new(
            "invalid_path",
            "the file holds a path outside the bundle",
        ));
    }
    let parts: Vec<&str> = name.split('/').collect();
    if parts.len() == 1 {
        if json_part_slot(name).is_some() {
            return Ok(CrewmateEntryKind::Json(name.to_string()));
        }
        if is_avatar_entry(name) {
            return Ok(CrewmateEntryKind::Avatar(name.to_string()));
        }
        return Err(CrewmateVetError::new(
            "unknown_entry",
            format!("unknown entry '{}'", prefix64(name)),
        ));
    }
    if parts.len() == 3 && parts[0] == "skills" {
        let skill = validate_crewmate_part_name(parts[1], "skill")?;
        let file = validate_crewmate_part_name(parts[2], "skill file")?;
        return Ok(CrewmateEntryKind::Skill { skill, file });
    }
    if parts.len() == 2 && parts[0] == "crons" {
        let script = validate_crewmate_part_name(parts[1], "cron script")?;
        if !script.ends_with(".py") {
            return Err(CrewmateVetError::new(
                "invalid_path",
                "a cron script must be a .py file",
            ));
        }
        return Ok(CrewmateEntryKind::Script(script));
    }
    Err(CrewmateVetError::new(
        "invalid_path",
        "only skills/<name>/<file> and crons/<file>.py may hold a folder",
    ))
}

/// Returns true iff a ZIP entry represents an unencrypted plain regular file (no dir/symlink/device).
#[must_use]
pub fn is_plain_zip_file(filename: &str, flag_bits: u16, external_attr: u32) -> bool {
    let fname = filename.split('\0').next().unwrap_or("");
    if fname.ends_with('/') || (flag_bits & 0x1) != 0 {
        return false;
    }
    let mode = external_attr >> 16;
    let ifmt = mode & 0o170000;
    ifmt == 0 || ifmt == 0o100000
}

/// Returns true iff an entry is a zero-byte archiver folder marker for an allowed `.crewmate` folder.
pub fn is_crewmate_folder_marker(
    filename: &str,
    file_size: u64,
) -> Result<bool, CrewmateVetError> {
    let fname = filename.split('\0').next().unwrap_or("");
    if !fname.ends_with('/') || file_size != 0 {
        return Ok(false);
    }
    let mut parts: Vec<&str> = fname.split('/').collect();
    parts.pop();
    if parts == ["skills"] || parts == ["crons"] {
        return Ok(true);
    }
    if parts.len() == 2 && parts[0] == "skills" {
        validate_crewmate_part_name(parts[1], "skill")?;
        return Ok(true);
    }
    Ok(false)
}

/// One parsed entry from a ZIP archive's central directory (`PK\x01\x02`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CentralDirEntry {
    pub filename: String,
    pub flag_bits: u16,
    pub compress_type: u16,
    pub compressed_size: u32,
    pub uncompressed_size: u32,
    pub external_attr: u32,
    pub local_header_offset: u32,
}

/// Parse every central-directory record declared by a vetted `EocdInfo`.
pub fn parse_central_directory(
    archive: &[u8],
    eocd: &EocdInfo,
) -> Result<Vec<CentralDirEntry>, CrewmateVetError> {
    let start = usize::try_from(eocd.cdir_offset)
        .map_err(|_| CrewmateVetError::new("invalid_bundle", "central directory offset overflow"))?;
    let size = usize::try_from(eocd.cdir_size)
        .map_err(|_| CrewmateVetError::new("invalid_bundle", "central directory size overflow"))?;
    let end = start
        .checked_add(size)
        .ok_or_else(|| CrewmateVetError::new("invalid_bundle", "central directory bounds overflow"))?;
    if end > eocd.eocd_offset || end > archive.len() {
        return Err(CrewmateVetError::new(
            "invalid_bundle",
            "central directory extends past EOCD",
        ));
    }

    let mut entries = Vec::new();
    let mut cursor = start;
    while cursor < end {
        if cursor + CDIR_FIXED_SIZE > end || &archive[cursor..cursor + 4] != CDIR_HEADER_SIG {
            return Err(CrewmateVetError::new(
                "invalid_bundle",
                "corrupt central directory header",
            ));
        }
        let flag_bits = u16::from_le_bytes([archive[cursor + 8], archive[cursor + 9]]);
        let compress_type = u16::from_le_bytes([archive[cursor + 10], archive[cursor + 11]]);
        let compressed_size = u32::from_le_bytes([
            archive[cursor + 20],
            archive[cursor + 21],
            archive[cursor + 22],
            archive[cursor + 23],
        ]);
        let uncompressed_size = u32::from_le_bytes([
            archive[cursor + 24],
            archive[cursor + 25],
            archive[cursor + 26],
            archive[cursor + 27],
        ]);
        let name_len = usize::from(u16::from_le_bytes([archive[cursor + 28], archive[cursor + 29]]));
        let extra_len =
            usize::from(u16::from_le_bytes([archive[cursor + 30], archive[cursor + 31]]));
        let comment_len =
            usize::from(u16::from_le_bytes([archive[cursor + 32], archive[cursor + 33]]));
        let external_attr = u32::from_le_bytes([
            archive[cursor + 38],
            archive[cursor + 39],
            archive[cursor + 40],
            archive[cursor + 41],
        ]);
        let local_header_offset = u32::from_le_bytes([
            archive[cursor + 42],
            archive[cursor + 43],
            archive[cursor + 44],
            archive[cursor + 45],
        ]);

        let name_start = cursor + CDIR_FIXED_SIZE;
        let name_end = name_start + name_len;
        let next_cursor = name_end + extra_len + comment_len;
        if next_cursor > end {
            return Err(CrewmateVetError::new(
                "invalid_bundle",
                "truncated central directory entry",
            ));
        }
        let filename = std::str::from_utf8(&archive[name_start..name_end])
            .map_err(|_| CrewmateVetError::new("invalid_bundle", "entry name is not valid UTF-8"))?
            .to_string();

        entries.push(CentralDirEntry {
            filename,
            flag_bits,
            compress_type,
            compressed_size,
            uncompressed_size,
            external_attr,
            local_header_offset,
        });
        cursor = next_cursor;
    }

    if entries.len() != usize::from(eocd.entries_total) {
        return Err(CrewmateVetError::new(
            "invalid_bundle",
            "central directory entry count disagrees with EOCD",
        ));
    }
    Ok(entries)
}

/// Full fail-closed structural & zip-bomb vet of a `.crewmate` / `.kirobot` archive byte buffer.
pub fn vet_crewmate_archive_bytes(data: &[u8]) -> Result<Vec<CentralDirEntry>, CrewmateVetError> {
    if data.is_empty() {
        return Err(CrewmateVetError::new(
            "invalid_bundle",
            "this is not a .kirobot file",
        ));
    }
    if data.len() > CREWMATE_FILE_MAX_BYTES {
        return Err(CrewmateVetError::new(
            "too_large",
            "the file is over 8 MiB",
        ));
    }
    let eocd = vet_zip_inventory_bytes(data, CREWMATE_ENTRY_MAX as u64, DEFAULT_MAX_CDIR_ENTRY_BYTES)
        .map_err(|exc| {
            let code = if exc.reason == ZipRejectReason::TooManyMembers {
                "too_many_entries"
            } else {
                "invalid_bundle"
            };
            CrewmateVetError::new(code, "this is not a .kirobot file")
        })?;
    let entries = parse_central_directory(data, &eocd)?;
    if entries.len() > CREWMATE_ENTRY_MAX {
        return Err(CrewmateVetError::new(
            "too_many_entries",
            "the file has more than 64 entries",
        ));
    }

    let mut seen_exact: HashSet<&str> = HashSet::with_capacity(entries.len());
    let mut seen_folded: HashSet<String> = HashSet::with_capacity(entries.len());
    for entry in &entries {
        let folded = entry.filename.to_lowercase();
        if !seen_exact.insert(entry.filename.as_str()) || !seen_folded.insert(folded) {
            return Err(CrewmateVetError::new(
                "invalid_bundle",
                "the file names one entry twice",
            ));
        }
    }

    let mut seen_json_slots: HashSet<&'static str> = HashSet::new();
    let mut has_avatar = false;
    let mut skill_folder_bytes: HashMap<String, u64> = HashMap::new();
    let mut total_unpacked: u64 = 0;

    for entry in &entries {
        let size = u64::from(entry.uncompressed_size);
        if is_crewmate_folder_marker(&entry.filename, size)? {
            continue;
        }
        let kind = classify_crewmate_entry(&entry.filename)?;
        if !is_plain_zip_file(&entry.filename, entry.flag_bits, entry.external_attr) {
            return Err(CrewmateVetError::new(
                "invalid_entry",
                format!("'{}' is not a plain file", prefix64(&entry.filename)),
            ));
        }
        if !matches!(entry.compress_type, ZIP_STORED | ZIP_DEFLATED) {
            return Err(CrewmateVetError::new(
                "invalid_bundle",
                format!(
                    "'{}' uses an unsupported compression",
                    prefix64(&entry.filename)
                ),
            ));
        }
        let cap = match &kind {
            CrewmateEntryKind::Json(name) => {
                if let Some(slot) = json_part_slot(name)
                    && !seen_json_slots.insert(slot)
                {
                    return Err(CrewmateVetError::new(
                        "invalid_bundle",
                        "the file holds more than one manifest",
                    ));
                }
                CREWMATE_JSON_MAX_BYTES
            }
            CrewmateEntryKind::Avatar(_) => {
                if has_avatar {
                    return Err(CrewmateVetError::new(
                        "invalid_bundle",
                        "the file holds more than one avatar",
                    ));
                }
                has_avatar = true;
                CREWMATE_AVATAR_MAX_BYTES
            }
            CrewmateEntryKind::Skill { skill, .. } => {
                let acc = skill_folder_bytes.entry(skill.clone()).or_insert(0);
                *acc = acc.saturating_add(size);
                if *acc > CREWMATE_SKILL_FOLDER_MAX_BYTES {
                    return Err(CrewmateVetError::new(
                        "too_large",
                        format!("skill '{skill}' is over 1 MiB"),
                    ));
                }
                CREWMATE_CARRIED_FILE_MAX_BYTES
            }
            CrewmateEntryKind::Script(_) => CREWMATE_CARRIED_FILE_MAX_BYTES,
        };
        if size > cap {
            return Err(CrewmateVetError::new(
                "too_large",
                format!("'{}' is over its size limit", prefix64(&entry.filename)),
            ));
        }
        total_unpacked = total_unpacked.saturating_add(size);
        if total_unpacked > CREWMATE_FILE_MAX_BYTES as u64 {
            return Err(CrewmateVetError::new(
                "too_large",
                "the file unpacks to over 8 MiB",
            ));
        }
    }

    if !seen_json_slots.contains("crewmate") {
        return Err(CrewmateVetError::new(
            "invalid_bundle",
            "the file has no kirobot.json",
        ));
    }
    if !seen_json_slots.contains("agent") {
        return Err(CrewmateVetError::new(
            "invalid_bundle",
            "the file has no agent.json",
        ));
    }

    Ok(entries)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn make_eocd(count: u16, cdir_size: u32, cdir_offset: u32, comment: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(EOCD_FIXED_SIZE + comment.len());
        out.extend_from_slice(EOCD_SIG);
        out.extend_from_slice(&0u16.to_le_bytes()); // disk number
        out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cdir_size.to_le_bytes());
        out.extend_from_slice(&cdir_offset.to_le_bytes());
        out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    fn build_synthetic_zip(specs: &[(&str, u16, u16, u32, u32)]) -> Vec<u8> {
        // specs: (name, flag_bits, compress_type, uncompressed_size, external_attr)
        let mut buf = Vec::new();
        let cdir_offset = 0u32;
        for &(name, flags, comp, size, ext_attr) in specs {
            let nb = name.as_bytes();
            buf.extend_from_slice(CDIR_HEADER_SIG);
            buf.extend_from_slice(&20u16.to_le_bytes()); // version made by
            buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
            buf.extend_from_slice(&flags.to_le_bytes());
            buf.extend_from_slice(&comp.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
            buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
            buf.extend_from_slice(&0u32.to_le_bytes()); // crc32
            buf.extend_from_slice(&size.to_le_bytes()); // compressed size
            buf.extend_from_slice(&size.to_le_bytes()); // uncompressed size
            buf.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
            buf.extend_from_slice(&0u16.to_le_bytes()); // comment len
            buf.extend_from_slice(&0u16.to_le_bytes()); // disk start
            buf.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            buf.extend_from_slice(&ext_attr.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes()); // local header offset
            buf.extend_from_slice(nb);
        }
        let cdir_size = buf.len() as u32;
        let eocd = make_eocd(specs.len() as u16, cdir_size, cdir_offset, &[]);
        buf.extend_from_slice(&eocd);
        buf
    }

    #[test]
    fn eocd_vetting_matches_python_fail_closed_rules() {
        assert_eq!(
            vet_zip_inventory_bytes(b"not a zip", 64, DEFAULT_MAX_CDIR_ENTRY_BYTES)
                .unwrap_err()
                .reason,
            ZipRejectReason::MissingEocd
        );
        assert_eq!(
            vet_zip_inventory_bytes(b"PK\x05\x06short", 64, DEFAULT_MAX_CDIR_ENTRY_BYTES)
                .unwrap_err()
                .reason,
            ZipRejectReason::TruncatedEocd
        );
        // EOCD outside the 65557-byte tail window is ignored (missing_eocd)
        let mut outside = make_eocd(1, 100, 0, &[]);
        outside.resize(outside.len() + TAIL_WINDOW + 1, b'A');
        assert_eq!(
            vet_zip_inventory_bytes(&outside, 64, DEFAULT_MAX_CDIR_ENTRY_BYTES)
                .unwrap_err()
                .reason,
            ZipRejectReason::MissingEocd
        );
        // ZIP64 saturation sentinels refused
        assert_eq!(
            vet_zip_inventory_bytes(&make_eocd(0xFFFF, 100, 0, &[]), 64, 512)
                .unwrap_err()
                .reason,
            ZipRejectReason::Zip64Saturated
        );
        assert_eq!(
            vet_zip_inventory_bytes(&make_eocd(1, 0xFFFF_FFFF, 0, &[]), 64, 512)
                .unwrap_err()
                .reason,
            ZipRejectReason::Zip64Saturated
        );
        // Binding cdir_size cap checked before count
        assert_eq!(
            vet_zip_inventory_bytes(&make_eocd(2, 64 * 512 + 1, 0, &[]), 64, 512)
                .unwrap_err()
                .reason,
            ZipRejectReason::CdirTooLarge
        );
        assert_eq!(
            vet_zip_inventory_bytes(&make_eocd(65, 100, 0, &[]), 64, 512)
                .unwrap_err()
                .reason,
            ZipRejectReason::TooManyMembers
        );
        let ok = vet_zip_inventory_bytes(&make_eocd(64, 64 * 512, 0, &[]), 64, 512).unwrap();
        assert_eq!(ok.entries_total, 64);
        assert_eq!(ok.cdir_size, 64 * 512);
    }

    #[test]
    fn crewmate_path_traversal_device_names_and_symlinks_rejected() {
        assert_eq!(
            classify_crewmate_entry("../etc/passwd").unwrap_err().code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("/etc/passwd").unwrap_err().code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("skills\\a\\SKILL.md")
                .unwrap_err()
                .code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("C:agent.json").unwrap_err().code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("skills/CON/SKILL.md")
                .unwrap_err()
                .code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("crons/nul.py").unwrap_err().code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("crons/run.sh").unwrap_err().code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("skills/foo./SKILL.md")
                .unwrap_err()
                .code,
            "invalid_path"
        );
        assert_eq!(
            classify_crewmate_entry("skills/my-skill/SKILL.md").unwrap(),
            CrewmateEntryKind::Skill {
                skill: "my-skill".into(),
                file: "SKILL.md".into(),
            }
        );
        assert!(is_plain_zip_file("agent.json", 0, 0o100644 << 16));
        assert!(!is_plain_zip_file("agent.json", 1, 0o100644 << 16)); // encrypted
        assert!(!is_plain_zip_file("agent.json", 0, 0o120777 << 16)); // symlink
        assert!(!is_plain_zip_file("skills/", 0, 0o040755 << 16)); // dir
        assert!(is_crewmate_folder_marker("skills/helper/", 0).unwrap());
        assert!(!is_crewmate_folder_marker("skills/helper/", 10).unwrap());
    }

    #[test]
    fn crewmate_archive_vets_valid_and_blocks_zip_bombs_and_duplicates() {
        let valid = build_synthetic_zip(&[
            ("kirobot.json", 0, ZIP_DEFLATED, 512, 0o100644 << 16),
            ("agent.json", 0, ZIP_STORED, 1024, 0),
            ("skills/", 0, ZIP_STORED, 0, 0o040755 << 16),
            ("skills/helper/", 0, ZIP_STORED, 0, 0o040755 << 16),
            ("skills/helper/SKILL.md", 0, ZIP_DEFLATED, 2048, 0o100644 << 16),
            ("crons/check.py", 0, ZIP_DEFLATED, 400, 0o100644 << 16),
        ]);
        let entries = vet_crewmate_archive_bytes(&valid).unwrap();
        assert_eq!(entries.len(), 6);

        // Casefold duplicate rejected
        let dup = build_synthetic_zip(&[
            ("kirobot.json", 0, ZIP_STORED, 100, 0),
            ("AGENT.JSON", 0, ZIP_STORED, 100, 0),
            ("agent.json", 0, ZIP_STORED, 100, 0),
        ]);
        assert_eq!(
            vet_crewmate_archive_bytes(&dup).unwrap_err().code,
            "invalid_bundle"
        );

        // Zip-bomb: JSON entry > 64 KiB rejected
        let bomb = build_synthetic_zip(&[
            ("kirobot.json", 0, ZIP_DEFLATED, 100, 0),
            ("agent.json", 0, ZIP_DEFLATED, (CREWMATE_JSON_MAX_BYTES + 1) as u32, 0),
        ]);
        assert_eq!(
            vet_crewmate_archive_bytes(&bomb).unwrap_err().code,
            "too_large"
        );

        // Unsupported compression method (bzip2 = 12) rejected
        let bzip = build_synthetic_zip(&[
            ("kirobot.json", 0, 12, 100, 0),
            ("agent.json", 0, ZIP_STORED, 100, 0),
        ]);
        assert_eq!(
            vet_crewmate_archive_bytes(&bzip).unwrap_err().code,
            "invalid_bundle"
        );
    }
}
