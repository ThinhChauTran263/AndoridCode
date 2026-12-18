//! Aider-style deterministic Repository Map generator.
//!
//! Walks the workspace respecting `.gitignore`, extracts key code symbols across Rust, Kotlin,
//! Java, TypeScript/JavaScript, Python, Go, C/C++, Dart, and Shell, ranks files by cross-file
//! reference frequency (PageRank-lite), and renders a compact token-budgeted map.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use ignore::WalkBuilder;
use regex::Regex;

const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_SCANNED_FILES: usize = 400;
const MAX_SYMBOLS_PER_FILE: usize = 24;

#[derive(Debug, Clone)]
pub struct SymbolEntry {
    pub kind: &'static str,
    pub name: String,
    pub line: usize,
    pub signature: String,
}

#[derive(Debug, Clone)]
pub struct FileSymbolSummary {
    pub relative_path: String,
    pub symbols: Vec<SymbolEntry>,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct RepoMapReport {
    pub rendered: String,
    pub files_scanned: usize,
    pub files_included: usize,
    pub symbols_included: usize,
    pub approx_tokens: usize,
}

struct LangRegexes {
    rust: Regex,
    kotlin: Regex,
    ts_js: Regex,
    python: Regex,
    go: Regex,
    java_c: Regex,
    ident: Regex,
}

fn regexes() -> &'static LangRegexes {
    static RE: OnceLock<LangRegexes> = OnceLock::new();
    RE.get_or_init(|| {
        // Every pattern below is a compile-time constant verified by unit tests.
        let compile = |p: &str| match Regex::new(p) {
            Ok(r) => r,
            Err(_) => unreachable!("invalid static regex in repo_map"),
        };
        LangRegexes {
            rust: compile(
                r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(fn|struct|enum|trait|type|mod|const)\s+([A-Za-z_][A-Za-z0-9_]*)",
            ),
            kotlin: compile(
                r"^\s*(?:(?:public|private|internal|protected|open|abstract|sealed|data|inline|suspend|override|enum|annotation|value)\s+)*(class|interface|object|fun|typealias)\s+([A-Za-z_][A-Za-z0-9_]*)",
            ),
            ts_js: compile(
                r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(function|class|interface|type|enum|const)\s+([A-Za-z_$][A-Za-z0-9_$]*)",
            ),
            python: compile(r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)"),
            go: compile(r"^\s*(func|type)\s+(?:\([^)]+\)\s*)?([A-Za-z_][A-Za-z0-9_]*)"),
            java_c: compile(
                r"^\s*(?:(?:public|private|protected|static|final|abstract|virtual|inline)\s+)*(class|interface|enum|struct|record)\s+([A-Za-z_][A-Za-z0-9_]*)",
            ),
            ident: compile(r"\b[A-Za-z_][A-Za-z0-9_]{2,}\b"),
        }
    })
}

fn detect_lang(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "rs" => Some("rust"),
        "kt" | "kts" => Some("kotlin"),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => Some("ts_js"),
        "py" => Some("python"),
        "go" => Some("go"),
        "java" | "c" | "cc" | "cpp" | "cxx" | "h" | "hpp" | "dart" => Some("java_c"),
        _ => None,
    }
}

fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | "target"
            | "build"
            | ".gradle"
            | ".androidcode"
            | "__pycache__"
            | ".venv"
            | "dist"
            | ".next"
    )
}

fn extract_symbols(lang: &str, content: &str) -> Vec<SymbolEntry> {
    let re = regexes();
    let pat = match lang {
        "rust" => &re.rust,
        "kotlin" => &re.kotlin,
        "ts_js" => &re.ts_js,
        "python" => &re.python,
        "go" => &re.go,
        _ => &re.java_c,
    };

    let mut symbols = Vec::new();
    let mut seen = HashSet::new();

    for (idx, line) in content.lines().enumerate() {
        if symbols.len() >= MAX_SYMBOLS_PER_FILE {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with('#')
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            continue;
        }
        if let Some(caps) = pat.captures(line) {
            let kind_raw = caps.get(1).map(|m| m.as_str()).unwrap_or("sym");
            let name = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            if name.len() < 2 || !seen.insert(name.clone()) {
                continue;
            }
            // For TS/JS `const`, keep only exported or PascalCase/arrow/fn declarations
            if lang == "ts_js"
                && kind_raw == "const"
                && !trimmed.starts_with("export ")
                && !trimmed.contains("=>")
                && !name.chars().next().is_some_and(|c| c.is_uppercase())
            {
                continue;
            }
            let kind: &'static str = match kind_raw {
                "fn" | "fun" | "def" | "function" | "func" => "fn",
                "struct" => "struct",
                "class" | "record" => "class",
                "interface" | "trait" => "trait",
                "enum" => "enum",
                "object" => "object",
                "type" | "typealias" => "type",
                "mod" => "mod",
                _ => "const",
            };
            let sig: String = trimmed.chars().take(92).collect();
            symbols.push(SymbolEntry {
                kind,
                name,
                line: idx + 1,
                signature: sig,
            });
        }
    }
    symbols
}

/// Upper bound on source files read for one map (local walk and remote `WorkspaceFs` listing).
pub const REPO_MAP_MAX_SCANNED_FILES: usize = MAX_SCANNED_FILES;

