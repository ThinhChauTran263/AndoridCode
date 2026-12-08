//! `SKILL.md` discovery (`MAX_DEPTH = 6`), YAML frontmatter parser, `<available_skills>` XML
//! catalog renderer, and workspace-jailed `<skill_content>` loader.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

/// Scans standard workspace skill locations up to `MAX_DEPTH = 6` for `SKILL.md` files.
pub fn scan_skills(workspace_root: &Path) -> Vec<DiscoveredSkill> {
    scan_skills_with_extra_dirs(workspace_root, &[])
}

/// Scans standard workspace skill locations plus additional plugin skill directories.
pub fn scan_skills_with_extra_dirs(
    workspace_root: &Path,
    extra_dirs: &[PathBuf],
) -> Vec<DiscoveredSkill> {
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

    found.into_values().collect()
}

/// Formats a human-readable list of discovered workspace skills for the `/skills` command.
pub fn render_skills_list_report(workspace_root: &Path, active_skill_names: &[String]) -> String {
    let skills = scan_skills(workspace_root);
    if skills.is_empty() {
        return "No SKILL.md files discovered in workspace (checked .androidcode/skills, .agents/skills, .claude/skills, skills/).".to_string();
    }
    let mut out = format!("Available workspace skills ({}):\n", skills.len());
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

/// Loads a named skill from standard workspace dirs or plugin-provided skill directories.
pub fn load_skill_content_with_extra_dirs(
    workspace_root: &Path,
    skill_name: &str,
    extra_dirs: &[PathBuf],
) -> Result<String, String> {
    let skills = scan_skills_with_extra_dirs(workspace_root, extra_dirs);
    let skill = skills
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(skill_name.trim()))
        .ok_or_else(|| format!("skill '{skill_name}' not found in workspace"))?;

    let canonical = if extra_dirs.iter().any(|d| skill.path.starts_with(d)) {
        std::fs::canonicalize(&skill.path)
            .map_err(|e| format!("failed to canonicalize plugin skill '{}': {e}", skill.name))?
    } else {
        let jail = WorkspaceJail::new(workspace_root.to_path_buf(), Vec::new())
            .map_err(|e| format!("workspace jail error: {e}"))?;
        jail.resolve_in_workspace(&skill.path)
            .map_err(|e| format!("skill path rejected by workspace jail: {e}"))?
    };

    let raw = std::fs::read_to_string(&canonical)
        .map_err(|e| format!("failed to read skill '{}': {e}", skill.name))?;
    let parsed = parse_skill_frontmatter(&raw);
    let safe_body = neutralize_prompt_injection_markers(parsed.body.trim());

    Ok(format!(
        "<skill_content name=\"{}\" location=\"{}\">\n{}\n</skill_content>",
        xml_escape(&skill.name),
        xml_escape(&skill.relative_path),
        safe_body
    ))
}
