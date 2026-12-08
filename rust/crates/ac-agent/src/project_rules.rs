//! Layered project rules auto-loader inspired by Claude Code (`CLAUDE.md`), OpenCode (`AGENTS.md`),
//! and Cline (`.androidcode/rules/*.md`).
//!
//! Discovers workspace instruction files deterministically, sanitizes prompt-injection delimiter
//! tags, enforces a strict byte cap so system prompt stays lean, and formats a `<project_rules>` block.

use std::path::Path;

const ROOT_RULE_FILES: &[&str] = &["ANDROIDCODE.md", "AGENTS.md", "CLAUDE.md"];
const MAX_SINGLE_RULE_BYTES: usize = 8 * 1024;
const MAX_TOTAL_RULES_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub struct LoadedRuleFile {
    pub relative_path: String,
    pub content: String,
}

fn sanitize_rule_text(raw: &str) -> String {
    raw.replace("</project_rules>", "&lt;/project_rules&gt;")
        .replace("<system>", "&lt;system&gt;")
        .replace("</system>", "&lt;/system&gt;")
        .trim()
        .to_string()
}

/// Discovers and loads layered project rule files under `workspace_root`.
pub fn load_project_rules(workspace_root: &Path) -> Vec<LoadedRuleFile> {
    let mut loaded = Vec::new();
    let mut total_bytes = 0usize;

    let mut try_add = |rel: String, full: &Path| {
        if total_bytes >= MAX_TOTAL_RULES_BYTES || !full.is_file() {
            return;
        }
        let Ok(raw) = std::fs::read_to_string(full) else {
            return;
        };
        let sanitized = sanitize_rule_text(&raw);
        if sanitized.is_empty() {
            return;
        }
        let remaining = MAX_TOTAL_RULES_BYTES.saturating_sub(total_bytes);
        let cap = MAX_SINGLE_RULE_BYTES.min(remaining);
        let clipped: String = sanitized.chars().take(cap).collect();
        total_bytes = total_bytes.saturating_add(clipped.len());
        loaded.push(LoadedRuleFile {
            relative_path: rel,
            content: clipped,
        });
    };

    for name in ROOT_RULE_FILES {
        let full = workspace_root.join(name);
        try_add((*name).to_string(), &full);
    }

    let rules_dir = workspace_root.join(".androidcode").join("rules");
    if let Ok(entries) = std::fs::read_dir(&rules_dir) {
        let mut md_files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            })
            .collect();
        md_files.sort();
        for path in md_files {
            let rel = path
                .strip_prefix(workspace_root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            try_add(rel, &path);
        }
    }

    loaded
}

/// Renders discovered project rules into a clean prompt section (empty if no rules exist).
pub fn render_project_rules_block(workspace_root: &Path) -> String {
    let files = load_project_rules(workspace_root);
    if files.is_empty() {
        return String::new();
    }
    let mut out = String::from("<project_rules>\n");
    for f in files {
        out.push_str(&format!("## {}\n{}\n\n", f.relative_path, f.content));
    }
    out.push_str("</project_rules>");
    out
}
