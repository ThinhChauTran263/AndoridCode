//! Pure-Rust port of DeepSeek Harness `blast-radius.mjs` destructive command classifier
//! and dry-run output report parser.

#![forbid(unsafe_code)]

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

struct Patterns {
    risks: [(&'static str, &'static str, Regex); 5],
    delete_target: Regex,
}

static PATTERNS: LazyLock<Result<Patterns, String>> = LazyLock::new(|| {
    let re = |p| Regex::new(p).map_err(|e| e.to_string());
    Ok(Patterns {
        risks: [
            (
                "delete",
                "delete files recursively",
                re(
                    r"(?-u:\b)rm[\s\u{FEFF}]+(-[a-zA-Z]*r[a-zA-Z]*f|-[a-zA-Z]*f[a-zA-Z]*r)(?-u:\b)",
                )?,
            ),
            (
                "reset",
                "discard uncommitted changes",
                re(r"(?-u:\b)git[\s\u{FEFF}]+reset[\s\u{FEFF}]+--hard(?-u:\b)")?,
            ),
            (
                "clean",
                "delete untracked files",
                re(r"(?-u:\b)git[\s\u{FEFF}]+clean(?-u:\b)")?,
            ),
            (
                "force-push",
                "rewrite a remote branch",
                re(r"(?-u:\b)git[\s\u{FEFF}]+push(?-u:\b)[^\n]*[\s\u{FEFF}](--force|-f)(?-u:\b)")?,
            ),
            (
                "migrate",
                "change the database schema",
                re(
                    r"(?-u:\b)(migrate|manage\.py[\s\u{FEFF}]+migrate|prisma[\s\u{FEFF}]+migrate|rails[\s\u{FEFF}]+db:migrate)(?-u:\b)",
                )?,
            ),
        ],
        delete_target: re(r"(?-u:\b)rm[\s\u{FEFF}]+-[^\s\u{FEFF}]+[\s\u{FEFF}]+([^\s\u{FEFF}]+)")?,
    })
});

fn is_js_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

pub fn classify_blast_radius(command: String) -> Result<Option<Value>, String> {
    let pats = PATTERNS.as_ref().map_err(Clone::clone)?;
    for (kind, what, re) in &pats.risks {
        if re.is_match(&command) {
            return Ok(Some(
                json!({ "kind": kind, "what": what, "command": command }),
            ));
        }
    }
    Ok(None)
}

pub fn extract_delete_target(command: String) -> Result<Value, String> {
    let pats = PATTERNS.as_ref().map_err(Clone::clone)?;
    Ok(pats
        .delete_target
        .captures(&command)
        .and_then(|c| c.get(1))
        .map_or(Value::Null, |m| Value::String(m.as_str().to_string())))
}

pub fn parse_blast_radius_report(
    kind: String,
    what: String,
    command: String,
    cwd: String,
    primary_stdout: String,
    secondary_stdout: Option<String>,
) -> Result<Value, String> {
    let non_empty = |s: &str| -> Vec<String> {
        s.split('\n')
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    };
    let (summary, items) = match kind.as_str() {
        "delete" => {
            let target = extract_delete_target(command)?;
            let size = primary_stdout
                .trim_matches(is_js_ws)
                .split(is_js_ws)
                .next()
                .unwrap_or("?");
            let files = non_empty(secondary_stdout.as_deref().unwrap_or(""));
            let under = target.as_str().unwrap_or(&cwd);
            (
                format!("delete {} file(s) ({size}) under {under}", files.len()),
                files,
            )
        }
        "reset" => {
            let items = non_empty(&primary_stdout);
            (
                format!("discard uncommitted changes to {} file(s)", items.len()),
                items,
            )
        }
        "clean" => {
            let items = non_empty(&primary_stdout);
            (format!("delete {} untracked path(s)", items.len()), items)
        }
        "force-push" => {
            let items = non_empty(&primary_stdout);
            (
                format!(
                    "rewrite the remote branch, dropping {} commit(s) not on this branch",
                    items.len()
                ),
                items,
            )
        }
        "migrate" => {
            let items = non_empty(&primary_stdout);
            (format!("apply {} pending migration(s)", items.len()), items)
        }
        _ => (format!("{what} in {cwd}"), Vec::new()),
    };
    let lines: Vec<String> = items.into_iter().take(9).collect();
    Ok(json!({ "summary": summary, "lines": lines }))
}

pub fn format_blast_radius_deny(summary: String) -> Result<String, String> {
    Ok(format!(
        "Blast Radius held this command: the user pressed Cancel. It would have: {summary}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_and_summarizes_risky_commands() {
        assert_eq!(
            classify_blast_radius("rm -rf ./dist".into())
                .ok()
                .flatten()
                .and_then(|v| v["kind"].as_str().map(str::to_owned)),
            Some("delete".into())
        );
        assert_eq!(
            classify_blast_radius("git push origin main --force".into())
                .ok()
                .flatten()
                .and_then(|v| v["kind"].as_str().map(str::to_owned)),
            Some("force-push".into())
        );
        assert_eq!(classify_blast_radius("cargo test".into()), Ok(None));
        assert_eq!(
            extract_delete_target("rm -rf ./dist".into()),
            Ok(Value::String("./dist".into()))
        );
        assert_eq!(extract_delete_target("ls".into()), Ok(Value::Null));
        assert_eq!(
            parse_blast_radius_report(
                "reset".into(),
                "discard".into(),
                "git reset --hard".into(),
                "/r".into(),
                " M a.rs\n M b.rs\n".into(),
                None
            ),
            Ok(
                json!({"summary": "discard uncommitted changes to 2 file(s)", "lines": [" M a.rs", " M b.rs"]})
            )
        );
    }
}
