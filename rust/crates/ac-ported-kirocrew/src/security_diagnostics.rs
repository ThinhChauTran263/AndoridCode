//! Pure-Rust port of KiroCrew leak-free security refusal diagnostics
//! (`security/diagnostics.py`).
//!
//! Reports rule ID, component, span offsets, and a bounded character-class
//! census (`RefusalSpanShape`) WITHOUT ever echoing matched payload bytes into
//! model-facing refusals or audit logs.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Prefix for the final diagnostic line appended by [`annotate_refusal`].
pub const REFUSAL_DIAGNOSTIC_PREFIX: &str = "Refusal diagnostic: ";

/// Stand-in for an invalid or untrusted rule/component identifier.
pub const UNNAMED_DIAGNOSTIC_ID: &str = "unnamed";

/// Ceiling on how many characters [`refusal_span_shape`] walks.
pub const MAX_CENSUS_CHARS: usize = 4_096;

/// Ceiling on how many characters [`case_distinct_names`] scans.
pub const MAX_NAME_SCAN_CHARS: usize = 65_536;

/// Fixed operator hint when two shell variables differ only in ASCII case.
pub const CASE_NAME_HINT: &str = " This command was refused because two shell variable names differ only in \
case (such as `S` and `s`): rename one of them and retry.";

/// Character-class census of a matched refusal span carrying zero payload bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalSpanShape {
    pub length: usize,
    pub censused: usize,
    pub ascii_uppercase: usize,
    pub ascii_lowercase: usize,
    pub digits: usize,
    pub path_separators: usize,
    pub whitespace: usize,
    pub symbols: usize,
    pub other: usize,
}

/// Structured leak-free refusal diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalDiagnostic {
    pub rule: String,
    pub component: String,
    pub start: usize,
    pub end: usize,
    pub shape: RefusalSpanShape,
}

impl RefusalDiagnostic {
    /// Renders the diagnostic as a single structured line free of payload bytes.
    pub fn as_line(&self) -> String {
        let s = self.shape;
        format!(
            "{REFUSAL_DIAGNOSTIC_PREFIX}rule={} component={} span={}..{} \
             shape=len={},seen={},upper={},lower={},digit={},sep={},space={},symbol={},other={}",
            self.rule,
            self.component,
            self.start,
            self.end,
            s.length,
            s.censused,
            s.ascii_uppercase,
            s.ascii_lowercase,
            s.digits,
            s.path_separators,
            s.whitespace,
            s.symbols,
            s.other
        )
    }
}

/// Validates a closed diagnostic identifier (`[a-z0-9][a-z0-9._-]{0,63}`),
/// replacing any other value with [`UNNAMED_DIAGNOSTIC_ID`].
pub fn sanitize_diagnostic_id(value: &str) -> String {
    let bytes = value.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= 64
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..].iter().all(|&b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'.' | b'_' | b'-')
        });
    if valid {
        value.to_string()
    } else {
        UNNAMED_DIAGNOSTIC_ID.to_string()
    }
}

/// Computes a bounded character-class census of `value` without storing any characters.
pub fn refusal_span_shape(value: &str) -> RefusalSpanShape {
    let mut length = 0usize;
    let mut censused = 0usize;
    let mut ascii_uppercase = 0usize;
    let mut ascii_lowercase = 0usize;
    let mut digits = 0usize;
    let mut path_separators = 0usize;
    let mut whitespace = 0usize;
    let mut symbols = 0usize;
    let mut other = 0usize;

    for ch in value.chars() {
        length += 1;
        if censused >= MAX_CENSUS_CHARS {
            continue;
        }
        censused += 1;
        if ch.is_ascii_uppercase() {
            ascii_uppercase += 1;
        } else if ch.is_ascii_lowercase() {
            ascii_lowercase += 1;
        } else if ch.is_ascii_digit() {
            digits += 1;
        } else if ch == '/' || ch == '\\' {
            path_separators += 1;
        } else if ch.is_whitespace() {
            whitespace += 1;
        } else if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u32)) {
            symbols += 1;
        } else {
            other += 1;
        }
    }

    RefusalSpanShape {
        length,
        censused,
        ascii_uppercase,
        ascii_lowercase,
        digits,
        path_separators,
        whitespace,
        symbols,
        other,
    }
}

/// Builds a [`RefusalDiagnostic`] for `subject` (clamping character span offsets safely).
pub fn refusal_diagnostic(
    rule: &str,
    component: &str,
    subject: &str,
    span: Option<(usize, usize)>,
) -> RefusalDiagnostic {
    let char_len = subject.chars().count();
    let (start, end) = match span {
        None => (0, char_len),
        Some((s, e)) => {
            let clamped_start = s.min(char_len);
            let clamped_end = e.min(char_len).max(clamped_start);
            (clamped_start, clamped_end)
        }
    };
    let slice: String = subject.chars().skip(start).take(end - start).collect();
    RefusalDiagnostic {
        rule: sanitize_diagnostic_id(rule),
        component: sanitize_diagnostic_id(component),
        start,
        end,
        shape: refusal_span_shape(&slice),
    }
}

/// Appends `diagnostic` on its own final line; returns empty `reason` unchanged.
pub fn annotate_refusal(reason: &str, diagnostic: &RefusalDiagnostic) -> String {
    if reason.is_empty() {
        return String::new();
    }
    format!("{reason}\n{}", diagnostic.as_line())
}

