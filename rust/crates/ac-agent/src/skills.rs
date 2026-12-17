//! `SKILL.md` discovery (`MAX_DEPTH = 6`), YAML frontmatter parser, `<available_skills>` XML
//! catalog renderer, and workspace-jailed `<skill_content>` loader.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use ac_ported_kirocrew::skills_dedupe::{
    build_dedupe_prompt, parse_dedupe_verdict, DedupeVerdict, SkillMetaSummary,
};
use ac_ported_zcode::gated::skill_scan_policy::{
    should_walk_skill_directory_entry, MAX_SKILL_SCAN_DEPTH, SKILL_FILE_NAME,
};
use ac_sandbox::{neutralize_prompt_injection_markers, WorkspaceJail};
use serde::{Deserialize, Serialize};

pub const MAX_DEPTH: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredSkill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub relative_path: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub body: String,
}

/// Parses YAML frontmatter delimited by leading `---` and closing `---`.
pub fn parse_skill_frontmatter(raw: &str) -> ParsedFrontmatter {
    let normalized = raw.replace("\r\n", "\n");
    let trimmed_start = normalized.trim_start_matches('\u{feff}');
    let Some((first_line, rest)) = trimmed_start.split_once('\n') else {
        return ParsedFrontmatter {
            name: None,
            description: None,
            body: normalized,
        };
    };
    if first_line.trim() != "---" {
        return ParsedFrontmatter {
            name: None,
            description: None,
            body: normalized,
        };
    }

    let Some(end_idx) = find_frontmatter_end(rest) else {
        return ParsedFrontmatter {
            name: None,
            description: None,
            body: normalized,
        };
    };

    let yaml_block = &rest[..end_idx];
    let after_delim = &rest[end_idx..];
    let body = match after_delim.split_once('\n') {
        Some((_, tail)) => tail.trim_start_matches('\n').to_string(),
        None => String::new(),
    };

    let mut name = None;
    let mut description = None;
    let mut current_multiline_key: Option<&str> = None;
    let mut multiline_buf = String::new();

    for line in yaml_block.lines() {
        if let Some(key) = current_multiline_key {
            if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
                if !multiline_buf.is_empty() {
                    multiline_buf.push(' ');
                }
                multiline_buf.push_str(line.trim());
                continue;
            } else {
                let finished = multiline_buf.trim().to_string();
                match key {
                    "name" => name = Some(finished),
                    "description" => description = Some(finished),
                    _ => {}
                }
                multiline_buf.clear();
                current_multiline_key = None;
            }
        }

        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if val == "|" || val == ">" || val == "|-" || val == ">-" {
                if key == "name" || key == "description" {
                    current_multiline_key = Some(key);
                    multiline_buf.clear();
                }
                continue;
            }
            let cleaned = unquote_yaml_scalar(val);
            match key {
                "name" if !cleaned.is_empty() => name = Some(cleaned),
                "description" if !cleaned.is_empty() => description = Some(cleaned),
                _ => {}
            }
        }
    }

    if let Some(key) = current_multiline_key {
        let finished = multiline_buf.trim().to_string();
        if !finished.is_empty() {
            match key {
                "name" => name = Some(finished),
                "description" => description = Some(finished),
                _ => {}
            }
        }
    }

    ParsedFrontmatter {
        name,
        description,
        body,
    }
}

