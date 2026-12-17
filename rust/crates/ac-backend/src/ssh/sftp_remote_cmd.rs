//! Host-side command builders and output parsers used by [`super::sftp_fs::SftpFs`] for
//! `search_text` (`rg`, falling back to `find` + `grep`) and `git_exec` (`git` on the host).
//!
//! Every dynamic value (workspace root, sub-path, pattern, git argument) is POSIX single-quote
//! escaped with [`shell_escape`], so it is never interpreted by the remote shell. The commands use
//! only POSIX `sh` / `find` / `grep` features that BusyBox (Alpine) and GNU userlands both support.

use crate::fs::{SearchMatch, WsPath, DEFAULT_SKIP_DIRS};
use crate::ssh::session::shell_escape;

/// Exit code used when `cd` into the canonical workspace root fails on the host.
pub(crate) const CD_FAILED_EXIT: i32 = 3;
/// Exit code used when `git` is not installed on the host.
pub(crate) const GIT_MISSING_EXIT: i32 = 127;
/// Marker written to stderr when `git` is not installed on the host.
pub(crate) const GIT_MISSING_MARKER: &str = "__AC_GIT_NOT_INSTALLED__";

fn cd_prefix(canon_root: &str) -> String {
    format!("cd {} || exit {CD_FAILED_EXIT}; ", shell_escape(canon_root))
}

fn search_target(sub: &WsPath) -> String {
    if sub.is_root() {
        ".".to_string()
    } else {
        shell_escape(&format!("./{}", sub.as_str()))
    }
}

/// Builds the host command for `search_text`: `rg` when available, otherwise
/// `find <target> ( -name <skip> ... ) -prune -o -type f -exec grep -nH -s -E -e <pat> -- {} +`.
/// Output is capped with `head -n <max_results>` and has the form `./<path>:<line>:<text>`.
pub(crate) fn build_search_command(
    canon_root: &str,
    sub: &WsPath,
    pattern: &str,
    case_insensitive: bool,
    max_results: usize,
) -> String {
    let target = search_target(sub);
    let pat = shell_escape(pattern);
    let ci = if case_insensitive { " -i" } else { "" };
    let rg_globs: String = DEFAULT_SKIP_DIRS
        .iter()
        .map(|d| format!(" -g {}", shell_escape(&format!("!{d}"))))
        .collect();
    let prune: String = DEFAULT_SKIP_DIRS
        .iter()
        .map(|d| format!("-name {}", shell_escape(d)))
        .collect::<Vec<_>>()
        .join(" -o ");
    format!(
        "{cd}{{ if command -v rg >/dev/null 2>&1; then \
         rg --no-config --no-heading --with-filename --line-number --color never --hidden \
         --no-messages{ci}{rg_globs} -e {pat} -- {target}; \
         else find {target} \\( {prune} \\) -prune -o -type f \
         -exec grep -nH -s -E{ci} -e {pat} -- {{}} +; fi; }} | head -n {max}",
        cd = cd_prefix(canon_root),
        max = max_results.max(1),
    )
}

/// Parses one `./<path>:<line>:<text>` line. The path is split at the first `:<digits>:` so file
/// names containing `:` still parse; lines that are not matches (e.g. `Binary file ... matches`)
/// return `None`.
fn parse_search_line(line: &str) -> Option<SearchMatch> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start && j < bytes.len() && bytes[j] == b':' {
                let raw_path = &line[..i];
                let rel = raw_path.strip_prefix("./").unwrap_or(raw_path);
                let line_no: usize = line[start..j].parse().ok()?;
                let path = WsPath::parse(rel).ok()?;
                if path.is_root() {
                    return None;
                }
                let text = line[j + 1..].trim_end_matches(['\r', '\n']).to_string();
                return Some(SearchMatch {
                    path,
                    line: line_no,
                    text,
                });
            }
        }
        i += 1;
    }
    None
}