/// Extracts the validated `rule` ID from the last diagnostic line in `text`, or `""`.
pub fn refusal_rule_id(text: &str) -> String {
    for line in text.lines().rev() {
        let Some(rest) = line.strip_prefix(REFUSAL_DIAGNOSTIC_PREFIX) else {
            continue;
        };
        for token in rest.split_whitespace() {
            if let Some(raw_val) = token.strip_prefix("rule=") {
                let id = sanitize_diagnostic_id(raw_val);
                return if id == UNNAMED_DIAGNOSTIC_ID {
                    String::new()
                } else {
                    id
                };
            }
        }
        return String::new();
    }
    String::new()
}

#[derive(Debug, Clone)]
struct ShellNameSite {
    start_byte: usize,
    end_byte: usize,
    prefix: String,
    name: String,
}

fn is_shell_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_shell_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_word_boundary_before_lhs(bytes: &[u8], pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    let prev = bytes[pos - 1];
    prev.is_ascii_whitespace() || matches!(prev, b';' | b'&' | b'|' | b'(' | b')' | b'`')
}

fn find_shell_name_sites(command: &str) -> Vec<ShellNameSite> {
    let bytes = command.as_bytes();
    let len = bytes.len();
    let mut sites = Vec::new();
    let mut i = 0usize;

    while i < len {
        // Match $name, ${name, ${#name, ${!name, $#name, $!name
        if bytes[i] == b'$' {
            let mut j = i + 1;
            if j < len && bytes[j] == b'{' {
                j += 1;
            }
            if j < len && (bytes[j] == b'#' || bytes[j] == b'!') {
                j += 1;
            }
            if j < len && is_shell_ident_start(bytes[j]) {
                let name_start = j;
                j += 1;
                while j < len && is_shell_ident_cont(bytes[j]) {
                    j += 1;
                }
                sites.push(ShellNameSite {
                    start_byte: i,
                    end_byte: j,
                    prefix: command[i..name_start].to_string(),
                    name: command[name_start..j].to_string(),
                });
                i = j;
                continue;
            }
        }

        // Match word-start assignment LHS: name= or name+=
        if is_shell_ident_start(bytes[i]) && is_word_boundary_before_lhs(bytes, i) {
            let mut j = i + 1;
            while j < len && is_shell_ident_cont(bytes[j]) {
                j += 1;
            }
            let has_assign = (j < len && bytes[j] == b'=')
                || (j + 1 < len && bytes[j] == b'+' && bytes[j + 1] == b'=');
            if has_assign {
                sites.push(ShellNameSite {
                    start_byte: i,
                    end_byte: j,
                    prefix: String::new(),
                    name: command[i..j].to_string(),
                });
                i = j;
                continue;
            }
        }

        i += 1;
    }
    sites
}

/// Renames shell variable names that differ only in ASCII case apart with `_kc<n>`
/// suffixes, returning `None` if no case-colliding names exist or if `command`
/// exceeds [`MAX_NAME_SCAN_CHARS`].
pub fn case_distinct_names(command: &str) -> Option<String> {
    if command.chars().count() > MAX_NAME_SCAN_CHARS {
        return None;
    }
    let sites = find_shell_name_sites(command);
    let mut spellings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for site in &sites {
        let lower = site.name.to_ascii_lowercase();
        let entry = spellings.entry(lower).or_default();
        if !entry.contains(&site.name) {
            entry.push(site.name.clone());
        }
    }

    let mut renamed: BTreeMap<String, String> = BTreeMap::new();
    let mut taken: BTreeSet<String> = spellings.keys().cloned().collect();
    for (lowered, names) in &spellings {
        let mut n = 1usize;
        for name in names.iter().skip(1) {
            let mut candidate = format!("{lowered}_kc{n}");
            while taken.contains(&candidate) {
                n += 1;
                candidate = format!("{lowered}_kc{n}");
            }
            renamed.insert(name.clone(), candidate.clone());
            taken.insert(candidate);
        }
    }
    if renamed.is_empty() {
        return None;
    }

    let mut out = String::with_capacity(command.len() + 16);
    let mut cursor = 0usize;
    for site in sites {
        out.push_str(&command[cursor..site.start_byte]);
        out.push_str(&site.prefix);
        match renamed.get(&site.name) {
            Some(rep) => out.push_str(rep),
            None => out.push_str(&site.name),
        }
        cursor = site.end_byte;
    }
    out.push_str(&command[cursor..]);
    Some(out)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn builds_leak_free_diagnostic_and_roundtrips_rule_id() {
        let secret_cmd = "cat /Users/alice/.ssh/id_rsa";
        let diag = refusal_diagnostic(
            "sensitive-path.ssh",
            "path_fence",
            secret_cmd,
            Some((4, secret_cmd.len())),
        );
        let line = diag.as_line();
        assert!(line.starts_with(REFUSAL_DIAGNOSTIC_PREFIX));
        assert!(!line.contains("id_rsa"));
        assert!(!line.contains("alice"));
        assert!(line.contains("sep=4"));

        let annotated = annotate_refusal("Blocked sensitive path read", &diag);
        assert_eq!(refusal_rule_id(&annotated), "sensitive-path.ssh");

        // Invalid / injection rule names collapse to unnamed and yield empty rule_id
        let bad = refusal_diagnostic("rm -rf /", "BAD COMPONENT", "abc", None);
        assert_eq!(bad.rule, "unnamed");
        assert_eq!(bad.component, "unnamed");
        assert_eq!(refusal_rule_id(&bad.as_line()), "");
    }

    #[test]
    fn renames_case_colliding_shell_variable_names() {
        assert_eq!(case_distinct_names("FOO=1; echo $FOO"), None);
        let renamed = case_distinct_names("S=foo; s=bar; echo $S ${s}").expect("should rename");
        assert_eq!(renamed, "S=foo; s_kc1=bar; echo $S ${s_kc1}");
    }
}