fn find_frontmatter_end(s: &str) -> Option<usize> {
    let mut offset = 0usize;
    for line in s.split_inclusive('\n') {
        let stripped = line.trim();
        if stripped == "---" {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

fn unquote_yaml_scalar(val: &str) -> String {
    let s = val.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"'))
            || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn scan_dir_recursive(
    dir: &Path,
    workspace_root: &Path,
    depth: usize,
    out: &mut BTreeMap<String, DiscoveredSkill>,
) {
    let effective_max_depth = MAX_DEPTH.min(MAX_SKILL_SCAN_DEPTH);
    if depth > effective_max_depth || !dir.is_dir() {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry_res in entries {
        let Ok(entry) = entry_res else { continue };
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            if !should_walk_skill_directory_entry(&name_str) {
                continue;
            }
            scan_dir_recursive(&path, workspace_root, depth + 1, out);
        } else if ft.is_file() && name_str == SKILL_FILE_NAME {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let parsed = parse_skill_frontmatter(&raw);
            let fallback_name = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "unnamed-skill".to_string());
            let skill_name = parsed
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(fallback_name);
            let description = parsed
                .description
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Workspace skill".to_string());

            let rel = path
                .strip_prefix(workspace_root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");

            let key = skill_name.trim().to_ascii_lowercase();
            out.entry(key).or_insert(DiscoveredSkill {
                name: neutralize_prompt_injection_markers(skill_name.trim()),
                description: neutralize_prompt_injection_markers(description.trim()),
                path,
                relative_path: rel,
                active: false,
            });
        }
    }
}

fn scan_disk_skills(
    workspace_root: &Path,
    extra_dirs: &[PathBuf],
) -> BTreeMap<String, DiscoveredSkill> {
    let mut found = BTreeMap::new();
    let candidate_roots = [
        workspace_root.join(".androidcode").join("skills"),
        workspace_root.join(".agents").join("skills"),
        workspace_root.join(".claude").join("skills"),
        workspace_root.join("skills"),
    ];

    for root in candidate_roots {
        if root.is_dir() {
            scan_dir_recursive(&root, workspace_root, 0, &mut found);
        }
    }

    for extra in extra_dirs {
        if extra.is_dir() {
            scan_dir_recursive(extra, workspace_root, 0, &mut found);
        }
    }

    // Also allow top-level SKILL.md discovery inside workspace up to MAX_DEPTH
    scan_dir_recursive(workspace_root, workspace_root, 0, &mut found);

    found
}

/// Scans standard workspace skill locations up to `MAX_DEPTH = 6` for `SKILL.md` files
/// and merges all bundled built-in plugin skills (workspace skills take precedence on name collision).
pub fn scan_skills(workspace_root: &Path) -> Vec<DiscoveredSkill> {
    scan_skills_with_extra_dirs(workspace_root, &[])
}

/// Scans standard workspace skill locations plus additional plugin skill directories,
/// merging all bundled built-in plugin skills (workspace skills take precedence on collision).
pub fn scan_skills_with_extra_dirs(
    workspace_root: &Path,
    extra_dirs: &[PathBuf],
) -> Vec<DiscoveredSkill> {
    let mut found = scan_disk_skills(workspace_root, extra_dirs);

    for bundled in crate::builtin_plugins::builtin_bundled_skills() {
        let key = bundled.name.to_ascii_lowercase();
        found.entry(key).or_insert_with(|| DiscoveredSkill {
            name: bundled.name.to_string(),
            description: neutralize_prompt_injection_markers(bundled.description),
            path: PathBuf::from(format!("builtin://{}/SKILL.md", bundled.name)),
            relative_path: format!("builtin:{}/{}", bundled.plugin_id, bundled.name),
            active: false,
        });
    }

    found.into_values().collect()
}

/// Formats a human-readable list of discovered workspace and built-in skills for `/skills`.
pub fn render_skills_list_report(workspace_root: &Path, active_skill_names: &[String]) -> String {
    render_skills_list_report_with_extra_dirs(workspace_root, &[], active_skill_names)
}

/// Formats a human-readable list of discovered workspace, plugin-dir, and built-in skills.
pub fn render_skills_list_report_with_extra_dirs(
    workspace_root: &Path,
    extra_dirs: &[PathBuf],
    active_skill_names: &[String],
) -> String {
    let skills = scan_skills_with_extra_dirs(workspace_root, extra_dirs);
    if skills.is_empty() {
        return "No skills discovered.".to_string();
    }
    let workspace_count = skills
        .iter()
        .filter(|s| !s.relative_path.starts_with("builtin:"))
        .count();
    let builtin_count = skills.len().saturating_sub(workspace_count);
    let mut out = format!(
        "Available skills ({} total: {} workspace, {} built-in):\n",
        skills.len(),
        workspace_count,
        builtin_count
    );
    for s in skills {
        let is_active = active_skill_names
            .iter()
            .any(|a| a.eq_ignore_ascii_case(&s.name));
        let marker = if is_active { " [active]" } else { "" };
        out.push_str(&format!(
            "- {}{marker} ({}): {}\n",
            s.name, s.relative_path, s.description
        ));
    }
    out.push_str("Use `/skill <name>` or the `use_skill` tool to activate a skill.");
    out
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Renders discovered skills into the canonical `<available_skills>` XML catalog block.
pub fn render_available_skills_xml(skills: &[DiscoveredSkill]) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let mut out = String::from("<available_skills>\n");
    for s in skills {
        out.push_str("  <skill>\n");
        out.push_str(&format!("    <name>{}</name>\n", xml_escape(&s.name)));
        out.push_str(&format!(
            "    <description>{}</description>\n",
            xml_escape(&s.description)
        ));
        out.push_str(&format!(
            "    <location>{}</location>\n",
            xml_escape(&s.relative_path)
        ));
        out.push_str("  </skill>\n");
    }
    out.push_str("</available_skills>");
    out
}

/// Loads a named skill from the workspace (jailed inside `workspace_root`) and wraps its
/// sanitized markdown body in `<skill_content name="...">...</skill_content>`.
pub fn load_skill_content(workspace_root: &Path, skill_name: &str) -> Result<String, String> {
    load_skill_content_with_extra_dirs(workspace_root, skill_name, &[])
}

/// Loads a named skill from standard workspace dirs, plugin-provided skill directories,
/// or bundled built-in plugin skills (workspace skills always take precedence on collision).
pub fn load_skill_content_with_extra_dirs(
    workspace_root: &Path,
    skill_name: &str,
    extra_dirs: &[PathBuf],
) -> Result<String, String> {
    let disk_skills = scan_disk_skills(workspace_root, extra_dirs);
    load_skill_content_from(disk_skills, Some(workspace_root), skill_name, extra_dirs)
}

/// FIX-3 (I-5): `use_skill` on a workspace without `LOCAL_FS`. Workspace skills are discovered on
/// the HOST through `WorkspaceFs`; the local placeholder directory is never scanned. Plugin skill
/// directories and bundled built-in skills belong to the app, so they still come from the app side.
pub async fn load_skill_content_remote(
    fs: &dyn ac_backend::WorkspaceFs,
    skill_name: &str,
    extra_dirs: &[PathBuf],
) -> Result<String, String> {
    let trimmed = skill_name.trim();
    let remote = scan_remote_skills(fs).await;
    if let Some((name, rel, raw)) = remote.get(&trimmed.to_ascii_lowercase()) {
        let parsed = parse_skill_frontmatter(raw);
        let safe_body = neutralize_prompt_injection_markers(parsed.body.trim());
        return Ok(format!(
            "<skill_content name=\"{}\" location=\"{}\">\n{}\n</skill_content>",
            xml_escape(name),
            xml_escape(rel),
            safe_body
        ));
    }
    let mut app_skills = BTreeMap::new();
    for extra in extra_dirs {
        if extra.is_dir() {
            scan_dir_recursive(extra, Path::new(""), 0, &mut app_skills);
        }
    }
    load_skill_content_from(app_skills, None, skill_name, extra_dirs)
}

/// Upper bound on remote `SKILL.md` files read per lookup (each read is an SFTP round trip).
const MAX_REMOTE_SKILLS: usize = 200;

/// Returns `lowercase name -> (display name, workspace-relative path, raw SKILL.md)` for the skill
/// roots of the host workspace. Unreadable roots or files are skipped, like the local scan.
async fn scan_remote_skills(
    fs: &dyn ac_backend::WorkspaceFs,
) -> BTreeMap<String, (String, String, String)> {
    let mut out: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let roots = [
        ".androidcode/skills",
        ".agents/skills",
        ".claude/skills",
        "skills",
    ];
    let depth = MAX_DEPTH.min(MAX_SKILL_SCAN_DEPTH) as u8;
    let mut reads = 0usize;
    for root in roots {
        let Ok(root_path) = ac_backend::WsPath::parse(root) else {
            continue;
        };
        let Ok(entries) = fs.list(&root_path, depth).await else {
            continue;
        };
        let mut files: Vec<ac_backend::FsEntry> = entries
            .into_iter()
            .filter(|e| !e.is_dir && !e.is_symlink)
            .filter(|e| {
                let mut parts: Vec<&str> = e.path.as_str().split('/').collect();
                let last = parts.pop().unwrap_or_default();
                last == SKILL_FILE_NAME
                    && parts
                        .iter()
                        .skip(root.split('/').count())
                        .all(|c| should_walk_skill_directory_entry(c))
            })
            .collect();
        files.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
        for entry in files {
            if reads >= MAX_REMOTE_SKILLS {
                return out;
            }
            reads += 1;
            let Ok(bytes) = fs.read(&entry.path).await else {
                continue;
            };
            let raw = String::from_utf8_lossy(&bytes).into_owned();
            let parsed = parse_skill_frontmatter(&raw);
            let rel = entry.path.as_str().to_string();
            let fallback_name = rel
                .rsplit('/')
                .nth(1)
                .unwrap_or("unnamed-skill")
                .to_string();
            let name = parsed
                .name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(fallback_name);
            let name = neutralize_prompt_injection_markers(name.trim());
            out.entry(name.to_ascii_lowercase())
                .or_insert((name, rel, raw));
        }
    }
    out
}

fn load_skill_content_from(
    disk_skills: BTreeMap<String, DiscoveredSkill>,
    workspace_root: Option<&Path>,
    skill_name: &str,
    extra_dirs: &[PathBuf],
) -> Result<String, String> {
    let trimmed = skill_name.trim();
    let direct_disk = disk_skills
        .values()
        .find(|s| s.name.eq_ignore_ascii_case(trimmed))
        .cloned();

    let resolved_disk = match direct_disk {
        Some(found) => Some(found),
        None => crate::builtin_plugins::find_builtin_skill(trimmed).and_then(|bundled| {
            disk_skills
                .values()
                .find(|s| s.name.eq_ignore_ascii_case(bundled.name))
                .cloned()
        }),
    };

    if let Some(skill) = resolved_disk {
        let canonical = if workspace_root.is_none()
            || extra_dirs.iter().any(|d| skill.path.starts_with(d))
        {
            std::fs::canonicalize(&skill.path)
                .map_err(|e| format!("failed to canonicalize plugin skill '{}': {e}", skill.name))?
        } else {
            let jail = WorkspaceJail::new(
                workspace_root
                    .unwrap_or_else(|| Path::new(""))
                    .to_path_buf(),
                Vec::new(),
            )
            .map_err(|e| format!("workspace jail error: {e}"))?;
            jail.resolve_in_workspace(&skill.path)
                .map_err(|e| format!("skill path rejected by workspace jail: {e}"))?
        };

        let raw = std::fs::read_to_string(&canonical)
            .map_err(|e| format!("failed to read skill '{}': {e}", skill.name))?;
        let parsed = parse_skill_frontmatter(&raw);
        let safe_body = neutralize_prompt_injection_markers(parsed.body.trim());

        return Ok(format!(
            "<skill_content name=\"{}\" location=\"{}\">\n{}\n</skill_content>",
            xml_escape(&skill.name),
            xml_escape(&skill.relative_path),
            safe_body
        ));
    }

    if let Some(bundled) = crate::builtin_plugins::find_builtin_skill(trimmed) {
        let location = format!("builtin:{}/{}", bundled.plugin_id, bundled.name);
        let safe_body = neutralize_prompt_injection_markers(bundled.instructions.trim());
        return Ok(format!(
            "<skill_content name=\"{}\" location=\"{}\">\n{}\n</skill_content>",
            xml_escape(bundled.name),
            xml_escape(&location),
            safe_body
        ));
    }

    Err(format!(
        "skill '{skill_name}' not found in workspace or built-in plugins"
    ))
}

/// Builds a compact KiroCrew metadata-only skill deduplication judge prompt comparing a new
/// candidate against all currently discovered workspace & built-in skills.
pub fn build_skill_dedupe_prompt(
    candidate_name: &str,
    candidate_description: &str,
    candidate_triggers: &str,
    existing: &[DiscoveredSkill],
) -> String {
    let candidate = SkillMetaSummary {
        key: candidate_name.trim().to_string(),
        description: candidate_description.trim().to_string(),
        triggers: candidate_triggers.trim().to_string(),
    };
    let summaries: Vec<SkillMetaSummary> = existing
        .iter()
        .map(|s| SkillMetaSummary {
            key: s.name.clone(),
            description: s.description.clone(),
            triggers: s.relative_path.clone(),
        })
        .collect();
    build_dedupe_prompt(&candidate, &summaries)
}

/// Parses a deduplication judge reply (`NONE` / `DUP <key>` / `UPDATE <key>`) against the
/// discovered skill keys using `ac_ported_kirocrew::skills_dedupe::parse_dedupe_verdict`.
pub fn parse_skill_dedupe_verdict(
    judge_output: &str,
    existing: &[DiscoveredSkill],
) -> DedupeVerdict {
    let keys: Vec<&str> = existing.iter().map(|s| s.name.as_str()).collect();
    parse_dedupe_verdict(judge_output, &keys)
}

/// Applies a deduplication verdict (`New`, `Dup`, `Update`) to a discovered skills list.
pub fn apply_skill_dedupe_verdict(
    mut existing: Vec<DiscoveredSkill>,
    candidate: DiscoveredSkill,
    verdict: &DedupeVerdict,
) -> Vec<DiscoveredSkill> {
    match verdict {
        DedupeVerdict::New => {
            if !existing
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&candidate.name))
            {
                existing.push(candidate);
            }
        }
        DedupeVerdict::Dup(_) => {}
        DedupeVerdict::Update(target_key) => {
            if let Some(slot) = existing
                .iter_mut()
                .find(|s| s.name.eq_ignore_ascii_case(target_key))
            {
                slot.description = candidate.description;
                slot.path = candidate.path;
                slot.relative_path = candidate.relative_path;
            } else {
                existing.push(candidate);
            }
        }
    }
    existing
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalPromptMention {
    Skill { name: String, path: String },
    Plugin { label: String, plugin_id: String },
    Session { label: String, session_id: String },
    File { label: String, path: String },
}

fn unescape_md_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
                continue;
            }
        }
        out.push(c);
    }
    out
}