/// Parses host search output into at most `max_results` matches.
pub(crate) fn parse_search_output(stdout: &str, max_results: usize) -> Vec<SearchMatch> {
    stdout
        .lines()
        .filter_map(parse_search_line)
        .take(max_results.max(1))
        .collect()
}

/// Builds the host command for `git_exec`: runs `git <args>` inside the canonical workspace root,
/// or exits [`GIT_MISSING_EXIT`] with [`GIT_MISSING_MARKER`] when `git` is not installed.
pub(crate) fn build_git_command(canon_root: &str, args: &[String]) -> String {
    let argv: String = args
        .iter()
        .map(|a| format!(" {}", shell_escape(a)))
        .collect();
    format!(
        "{cd}if ! command -v git >/dev/null 2>&1; then echo {GIT_MISSING_MARKER} >&2; \
         exit {GIT_MISSING_EXIT}; fi; GIT_TERMINAL_PROMPT=0 git{argv}",
        cd = cd_prefix(canon_root),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_command_escapes_pattern_root_and_subpath() {
        let sub = WsPath::parse("dir with space").ok();
        assert!(sub.is_some());
        let sub = sub.unwrap_or_else(WsPath::root);
        let cmd = build_search_command("/home/a b", &sub, "'; rm -rf / #", true, 5);
        assert!(cmd.starts_with("cd '/home/a b' || exit 3; "), "{cmd}");
        assert!(cmd.contains("-e ''\\''; rm -rf / #'"), "{cmd}");
        assert!(cmd.contains("'./dir with space'"), "{cmd}");
        assert!(cmd.contains(" -i"), "{cmd}");
        assert!(cmd.ends_with("| head -n 5"), "{cmd}");
        for d in DEFAULT_SKIP_DIRS {
            assert!(cmd.contains(&format!("-name {d}")), "{cmd}");
            assert!(cmd.contains(&format!("-g '!{d}'")), "{cmd}");
        }
        let root_cmd = build_search_command("/w", &WsPath::root(), "x", false, 0);
        assert!(root_cmd.contains("-- .;"), "{root_cmd}");
        assert!(!root_cmd.contains(" -i"), "{root_cmd}");
        assert!(root_cmd.ends_with("| head -n 1"), "{root_cmd}");
    }

    #[test]
    fn search_output_parsing_handles_colons_and_non_match_lines() {
        let out = "./lib/x.rs:1:fn needle() {}\r\n\
                   ./src/key:val.txt:12:k: v\n\
                   Binary file ./bin.dat matches\n\
                   ./dir with space/s.txt:3:x\n";
        let hits = parse_search_output(out, 10);
        let got: Vec<(&str, usize, &str)> = hits
            .iter()
            .map(|h| (h.path.as_str(), h.line, h.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("lib/x.rs", 1, "fn needle() {}"),
                ("src/key:val.txt", 12, "k: v"),
                ("dir with space/s.txt", 3, "x"),
            ]
        );
        assert_eq!(parse_search_output(out, 1).len(), 1);
        assert!(parse_search_output("../outside/f.txt:1:x\n", 10).is_empty());
        assert!(parse_search_output("/abs/f.txt:1:x\n", 10).is_empty());
    }

    #[test]
    fn git_command_escapes_args_and_reports_missing_git() {
        let cmd = build_git_command(
            "/w s",
            &[
                "log".to_string(),
                "; touch /tmp/x".to_string(),
                String::new(),
            ],
        );
        assert!(cmd.starts_with("cd '/w s' || exit 3; "), "{cmd}");
        assert!(cmd.contains(GIT_MISSING_MARKER), "{cmd}");
        assert!(cmd.contains("exit 127"), "{cmd}");
        assert!(
            cmd.ends_with("GIT_TERMINAL_PROMPT=0 git log '; touch /tmp/x' ''"),
            "{cmd}"
        );
    }
}