/// True iff the workspace-relative, `/`-separated `rel` of `size` bytes is indexed by the repo
/// map: a known source language, non-empty, at most 256 KiB, and not under a skipped directory.
/// Shared by the local walk and the remote (`WorkspaceFs::list`) path so both select the same files.
pub fn is_repo_map_candidate(rel: &str, size: u64) -> bool {
    if size == 0 || size > MAX_FILE_BYTES {
        return false;
    }
    let mut parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if parts.pop().is_none() {
        return false;
    }
    if parts.iter().any(|d| is_skipped_dir(d)) {
        return false;
    }
    detect_lang(Path::new(rel)).is_some()
}

/// Builds a deterministic, cross-file-ranked, token-budgeted repository symbol map by walking a
/// LOCAL workspace root (`LOCAL_FS` backends). Remote workspaces read their files through
/// `WorkspaceFs` and call [`build_repo_map_from_sources`] directly.
pub fn build_repo_map(workspace_root: &Path, max_tokens: usize, max_files: usize) -> RepoMapReport {
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
    let mut walker = WalkBuilder::new(workspace_root);
    walker
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !(entry.file_type().is_some_and(|ft| ft.is_dir()) && is_skipped_dir(&name))
        });

    let mut sources = Vec::new();
    for entry in walker.build().flatten() {
        if sources.len() >= MAX_SCANNED_FILES {
            break;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path();
        if detect_lang(path).is_none() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        let rel = path
            .strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        sources.push((rel, content));
    }
    build_repo_map_from_sources(sources, max_tokens, max_files)
}

/// Pure core of the repo map: extracts symbols from `(relative_path, content)` pairs, ranks files
/// by cross-file references and renders the token-budgeted map. Performs no I/O, so the result
/// depends only on the given files, not on where they were read from.
pub fn build_repo_map_from_sources(
    sources: Vec<(String, String)>,
    max_tokens: usize,
    max_files: usize,
) -> RepoMapReport {
    let budget_tokens = max_tokens.clamp(120, 4000);
    let budget_chars = budget_tokens * 4;
    let file_cap = max_files.clamp(5, 120);

    struct ScannedFile {
        rel: String,
        symbols: Vec<SymbolEntry>,
        content_idents: HashSet<String>,
    }

    let mut scanned = Vec::new();
    let ident_re = &regexes().ident;

    for (rel, content) in sources.into_iter().take(MAX_SCANNED_FILES) {
        let Some(lang) = detect_lang(Path::new(&rel)) else {
            continue;
        };
        let symbols = extract_symbols(lang, &content);
        let content_idents: HashSet<String> = ident_re
            .find_iter(&content)
            .map(|m| m.as_str().to_string())
            .collect();

        scanned.push(ScannedFile {
            rel,
            symbols,
            content_idents,
        });
    }

    let files_scanned = scanned.len();
    if scanned.is_empty() {
        return RepoMapReport {
            rendered: String::new(),
            files_scanned: 0,
            files_included: 0,
            symbols_included: 0,
            approx_tokens: 0,
        };
    }

    // Count how many distinct files mention each identifier (cross-file reference popularity)
    let mut doc_freq: HashMap<String, usize> = HashMap::new();
    for f in &scanned {
        for id in &f.content_idents {
            *doc_freq.entry(id.clone()).or_insert(0) += 1;
        }
    }

    // Score each file by cross-file references to its defined symbols + entrypoint bonus
    let mut ranked: Vec<FileSymbolSummary> = scanned
        .into_iter()
        .map(|f| {
            let mut score = 1.0 + (f.symbols.len() as f64 * 0.25);
            for sym in &f.symbols {
                let refs = doc_freq
                    .get(&sym.name)
                    .copied()
                    .unwrap_or(1)
                    .saturating_sub(1);
                score += (refs as f64) * 1.5;
            }
            let lower = f.rel.to_ascii_lowercase();
            if lower.ends_with("lib.rs")
                || lower.ends_with("main.rs")
                || lower.ends_with("main.kt")
                || lower.ends_with("index.ts")
                || lower.ends_with("index.tsx")
                || lower.ends_with("app.tsx")
                || lower.ends_with("main.py")
            {
                score += 2.0;
            }
            FileSymbolSummary {
                relative_path: f.rel,
                symbols: f.symbols,
                score,
            }
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });

    let mut out = String::from("<repository_map>\n");
    let mut files_included = 0usize;
    let mut symbols_included = 0usize;

    for summary in ranked.into_iter().take(file_cap) {
        let mut block = format!("{}:\n", summary.relative_path);
        let mut added_syms = 0usize;
        for sym in &summary.symbols {
            block.push_str(&format!(
                "  L{}: [{}] {}\n",
                sym.line, sym.kind, sym.signature
            ));
            added_syms += 1;
        }
        if added_syms == 0 {
            block.push_str("  (module file)\n");
        }
        if out.len() + block.len() + 20 > budget_chars {
            break;
        }
        out.push_str(&block);
        files_included += 1;
        symbols_included += added_syms;
    }

    if files_included < files_scanned {
        out.push_str(&format!(
            "... ({} more source files omitted; call `repo_map` or `glob` for full listing)\n",
            files_scanned - files_included
        ));
    }
    out.push_str("</repository_map>");

    let approx_tokens = out.len().div_ceil(4);
    RepoMapReport {
        rendered: out,
        files_scanned,
        files_included,
        symbols_included,
        approx_tokens,
    }
}