fn unescape_md_dest(raw: &str) -> String {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or(trimmed);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek() {
                if matches!(next, '\\' | '(' | ')' | '[' | ']' | '<' | '>') {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

fn has_external_url_scheme(dest: &str) -> bool {
    let lower = dest.trim().to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
}

fn is_local_file_destination(dest: &str) -> bool {
    let d = dest.trim();
    if d.is_empty() || d.starts_with("//") || has_external_url_scheme(d) {
        return false;
    }
    if d.starts_with("./") || d.starts_with("../") || d.starts_with('/') {
        return true;
    }
    let bytes = d.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\')
}

fn parse_md_link_at(text: &str, start: usize) -> Option<(usize, String, String)> {
    let bytes = text.as_bytes();
    if bytes.get(start).copied() != Some(b'[') {
        return None;
    }
    let mut i = start + 1;
    let mut label_end = None;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b']' {
            label_end = Some(i);
            break;
        }
        if bytes[i] == b'\n' {
            return None;
        }
        i += 1;
    }
    let label_end = label_end?;
    if bytes.get(label_end + 1).copied() != Some(b'(') {
        return None;
    }
    let dest_start = label_end + 2;
    let mut j = dest_start;
    let angle = bytes.get(j).copied() == Some(b'<');
    if angle {
        j += 1;
        while j < bytes.len() {
            if bytes[j] == b'\\' && j + 1 < bytes.len() {
                j += 2;
                continue;
            }
            if bytes[j] == b'>' {
                if bytes.get(j + 1).copied() == Some(b')') {
                    let raw_label = &text[start + 1..label_end];
                    let raw_dest = &text[dest_start..=j];
                    return Some((
                        j + 2,
                        unescape_md_label(raw_label),
                        unescape_md_dest(raw_dest),
                    ));
                }
                return None;
            }
            if bytes[j] == b'\n' {
                return None;
            }
            j += 1;
        }
        return None;
    }

    while j < bytes.len() {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
            continue;
        }
        if bytes[j] == b')' {
            let raw_label = &text[start + 1..label_end];
            let raw_dest = &text[dest_start..j];
            return Some((
                j + 1,
                unescape_md_label(raw_label),
                unescape_md_dest(raw_dest),
            ));
        }
        if bytes[j] == b'\n' {
            return None;
        }
        j += 1;
    }
    None
}

fn classify_canonical_link(label: &str, dest: &str) -> Option<(CanonicalPromptMention, String)> {
    let dest_trimmed = dest.trim();
    if label.is_empty() || dest_trimmed.is_empty() {
        return None;
    }
    if let Some(sid) = dest_trimmed.strip_prefix('#') {
        if (sid.starts_with("sess_") || sid.starts_with("session_") || sid.starts_with("ses_"))
            && sid
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            let clean = label.strip_prefix('#').unwrap_or(label).trim().to_string();
            return Some((
                CanonicalPromptMention::Session {
                    label: clean.clone(),
                    session_id: sid.to_string(),
                },
                clean,
            ));
        }
        return None;
    }
    if let Some(plugin_id) = dest_trimmed.strip_prefix("plugin://") {
        if !plugin_id.is_empty()
            && plugin_id.len() <= 256
            && plugin_id.contains('@')
            && plugin_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
        {
            let clean = label.strip_prefix('@').unwrap_or(label).trim().to_string();
            return Some((
                CanonicalPromptMention::Plugin {
                    label: clean.clone(),
                    plugin_id: plugin_id.to_string(),
                },
                clean,
            ));
        }
        return None;
    }
    if let Some(skill_raw) = label.strip_prefix('$') {
        let skill_name = skill_raw.trim();
        if !skill_name.is_empty() && !has_external_url_scheme(dest_trimmed) {
            return Some((
                CanonicalPromptMention::Skill {
                    name: skill_name.to_string(),
                    path: dest_trimmed.to_string(),
                },
                skill_name.to_string(),
            ));
        }
        return None;
    }
    if is_local_file_destination(dest_trimmed) {
        let clean = label.strip_prefix('@').unwrap_or(label).trim().to_string();
        if !dest_trimmed.ends_with('/') && !dest_trimmed.ends_with('\\') {
            return Some((
                CanonicalPromptMention::File {
                    label: clean.clone(),
                    path: dest_trimmed.to_string(),
                },
                clean,
            ));
        }
        return None;
    }
    None
}

