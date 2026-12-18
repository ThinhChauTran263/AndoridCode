//! Native ripgrep-grade workspace traversal and regex content search (`ignore` + `grep-searcher`).

use std::path::Path;

use globset::Glob;
use grep_regex::RegexMatcherBuilder;
use grep_searcher::sinks::UTF8;
use grep_searcher::SearcherBuilder;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTreeEntry {
    pub relative_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrepMatch {
    pub relative_path: String,
    pub line_number: u64,
    pub line_text: String,
}

pub fn list_workspace_tree(
    workspace_root: &Path,
    max_depth: usize,
    max_entries: usize,
) -> std::io::Result<Vec<FileTreeEntry>> {
    let mut entries = Vec::new();
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 list
    let walker = WalkBuilder::new(workspace_root)
        .max_depth(Some(max_depth.max(1)))
        .hidden(false)
        .git_ignore(true)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != ".androidcode")
        .build();

    for dent_res in walker {
        if entries.len() >= max_entries {
            break;
        }
        let Ok(dent) = dent_res else { continue };
        if dent.depth() == 0 {
            continue;
        }
        let path = dent.path();
        let rel = path
            .strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let meta = dent.metadata().ok();
        entries.push(FileTreeEntry {
            relative_path: rel,
            name: dent.file_name().to_string_lossy().into_owned(),
            is_dir: dent.file_type().map(|t| t.is_dir()).unwrap_or(false),
            size_bytes: meta.map(|m| m.len()).unwrap_or(0),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    Ok(entries)
}

pub fn glob_files(
    workspace_root: &Path,
    pattern: &str,
    max_results: usize,
) -> Result<Vec<String>, String> {
    let matcher = Glob::new(pattern)
        .map_err(|e| format!("invalid glob pattern '{pattern}': {e}"))?
        .compile_matcher();

    let mut matches = Vec::new();
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 list
    let walker = WalkBuilder::new(workspace_root)
        .git_ignore(true)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != ".androidcode")
        .build();

    for dent_res in walker {
        if matches.len() >= max_results {
            break;
        }
        let Ok(dent) = dent_res else { continue };
        if dent.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let rel = dent
                .path()
                .strip_prefix(workspace_root)
                .unwrap_or(dent.path())
                .to_string_lossy()
                .replace('\\', "/");
            if matcher.is_match(&rel) {
                matches.push(rel);
            }
        }
    }
    matches.sort();
    Ok(matches)
}

/// Pure glob filter over already-listed workspace-relative file paths (P2-03: used for remote
/// workspaces whose file list comes from `WorkspaceFs::list`, so no local traversal happens).
pub fn glob_match_paths(
    paths: &[String],
    pattern: &str,
    max_results: usize,
) -> Result<Vec<String>, String> {
    let matcher = Glob::new(pattern)
        .map_err(|e| format!("invalid glob pattern '{pattern}': {e}"))?
        .compile_matcher();
    let mut matches: Vec<String> = paths
        .iter()
        .filter(|p| matcher.is_match(p.as_str()))
        .take(max_results)
        .cloned()
        .collect();
    matches.sort();
    Ok(matches)
}

pub fn grep_workspace(
    workspace_root: &Path,
    query_regex: &str,
    case_insensitive: bool,
    max_matches: usize,
) -> Result<Vec<GrepMatch>, String> {
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(case_insensitive)
        .build(query_regex)
        .map_err(|e| format!("invalid regex '{query_regex}': {e}"))?;

    let mut searcher = SearcherBuilder::new().line_number(true).build();
    let mut hits = Vec::new();

    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 search
    let walker = WalkBuilder::new(workspace_root)
        .git_ignore(true)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != ".androidcode")
        .build();

    for dent_res in walker {
        if hits.len() >= max_matches {
            break;
        }
        let Ok(dent) = dent_res else { continue };
        if !dent.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let rel = dent
            .path()
            .strip_prefix(workspace_root)
            .unwrap_or(dent.path())
            .to_string_lossy()
            .replace('\\', "/");

        let _ = searcher.search_path(
            &matcher,
            dent.path(),
            UTF8(|line_num, line| {
                if hits.len() >= max_matches {
                    return Ok(false);
                }
                hits.push(GrepMatch {
                    relative_path: rel.clone(),
                    line_number: line_num,
                    line_text: line.trim_end_matches(&['\r', '\n'][..]).to_string(),
                });
                Ok(true)
            }),
        );
    }

    Ok(hits)
}
