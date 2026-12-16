#![forbid(unsafe_code)]
//! Auto-formatter discovery and command resolution powered by
//! `ac_ported_opencode::formatter_match` (`26` built-in formatters, upward config discovery,
//! `package.json` dependency probes, and layered config overrides).

use std::collections::BTreeMap;
use std::path::Path;

pub use ac_ported_opencode::formatter_match::{
    builtin_catalog as builtin_formatter_catalog, builtin_catalog_json,
    evaluate_builtin_command, evaluate_builtin_command_typed, formatters_for_extension,
    has_dependency, has_record_key, match_formatters, match_formatters_json, path_extension,
    resolve_config_layers, substitute_file_placeholder, BuiltinDescriptor, CommandProbeResult,
    FormatterConfigEntry, FormatterConfigLayer, MatchedFormatter, ProbeEnv, WEB_EXTENSIONS,
};

const PROBED_EXECUTABLES: &[&str] = &[
    "gofmt",
    "mix",
    "oxfmt",
    "prettier",
    "biome",
    "zig",
    "clang-format",
    "ktlint",
    "ruff",
    "air",
    "uv",
    "rubocop",
    "standardrb",
    "htmlbeautifier",
    "rustfmt",
    "dart",
    "ocamlformat",
    "terraform",
    "gleam",
    "nixfmt",
    "ormolu",
    "cljfmt",
    "fantomas",
    "shfmt",
    "stylua",
    "taplo",
];

const PROBED_NPM_BINS: &[&str] = &["prettier", "biome", "oxfmt"];

const PROBED_CONFIG_FILENAMES: &[&str] = &[
    "package.json",
    "biome.json",
    "biome.jsonc",
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".prettierrc.js",
    ".prettierrc.cjs",
    ".prettierrc.mjs",
    "prettier.config.js",
    "prettier.config.cjs",
    "prettier.config.mjs",
    "oxfmtrc.json",
    ".oxfmtrc.json",
    "pyproject.toml",
    "ruff.toml",
    ".ruff.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "Cargo.toml",
    "go.mod",
    ".clang-format",
    "mix.exs",
    "pubspec.yaml",
    "gleam.toml",
    ".ocamlformat",
    "stylua.toml",
    ".stylua.toml",
];

fn find_executable_in_path(bin: &str) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };

    for dir in std::env::split_paths(&path_var) {
        let direct = dir.join(bin);
        if direct.is_file() {
            return Some(direct.to_string_lossy().into_owned());
        }
        if cfg!(windows) {
            for ext in &exts {
                let candidate = dir.join(format!("{bin}{ext}"));
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

fn find_npm_bin_in_workspace(workspace_root: &Path, bin: &str) -> Option<String> {
    let bin_dir = workspace_root.join("node_modules").join(".bin");
    if !bin_dir.is_dir() {
        return None;
    }
    let candidates: Vec<String> = if cfg!(windows) {
        vec![format!("{bin}.cmd"), format!("{bin}.exe"), bin.to_string()]
    } else {
        vec![bin.to_string()]
    };
    for name in candidates {
        let p = bin_dir.join(&name);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

/// Scans `workspace_root` (upward from `filepath` up to `workspace_root`) and `PATH` to build
/// a pure [`ProbeEnv`] snapshot for `ac_ported_opencode::formatter_match`.
pub fn build_probe_env_for_workspace(filepath: &Path, workspace_root: &Path) -> ProbeEnv {
    let mut executables = BTreeMap::new();
    for &bin in PROBED_EXECUTABLES {
        if let Some(found) = find_executable_in_path(bin) {
            executables.insert(bin.to_string(), found);
        }
    }

    let mut npm_bins = BTreeMap::new();
    for &bin in PROBED_NPM_BINS {
        if let Some(found) = find_npm_bin_in_workspace(workspace_root, bin) {
            npm_bins.insert(bin.to_string(), found);
        }
    }

    let mut found_up: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut json_files = BTreeMap::new();
    let mut text_files = BTreeMap::new();

    let start_dir = if filepath.is_absolute() {
        filepath.parent().unwrap_or(workspace_root).to_path_buf()
    } else {
        workspace_root
            .join(filepath)
            .parent()
            .unwrap_or(workspace_root)
            .to_path_buf()
    };

    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 WorkspaceFs migration
    let canonical_root = std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 WorkspaceFs migration
    let mut current = std::fs::canonicalize(&start_dir).unwrap_or(start_dir);
    let mut visited = 0usize;

    loop {
        if visited > 32 {
            break;
        }
        visited += 1;

        for &cfg_name in PROBED_CONFIG_FILENAMES {
            let candidate = current.join(cfg_name);
            if candidate.is_file() {
                let path_str = candidate.to_string_lossy().into_owned();
                found_up
                    .entry(cfg_name.to_string())
                    .or_default()
                    .push(path_str.clone());
                if cfg_name.ends_with(".json") {
                    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 WorkspaceFs migration
                    if let Ok(raw) = std::fs::read_to_string(&candidate) {
                        if let Ok(val) = serde_json::from_str(&raw) {
                            json_files.insert(path_str.clone(), val);
                        }
                        text_files.insert(path_str, raw);
                    }
                } else if cfg_name.ends_with(".toml") || cfg_name == ".prettierrc" {
                    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 WorkspaceFs migration
                    if let Ok(raw) = std::fs::read_to_string(&candidate) {
                        text_files.insert(path_str, raw);
                    }
                }
            }
        }

        if current == canonical_root || !current.starts_with(&canonical_root) {
            break;
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => break,
        }
    }

    ProbeEnv {
        executables,
        npm_bins,
        found_up,
        json_files,
        text_files,
        command_probes: BTreeMap::new(),
    }
}

/// Resolves all applicable auto-formatters for `path` inside `workspace_root` using
/// `ac_ported_opencode::formatter_match`.
pub fn match_formatters_for_file(
    path: &Path,
    workspace_root: &Path,
) -> Result<Vec<MatchedFormatter>, String> {
    match_formatters_for_file_with_layers(path, workspace_root, &[])
}

/// Resolves applicable auto-formatters for `path` inside `workspace_root` with optional
/// user/workspace `FormatterConfigLayer` overrides.
pub fn match_formatters_for_file_with_layers(
    path: &Path,
    workspace_root: &Path,
    layers: &[FormatterConfigLayer],
) -> Result<Vec<MatchedFormatter>, String> {
    let env = build_probe_env_for_workspace(path, workspace_root);
    let abs_path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace_root.join(path)
    };
    let filepath_str = abs_path.to_string_lossy();
    match_formatters(&filepath_str, &env, layers)
}