/// Extracts canonical ZCode prompt mentions (`[$skill](dest)`, `[@plugin](plugin://id)`,
/// `[#session](#sess_...)`, `[file](./path)`) plus standalone inline `$skill` tokens.
pub fn extract_canonical_prompt_mentions(text: &str) -> Vec<CanonicalPromptMention> {
    let mut mentions = Vec::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    let mut plain_ranges: Vec<(usize, usize)> = Vec::new();
    let mut plain_start = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some((next_idx, label, dest)) = parse_md_link_at(text, i) {
                if let Some((mention, _)) = classify_canonical_link(&label, &dest) {
                    if i > plain_start {
                        plain_ranges.push((plain_start, i));
                    }
                    mentions.push(mention);
                    i = next_idx;
                    plain_start = next_idx;
                    continue;
                }
            }
        }
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }
    if plain_start < bytes.len() {
        plain_ranges.push((plain_start, bytes.len()));
    }

    for (start, end) in plain_ranges {
        let slice = &text[start..end];
        for raw_token in slice.split_whitespace() {
            let Some(after_dollar) = raw_token.strip_prefix('$') else {
                continue;
            };
            let candidate = after_dollar.trim_end_matches(|c: char| {
                matches!(c, ',' | ';' | ':' | '.' | ')' | ']' | '}' | '!' | '?')
            });
            if candidate.len() >= 2
                && candidate
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && candidate
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                mentions.push(CanonicalPromptMention::Skill {
                    name: candidate.to_string(),
                    path: String::new(),
                });
            }
        }
    }

    mentions
}

/// Replaces canonical mention markdown links with their clean human-readable labels for session
/// titles and compact previews while leaving normal web URLs untouched.
pub fn render_mention_markdown_as_plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some((next_idx, label, dest)) = parse_md_link_at(text, i) {
                if let Some((_, display)) = classify_canonical_link(&label, &dest) {
                    out.push_str(&display);
                    i = next_idx;
                    continue;
                }
                if dest.starts_with("zcode-element://")
                    || (is_local_file_destination(&dest)
                        && (dest.ends_with('/') || dest.ends_with('\\')))
                {
                    let clean = label.strip_prefix('@').unwrap_or(&label).trim();
                    out.push_str(clean);
                    i = next_idx;
                    continue;
                }
            }
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod canonical_mention_tests {
    use super::*;

    #[test]
    fn extracts_canonical_skill_plugin_file_session_and_ignores_web_links() {
        let prompt = "[$plugin-creator](builtin:plugin-creator/plugin-creator) [@Design](plugin://design@zcode-plugins-official) [anim.py](./src/anim.py) [#Old Chat](#sess_42) [Docs](https://example.com) [$100](https://shop.example) $code-review";
        let mentions = extract_canonical_prompt_mentions(prompt);
        assert_eq!(
            mentions,
            vec![
                CanonicalPromptMention::Skill {
                    name: "plugin-creator".into(),
                    path: "builtin:plugin-creator/plugin-creator".into(),
                },
                CanonicalPromptMention::Plugin {
                    label: "Design".into(),
                    plugin_id: "design@zcode-plugins-official".into(),
                },
                CanonicalPromptMention::File {
                    label: "anim.py".into(),
                    path: "./src/anim.py".into(),
                },
                CanonicalPromptMention::Session {
                    label: "Old Chat".into(),
                    session_id: "sess_42".into(),
                },
                CanonicalPromptMention::Skill {
                    name: "code-review".into(),
                    path: String::new(),
                },
            ]
        );
    }

    #[test]
    fn renders_clean_plain_text_for_session_titles() {
        let rendered = render_mention_markdown_as_plain_text(
            "[$plugin-creator](builtin:plugin-creator/plugin-creator) tạo plugin mới với [@Design](plugin://design@zcode-plugins-official)",
        );
        assert_eq!(rendered, "plugin-creator tạo plugin mới với Design");

        let with_url = render_mention_markdown_as_plain_text("Xem [Google](https://google.com)");
        assert_eq!(with_url, "Xem [Google](https://google.com)");
    }
}
