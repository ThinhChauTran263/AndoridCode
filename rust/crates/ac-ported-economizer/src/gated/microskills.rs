//! The Rust port of `tokeneconomizer/microskills/`.
//!
//! Faithfully mirrors Python semantics (including error types, truthiness,
//! ordering, path/regex handling, and state persistence) in safe Rust.


use fancy_regex::{NoExpand, Regex as FancyRegex};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

// ---------------------------------------------------------------------------
// Regex cache & helpers (zero unwrap/expect/panic)
// ---------------------------------------------------------------------------

macro_rules! re_slot {
    ($name:ident, $pat:expr) => {
        fn $name() -> Option<&'static FancyRegex> {
            static SLOT: OnceLock<Option<FancyRegex>> = OnceLock::new();
            SLOT.get_or_init(|| FancyRegex::new($pat).ok()).as_ref()
        }
    };
}

fn re_is_match(re: Option<&FancyRegex>, s: &str) -> bool {
    re.is_some_and(|r| r.is_match(s).unwrap_or(false))
}

fn re_find<'a>(re: Option<&FancyRegex>, s: &'a str) -> Option<(usize, usize, &'a str)> {
    re.and_then(|r| r.find(s).ok().flatten())
        .map(|m| (m.start(), m.end(), m.as_str()))
}

fn re_replace_all_lit(re: Option<&FancyRegex>, s: &str, rep: &str) -> String {
    match re {
        Some(r) => r.replace_all(s, NoExpand(rep)).into_owned(),
        None => s.to_string(),
    }
}

fn re_replace_one_lit(re: Option<&FancyRegex>, s: &str, rep: &str) -> String {
    match re {
        Some(r) => r.replace(s, NoExpand(rep)).into_owned(),
        None => s.to_string(),
    }
}

fn re_fullmatch(re: Option<&FancyRegex>, s: &str) -> bool {
    re_find(re, s).is_some_and(|(a, b, _)| a == 0 && b == s.len())
}

// distiller.py regexes
re_slot!(re_pytest, r"-m\s+pytest|\bpytest\b|\bpy\.test\b");
re_slot!(re_repro, r"python[0-9.]*\s+-c|/tmp/\S*\.py|reproduce|repro");
re_slot!(
    re_badarg,
    r"unrecognized arguments|no such option|usage:|error: argument"
);
re_slot!(re_py_test_extra, r"runtests\.py|unittest|nosetests|tox");
re_slot!(
    re_importerror,
    r"ImportError|ModuleNotFoundError|No module named"
);
re_slot!(
    re_check,
    concat!(
        r"\b(?:pytest|py\.test|tox|nox|unittest|runtests\.py|jest|vitest|mocha|rspec|phpunit|ctest|",
        r"tsc|eslint|prettier|ruff|flake8|pylint|mypy|pyright|golangci-lint|cmake|ninja|bazel)\b|",
        r"(?:^|[\s;&|(])make\b|",
        r"\b(?:npm|yarn|pnpm|bun)\s+(?:run\s+)?(?:test|build|lint|check|typecheck)\b|",
        r"\b(?:cargo|go|mvn|gradle|gradlew|dotnet|mix|swift)\s+",
        r"(?:test|build|check|vet|clippy|compile|package|verify)\b"
    )
);
re_slot!(
    re_test,
    concat!(
        r"\b(?:pytest|py\.test|tox|nox|unittest|runtests\.py|jest|vitest|mocha|rspec|phpunit|ctest)\b|",
        r"\b(?:make|npm|yarn|pnpm|bun|cargo|go|mvn|gradle|gradlew|dotnet|mix|swift|rake)\s+",
        r"(?:run\s+)?test\b"
    )
);
re_slot!(
    re_missing_cmd,
    r"(?i)command not found|: not found\b|is not recognized as"
);
re_slot!(
    re_missing_dep,
    concat!(
        r"(?i)ModuleNotFoundError|No module named|ImportError|Cannot find module|ERR_MODULE_NOT_FOUND|",
        r"cannot find package|could not find (?:package|crate|module|gem)|unresolved import|",
        r"cannot load such file|undefined reference to|fatal error: [^\n]*: No such file"
    )
);
re_slot!(
    re_bad_usage,
    concat!(
        r"(?im)^usage:|unrecognized arguments?|no such option|",
        r"unknown (?:option|flag|command)|invalid option|unexpected argument|",
        r"error: argument"
    )
);
re_slot!(
    re_exit,
    r"(?i)\bexit(?:ed with)?(?: code| status)?[:=\s]+(\d+)"
);
re_slot!(
    re_failed_out,
    r"(?m)Traceback \(most recent call last\)|^\w*Error\b"
);
re_slot!(
    re_error_line,
    r"(?i)\b(?:error|failed|failure|fatal|exception|traceback|cannot|not found|denied|refused|panic)\b"
);
re_slot!(re_cd_dot, r"^cd \.\s*(?:&&|;)\s*");
re_slot!(re_hex, r"0x[0-9a-fA-F]+");
re_slot!(re_abs_path, r#"(?<![\w.~])/[^\s'"`:,)]+"#);
re_slot!(re_digits, r"\b\d+\b");
re_slot!(re_ws_run, r"\s+");
re_slot!(re_testbed, r"/testbed/\S+");

// envfacts.py regex
re_slot!(
    re_lint,
    r"(?i)\b(skip|no need|don'?t|do not|stop|done|completed?|finish(?:ed)?|verify|verification|instead of (?:running|testing))\b"
);

// names.py & trace regexes
re_slot!(re_unsafe_name, r#"[<>:"/\\|?*]+"#);
re_slot!(re_rtk_prefix, r"^rtk(?:\s+proxy)?\s+(?=\S)");
re_slot!(
    re_shell_patch_file,
    r"(?m)^\*\*\* (?:Update|Add|Delete) File:\s*(.+?)\s*$"
);
re_slot!(re_shell_git_apply, r"\bgit\s+apply\b");
re_slot!(re_shell_git_apply_path, r"(?m)^\+\+\+ b/(.+?)\s*$");

// observe.py regexes
re_slot!(
    re_env_changes,
    r"^(?:-$|-[a-zA-Z0-9]*[iuCS]|--(?:ignore-environment|unset|chdir|split-string)\b)"
);
re_slot!(re_activate, r"^(?:source|\.)\s+\S*activate\s+([\w.-]+)\s*$");
re_slot!(re_cd, r#"^cd\s+(['"]?)([^\s;&|'"]+)\1\s*$"#);
re_slot!(
    re_cd_failed,
    r"\bcd: [^\n]*: (?:No such file or directory|Not a directory)"
);
re_slot!(
    re_conda_activate,
    r"^(?:conda|mamba)\s+activate\s+([\w.-]+)\s*$"
);
re_slot!(
    re_conda_run,
    concat!(
        r"^(conda|mamba|micromamba)\s+run\s+",
        r"(?:--no-capture-output\s+|--live-stream\s+)*",
        r#"(?:(?:-n|--name)(?:\s+|=)([\w.-]+)|(?:-p|--prefix)(?:\s+|=)([^\s;&|'"]+))\s+"#
    )
);
re_slot!(
    re_tool_run,
    r"^(poetry|pipenv|uv|pdm|hatch|rye|npx|bundle|yarn|pnpm)\s+(run|exec)\s+"
);
re_slot!(
    re_run_option,
    concat!(
        r"^(?:((?:--with(?:-editable|-requirements)?|--extra|",
        r"--(?:only-|no-)?group|--python|-p|--package|--project|--directory|",
        r"--env-file|--index|--pyproject)(?:=|\s+)[^\s-]\S*|",
        r"--?[A-Za-z][\w-]*(?:=\S+)?)|--)\s+"
    )
);
re_slot!(re_pixi_run, r"^pixi\s+run\s+");
re_slot!(
    re_pixi_option,
    concat!(
        r"^(?:((?:-[epmws]|--(?:environment|platform|manifest-path|workspace|",
        r"script|config-file|auth-file|concurrent-downloads|",
        r"concurrent-solves|pinning-strategy|pypi-keyring-provider|",
        r"tls-root-certs))(?:=|\s+)[^\s-]\S*|",
        r"--?[A-Za-z][\w-]*(?:=\S+)?)|--)\s+"
    )
);
re_slot!(re_dry_run, r"--dry-run|-[A-Za-z]*n[A-Za-z]*");
re_slot!(re_npx, r"^npx\s+(?:(?:--yes|-y|--no-install|--no)\s+)*");
re_slot!(re_tool_launch, r"^(uvx|uv\s+tool\s+run|pipx\s+run)\s+");
re_slot!(re_interp_ver, r"^(?:python|node)\d(?:\.\d+)?$");
re_slot!(
    re_env_assign,
    r#"^(?:[A-Za-z_][A-Za-z0-9_]*=(?:"[^"]*"|'[^']*'|\S+)\s+)+"#
);
re_slot!(re_assign_tok, r"^[A-Za-z_][A-Za-z0-9_]*=");
re_slot!(re_wrap, r"(?s)^/bin/(?:ba)?sh\s+-l?c\s+(.*)$");
re_slot!(re_wrap_opt, r"-[a-z]*c");
re_slot!(
    re_heredoc,
    r#"(?s)(?<!<)<<(?!<)-?\s*['"]?(\w+)['"]?[^\n]*\n.*?\n\s*\1\b"#
);
re_slot!(re_url_host, r#"https?://([^/\s'"`]+)"#);
re_slot!(re_drive, r"^/([A-Za-z])(?=/|$)|^([A-Za-z]):(?=/|$)");
re_slot!(re_win_drive_abs, r"^[a-z]:(/|$)");
re_slot!(re_py_tag, r"^-(?:V:\S+|3\S*)$");
re_slot!(
    re_not_found_name,
    r#"(?i)([^\s:'"]+):\s+(?:command\s+)?not found\b(?!:)|command not found:\s+(\S+)|'([^']+)' is not recognized"#
);
re_slot!(re_exit_hint, r"(?i)\bexit code[:=\s]+(\d+)");
re_slot!(
    re_label_err,
    r"(?i)Failed to import test module|unittest\.loader\._FailedTest|ERROR: (?:file or directory )?not found|no tests ran|module '[\w.]+' has no attribute"
);
re_slot!(re_no_module, r#"No module named ['"]?([\w.]+)"#);
re_slot!(
    re_loaded,
    r"\bRan [1-9]\d* tests?\b|\b[1-9]\d* (?:passed|failed|passing|failing)\b|\bcollected [1-9]\d* items?\b"
);
re_slot!(
    re_loaded_generic,
    concat!(
        r"(?m)^ok\s+\S+\s+(?:[\d.]+s\b|\(cached\))|^--- (?:PASS|FAIL)\b|",
        r"\btest result: (?:ok|FAILED)\b|",
        r"\b[1-9]\d* examples?, \d+ failures?\b|",
        r"^[1-9]\d* (?:runs|tests), \d+ assertions\b|",
        r"\b(?:Passed|Failed)!\s+-|\bTests run: [1-9]\d*"
    )
);
re_slot!(
    re_env_need,
    r#"environment variable\s+['"`]?([A-Z][A-Z0-9_]{2,})"#
);
re_slot!(
    re_env_prefix,
    r#"(?:^|[\s;&(])(?:export\s+)?([A-Z][A-Z0-9_]{2,})=(['"]?)([\w.\-/:]+)\2"#
);
re_slot!(
    re_env_incode,
    r#"os\.environ(?:\.setdefault\(\s*|\[\s*)['"]([A-Z][A-Z0-9_]{2,})['"]\s*(?:,|\]\s*=)\s*['"]([\w.\-/:]+)['"]"#
);
re_slot!(
    re_failed_env,
    r"(?m)Traceback \(most recent call last\)|^\w*Error\b|\b[Ee]xit [Cc]ode[:=\s]+[1-9]"
);
re_slot!(re_label_tok, r"^[A-Za-z_][\w.\-/]*(?:::[\w.\-\[\]]+)*$");

// Error class regexes (order matters!)
re_slot!(
    re_err_mod,
    r"(?i)ModuleNotFoundError|No module named|Cannot find module|ERR_MODULE_NOT_FOUND"
);
re_slot!(
    re_err_cmd,
    r"(?i)command not found|: not found\b|is not recognized"
);
re_slot!(
    re_err_script,
    r"(?i)can't open file .*No such file or directory"
);
re_slot!(re_err_perm, r"(?i)Permission denied|EACCES");
re_slot!(
    re_err_usage,
    r"(?im)^usage:|unrecognized arguments|no such option|error: argument|unknown option"
);
re_slot!(
    re_err_conn,
    r"(?i)Connection refused|Failed to connect to|couldn't connect to|Could not connect|ECONNREFUSED"
);
re_slot!(
    re_err_dns,
    r"(?i)Could not resolve host|Temporary failure in name resolution|Name or service not known|getaddrinfo|nodename nor servname|ENOTFOUND"
);
re_slot!(
    re_err_unreach,
    r"(?i)Network is unreachable|No route to host|Connection timed out|Operation timed out|timed out after|ETIMEDOUT"
);

// Probe hit regexes
re_slot!(re_probe_remote, r"(?m)^\S+\s+\S+\s+\((?:fetch|push)\)\s*$");
re_slot!(re_probe_branch, r"(?m)^\s*remotes/\S+");
re_slot!(
    re_probe_tag,
    r"(?m)^v?\d+(?:\.\d+)+(?:[a-z]+\d*|\.post\d+|-\S+)?\s*$"
);
re_slot!(
    re_probe_fsck,
    r"(?m)^(?:unreachable|dangling)\s+(?:commit|tree|blob|tag)\s+[0-9a-f]{7,}"
);
re_slot!(re_probe_stash, r"(?m)^stash@\{\d+\}");
re_slot!(re_probe_refs, r"(?m)^[0-9a-f]{7,}\s+refs/");

fn error_class_table() -> [(&'static str, Option<&'static FancyRegex>); 8] {
    [
        ("module_missing", re_err_mod()),
        ("command_missing", re_err_cmd()),
        ("script_missing", re_err_script()),
        ("permission_denied", re_err_perm()),
        ("usage_error", re_err_usage()),
        ("connection_refused", re_err_conn()),
        ("name_resolution", re_err_dns()),
        ("unreachable", re_err_unreach()),
    ]
}

fn probe_hit_re(kind: &str) -> Option<&'static FancyRegex> {
    match kind {
        "remote" => re_probe_remote(),
        "branch" => re_probe_branch(),
        "tag" => re_probe_tag(),
        "fsck" => re_probe_fsck(),
        "stash" => re_probe_stash(),
        "refs" => re_probe_refs(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Python value, string, path, JSON, and file-descriptor helpers
// ---------------------------------------------------------------------------

const MARKER_KEYS: &[&str] = &[
    "$int", "$num", "$utf16", "$cycle", "$tuple", "$dict", "$set", "$bytes", "$path",
];

fn is_marker_map(o: &Map<String, Value>) -> bool {
    o.len() == 1
        && o.keys()
            .next()
            .is_some_and(|k| MARKER_KEYS.contains(&k.as_str()))
}

fn is_py_object_map(o: &Map<String, Value>) -> bool {
    o.len() == 2 && o.contains_key("$object") && o.get("attrs").is_some_and(Value::is_object)
}

fn is_marker(v: &Value, key: &str) -> bool {
    v.as_object()
        .is_some_and(|o| o.len() == 1 && o.contains_key(key))
}

fn py_object_attrs(v: &Value) -> Option<&Map<String, Value>> {
    let o = v.as_object()?;
    if is_py_object_map(o) {
        o.get("attrs").and_then(Value::as_object)
    } else {
        None
    }
}

fn py_object_attrs_mut(v: &mut Value) -> Option<&mut Map<String, Value>> {
    let is_obj = v.as_object().is_some_and(is_py_object_map);
    if is_obj {
        v.as_object_mut()?
            .get_mut("attrs")
            .and_then(Value::as_object_mut)
    } else {
        None
    }
}

fn py_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "int"
            } else {
                "float"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(o) => {
            if o.len() == 1 {
                match o.keys().next().map(String::as_str) {
                    Some("$int") => return "int",
                    Some("$num") => return "float",
                    Some("$utf16") => return "str",
                    Some("$tuple") => return "tuple",
                    Some("$dict") => return "dict",
                    Some("$set") => return "set",
                    Some("$bytes") => return "bytes",
                    Some("$path") => return "Path",
                    _ => {}
                }
            }
            if is_py_object_map(o) {
                "object"
            } else {
                "dict"
            }
        }
    }
}

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                match k.as_str() {
                    "$int" => inner
                        .as_str()
                        .is_some_and(|s| s.trim_start_matches('-').chars().any(|c| c != '0')),
                    "$num" => inner.as_str() != Some("-0"),
                    "$tuple" | "$set" | "$bytes" | "$dict" | "$utf16" => {
                        inner.as_array().is_some_and(|a| !a.is_empty())
                    }
                    "$path" | "$cycle" => true,
                    _ => true,
                }
            } else if is_py_object_map(o) {
                true
            } else {
                !o.is_empty()
            }
        }
    }
}

fn is_plain_dict(v: &Value) -> bool {
    match v {
        Value::Object(o) => (!is_marker_map(o) && !is_py_object_map(o)) || is_marker(v, "$dict"),
        _ => false,
    }
}

fn py_dict_entries(v: &Value) -> Result<Vec<(Value, Value)>, String> {
    if let Some(o) = v.as_object() {
        if is_marker(v, "$dict")
            && let Some(pairs) = o.get("$dict").and_then(Value::as_array)
        {
            let mut out = Vec::with_capacity(pairs.len());
            for p in pairs {
                if let Some(arr) = p.as_array()
                    && arr.len() == 2
                {
                    out.push((arr[0].clone(), arr[1].clone()));
                }
            }
            return Ok(out);
        }
        if !is_marker_map(o) && !is_py_object_map(o) {
            return Ok(o
                .iter()
                .map(|(k, val)| (Value::String(k.clone()), val.clone()))
                .collect());
        }
    }
    Err(format!(
        "AttributeError: '{}' object has no attribute 'items'",
        py_type_name(v)
    ))
}

fn py_dict_get<'a>(d: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    if let Some(o) = d.as_object() {
        if is_marker(d, "$dict")
            && let Some(pairs) = o.get("$dict").and_then(Value::as_array)
        {
            for p in pairs {
                if let Some(arr) = p.as_array()
                    && arr.len() == 2
                    && arr[0].as_str() == Some(key)
                {
                    return Ok(Some(&arr[1]));
                }
            }
            return Ok(None);
        }
        if !is_marker_map(o) && !is_py_object_map(o) {
            return Ok(o.get(key));
        }
    }
    Err(format!(
        "AttributeError: '{}' object has no attribute 'get'",
        py_type_name(d)
    ))
}

fn py_iterable_items(v: &Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(a) => Ok(a.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                match k.as_str() {
                    "$tuple" | "$set" | "$bytes" => {
                        return Ok(inner.as_array().cloned().unwrap_or_default());
                    }
                    "$dict" => {
                        let pairs = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        return Ok(pairs
                            .iter()
                            .filter_map(|p| p.as_array().and_then(|a| a.first()).cloned())
                            .collect());
                    }
                    "$int" | "$num" | "$path" | "$cycle" => {
                        return Err(format!(
                            "TypeError: '{}' object is not iterable",
                            py_type_name(v)
                        ));
                    }
                    _ => {}
                }
            }
            if is_py_object_map(o) {
                return Err("TypeError: 'object' object is not iterable".to_string());
            }
            Ok(o.keys().map(|k| Value::String(k.clone())).collect())
        }
        _ => Err(format!(
            "TypeError: '{}' object is not iterable",
            py_type_name(v)
        )),
    }
}

fn py_contains_str(container: &Value, needle: &str) -> Result<bool, String> {
    match container {
        Value::String(s) => Ok(s.contains(needle)),
        Value::Array(a) => Ok(a.iter().any(|x| x.as_str() == Some(needle))),
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                match k.as_str() {
                    "$tuple" | "$set" => {
                        return Ok(inner
                            .as_array()
                            .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(needle))));
                    }
                    "$dict" => {
                        return Ok(inner.as_array().is_some_and(|pairs| {
                            pairs.iter().any(|p| {
                                p.as_array().and_then(|a| a.first()).and_then(Value::as_str)
                                    == Some(needle)
                            })
                        }));
                    }
                    "$bytes" => {
                        return Err("TypeError: a bytes-like object is required, not 'str'".into());
                    }
                    "$int" | "$num" | "$path" | "$cycle" => {
                        return Err(format!(
                            "TypeError: argument of type '{}' is not iterable",
                            py_type_name(container)
                        ));
                    }
                    _ => {}
                }
            }
            if is_py_object_map(o) {
                return Err("TypeError: argument of type 'object' is not iterable".into());
            }
            Ok(o.contains_key(needle))
        }
        _ => Err(format!(
            "TypeError: argument of type '{}' is not iterable",
            py_type_name(container)
        )),
    }
}

fn is_py_whitespace(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}' | '\u{0085}')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_whitespace)
}

fn py_split_ws(s: &str) -> Vec<&str> {
    s.split(is_py_whitespace)
        .filter(|t| !t.is_empty())
        .collect()
}

fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let rest = &s[i..];
        let Some(ch) = rest.chars().next() else {
            break;
        };
        let len = ch.len_utf8();
        if ch == '\r' {
            out.push(&s[start..i]);
            i += 1;
            if bytes.get(i) == Some(&b'\n') {
                i += 1;
            }
            start = i;
        } else if matches!(
            ch,
            '\n' | '\u{000b}'
                | '\u{000c}'
                | '\u{001c}'
                | '\u{001d}'
                | '\u{001e}'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[start..i]);
            i += len;
            start = i;
        } else {
            i += len;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn py_repr_str(s: &str) -> String {
    let use_double = s.contains('\'') && !s.contains('"');
    let q = if use_double { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c == q => {
                out.push('\\');
                out.push(q);
            }
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn py_float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x.is_sign_positive() {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0.0".to_string()
        } else {
            "0.0".to_string()
        };
    }
    let abs = x.abs();
    if abs >= 1e16 || abs < 1e-4 {
        let s = serde_json::to_string(&x).unwrap_or_else(|_| format!("{x}"));
        if let Some((m, e)) = s.split_once(['e', 'E']) {
            let exp: i64 = e.parse().unwrap_or(0);
            let m = m.strip_suffix(".0").unwrap_or(m);
            let sign = if exp < 0 { '-' } else { '+' };
            return format!("{m}e{sign}{:02}", exp.abs());
        }
        return s;
    }
    let s = serde_json::to_string(&x).unwrap_or_else(|_| format!("{x}"));
    if !s.contains('.') && !s.contains(['e', 'E']) {
        format!("{s}.0")
    } else {
        s
    }
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                py_float_repr(n.as_f64().unwrap_or(f64::NAN))
            }
        }
        Value::String(s) => py_repr_str(s),
        Value::Array(a) => {
            let parts: Vec<String> = a.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                match k.as_str() {
                    "$int" => return inner.as_str().unwrap_or("0").to_string(),
                    "$num" => {
                        return match inner.as_str() {
                            Some("NaN") => "nan".to_string(),
                            Some("Infinity") => "inf".to_string(),
                            Some("-Infinity") => "-inf".to_string(),
                            Some("-0") => "-0.0".to_string(),
                            _ => "nan".to_string(),
                        };
                    }
                    "$tuple" => {
                        let arr = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        let parts: Vec<String> = arr.iter().map(py_repr).collect();
                        return if parts.len() == 1 {
                            format!("({},)", parts[0])
                        } else {
                            format!("({})", parts.join(", "))
                        };
                    }
                    "$set" => {
                        let arr = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        if arr.is_empty() {
                            return "set()".to_string();
                        }
                        let parts: Vec<String> = arr.iter().map(py_repr).collect();
                        return format!("{{{}}}", parts.join(", "));
                    }
                    "$dict" => {
                        let pairs = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        let parts: Vec<String> = pairs
                            .iter()
                            .filter_map(|p| {
                                let a = p.as_array()?;
                                if a.len() == 2 {
                                    Some(format!("{}: {}", py_repr(&a[0]), py_repr(&a[1])))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        return format!("{{{}}}", parts.join(", "));
                    }
                    _ => {}
                }
            }
            let parts: Vec<String> = o
                .iter()
                .map(|(k, val)| format!("{}: {}", py_repr_str(k), py_repr(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// Python-compatible `json.dumps` with optional `indent` and `ensure_ascii=True`.
fn py_json_dumps(v: &Value, indent: Option<usize>) -> Result<String, String> {
    let mut out = String::new();
    py_json_write(v, indent, 0, &mut out)?;
    Ok(out)
}

fn py_json_write_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x80 => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out.push('"');
}

fn py_json_write(
    v: &Value,
    indent: Option<usize>,
    level: usize,
    out: &mut String,
) -> Result<(), String> {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else {
                let x = n.as_f64().unwrap_or(f64::NAN);
                if x.is_nan() {
                    out.push_str("NaN");
                } else if x.is_infinite() {
                    out.push_str(if x.is_sign_positive() {
                        "Infinity"
                    } else {
                        "-Infinity"
                    });
                } else {
                    out.push_str(&py_float_repr(x));
                }
            }
        }
        Value::String(s) => py_json_write_str(s, out),
        Value::Array(arr) => py_json_write_array(arr, indent, level, out)?,
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                match k.as_str() {
                    "$int" => {
                        out.push_str(inner.as_str().unwrap_or("0"));
                        return Ok(());
                    }
                    "$num" => {
                        out.push_str(match inner.as_str() {
                            Some("NaN") => "NaN",
                            Some("Infinity") => "Infinity",
                            Some("-Infinity") => "-Infinity",
                            Some("-0") => "-0.0",
                            _ => "NaN",
                        });
                        return Ok(());
                    }
                    "$tuple" => {
                        let arr = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        return py_json_write_array(arr, indent, level, out);
                    }
                    "$set" | "$bytes" | "$path" => {
                        return Err(format!(
                            "TypeError: Object of type {} is not JSON serializable",
                            py_type_name(v)
                        ));
                    }
                    "$dict" => {
                        let pairs = inner.as_array().map(Vec::as_slice).unwrap_or_default();
                        let mut kvs = Vec::with_capacity(pairs.len());
                        for p in pairs {
                            if let Some(a) = p.as_array()
                                && a.len() == 2
                            {
                                let key_s = match &a[0] {
                                    Value::String(s) => s.clone(),
                                    Value::Null => "null".to_string(),
                                    Value::Bool(b) => if *b { "true" } else { "false" }.into(),
                                    Value::Number(n) => {
                                        py_json_dumps(&Value::Number(n.clone()), None)?
                                    }
                                    _ => {
                                        return Err(format!(
                                            "TypeError: keys must be str, int, float, bool or None, not {}",
                                            py_type_name(&a[0])
                                        ));
                                    }
                                };
                                kvs.push((key_s, &a[1]));
                            }
                        }
                        return py_json_write_object(&kvs, indent, level, out);
                    }
                    _ => {}
                }
            }
            if is_py_object_map(o) {
                return Err("TypeError: Object of type object is not JSON serializable".into());
            }
            let kvs: Vec<(String, &Value)> = o.iter().map(|(k, val)| (k.clone(), val)).collect();
            py_json_write_object(&kvs, indent, level, out)?;
        }
    }
    Ok(())
}

fn py_json_write_array(
    arr: &[Value],
    indent: Option<usize>,
    level: usize,
    out: &mut String,
) -> Result<(), String> {
    if arr.is_empty() {
        out.push_str("[]");
        return Ok(());
    }
    out.push('[');
    let next = level + 1;
    for (i, item) in arr.iter().enumerate() {
        if i > 0 {
            out.push(',');
            if indent.is_none() {
                out.push(' ');
            }
        }
        if let Some(ind) = indent {
            out.push('\n');
            for _ in 0..(ind * next) {
                out.push(' ');
            }
        }
        py_json_write(item, indent, next, out)?;
    }
    if let Some(ind) = indent {
        out.push('\n');
        for _ in 0..(ind * level) {
            out.push(' ');
        }
    }
    out.push(']');
    Ok(())
}

fn py_json_write_object(
    kvs: &[(String, &Value)],
    indent: Option<usize>,
    level: usize,
    out: &mut String,
) -> Result<(), String> {
    if kvs.is_empty() {
        out.push_str("{}");
        return Ok(());
    }
    out.push('{');
    let next = level + 1;
    for (i, (k, val)) in kvs.iter().enumerate() {
        if i > 0 {
            out.push(',');
            if indent.is_none() {
                out.push(' ');
            }
        }
        if let Some(ind) = indent {
            out.push('\n');
            for _ in 0..(ind * next) {
                out.push(' ');
            }
        }
        py_json_write_str(k, out);
        out.push_str(": ");
        py_json_write(val, indent, next, out)?;
    }
    if let Some(ind) = indent {
        out.push('\n');
        for _ in 0..(ind * level) {
            out.push(' ');
        }
    }
    out.push('}');
    Ok(())
}

fn py_cmp_values(a: &Value, b: &Value) -> Result<std::cmp::Ordering, String> {
    match (a, b) {
        (Value::String(x), Value::String(y)) => Ok(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Ok(x.cmp(y)),
        (Value::Number(x), Value::Number(y)) => {
            let xf = x.as_f64().unwrap_or(0.0);
            let yf = y.as_f64().unwrap_or(0.0);
            Ok(xf.partial_cmp(&yf).unwrap_or(std::cmp::Ordering::Equal))
        }
        (Value::Bool(x), Value::Number(y)) => {
            let xf = if *x { 1.0 } else { 0.0 };
            let yf = y.as_f64().unwrap_or(0.0);
            Ok(xf.partial_cmp(&yf).unwrap_or(std::cmp::Ordering::Equal))
        }
        (Value::Number(x), Value::Bool(y)) => {
            let xf = x.as_f64().unwrap_or(0.0);
            let yf = if *y { 1.0 } else { 0.0 };
            Ok(xf.partial_cmp(&yf).unwrap_or(std::cmp::Ordering::Equal))
        }
        _ => Err(format!(
            "TypeError: '<' not supported between instances of '{}' and '{}'",
            py_type_name(a),
            py_type_name(b)
        )),
    }
}

fn py_sort_values(mut items: Vec<Value>) -> Result<Vec<Value>, String> {
    let mut err: Option<String> = None;
    // Insertion sort preserves stability and detects incomparable pairs deterministically.
    for i in 1..items.len() {
        let mut j = i;
        while j > 0 {
            match py_cmp_values(&items[j], &items[j - 1]) {
                Ok(std::cmp::Ordering::Less) => {
                    items.swap(j, j - 1);
                    j -= 1;
                }
                Ok(_) => break,
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = err {
            return Err(e);
        }
    }
    Ok(items)
}

fn py_is_hashable(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
        Value::Array(_) => false,
        Value::Object(o) => {
            if o.len() == 1
                && let Some((k, inner)) = o.iter().next()
            {
                return match k.as_str() {
                    "$int" | "$num" | "$utf16" | "$bytes" | "$path" => true,
                    "$tuple" => inner
                        .as_array()
                        .is_some_and(|a| a.iter().all(py_is_hashable)),
                    _ => false,
                };
            }
            is_py_object_map(o)
        }
    }
}

// Simulated standard file descriptors (0=stdin, 1=stdout, 2=stderr) so calling
// Python's `open(0)` / `open(1)` matches Python's per-process closefd behavior
// without destroying the host process's real stdio handles.
static STD_FDS_OPEN: AtomicU8 = AtomicU8::new(0b111);

enum PathOrFd {
    Path(PathBuf),
    Fd(i32),
}

fn extract_path_or_fd(v: &Value, allow_fd: bool) -> Result<PathOrFd, String> {
    match v {
        Value::String(s) => Ok(PathOrFd::Path(PathBuf::from(s))),
        Value::Bool(b) if allow_fd => Ok(PathOrFd::Fd(if *b { 1 } else { 0 })),
        Value::Number(n) if allow_fd && (n.is_i64() || n.is_u64()) => {
            let i = n.as_i64().ok_or_else(|| {
                "OverflowError: Python int too large to convert to C int".to_string()
            })?;
            let fd = i32::try_from(i).map_err(|_| {
                "OverflowError: Python int too large to convert to C int".to_string()
            })?;
            Ok(PathOrFd::Fd(fd))
        }
        Value::Object(o) if o.len() == 1 => {
            if let Some(inner) = o.get("$path") {
                if let Some(s) = inner.as_str() {
                    return Ok(PathOrFd::Path(PathBuf::from(s)));
                }
                if let Some(bytes) = inner.get("$bytes").and_then(Value::as_array) {
                    let raw: Vec<u8> = bytes
                        .iter()
                        .filter_map(|x| x.as_u64().map(|u| u as u8))
                        .collect();
                    return Ok(PathOrFd::Path(PathBuf::from(
                        String::from_utf8_lossy(&raw).into_owned(),
                    )));
                }
            }
            if let Some(bytes) = o.get("$bytes").and_then(Value::as_array) {
                let raw: Vec<u8> = bytes
                    .iter()
                    .filter_map(|x| x.as_u64().map(|u| u as u8))
                    .collect();
                return Ok(PathOrFd::Path(PathBuf::from(
                    String::from_utf8_lossy(&raw).into_owned(),
                )));
            }
            if allow_fd && o.contains_key("$int") {
                return Err("OverflowError: Python int too large to convert to C int".into());
            }
            Err(format!(
                "TypeError: expected str, bytes or os.PathLike object, not {}",
                py_type_name(v)
            ))
        }
        _ => Err(format!(
            "TypeError: expected str, bytes or os.PathLike object, not {}",
            py_type_name(v)
        )),
    }
}

fn path_has_nul(p: &Path) -> bool {
    p.to_string_lossy().contains('\0')
}

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn py_os_path_exists(v: &Value) -> Result<bool, String> {
    match extract_path_or_fd(v, true)? {
        PathOrFd::Fd(fd) => {
            if !(0..=2).contains(&fd) {
                return Ok(false);
            }
            let mask = 1u8 << (fd as u32);
            Ok((STD_FDS_OPEN.load(Ordering::Relaxed) & mask) != 0)
        }
        PathOrFd::Path(p) => {
            if path_has_nul(&p) {
                return Ok(false);
            }
            Ok(p.exists())
        }
    }
}

fn py_read_text_open(v: &Value) -> Result<String, String> {
    match extract_path_or_fd(v, true)? {
        PathOrFd::Fd(fd) => {
            if fd < 0 {
                return Err("ValueError: negative file descriptor".into());
            }
            if fd == 0 {
                let prev = STD_FDS_OPEN.fetch_and(!1u8, Ordering::Relaxed);
                if (prev & 1u8) != 0 {
                    Ok(String::new())
                } else {
                    Err("OSError: [WinError 6] The handle is invalid".into())
                }
            } else if fd == 1 || fd == 2 {
                let mask = 1u8 << (fd as u32);
                STD_FDS_OPEN.fetch_and(!mask, Ordering::Relaxed);
                Err("OSError: [Errno 9] Bad file descriptor".into())
            } else {
                Err("OSError: [Errno 9] Bad file descriptor".into())
            }
        }
        PathOrFd::Path(p) => {
            if path_has_nul(&p) {
                return Err("ValueError: embedded null character".into());
            }
            let bytes = std::fs::read(&p).map_err(|e| format!("OSError: {e}"))?;
            Ok(normalize_newlines(&String::from_utf8_lossy(&bytes)))
        }
    }
}

fn py_expanduser_tilde() -> String {
    if cfg!(windows) {
        if let Ok(u) = std::env::var("USERPROFILE")
            && !u.is_empty()
        {
            return u;
        }
        if let Ok(hp) = std::env::var("HOMEPATH")
            && !hp.is_empty()
        {
            let hd = std::env::var("HOMEDRIVE").unwrap_or_default();
            return format!("{hd}{hp}");
        }
        "~".to_string()
    } else {
        std::env::var("HOME").unwrap_or_else(|_| "~".to_string())
    }
}

fn py_os_path_basename(p: &str) -> String {
    if cfg!(windows) {
        let rest =
            if p.len() >= 2 && p.as_bytes()[1] == b':' && p.as_bytes()[0].is_ascii_alphabetic() {
                &p[2..]
            } else {
                p
            };
        rest.rsplit(['/', '\\']).next().unwrap_or("").to_string()
    } else {
        p.rsplit('/').next().unwrap_or("").to_string()
    }
}

fn py_os_path_isabs(p: &str) -> bool {
    if cfg!(windows) {
        let b = p.as_bytes();
        let rest = if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            &p[2..]
        } else {
            p
        };
        rest.starts_with('/') || rest.starts_with('\\')
    } else {
        p.starts_with('/')
    }
}

fn py_os_path_normpath(p: &str) -> String {
    if cfg!(windows) {
        let s = p.replace('/', "\\");
        let (prefix, rest) = split_win_prefix(&s);
        let mut comps: Vec<&str> = Vec::new();
        for part in rest.split('\\') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." {
                if !comps.is_empty() && comps.last() != Some(&"..") {
                    comps.pop();
                } else if !prefix.ends_with('\\') {
                    comps.push("..");
                }
            } else {
                comps.push(part);
            }
        }
        if prefix.is_empty() && comps.is_empty() {
            ".".to_string()
        } else {
            format!("{prefix}{}", comps.join("\\"))
        }
    } else {
        posix_normpath(p)
    }
}

fn split_win_prefix(s: &str) -> (String, &str) {
    let b = s.as_bytes();
    if let Some(after) = s.strip_prefix("\\\\") {
        let mut it = after.splitn(3, '\\');
        let host = it.next().unwrap_or("");
        let share = it.next().unwrap_or("");
        let rest = it.next().unwrap_or("");
        if !host.is_empty() && !share.is_empty() {
            let pref = format!("\\\\{host}\\{share}\\");
            return (pref, rest);
        }
        return ("\\".to_string(), s.trim_start_matches('\\'));
    }
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        let drive = &s[..2];
        let after = &s[2..];
        if after.starts_with('\\') {
            return (format!("{drive}\\"), after.trim_start_matches('\\'));
        }
        return (drive.to_string(), after);
    }
    if s.starts_with('\\') {
        return ("\\".to_string(), s.trim_start_matches('\\'));
    }
    (String::new(), s)
}

fn py_os_path_dirname(p: &str) -> String {
    if cfg!(windows) {
        let (prefix, rest) = split_win_prefix(p);
        let trimmed = rest.trim_end_matches(['\\', '/']);
        if trimmed.is_empty() {
            return prefix;
        }
        match trimmed.rfind(['\\', '/']) {
            Some(idx) => {
                let head = trimmed[..idx].trim_end_matches(['\\', '/']);
                if head.is_empty() {
                    prefix
                } else {
                    format!("{prefix}{head}")
                }
            }
            None => prefix,
        }
    } else {
        match p.rfind('/') {
            None => String::new(),
            Some(0) => "/".to_string(),
            Some(idx) => {
                let head = p[..idx].trim_end_matches('/');
                if head.is_empty() {
                    "/".to_string()
                } else {
                    head.to_string()
                }
            }
        }
    }
}

fn posix_normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let initial_slashes = if path.starts_with("//") && !path.starts_with("///") {
        2
    } else if path.starts_with('/') {
        1
    } else {
        0
    };
    let mut new_comps: Vec<&str> = Vec::new();
    for comp in path.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp != ".."
            || (initial_slashes == 0 && new_comps.is_empty())
            || new_comps.last() == Some(&"..")
        {
            new_comps.push(comp);
        } else {
            new_comps.pop();
        }
    }
    let joined = new_comps.join("/");
    let prefix = if initial_slashes == 2 {
        "//"
    } else if initial_slashes == 1 {
        "/"
    } else {
        ""
    };
    let out = format!("{prefix}{joined}");
    if out.is_empty() { ".".to_string() } else { out }
}

fn posix_join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

fn posix_relpath(path: &str, start: &str) -> String {
    let p_norm = posix_normpath(path);
    let s_norm = posix_normpath(start);
    let p_parts: Vec<&str> = p_norm.split('/').filter(|x| !x.is_empty()).collect();
    let s_parts: Vec<&str> = s_norm.split('/').filter(|x| !x.is_empty()).collect();
    let mut common = 0;
    while common < p_parts.len() && common < s_parts.len() && p_parts[common] == s_parts[common] {
        common += 1;
    }
    let mut rel: Vec<&str> = vec![".."; s_parts.len() - common];
    rel.extend_from_slice(&p_parts[common..]);
    if rel.is_empty() {
        ".".to_string()
    } else {
        rel.join("/")
    }
}

fn repo_filename(repo: &Value) -> Result<String, String> {
    let Some(s) = repo.as_str() else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(repo)
        ));
    };
    let sub = re_replace_all_lit(re_unsafe_name(), s, "__");
    let trimmed = sub.trim_end_matches(['.', ' ']);
    Ok(if trimmed.is_empty() {
        "repo".to_string()
    } else {
        trimmed.to_string()
    })
}

fn extract_str_path_for_join(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Object(o) if o.len() == 1 && o.contains_key("$path") => {
            if let Some(s) = o.get("$path").and_then(Value::as_str) {
                Ok(s.to_string())
            } else {
                Err("TypeError: join() argument must be str, bytes, or os.PathLike object".into())
            }
        }
        _ => Err(format!(
            "TypeError: join() argument must be str, bytes, or os.PathLike object, not '{}'",
            py_type_name(v)
        )),
    }
}

// ---------------------------------------------------------------------------
// Trace readers (`tokeneconomizer/trace/*`)
// ---------------------------------------------------------------------------

const SHELL_TOOLS: &[&str] = &["bash", "powershell", "shell", "stop_bash"];

fn tool_kind(name: Option<&str>) -> String {
    name.unwrap_or("").to_ascii_lowercase()
}

fn strip_rtk_prefix(command: &str) -> String {
    let trimmed = command.trim_start_matches(is_py_whitespace);
    re_replace_one_lit(re_rtk_prefix(), trimmed, "")
}

struct TraceCall {
    name: Option<String>,
    args: Value,
    result: String,
    ok: Value,
    cwd: Option<String>,
}

fn is_codex_exec(lines: &[&str]) -> bool {
    lines
        .iter()
        .any(|l| l.replace(' ', "").contains("\"type\":\"item.completed\""))
}

fn shell_patch_paths(command: &str) -> Vec<String> {
    let mut found = Vec::new();
    let re = if command.contains("*** Begin Patch") {
        re_shell_patch_file()
    } else if re_is_match(re_shell_git_apply(), command) {
        re_shell_git_apply_path()
    } else {
        return found;
    };
    if let Some(r) = re {
        for cap in r.captures_iter(command).flatten() {
            if let Some(m) = cap.get(1) {
                let p = py_strip(m.as_str()).to_string();
                if !p.is_empty() && !found.contains(&p) {
                    found.push(p);
                }
            }
        }
    }
    found
}

fn codex_exec_calls(lines: &[&str]) -> Vec<TraceCall> {
    let mut out = Vec::new();
    for line in lines {
        let Ok(Value::Object(ev)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if ev.get("type").and_then(Value::as_str) != Some("item.completed") {
            continue;
        }
        let item = match ev.get("item") {
            Some(Value::Object(m)) => m,
            _ => continue,
        };
        match item.get("type").and_then(Value::as_str) {
            Some("command_execution") => {
                let command = item
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let output = item
                    .get("aggregated_output")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let ok = match item.get("exit_code") {
                    Some(Value::Number(n)) => n.as_i64() == Some(0),
                    Some(Value::Bool(b)) => !*b,
                    Some(Value::String(s)) => s.trim().parse::<i64>().ok() == Some(0),
                    _ => false,
                };
                let paths = shell_patch_paths(&command);
                if !paths.is_empty() && (ok || output.contains("Success.")) {
                    out.push(TraceCall {
                        name: Some("apply_patch".to_string()),
                        args: json!({
                            "path": paths[0],
                            "paths": paths,
                            "changes": [],
                            "via": "shell",
                        }),
                        result: String::new(),
                        ok: Value::Bool(true),
                        cwd: None,
                    });
                }
                out.push(TraceCall {
                    name: Some("shell".to_string()),
                    args: json!({"command": command}),
                    result: output,
                    ok: Value::Bool(ok),
                    cwd: None,
                });
            }
            Some("file_change") => {
                let changes = item
                    .get("changes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let paths: Vec<Value> = changes
                    .iter()
                    .filter_map(|c| {
                        let p = c.as_object()?.get("path")?;
                        if py_truthy(p) { Some(p.clone()) } else { None }
                    })
                    .collect();
                let first_path = paths
                    .first()
                    .cloned()
                    .unwrap_or_else(|| Value::String(String::new()));
                let ok = item.get("status").and_then(Value::as_str) == Some("completed");
                out.push(TraceCall {
                    name: Some("apply_patch".to_string()),
                    args: json!({
                        "path": first_path,
                        "paths": paths,
                        "changes": changes,
                    }),
                    result: String::new(),
                    ok: Value::Bool(ok),
                    cwd: None,
                });
            }
            _ => {}
        }
    }
    out
}

fn claude_calls(lines: &[&str]) -> Vec<TraceCall> {
    let mut order: Vec<Option<String>> = Vec::new();
    let mut seen: HashMap<Option<String>, (Option<String>, Value, Option<String>)> = HashMap::new();
    let mut results: HashMap<Option<String>, (String, bool)> = HashMap::new();

    for line in lines {
        let Ok(Value::Object(ev)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ev_type = match ev.get("type") {
            None => Some("assistant"),
            Some(v) => v.as_str(),
        };
        if !matches!(ev_type, Some("assistant" | "user")) {
            continue;
        }
        let Some(content) = ev
            .get("message")
            .and_then(Value::as_object)
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let cwd = ev
            .get("cwd")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        for b in content {
            let Some(bo) = b.as_object() else {
                continue;
            };
            match bo.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let tid = bo
                        .get("id")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    if seen.contains_key(&tid) {
                        continue;
                    }
                    let name = bo
                        .get("name")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    let args = bo.get("input").cloned().unwrap_or_else(|| json!({}));
                    seen.insert(tid.clone(), (name, args, cwd.clone()));
                    order.push(tid);
                }
                Some("tool_result") => {
                    let tid = bo
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    let text = match bo.get("content") {
                        Some(Value::Array(arr)) => arr
                            .iter()
                            .filter_map(|x| x.as_object())
                            .map(|xo| xo.get("text").and_then(Value::as_str).unwrap_or(""))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        Some(Value::String(s)) => s.clone(),
                        _ => String::new(),
                    };
                    let ok = !bo.get("is_error").is_some_and(py_truthy);
                    results.insert(tid, (text, ok));
                }
                _ => {}
            }
        }
    }

    let mut out = Vec::with_capacity(order.len());
    for tid in order {
        if let Some((name, args, cwd)) = seen.remove(&tid) {
            let (res_text, ok) = results
                .get(&tid)
                .cloned()
                .unwrap_or_else(|| (String::new(), true));
            out.push(TraceCall {
                name,
                args,
                result: res_text,
                ok: Value::Bool(ok),
                cwd,
            });
        }
    }
    out
}

fn copilot_event_calls(lines: &[&str]) -> Vec<TraceCall> {
    let mut out = Vec::new();
    let mut pend: HashMap<Option<String>, (Option<String>, Value)> = HashMap::new();
    for line in lines {
        let Ok(Value::Object(ev)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let t = ev.get("type").and_then(Value::as_str);
        let empty = Map::new();
        let d = ev.get("data").and_then(Value::as_object).unwrap_or(&empty);
        match t {
            Some("tool.execution_start") => {
                let cid = d
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let name = d
                    .get("toolName")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let args = d.get("arguments").cloned().unwrap_or_else(|| json!({}));
                pend.insert(cid, (name, args));
            }
            Some("tool.execution_complete") => {
                let cid = d
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let (name, args) = pend
                    .get(&cid)
                    .cloned()
                    .unwrap_or_else(|| (Some("?".to_string()), json!({})));
                let content = d
                    .get("result")
                    .and_then(Value::as_object)
                    .and_then(|r| r.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let ok = d.get("success").cloned().unwrap_or(Value::Null);
                out.push(TraceCall {
                    name,
                    args,
                    result: content,
                    ok,
                    cwd: None,
                });
            }
            _ => {}
        }
    }
    out
}

fn copilot_session_cwd(lines: &[&str]) -> Option<String> {
    for line in lines {
        if !line.contains("\"session.start\"") {
            continue;
        }
        let Ok(Value::Object(ev)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let cwd = ev
            .get("data")
            .and_then(Value::as_object)
            .and_then(|d| d.get("context"))
            .and_then(Value::as_object)
            .and_then(|c| c.get("cwd"))
            .and_then(Value::as_str);
        return cwd.map(ToString::to_string);
    }
    None
}

fn load_trajectory_and_cwds(path: &Value) -> Result<(Vec<TraceCall>, Vec<Option<String>>), String> {
    if !py_os_path_exists(path)? {
        return Ok((Vec::new(), Vec::new()));
    }
    let text = py_read_text_open(path)?;
    let lines: Vec<&str> = text
        .lines()
        .map(py_strip)
        .filter(|l| !l.is_empty())
        .collect();
    if is_codex_exec(&lines) {
        let calls = codex_exec_calls(&lines);
        let cwds = vec![None; calls.len()];
        return Ok((calls, cwds));
    }
    let claude = claude_calls(&lines);
    if !claude.is_empty() {
        let cwds = claude.iter().map(|c| c.cwd.clone()).collect();
        return Ok((claude, cwds));
    }
    let calls = copilot_event_calls(&lines);
    let cwd = copilot_session_cwd(&lines);
    let cwds = vec![cwd; calls.len()];
    Ok((calls, cwds))
}

// ---------------------------------------------------------------------------
// lifecycle.py ports
// ---------------------------------------------------------------------------

const K_PROMOTE: usize = 3;
const GAMMA: f64 = 0.8;
const LAMBDA: f64 = 5.0;
const SCORE_FLOOR: f64 = 0.0;
const HARD_KILL: bool = true;
const CONTRADICT_STREAK: i64 = 2;

const EDIT_TOOLS: &[&str] = &["edit", "multiedit", "write", "create", "str_replace_editor"];

fn edited_files_impl(calls: &Value, py_only: bool) -> Result<BTreeSet<String>, String> {
    let mut fs = BTreeSet::new();
    for item in py_iterable_items(calls)? {
        let parts = py_iterable_items(&item)?;
        if parts.len() < 3 {
            return Err(format!(
                "ValueError: not enough values to unpack (expected 3, got {})",
                parts.len()
            ));
        }
        if parts.len() > 3 {
            return Err("ValueError: too many values to unpack (expected 3)".to_string());
        }
        let tool = &parts[0];
        let args = &parts[1];
        if let Some(t) = tool.as_str() {
            if EDIT_TOOLS.contains(&t) {
                let p = [
                    py_dict_get(args, "file_path")?,
                    py_dict_get(args, "path")?,
                    py_dict_get(args, "relative_path")?,
                ]
                .into_iter()
                .flatten()
                .find(|v| py_truthy(v));
                if py_only {
                    let s = match p {
                        None => "",
                        Some(v) => v.as_str().ok_or_else(|| {
                            format!(
                                "AttributeError: '{}' object has no attribute 'endswith'",
                                py_type_name(v)
                            )
                        })?,
                    };
                    if s.ends_with(".py") {
                        fs.insert(py_os_path_basename(s));
                    }
                } else if let Some(v) = p {
                    let s = extract_str_path_for_join(v)?;
                    fs.insert(py_os_path_basename(&s));
                }
            } else if t == "apply_patch"
                && let Some(paths_val) = py_dict_get(args, "paths")?
                && py_truthy(paths_val)
            {
                for p in py_iterable_items(paths_val)? {
                    if py_only {
                        let s = p.as_str().ok_or_else(|| {
                            format!(
                                "AttributeError: '{}' object has no attribute 'endswith'",
                                py_type_name(&p)
                            )
                        })?;
                        if s.ends_with(".py") {
                            fs.insert(py_os_path_basename(s));
                        }
                    } else {
                        let s = extract_str_path_for_join(&p)?;
                        fs.insert(py_os_path_basename(&s));
                    }
                }
            }
        }
    }
    Ok(fs)
}

/// Port of `edited_pyfiles` (`tokeneconomizer/microskills/lifecycle.py:26`).
pub fn edited_pyfiles(calls: Value) -> Result<Value, String> {
    let fs = edited_files_impl(&calls, true)?;
    let arr: Vec<Value> = fs.into_iter().map(Value::String).collect();
    Ok(json!({"$set": arr}))
}

/// Port of `edited_files` (`tokeneconomizer/microskills/lifecycle.py:40`).
pub fn edited_files(calls: Value) -> Result<Value, String> {
    let fs = edited_files_impl(&calls, false)?;
    let arr: Vec<Value> = fs.into_iter().map(Value::String).collect();
    Ok(json!({"$set": arr}))
}

fn write_json_atomic(path: &Path, obj: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("OSError: {e}"))?;
    }
    let tmp = PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
    let text = py_json_dumps(obj, Some(2))?;
    let write_res = std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("OSError: {e}"));
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let backoffs: &[u64] = if cfg!(windows) {
        &[10, 20, 50, 100, 200]
    } else {
        &[]
    };
    for &ms in backoffs {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
            Err(_) => break,
        }
    }
    let res = std::fs::rename(&tmp, path).map_err(|e| format!("OSError: {e}"));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

// ---------------------------------------------------------------------------
// observe.py ports
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Vocab {
    interpreters: HashSet<String>,
    canonical_interpreter: String,
    runner_heads: HashSet<String>,
    runner_scripts: Vec<String>,
    runner_modules: HashSet<String>,
    package_tools: HashSet<String>,
    fetch_heads: HashSet<String>,
    env_probe_heads: HashSet<String>,
    task_heads: HashSet<String>,
    build_heads: HashSet<String>,
    generic: bool,
}

fn sset(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn default_vocab() -> Vocab {
    Vocab {
        interpreters: sset(&["python", "python2", "python3", "pypy", "pypy3", "py"]),
        canonical_interpreter: "python".to_string(),
        runner_heads: sset(&["pytest", "py.test", "tox", "nox", "nosetests", "trial"]),
        runner_scripts: vec![
            "runtests.py".into(),
            "bin/test".into(),
            "bin/doctest".into(),
            "manage.py".into(),
        ],
        runner_modules: sset(&["pytest", "unittest", "nose", "django", "tox", "nox"]),
        package_tools: sset(&[
            "pip", "pip3", "conda", "mamba", "poetry", "pipenv", "uv", "apt", "apt-get",
        ]),
        fetch_heads: sset(&["curl", "wget"]),
        env_probe_heads: sset(&["which", "command", "type", "whereis"]),
        task_heads: sset(&["make", "npm", "yarn", "pnpm", "cargo", "go"]),
        build_heads: HashSet::new(),
        generic: false,
    }
}

fn extract_str_set_attr(attrs: &Map<String, Value>, key: &str) -> Result<HashSet<String>, String> {
    let val = attrs
        .get(key)
        .ok_or_else(|| format!("AttributeError: 'Vocabulary' object has no attribute '{key}'"))?;
    let mut out = HashSet::new();
    for item in py_iterable_items(val)? {
        if let Some(s) = item.as_str() {
            out.insert(s.to_string());
        }
    }
    Ok(out)
}

fn extract_str_vec_attr(attrs: &Map<String, Value>, key: &str) -> Result<Vec<String>, String> {
    let val = attrs
        .get(key)
        .ok_or_else(|| format!("AttributeError: 'Vocabulary' object has no attribute '{key}'"))?;
    let mut out = Vec::new();
    for item in py_iterable_items(val)? {
        if let Some(s) = item.as_str() {
            out.push(s.to_string());
        }
    }
    Ok(out)
}

fn resolve_vocab(v: Option<&Value>, attr_hint: &str) -> Result<Vocab, String> {
    let Some(val) = v.filter(|x| py_truthy(x)) else {
        return Ok(default_vocab());
    };
    let Some(attrs) = py_object_attrs(val) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute '{attr_hint}'",
            py_type_name(val)
        ));
    };
    let generic = attrs
        .get("generic")
        .ok_or_else(|| "AttributeError: 'Vocabulary' object has no attribute 'generic'".to_string())
        .map(py_truthy)?;
    let canonical_interpreter = attrs
        .get("canonical_interpreter")
        .and_then(Value::as_str)
        .unwrap_or("python")
        .to_string();
    Ok(Vocab {
        interpreters: extract_str_set_attr(attrs, "interpreters")?,
        canonical_interpreter,
        runner_heads: extract_str_set_attr(attrs, "runner_heads")?,
        runner_scripts: extract_str_vec_attr(attrs, "runner_scripts")?,
        runner_modules: extract_str_set_attr(attrs, "runner_modules")?,
        package_tools: extract_str_set_attr(attrs, "package_tools")?,
        fetch_heads: extract_str_set_attr(attrs, "fetch_heads")?,
        env_probe_heads: extract_str_set_attr(attrs, "env_probe_heads")?,
        task_heads: extract_str_set_attr(attrs, "task_heads")?,
        build_heads: extract_str_set_attr(attrs, "build_heads")?,
        generic,
    })
}

const WRAP_SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];
const BUILD_SUBS: &[&str] = &[
    "build",
    "check",
    "compile",
    "lint",
    "vet",
    "typecheck",
    "type-check",
    "clippy",
    "package",
    "verify",
    "fmt",
    "format",
];
const RUN_SCRIPT_HEADS: &[&str] = &["npm", "yarn", "pnpm", "bun"];
const GIT_FETCH_SUBS: &[&str] = &["fetch", "clone", "pull", "ls-remote"];
const GIT_PROBE_SUBS: &[&str] = &[
    "remote",
    "branch",
    "tag",
    "fsck",
    "stash",
    "show-ref",
    "for-each-ref",
];
const PASSTHROUGH: &[&str] = &[
    "cd", "echo", "head", "tail", "cat", "sort", "uniq", "tee", "true", "printf", "less", "more",
];
const PY_LAUNCHERS: &[&str] = &["poetry", "pipenv", "uv", "pdm", "hatch", "rye"];
const FORM_ERRORS: &[&str] = &[
    "module_missing",
    "command_missing",
    "script_missing",
    "usage_error",
    "permission_denied",
];
const NETWORK_ERRORS: &[&str] = &["connection_refused", "name_resolution", "unreachable"];
const COVERAGE_VALUE_OPTS: &[&str] = &[
    "--rcfile",
    "--source",
    "--omit",
    "--include",
    "--data-file",
    "--context",
    "--concurrency",
    "--debug",
    "--save-signal",
];

fn prefix_head_opts(head: &str) -> Option<&'static [&'static str]> {
    match head {
        "sudo" => Some(&[
            "-u",
            "-g",
            "-p",
            "-C",
            "-D",
            "-R",
            "-r",
            "-t",
            "-T",
            "-U",
            "--user",
            "--group",
            "--prompt",
            "--close-from",
            "--chdir",
            "--chroot",
            "--role",
            "--type",
            "--command-timeout",
            "--other-user",
        ]),
        "env" => Some(&["-u", "-C", "-S", "--unset", "--chdir", "--split-string"]),
        "time" => Some(&["-f", "-o", "--format", "--output"]),
        "exec" => Some(&["-a"]),
        "nice" => Some(&["-n", "--adjustment"]),
        "nohup" => Some(&[]),
        "timeout" => Some(&["-s", "-k", "--signal", "--kill-after"]),
        _ => None,
    }
}

/// Faithful Python `shlex.split(s, comments=False, posix=True)`.
fn shlex_split(s: &str) -> Result<Vec<String>, ()> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut quote: Option<char> = None;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        match quote {
            None => {
                if matches!(c, ' ' | '\t' | '\r' | '\n') {
                    if has_token {
                        out.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                } else if c == '\\' {
                    i += 1;
                    if i >= chars.len() {
                        return Err(());
                    }
                    cur.push(chars[i]);
                    has_token = true;
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    has_token = true;
                } else {
                    cur.push(c);
                    has_token = true;
                }
            }
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    i += 1;
                    if i >= chars.len() {
                        return Err(());
                    }
                    let next = chars[i];
                    if next == '"' || next == '\\' {
                        cur.push(next);
                    } else {
                        cur.push('\\');
                        cur.push(next);
                    }
                } else {
                    cur.push(c);
                }
            }
            Some(_) => {}
        }
        i += 1;
    }
    if quote.is_some() {
        return Err(());
    }
    if has_token {
        out.push(cur);
    }
    Ok(out)
}

fn unwrap_str(cmd: &str) -> String {
    if let Ok(parts) = shlex_split(cmd)
        && parts.len() == 3
    {
        let base = parts[0].rsplit('/').next().unwrap_or("");
        if WRAP_SHELLS.contains(&base) && re_fullmatch(re_wrap_opt(), &parts[1]) {
            return parts[2].clone();
        }
    }
    let trimmed = py_strip(cmd);
    let Some(caps) = re_wrap().and_then(|r| r.captures(trimmed).ok().flatten()) else {
        return cmd.to_string();
    };
    let mut inner = py_strip(caps.get(1).map(|m| m.as_str()).unwrap_or("")).to_string();
    let chars: Vec<char> = inner.chars().collect();
    if chars.len() >= 2 && chars[0] == chars[chars.len() - 1] && matches!(chars[0], '"' | '\'') {
        let q = chars[0];
        inner = chars[1..chars.len() - 1].iter().collect();
        if q == '"' {
            inner = inner
                .replace("\\\"", "\"")
                .replace("\\$", "$")
                .replace("\\\\", "\\");
        }
    }
    inner
}

/// Port of `unwrap` (`tokeneconomizer/microskills/observe.py:224`).
pub fn unwrap(cmd: Value) -> Result<Value, String> {
    if !py_truthy(&cmd) {
        return Ok(Value::String(String::new()));
    }
    let Some(s) = cmd.as_str() else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'read'",
            py_type_name(&cmd)
        ));
    };
    Ok(Value::String(unwrap_str(s)))
}

fn segments_str(cmd: &str) -> Vec<String> {
    let cleaned = match re_heredoc() {
        Some(r) => r
            .replace_all(cmd, |caps: &fancy_regex::Captures<'_, str>| {
                let full = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                let first_line = full.split('\n').next().unwrap_or("");
                format!("{first_line} <heredoc>")
            })
            .into_owned(),
        None => cmd.to_string(),
    };
    let chars: Vec<char> = cleaned.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut q: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(qc) = q {
            buf.push(c);
            if c == qc {
                q = None;
            } else if c == '\\' && i + 1 < chars.len() {
                buf.push(chars[i + 1]);
                i += 1;
            }
        } else if c == '"' || c == '\'' {
            q = Some(c);
            buf.push(c);
        } else if c == '\n' || c == ';' || c == '|' || (c == '&' && chars.get(i + 1) == Some(&'&'))
        {
            out.push(std::mem::take(&mut buf));
            if (c == '&' && chars.get(i + 1) == Some(&'&'))
                || (c == '|' && chars.get(i + 1) == Some(&'|'))
            {
                i += 1;
            }
        } else {
            buf.push(c);
        }
        i += 1;
    }
    out.push(buf);
    out.into_iter()
        .map(|s| py_strip(py_strip(&s).trim_matches(['(', ')'])).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Port of `segments` (`tokeneconomizer/microskills/observe.py:247`).
pub fn segments(cmd: Value) -> Result<Value, String> {
    if !py_truthy(&cmd) {
        return Ok(Value::Array(Vec::new()));
    }
    let Some(s) = cmd.as_str() else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(&cmd)
        ));
    };
    Ok(Value::Array(
        segments_str(s).into_iter().map(Value::String).collect(),
    ))
}

fn repository_top_str(start: &str) -> Option<String> {
    if start.is_empty() || !py_os_path_isabs(start) || path_has_nul(Path::new(start)) {
        return None;
    }
    if !Path::new(start).is_dir() {
        return None;
    }
    let mut d = py_os_path_normpath(start);
    loop {
        if Path::new(&d).join(".git").exists() {
            return Some(d);
        }
        let up = py_os_path_dirname(&d);
        if up == d {
            return None;
        }
        d = up;
    }
}

/// Port of `repository_top` (`tokeneconomizer/microskills/observe.py:296`).
pub fn repository_top(start: Value) -> Result<Value, String> {
    if !py_truthy(&start) {
        return Ok(Value::Null);
    }
    let is_bytes = is_marker(&start, "$bytes");
    let PathOrFd::Path(p) = extract_path_or_fd(&start, false)? else {
        return Ok(Value::Null);
    };
    let s = p.to_string_lossy();
    match repository_top_str(&s) {
        None => Ok(Value::Null),
        Some(top) => {
            if is_bytes {
                Ok(json!({"$bytes": top.as_bytes().to_vec()}))
            } else {
                Ok(Value::String(top))
            }
        }
    }
}

fn shell_path(p: &str) -> String {
    let s = if cfg!(windows) {
        p.replace('\\', "/")
    } else {
        p.to_string()
    };
    if cfg!(windows)
        && let Some(caps) = re_drive().and_then(|r| r.captures(&s).ok().flatten())
    {
        let drive = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();
        let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
        return format!("{drive}:{}", &s[end..]);
    }
    s
}

fn shell_isabs(p: &str) -> bool {
    p.starts_with('/') || (cfg!(windows) && re_is_match(re_win_drive_abs(), p))
}

fn cd_target(cur: &str, target: &str, root: Option<&str>, top: Option<&str>) -> Option<String> {
    if target.is_empty() || matches!(target.chars().next(), Some('~' | '$' | '-')) {
        return None;
    }
    let target = shell_path(target);
    let cur = shell_path(if cur.is_empty() { "." } else { cur });
    let rel = if shell_isabs(&target) {
        let r = root.filter(|x| !x.is_empty())?;
        posix_relpath(&posix_normpath(&target), &posix_normpath(&shell_path(r)))
    } else {
        posix_normpath(&posix_join(&cur, &target))
    };
    if rel == "." {
        return Some(String::new());
    }
    if rel == ".." || rel.starts_with("../") {
        let (Some(t), Some(r)) = (
            top.filter(|x| !x.is_empty()),
            root.filter(|x| !x.is_empty()),
        ) else {
            return None;
        };
        let at = posix_normpath(&posix_join(&shell_path(r), &rel));
        return if at == posix_normpath(&shell_path(t)) {
            Some(String::new())
        } else {
            None
        };
    }
    Some(rel)
}

#[derive(Clone, Debug)]
struct Obs {
    #[expect(
        dead_code,
        reason = "kept for parity with Python Observation.__slots__"
    )]
    call: Value,
    intent: String,
    form: String,
    head: String,
    #[expect(
        dead_code,
        reason = "kept for parity with Python Observation.__slots__"
    )]
    prefix: String,
    segment: String,
    hosts: Vec<String>,
    probe: Option<String>,
    outcome: Option<String>,
    labels: Vec<String>,
    label_err: bool,
    loaded: bool,
    tests_ran: bool,
    env: bool,
    not_found: bool,
}

impl Obs {
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Python Observation.__init__ signature"
    )]
    fn new(
        call: Value,
        intent: &str,
        form: String,
        head: String,
        prefix: String,
        segment: String,
        hosts: Vec<String>,
        probe: Option<String>,
    ) -> Self {
        Self {
            call,
            intent: intent.to_string(),
            form,
            head,
            prefix,
            segment,
            hosts,
            probe,
            outcome: None,
            labels: Vec::new(),
            label_err: false,
            loaded: false,
            tests_ran: false,
            env: false,
            not_found: false,
        }
    }

    fn to_repr_value(&self) -> Value {
        let outcome = self.outcome.as_deref().unwrap_or("None");
        let text = format!(
            "Obs({},{},{})",
            self.intent,
            py_repr_str(&self.form),
            outcome
        );
        json!({"$repr": "Observation", "text": text})
    }
}

fn past_options<'a>(mut body: &'a str, opt_re: Option<&FancyRegex>) -> (&'a str, Vec<String>) {
    let mut opts = Vec::new();
    while let Some(caps) = opt_re.and_then(|r| r.captures(body).ok().flatten()) {
        let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
        if end == 0 {
            break;
        }
        body = &body[end..];
        match caps.get(1) {
            None => break,
            Some(g1) => opts.push(py_split_ws(g1.as_str()).join(" ")),
        }
    }
    (body, opts)
}

fn past_prefix<'a>(toks: &[&'a str]) -> Vec<&'a str> {
    let takes_value = toks
        .first()
        .and_then(|h| prefix_head_opts(h))
        .unwrap_or(&[]);
    let mut i = 1;
    while i < toks.len() && toks[i].starts_with('-') {
        let t = toks[i];
        i += 1;
        if t == "--" {
            break;
        }
        if t.starts_with("--") {
            if takes_value.contains(&t) {
                i += 1;
            }
            continue;
        }
        let chars: Vec<char> = t.chars().collect();
        for (idx, letter) in chars.iter().skip(1).enumerate() {
            let n = idx + 2;
            let short = format!("-{letter}");
            if takes_value.contains(&short.as_str()) {
                if n == chars.len() {
                    i += 1;
                }
                break;
            }
        }
    }
    if toks.first() == Some(&"timeout") {
        i += 1;
    }
    if i >= toks.len() {
        Vec::new()
    } else {
        toks[i..].to_vec()
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or("")
}

fn command_base(head: &str) -> String {
    let b = base_name(head);
    if b.len() >= 4 && b[b.len() - 4..].eq_ignore_ascii_case(".exe") {
        b[..b.len() - 4].to_string()
    } else {
        b.to_string()
    }
}

fn runner_script(rest: &[&str], vocab: &Vocab) -> Option<String> {
    for &t in rest {
        if t.starts_with('-') {
            continue;
        }
        for s in &vocab.runner_scripts {
            if t == s || t.ends_with(&format!("/{s}")) || t.ends_with(s.as_str()) {
                return Some(if t.starts_with("./") {
                    t.trim_start_matches(['.', '/']).to_string()
                } else {
                    t.to_string()
                });
            }
        }
        return None;
    }
    None
}

fn coverage_target(args: &[&str], vocab: &Vocab) -> Option<String> {
    let mut i = 0;
    while i < args.len() && args[i].starts_with('-') && args[i] != "-m" {
        i += if COVERAGE_VALUE_OPTS.contains(&args[i]) {
            2
        } else {
            1
        };
    }
    if args.get(i) == Some(&"-m") {
        let mod_name = args.get(i + 1).copied().unwrap_or("");
        return if vocab.runner_modules.contains(mod_name) {
            Some(format!("-m {mod_name}"))
        } else {
            None
        };
    }
    let slice = if i < args.len() { &args[i..i + 1] } else { &[] };
    let script = runner_script(slice, vocab)?;
    let tail = if i + 1 < args.len() {
        &args[i + 1..]
    } else {
        &[]
    };
    if script != "manage.py" || tail.contains(&"test") {
        Some(script)
    } else {
        None
    }
}

fn probe_kind(sub: &str, args: &[&str]) -> Option<&'static str> {
    match sub {
        "remote" => Some("remote"),
        "branch" => {
            if args
                .iter()
                .any(|a| matches!(*a, "-a" | "-r" | "--all" | "--remotes" | "-ar" | "-ra"))
            {
                Some("branch")
            } else {
                None
            }
        }
        "tag" => {
            if args.contains(&"--contains") {
                Some("tag")
            } else {
                None
            }
        }
        "fsck" => Some("fsck"),
        "stash" => {
            if args.first() == Some(&"list") {
                Some("stash")
            } else {
                None
            }
        }
        "show-ref" | "for-each-ref" => Some("refs"),
        _ => None,
    }
}

fn url_hosts(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(r) = re_url_host() {
        for cap in r.captures_iter(body).flatten() {
            if let Some(m) = cap.get(1) {
                out.push(m.as_str().to_string());
            }
        }
    }
    out
}

#[expect(
    clippy::too_many_arguments,
    reason = "mirrors Python observe._classify signature"
)]
fn classify_one(
    head_in: &str,
    base: &str,
    rest_in: &[&str],
    body: &str,
    prefix: &str,
    seg: &str,
    call: &Value,
    vocab: &Vocab,
) -> Option<Obs> {
    let make_form = |expr: &str| -> String {
        if prefix.is_empty() {
            expr.to_string()
        } else {
            py_strip(&format!("{prefix} {expr}")).to_string()
        }
    };

    let (head_owned, rest): (String, &[&str]) =
        if base == "py" && !rest_in.is_empty() && re_is_match(re_py_tag(), rest_in[0]) {
            (format!("{head_in} {}", rest_in[0]), &rest_in[1..])
        } else {
            (head_in.to_string(), rest_in)
        };
    let head = head_owned.as_str();

    if base == "coverage"
        && rest.first() == Some(&"run")
        && let Some(target) = coverage_target(&rest[1..], vocab)
    {
        return Some(Obs::new(
            call.clone(),
            "run_tests",
            make_form(&format!("{head} run {target}")),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    if vocab.interpreters.contains(base) || re_is_match(re_interp_ver(), base) {
        if !rest.is_empty()
            && rest
                .iter()
                .all(|t| matches!(*t, "--version" | "-V" | "-VV" | "-v"))
        {
            return Some(Obs::new(
                call.clone(),
                "probe_env",
                make_form(head),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                None,
            ));
        }
        if let Some(m_idx) = rest.iter().position(|t| *t == "-m") {
            let mod_name = rest.get(m_idx + 1).copied().unwrap_or("");
            let after = if m_idx + 2 <= rest.len() {
                &rest[m_idx + 2..]
            } else {
                &[]
            };
            if mod_name == "coverage"
                && after.first() == Some(&"run")
                && let Some(target) = coverage_target(&after[1..], vocab)
            {
                return Some(Obs::new(
                    call.clone(),
                    "run_tests",
                    make_form(&format!("{head} -m coverage run {target}")),
                    head.to_string(),
                    prefix.to_string(),
                    seg.to_string(),
                    Vec::new(),
                    None,
                ));
            }
            if vocab.runner_modules.contains(mod_name) {
                return Some(Obs::new(
                    call.clone(),
                    "run_tests",
                    make_form(&format!("{head} -m {mod_name}")),
                    head.to_string(),
                    prefix.to_string(),
                    seg.to_string(),
                    Vec::new(),
                    None,
                ));
            }
            if vocab.generic && vocab.build_heads.contains(mod_name) {
                return Some(Obs::new(
                    call.clone(),
                    "run_build",
                    make_form(&format!("{head} -m {mod_name}")),
                    head.to_string(),
                    prefix.to_string(),
                    seg.to_string(),
                    Vec::new(),
                    None,
                ));
            }
        }
        if let Some(script) = runner_script(rest, vocab)
            && (script != "manage.py" || rest.contains(&"test"))
        {
            return Some(Obs::new(
                call.clone(),
                "run_tests",
                make_form(&format!("{head} {script}")),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                None,
            ));
        }
        return Some(Obs::new(
            call.clone(),
            "run_interpreter",
            make_form(head),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    if vocab.runner_heads.contains(base) {
        return Some(Obs::new(
            call.clone(),
            "run_tests",
            make_form(head),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    for s in &vocab.runner_scripts {
        if head == s || head.ends_with(&format!("/{s}")) || head == format!("./{s}") {
            if s == "manage.py" && !rest.contains(&"test") {
                break;
            }
            let stripped = head.trim_start_matches(['.', '/']);
            return Some(Obs::new(
                call.clone(),
                "run_tests",
                make_form(&format!("{} {stripped}", vocab.canonical_interpreter)),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                None,
            ));
        }
    }
    if vocab.task_heads.contains(base) && rest.first() == Some(&"test") {
        return Some(Obs::new(
            call.clone(),
            "run_tests",
            make_form(&format!("{base} test")),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    if vocab.generic {
        if RUN_SCRIPT_HEADS.contains(&base) && rest.len() > 1 && rest[0] == "run" {
            let script = rest[1];
            let kind = script.split(':').next().unwrap_or("");
            if kind == "test" {
                return Some(Obs::new(
                    call.clone(),
                    "run_tests",
                    make_form(&format!("{base} run {script}")),
                    head.to_string(),
                    prefix.to_string(),
                    seg.to_string(),
                    Vec::new(),
                    None,
                ));
            }
            if BUILD_SUBS.contains(&kind) {
                return Some(Obs::new(
                    call.clone(),
                    "run_build",
                    make_form(&format!("{base} run {script}")),
                    head.to_string(),
                    prefix.to_string(),
                    seg.to_string(),
                    Vec::new(),
                    None,
                ));
            }
        }
        if vocab.task_heads.contains(base)
            && let Some(&sub) = rest.first()
            && BUILD_SUBS.contains(&sub)
        {
            return Some(Obs::new(
                call.clone(),
                "run_build",
                make_form(&format!("{base} {sub}")),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                None,
            ));
        }
        if vocab.build_heads.contains(base) {
            return Some(Obs::new(
                call.clone(),
                "run_build",
                make_form(base),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                None,
            ));
        }
    }
    if vocab.env_probe_heads.contains(base) {
        return Some(Obs::new(
            call.clone(),
            "probe_env",
            make_form(base),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    if vocab.fetch_heads.contains(base) {
        return Some(Obs::new(
            call.clone(),
            "fetch_remote",
            make_form(base),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            url_hosts(body),
            None,
        ));
    }
    if base == "git" && !rest.is_empty() {
        let sub = rest[0];
        if GIT_FETCH_SUBS.contains(&sub) {
            return Some(Obs::new(
                call.clone(),
                "fetch_remote",
                make_form(&format!("git {sub}")),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                url_hosts(body),
                None,
            ));
        }
        if GIT_PROBE_SUBS.contains(&sub)
            && let Some(kind) = probe_kind(sub, &rest[1..])
        {
            return Some(Obs::new(
                call.clone(),
                "probe_vcs_refs",
                make_form(&format!("git {sub}")),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                Vec::new(),
                Some(kind.to_string()),
            ));
        }
        return None;
    }
    if vocab.package_tools.contains(base) {
        if (base.starts_with("pip")
            || base.starts_with("npm")
            || base.starts_with("yarn")
            || base.starts_with("pnpm"))
            && let Some(&sub) = rest.first()
            && matches!(sub, "install" | "download" | "add" | "ci")
        {
            return Some(Obs::new(
                call.clone(),
                "fetch_remote",
                make_form(&format!("{base} {sub}")),
                head.to_string(),
                prefix.to_string(),
                seg.to_string(),
                url_hosts(body),
                None,
            ));
        }
        return Some(Obs::new(
            call.clone(),
            "package_tool",
            make_form(base),
            head.to_string(),
            prefix.to_string(),
            seg.to_string(),
            Vec::new(),
            None,
        ));
    }
    None
}

fn classify_command_internal(
    cmd: &str,
    call_index: &Value,
    vocab_val: Option<&Value>,
    cwd: Option<&Value>,
    root: Option<&Value>,
    top: Option<&Value>,
) -> Result<Vec<Obs>, String> {
    let mut obs = Vec::new();
    let mut carried = String::new();
    let mut here: Option<Value> = Some(match cwd {
        Some(v) if py_truthy(v) => v.clone(),
        _ => Value::String(String::new()),
    });
    let mut cd = match here.as_ref() {
        Some(v) if py_truthy(v) => format!("cd {} &&", py_str(v)),
        _ => String::new(),
    };
    let mut cached_vocab: Option<Vocab> = None;

    for raw_seg in segments_str(&unwrap_str(cmd)) {
        let typed = py_strip(&raw_seg);
        let seg1 = py_strip(&re_replace_all_lit(re_env_assign(), typed, "")).to_string();
        let mut assigned = seg1 != typed;
        let unwrapped = py_strip(&strip_rtk_prefix(&seg1)).to_string();
        let seg = py_strip(&re_replace_all_lit(re_env_assign(), &unwrapped, "")).to_string();
        assigned = assigned || seg != unwrapped;
        if seg.is_empty() {
            continue;
        }
        if let Some(caps) = re_cd().and_then(|r| r.captures(&seg).ok().flatten()) {
            let tgt = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let root_s = match root {
                Some(v) if py_truthy(v) => Some(v.as_str().ok_or_else(|| {
                    format!(
                        "AttributeError: '{}' object has no attribute 'replace'",
                        py_type_name(v)
                    )
                })?),
                _ => None,
            };
            let top_s = match top {
                Some(v) if py_truthy(v) => Some(v.as_str().ok_or_else(|| {
                    format!(
                        "AttributeError: '{}' object has no attribute 'replace'",
                        py_type_name(v)
                    )
                })?),
                _ => None,
            };
            let there = match here.as_ref() {
                None => None,
                Some(hv) => {
                    let h_str = if !py_truthy(hv) {
                        ""
                    } else {
                        hv.as_str().ok_or_else(|| {
                            format!(
                                "AttributeError: '{}' object has no attribute 'replace'",
                                py_type_name(hv)
                            )
                        })?
                    };
                    cd_target(h_str, tgt, root_s, top_s)
                }
            };
            match there {
                None => {
                    here = None;
                    cd = format!("cd {tgt} &&");
                }
                Some(t) => {
                    cd = if t.is_empty() {
                        String::new()
                    } else {
                        format!("cd {t} &&")
                    };
                    here = Some(Value::String(t));
                }
            }
            continue;
        }
        if let Some(caps) = re_activate()
            .and_then(|r| r.captures(&seg).ok().flatten())
            .or_else(|| re_conda_activate().and_then(|r| r.captures(&seg).ok().flatten()))
        {
            let env_name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let first_word = py_split_ws(&seg).first().copied().unwrap_or("");
            let mut c = format!(
                "{} activate {env_name} &&",
                if seg.starts_with("conda") || seg.starts_with("mamba") {
                    first_word
                } else {
                    "source"
                }
            );
            if c.starts_with("conda") || c.starts_with("mamba") {
                c = format!("conda activate {env_name} &&");
            }
            carried = c;
            continue;
        }

        let mut prefix = match (cd.is_empty(), carried.is_empty()) {
            (true, true) => String::new(),
            (false, true) => cd.clone(),
            (true, false) => carried.clone(),
            (false, false) => format!("{cd} {carried}"),
        };
        let mut body: &str = &seg;

        if let Some(caps) = re_conda_run().and_then(|r| r.captures(body).ok().flatten()) {
            let launcher = if caps.get(1).map(|m| m.as_str()) == Some("micromamba") {
                "micromamba"
            } else {
                "conda"
            };
            let env_arg = if let Some(n) = caps.get(2) {
                format!("-n {}", n.as_str())
            } else {
                format!("-p {}", caps.get(3).map(|m| m.as_str()).unwrap_or(""))
            };
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str(&format!("{launcher} run {env_arg}"));
            let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
            body = &body[end..];
        }
        if let Some((_, end, _)) = re_find(re_pixi_run(), body) {
            let (new_body, opts) = past_options(&body[end..], re_pixi_option());
            body = new_body;
            if opts.iter().any(|opt| re_fullmatch(re_dry_run(), opt)) {
                continue;
            }
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str("pixi run");
            for o in opts {
                prefix.push(' ');
                prefix.push_str(&o);
            }
        }
        if let Some(caps) = re_tool_run().and_then(|r| r.captures(body).ok().flatten()) {
            let g1 = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let g2 = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let mut launcher = vec![format!("{g1} {g2}")];
            let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
            body = &body[end..];
            if PY_LAUNCHERS.contains(&g1) {
                let (new_body, opts) = past_options(body, re_run_option());
                body = new_body;
                launcher.extend(opts);
            }
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str(&launcher.join(" "));
        } else if let Some((_, end, _)) = re_find(re_npx(), body)
            && end > 0
        {
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str("npx");
            body = &body[end..];
        } else {
            let vocab = match cached_vocab.as_ref() {
                Some(v) => v,
                None => {
                    let v = resolve_vocab(vocab_val, "generic")?;
                    cached_vocab.insert(v)
                }
            };
            if vocab.generic
                && let Some(caps) = re_tool_launch().and_then(|r| r.captures(body).ok().flatten())
            {
                let g1 = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let launcher = if g1.starts_with("pipx") {
                    "pipx run"
                } else {
                    "uvx"
                };
                if !prefix.is_empty() {
                    prefix.push(' ');
                }
                prefix.push_str(launcher);
                let end = caps.get(0).map(|m| m.end()).unwrap_or(0);
                body = &body[end..];
            }
        }

        let mut toks = py_split_ws(body);
        while !toks.is_empty()
            && (prefix_head_opts(toks[0]).is_some() || re_is_match(re_assign_tok(), toks[0]))
        {
            if re_is_match(re_assign_tok(), toks[0]) {
                assigned = true;
                toks.remove(0);
            } else {
                let rest = past_prefix(&toks);
                let consumed_end = toks.len().saturating_sub(rest.len());
                if toks[0] == "env"
                    && toks[1..consumed_end]
                        .iter()
                        .any(|t| re_is_match(re_env_changes(), t))
                {
                    assigned = true;
                }
                toks = rest;
            }
        }
        if toks.is_empty() {
            continue;
        }
        let vocab = match cached_vocab.as_ref() {
            Some(v) => v,
            None => {
                let v = resolve_vocab(vocab_val, "interpreters")?;
                cached_vocab.insert(v)
            }
        };
        let head = toks[0];
        let base = command_base(head);
        if let Some(mut o) = classify_one(
            head,
            &base,
            &toks[1..],
            body,
            &prefix,
            &seg,
            call_index,
            vocab,
        ) {
            o.env = assigned;
            obs.push(o);
        }
    }
    Ok(obs)
}

/// Port of `classify_command` (`tokeneconomizer/microskills/observe.py:360`).
///
/// `call_index` defaults to `0` in the source.
/// `vocab` defaults to `None` in the source.
/// `cwd` defaults to `""` in the source.
/// `root` defaults to `None` in the source.
/// `top` defaults to `None` in the source.
pub fn classify_command(
    cmd: Value,
    call_index: Option<i64>,
    vocab: Option<Value>,
    cwd: Option<String>,
    root: Option<Value>,
    top: Option<Value>,
) -> Result<Value, String> {
    if !py_truthy(&cmd) {
        return Ok(Value::Array(Vec::new()));
    }
    let Some(s) = cmd.as_str() else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'read'",
            py_type_name(&cmd)
        ));
    };
    let idx = call_index.map_or(Value::Null, |n| json!(n));
    let cwd_val = cwd.map(Value::String);
    let obs = classify_command_internal(
        s,
        &idx,
        vocab.as_ref(),
        cwd_val.as_ref(),
        root.as_ref(),
        top.as_ref(),
    )?;
    Ok(Value::Array(obs.iter().map(Obs::to_repr_value).collect()))
}

fn error_class_str(output: &str) -> Option<&'static str> {
    for (name, re) in error_class_table() {
        if re_is_match(re, output) {
            return Some(name);
        }
    }
    None
}

/// Port of `error_class` (`tokeneconomizer/microskills/observe.py:618`).
pub fn error_class(output: Value) -> Result<Value, String> {
    if !py_truthy(&output) {
        return Ok(Value::Null);
    }
    let Some(s) = output.as_str() else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(&output)
        ));
    };
    Ok(match error_class_str(s) {
        Some(name) => Value::String(name.to_string()),
        None => Value::Null,
    })
}

/// Port of `label_rule` (`tokeneconomizer/microskills/observe.py:699`).
pub fn label_rule(a: Value, b: Value) -> Result<Value, String> {
    if py_contains_str(&a, "::")? && !py_contains_str(&b, "::")? {
        let a_s = a.as_str().ok_or_else(|| {
            format!(
                "AttributeError: '{}' object has no attribute 'replace'",
                py_type_name(&a)
            )
        })?;
        let da = a_s.replace("::", ".");
        if let Some(b_s) = b.as_str() {
            if b_s == da || da.starts_with(&format!("{b_s}.")) || b_s.starts_with(&format!("{da}."))
            {
                return Ok(json!({"$tuple": ["sep", "::"]}));
            }
        } else {
            return Err(format!(
                "TypeError: unsupported operand type(s) for +: '{}' and 'str'",
                py_type_name(&b)
            ));
        }
    }
    for sep in [".", "/"] {
        if !py_contains_str(&a, sep)? {
            continue;
        }
        let a_s = a.as_str().ok_or_else(|| {
            format!(
                "AttributeError: '{}' object has no attribute 'split'",
                py_type_name(&a)
            )
        })?;
        let first = a_s.split(sep).next().unwrap_or("");
        let p = format!("{first}{sep}");
        let rest = &a_s[p.len()..];
        if !rest.is_empty() {
            let b_s = b.as_str().ok_or_else(|| {
                format!(
                    "AttributeError: '{}' object has no attribute 'startswith'",
                    py_type_name(&b)
                )
            })?;
            if !b_s.starts_with(&p)
                && (b_s == rest
                    || rest.starts_with(&format!("{b_s}{sep}"))
                    || b_s.starts_with(&format!("{rest}{sep}")))
            {
                return Ok(json!({"$tuple": ["strip", p]}));
            }
        }
    }
    Ok(Value::Null)
}

/// Port of `form_failed` (`tokeneconomizer/microskills/observe.py:726`).
pub fn form_failed(o: Value) -> Result<Value, String> {
    let Some(attrs) = py_object_attrs(&o) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'outcome'",
            py_type_name(&o)
        ));
    };
    let outcome = attrs.get("outcome").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'outcome'".to_string()
    })?;
    let is_form_err = outcome.as_str().is_some_and(|s| FORM_ERRORS.contains(&s));
    if !is_form_err {
        return Ok(Value::Bool(false));
    }
    let label_err = attrs.get("label_err").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'label_err'".to_string()
    })?;
    if py_truthy(label_err) {
        return Ok(Value::Bool(false));
    }
    let intent = attrs.get("intent").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'intent'".to_string()
    })?;
    Ok(Value::Bool(
        !(intent.as_str() == Some("run_tests") && outcome.as_str() == Some("usage_error")),
    ))
}

/// Port of `form_worked` (`tokeneconomizer/microskills/observe.py:736`).
pub fn form_worked(o: Value) -> Result<Value, String> {
    let Some(attrs) = py_object_attrs(&o) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'outcome'",
            py_type_name(&o)
        ));
    };
    let outcome = attrs.get("outcome").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'outcome'".to_string()
    })?;
    if outcome.as_str() != Some("ran") {
        return Ok(Value::Bool(false));
    }
    let intent = attrs.get("intent").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'intent'".to_string()
    })?;
    if intent.as_str() != Some("run_tests") {
        return Ok(Value::Bool(true));
    }
    let tests_ran = attrs.get("tests_ran").ok_or_else(|| {
        "AttributeError: 'Observation' object has no attribute 'tests_ran'".to_string()
    })?;
    Ok(Value::Bool(py_truthy(tests_ran)))
}

fn exit_code_hint(output: &str) -> Option<i64> {
    re_exit_hint()
        .and_then(|r| r.captures(output).ok().flatten())
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i64>().ok())
}

fn label_failed(labels: &[String], out: &str) -> bool {
    if re_is_match(re_label_err(), out) {
        return true;
    }
    let heads: HashSet<&str> = labels
        .iter()
        .map(|lab| lab.split(['.', '/', ':']).next().unwrap_or(""))
        .collect();
    if let Some(r) = re_no_module() {
        for cap in r.captures_iter(out).flatten() {
            if let Some(m) = cap.get(1) {
                let h = m.as_str().split('.').next().unwrap_or("");
                if heads.contains(h) {
                    return true;
                }
            }
        }
    }
    false
}

fn test_labels(o: &Obs) -> Vec<String> {
    let toks = py_split_ws(&o.segment);
    let last = py_split_ws(&o.form).last().copied().unwrap_or("");
    let start = toks
        .iter()
        .position(|&t| {
            t == last
                || t.trim_start_matches(['.', '/']) == last
                || t.ends_with(&format!("/{last}"))
        })
        .map_or(toks.len(), |i| i + 1);
    let mut out = Vec::new();
    let mut skip = false;
    let mut prev = "";
    for &t in &toks[start..] {
        if skip {
            skip = false;
            prev = t;
            continue;
        }
        if matches!(t, ">" | ">>" | "2>" | "<" | "|")
            || t.starts_with("2>")
            || t.starts_with('>')
            || t.starts_with('<')
            || t.starts_with('|')
        {
            skip = matches!(t, ">" | ">>" | "2>" | "<");
            prev = t;
            continue;
        }
        let structured = t.contains('.') || t.contains("::") || t.contains('/');
        let after_option = prev.starts_with('-') && !prev.contains('=');
        if !t.starts_with('-') && re_is_match(re_label_tok(), t) && (structured || !after_option) {
            out.push(t.to_string());
        }
        prev = t;
    }
    out
}

fn env_calls_for(cmd: &str, out: &str, success: bool) -> (Vec<String>, Map<String, Value>, bool) {
    let mut sets = Map::new();
    if let Some(r) = re_env_prefix() {
        for cap in r.captures_iter(cmd).flatten() {
            if let (Some(k), Some(v)) = (cap.get(1), cap.get(3)) {
                sets.insert(
                    k.as_str().to_string(),
                    Value::String(v.as_str().to_string()),
                );
            }
        }
    }
    if let Some(r) = re_env_incode() {
        for cap in r.captures_iter(cmd).flatten() {
            if let (Some(k), Some(v)) = (cap.get(1), cap.get(2)) {
                sets.insert(
                    k.as_str().to_string(),
                    Value::String(v.as_str().to_string()),
                );
            }
        }
    }
    let mut need_set = BTreeSet::new();
    if let Some(r) = re_env_need() {
        for cap in r.captures_iter(out).flatten() {
            if let Some(m) = cap.get(1) {
                need_set.insert(m.as_str().to_string());
            }
        }
    }
    let ok = success && !re_is_match(re_failed_env(), out);
    (need_set.into_iter().collect(), sets, ok)
}

fn error_line_for<'a>(out: &'a str, err: &str) -> &'a str {
    let rx = error_class_table()
        .into_iter()
        .find(|(k, _)| *k == err)
        .and_then(|(_, r)| r);
    let Some((start_m, end_m, _)) = re_find(rx, out) else {
        return "";
    };
    let start = out[..start_m].rfind('\n').map_or(0, |i| i + 1);
    let end = out[end_m..].find('\n').map_or(out.len(), |i| end_m + i);
    &out[start..end]
}

fn not_found_name(line: &str) -> String {
    let Some(caps) = re_not_found_name().and_then(|r| r.captures(line).ok().flatten()) else {
        return String::new();
    };
    let raw = caps
        .get(1)
        .or_else(|| caps.get(2))
        .or_else(|| caps.get(3))
        .map(|m| m.as_str())
        .unwrap_or("");
    base_name(raw).to_string()
}

/// Port of `observe_task` (`tokeneconomizer/microskills/observe.py:743`).
///
/// `vocab` defaults to `None` in the source.
pub fn observe_task(transcript_path: Value, vocab: Option<Value>) -> Result<Value, String> {
    let (calls, cwds) = load_trajectory_and_cwds(&transcript_path)?;
    let root = cwds.iter().flatten().find(|c| !c.is_empty()).cloned();
    let top = root.as_deref().and_then(repository_top_str);
    let root_val = root.as_deref().map(|s| Value::String(s.to_string()));
    let top_val = top.as_deref().map(|s| Value::String(s.to_string()));

    let mut obs_all: Vec<Obs> = Vec::new();
    let mut triples: Vec<Value> = Vec::with_capacity(calls.len());
    let mut env_calls: Vec<Value> = Vec::new();

    for (idx, call) in calls.iter().enumerate() {
        let tool = tool_kind(call.name.as_deref());
        let args_obj = if call.args.is_object() {
            call.args.clone()
        } else {
            json!({})
        };
        triples.push(json!({"$tuple": [tool.clone(), args_obj.clone(), call.result.clone()]}));
        if !SHELL_TOOLS.contains(&tool.as_str()) {
            continue;
        }
        let cmd = py_dict_get(&args_obj, "command")
            .ok()
            .flatten()
            .filter(|v| py_truthy(v))
            .or_else(|| {
                py_dict_get(&args_obj, "cmd")
                    .ok()
                    .flatten()
                    .filter(|v| py_truthy(v))
            })
            .and_then(Value::as_str)
            .unwrap_or("");
        let out = call.result.as_str();
        if re_is_match(re_cd_failed(), out) {
            continue;
        }
        let here = if let (Some(r), Some(Some(c))) = (root.as_deref(), cwds.get(idx))
            && !c.is_empty()
        {
            cd_target("", c, Some(r), top.as_deref())
        } else {
            Some(String::new())
        };
        let idx_val = json!(idx as i64);
        let mut obs = match here {
            None => classify_command_internal(cmd, &idx_val, vocab.as_ref(), None, None, None)?,
            Some(ref h) => {
                let h_val = Value::String(h.clone());
                classify_command_internal(
                    cmd,
                    &idx_val,
                    vocab.as_ref(),
                    Some(&h_val),
                    root_val.as_ref(),
                    top_val.as_ref(),
                )?
            }
        };
        let resolved_vocab = resolve_vocab(vocab.as_ref(), "generic")?;
        let hint = exit_code_hint(out);
        let success = match hint {
            None => py_truthy(&call.ok),
            Some(code) => code == 0,
        };
        if resolved_vocab.generic || cmd.contains("python") || cmd.contains('=') {
            let (need, sets, ec_ok) = env_calls_for(cmd, out, success);
            if !need.is_empty() || !sets.is_empty() {
                let mut m = Map::new();
                m.insert(
                    "need".into(),
                    Value::Array(need.into_iter().map(Value::String).collect()),
                );
                m.insert("sets".into(), Value::Object(sets));
                m.insert("ok".into(), Value::Bool(ec_ok));
                m.insert("call".into(), json!(idx as i64));
                env_calls.push(Value::Object(m));
            }
        }
        if obs.is_empty() {
            continue;
        }
        for o in &mut obs {
            if o.intent == "run_tests" {
                o.labels = test_labels(o);
                o.label_err = !o.labels.is_empty() && label_failed(&o.labels, out);
                o.tests_ran = re_is_match(re_loaded(), out)
                    || (resolved_vocab.generic && re_is_match(re_loaded_generic(), out));
                o.loaded = !o.labels.is_empty() && !o.label_err && o.tests_ran;
            }
        }
        let n_seg = segments_str(&unwrap_str(cmd))
            .iter()
            .filter(|sg| {
                let w = py_split_ws(sg)
                    .first()
                    .copied()
                    .unwrap_or("")
                    .rsplit('/')
                    .next()
                    .unwrap_or("");
                !PASSTHROUGH.contains(&w)
            })
            .count();
        let distinct_intents: HashSet<&str> = obs.iter().map(|o| o.intent.as_str()).collect();
        let homogeneous = n_seg == obs.len() && distinct_intents.len() == 1;
        let err = error_class_str(out);

        if let Some(err_name) = err
            && (FORM_ERRORS.contains(&err_name) || NETWORK_ERRORS.contains(&err_name))
        {
            let target_indices: Vec<usize> = obs
                .iter()
                .enumerate()
                .filter(|(_, o)| {
                    matches!(
                        o.intent.as_str(),
                        "run_interpreter"
                            | "run_tests"
                            | "run_build"
                            | "package_tool"
                            | "fetch_remote"
                    )
                })
                .map(|(i, _)| i)
                .collect();
            let err_ln = error_line_for(out, err_name);
            let named: Vec<usize> = if NETWORK_ERRORS.contains(&err_name) {
                let matched: Vec<usize> = target_indices
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let o = &obs[i];
                        o.intent == "fetch_remote"
                            && (o.hosts.is_empty() || o.hosts.iter().any(|h| out.contains(h)))
                    })
                    .collect();
                if matched.is_empty() {
                    target_indices
                        .iter()
                        .copied()
                        .filter(|&i| obs[i].intent == "fetch_remote")
                        .collect()
                } else {
                    matched
                }
            } else {
                target_indices
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let o = &obs[i];
                        (!o.head.is_empty() && out.contains(&o.head))
                            || (!o.head.is_empty()
                                && err_ln.contains(o.head.rsplit('/').next().unwrap_or("")))
                    })
                    .collect()
            };
            let chosen: Vec<usize> = if !named.is_empty() {
                named
            } else if !success {
                target_indices.last().copied().into_iter().collect()
            } else {
                Vec::new()
            };
            let missing = if err_name == "command_missing" {
                not_found_name(err_ln)
            } else {
                String::new()
            };
            for i in chosen {
                obs[i].outcome = Some(err_name.to_string());
                obs[i].not_found = !missing.is_empty() && base_name(&obs[i].head) == missing;
            }
            if success {
                for o in &mut obs {
                    if o.outcome.is_none() {
                        o.outcome = Some("ran".to_string());
                    }
                }
            }
        } else if success {
            for o in &mut obs {
                o.outcome = Some("ran".to_string());
            }
        } else {
            let mut first = true;
            for o in &mut obs {
                if matches!(
                    o.intent.as_str(),
                    "run_interpreter" | "run_tests" | "run_build" | "package_tool" | "fetch_remote"
                ) {
                    o.outcome = if first { Some("ran".to_string()) } else { None };
                    first = false;
                } else {
                    o.outcome = if o.intent != "probe_vcs_refs" {
                        Some("ran".to_string())
                    } else {
                        None
                    };
                }
            }
        }

        for o in &mut obs {
            if o.intent == "probe_vcs_refs" {
                if !homogeneous {
                    o.outcome = None;
                } else if o
                    .probe
                    .as_deref()
                    .is_some_and(|p| re_is_match(probe_hit_re(p), out))
                {
                    o.outcome = Some("hit".to_string());
                } else {
                    o.outcome = if success {
                        Some("empty".to_string())
                    } else {
                        None
                    };
                }
            }
            if o.intent == "fetch_remote"
                && o.outcome.as_deref() == Some("ran")
                && (!homogeneous
                    || !success
                    || py_strip(out).is_empty()
                    || err.is_some_and(|e| NETWORK_ERRORS.contains(&e)))
            {
                o.outcome = None;
            }
        }
        obs_all.extend(obs);
    }

    let resolved_vocab = resolve_vocab(vocab.as_ref(), "generic")?;
    let edited = edited_files_impl(&Value::Array(triples), !resolved_vocab.generic)?;

    let mut result = Map::new();
    result.insert(
        "obs".into(),
        Value::Array(obs_all.iter().map(Obs::to_repr_value).collect()),
    );
    result.insert(
        "edited".into(),
        Value::Array(edited.into_iter().map(Value::String).collect()),
    );
    result.insert("n_calls".into(), json!(calls.len() as i64));
    result.insert("env".into(), Value::Array(env_calls));
    Ok(Value::Object(result))
}

/// Port of `is_bare` (`tokeneconomizer/microskills/observe.py:880`).
pub fn is_bare(form: Value) -> Result<Value, String> {
    let head = if py_truthy(&form) {
        let Some(s) = form.as_str() else {
            return Err(format!(
                "AttributeError: '{}' object has no attribute 'split'",
                py_type_name(&form)
            ));
        };
        let parts = py_split_ws(s);
        let Some(&first) = parts.first() else {
            return Err("IndexError: list index out of range".to_string());
        };
        first.to_string()
    } else {
        String::new()
    };
    if head.contains('/') {
        return Ok(Value::Bool(false));
    }
    if py_contains_str(&form, " activate ")?
        || py_contains_str(&form, " run ")?
        || py_contains_str(&form, " exec ")?
    {
        return Ok(Value::Bool(false));
    }
    let Some(s) = form.as_str() else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'startswith'",
            py_type_name(&form)
        ));
    };
    let prefixed = s.starts_with("conda run")
        || s.starts_with("poetry run")
        || s.starts_with("pipenv run")
        || s.starts_with("uv run")
        || s.starts_with("npx ")
        || s.starts_with("uvx ");
    Ok(Value::Bool(!prefixed))
}

// ---------------------------------------------------------------------------
// envfacts.py ports
// ---------------------------------------------------------------------------

fn value_as_f64(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        _ => Err(format!(
            "TypeError: unsupported operand type(s) for -: '{}' and 'int'",
            py_type_name(v)
        )),
    }
}

fn lifecycle_drifted_confirms(drift: bool, confirms: &[Value]) -> usize {
    if !drift {
        return confirms.len();
    }
    let mut kept: Vec<HashSet<String>> = Vec::new();
    for entry in confirms {
        let pair = if is_marker(entry, "$tuple") {
            entry.get("$tuple").and_then(Value::as_array)
        } else {
            entry.as_array()
        };
        let fs: HashSet<String> = pair
            .and_then(|p| p.get(1))
            .and_then(|v| py_iterable_items(v).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|v| py_repr(&v))
            .collect();
        if fs.is_empty() || kept.iter().all(|k| fs.is_disjoint(k)) {
            kept.push(fs);
        }
    }
    kept.len()
}

fn lifecycle_score(now: &Value, confirms: &[Value], contradicts: &[Value]) -> Result<f64, String> {
    let now_f = value_as_f64(now)?;
    let mut pos = 0.0;
    for entry in confirms {
        let pair = if is_marker(entry, "$tuple") {
            entry.get("$tuple").and_then(Value::as_array)
        } else {
            entry.as_array()
        };
        if let Some(i_val) = pair.and_then(|p| p.first()) {
            let i_f = value_as_f64(i_val)?;
            pos += GAMMA.powf(now_f - i_f);
        }
    }
    let mut neg = 0.0;
    for i_val in contradicts {
        let i_f = value_as_f64(i_val)?;
        neg += GAMMA.powf(now_f - i_f);
    }
    Ok(pos - LAMBDA * neg)
}

/// Port of `fold` (`tokeneconomizer/microskills/envfacts.py:158`).
pub fn fold(
    fact: &mut Value,
    now: Value,
    mut verdict: Value,
    fired: Value,
    exercised: Value,
    files: Value,
) -> Result<(), String> {
    let Some(attrs) = py_object_attrs_mut(fact) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'family'",
            py_type_name(fact)
        ));
    };
    let family = attrs
        .get("family")
        .ok_or_else(|| "AttributeError: 'EnvFact' object has no attribute 'family'".to_string())?
        .clone();
    let exercised_b = py_truthy(&exercised);
    if family.as_str() == Some("form_repair") && exercised_b {
        let params_val = attrs.get_mut("params").ok_or_else(|| {
            "AttributeError: 'EnvFact' object has no attribute 'params'".to_string()
        })?;
        let Some(params) = params_val.as_object_mut() else {
            return Err(format!(
                "AttributeError: '{}' object has no attribute 'get'",
                py_type_name(params_val)
            ));
        };
        let prev = params
            .get("contra_streak")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let streak = if verdict.as_str() == Some("contradict") {
            prev + 1
        } else {
            0
        };
        params.insert("contra_streak".to_string(), json!(streak));
        if verdict.as_str() == Some("contradict") && streak < CONTRADICT_STREAK {
            verdict = Value::Null;
        }
    }

    let life_val = attrs
        .get_mut("life")
        .ok_or_else(|| "AttributeError: 'EnvFact' object has no attribute 'life'".to_string())?;
    let Some(life) = py_object_attrs_mut(life_val) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'update'",
            py_type_name(life_val)
        ));
    };

    if exercised_b {
        let den = life.get("fire_den").and_then(Value::as_i64).unwrap_or(0) + 1;
        life.insert("fire_den".into(), json!(den));
        if py_truthy(&fired) {
            let num = life.get("fire_num").and_then(Value::as_i64).unwrap_or(0) + 1;
            life.insert("fire_num".into(), json!(num));
        }
    }
    if verdict.as_str() == Some("confirm") {
        let sorted_files = py_sort_values(py_iterable_items(&files)?)?;
        if let Some(Value::Array(confirms)) = life.get_mut("confirms") {
            confirms.push(json!({"$tuple": [now.clone(), sorted_files]}));
        }
    } else if verdict.as_str() == Some("contradict")
        && let Some(Value::Array(contradicts)) = life.get_mut("contradicts")
    {
        contradicts.push(now.clone());
    }

    let state = life
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let high = life.get("high").is_some_and(py_truthy);
    let drift = life.get("drift").is_some_and(py_truthy);
    let confirms = life
        .get("confirms")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let contradicts = life
        .get("contradicts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    if state == "CANDIDATE" {
        if lifecycle_drifted_confirms(drift, &confirms) >= K_PROMOTE {
            life.insert("state".into(), Value::String("ACTIVE".into()));
            life.insert("promoted_at".into(), now.clone());
        }
    } else if state == "ACTIVE" {
        let hard = high && verdict.as_str() == Some("contradict") && HARD_KILL;
        if hard || lifecycle_score(&now, &confirms, &contradicts)? < SCORE_FLOOR {
            life.insert("state".into(), Value::String("RETIRED".into()));
            life.insert("retired_at".into(), now.clone());
        }
    }

    let final_state = life.get("state").and_then(Value::as_str).unwrap_or("");
    if verdict.as_str() == Some("contradict") && high && final_state == "CANDIDATE" {
        life.insert("state".into(), Value::String("RETIRED".into()));
        life.insert("retired_at".into(), now);
    }
    Ok(())
}

/// Port of `typed_ok` (`tokeneconomizer/microskills/envfacts.py:179`).
pub fn typed_ok(o: Value) -> Result<Value, String> {
    let worked = form_worked(o.clone())?;
    if !py_truthy(&worked) {
        return Ok(Value::Bool(false));
    }
    let Some(attrs) = py_object_attrs(&o) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'env'",
            py_type_name(&o)
        ));
    };
    let env = attrs
        .get("env")
        .ok_or_else(|| "AttributeError: 'Observation' object has no attribute 'env'".to_string())?;
    Ok(Value::Bool(!py_truthy(env)))
}

/// Port of `lint_ok` (`tokeneconomizer/microskills/envfacts.py:239`).
pub fn lint_ok(text: Value) -> Result<Value, String> {
    if !py_truthy(&text) {
        return Ok(Value::Bool(true));
    }
    let Some(s) = text.as_str() else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(&text)
        ));
    };
    Ok(Value::Bool(!re_is_match(re_lint(), s)))
}

// ---------------------------------------------------------------------------
// distiller.py ports
// ---------------------------------------------------------------------------

const PROPOSER_HEAD: &str = concat!(
    "You mine a DURABLE, REPO-SPECIFIC operating manual for a coding agent from a ",
    "window of finished-task digests in ONE repository. Each digest lists edited ",
    "files, command templates, test invocations, and boolean flags \u{2014} NOT raw logs.\n\n",
    "Emit facts that a FUTURE task in this repo would want stated up front to avoid ",
    "wasted commands: the canonical test invocation, whether a repro is redundant, a ",
    "required env var, a build/reinstall step that's needed (or NOT needed), a lint/",
    "format hook that reformats, etc. Do NOT emit task-specific fixes or which lines ",
    "to change \u{2014} only durable interface facts true across tasks.\n\n",
);

const PROPOSER_BODY: &str = concat!(
    "For EACH fact return an object with:\n",
    "  id          short kebab slug\n",
    "  claim       one sentence, what is true about this repo\n",
    "  injection   the exact line to inject into the agent prefix. State it as a ",
    "DECLARATIVE fact about the repo (where things are, what the canonical command is). ",
    "NEVER phrase it as a prohibition on exploration or tool use \u{2014} do NOT tell the agent ",
    "to avoid `find`/`grep`/searching/reading, or to skip discovering files. A prior ",
    "that suppresses exploration silently breaks later tasks on a growing codebase where ",
    "the agent must discover accreted files. State what is true; never forbid a tool.\n",
    "  high_stakes true if a wrong belief would break the run (test cmd, build step)\n",
    "  detector    {scope, confirm, contradict?, fired?} where scope is a python ",
    "regex over the command string (or one of: repro_written, importerror, badarg, ",
    "ran_tests) selecting tasks where the fact is RELEVANT; confirm is a regex whose ",
    "match in commands+output means the fact HELD this task; contradict (optional) a ",
    "regex meaning the fact was FALSE this task; fired (optional) a predicate/regex ",
    "meaning the waste the fact prevents actually occurred.\n",
    "  cite        list of >=2 iids from the window where confirm matches (grounding)\n\n",
    "Return ONLY a JSON list of <=4 such objects. Be conservative: a fact you cannot ",
    "ground with a working detector + 2 citations is worse than no fact.",
    "\n\nADDITIONALLY: if a durable repo fact would need evidence NOT present in ",
    "the digest flags, first author an EXTRACTOR that surfaces it, then reference the ",
    "extractor's feature name as your detector scope/fired. Extractors are cheap ",
    "host-run predicates over raw commands/outputs.\n",
    "Return a JSON OBJECT: {\"extractors\": [{name, kind, pattern}], \"facts\": [...]}\n",
    "  extractor.kind in {cmd_regex, out_regex, cmd_count}; pattern is a python regex.\n",
    "  A fact's detector.scope/fired may name any extractor you define here or a ",
    "built-in (repro_written, importerror, badarg, ran_tests).",
    "\n\nREVISION: the CONTRADICTION condition of an existing note may be corrected \u{2014} ",
    "and nothing else. Re-emit a note with the SAME id and the SAME ",
    "claim/injection/high_stakes and the SAME detector.scope/detector.confirm/detector.fired, ",
    "changing ONLY detector.contradict, to fix or tighten the regex that marks the fact ",
    "FALSE this task. The note KEEPS its earned firing history and the new condition applies ",
    "going forward. Re-emitting an id while changing any other field is rejected; extractors ",
    "remain append-only."
);

const GENERIC_HEAD: &str = concat!(
    "You mine a DURABLE, REPO-SPECIFIC operating manual for a coding agent from a ",
    "window of finished-session digests in ONE repository, whatever its language and ",
    "toolchain. Each digest lists the files edited, command templates (paths relative to ",
    "the repository), the build, test and lint commands run, the commands that failed ",
    "with a normalized error line, and boolean flags \u{2014} NOT raw logs or file contents. ",
    "(Each session is called a task below.)\n\n",
    "Emit facts that a FUTURE session in this repository would want stated up front to ",
    "avoid wasted commands: how to build, run or check it here and the exact invocation ",
    "that works; the toolchain (interpreter, package manager, compiler, version manager) ",
    "and how it is reached; a setup, install, code-generation or rebuild step that is ",
    "needed (or NOT needed); an environment variable, service or working directory a ",
    "command needs; where generated, configured or vendored files live; a command that ",
    "fails here and the variant that works; a hook or formatter that rewrites files. ",
    "Tests are one such topic, not the focus. Do NOT emit task-specific fixes or which ",
    "lines to change \u{2014} only durable facts true across sessions.\n\n",
);

const GENERIC_PREDICATES_STR: &str =
    "ran_checks, ran_tests, command_failed, missing_command, missing_dependency, bad_usage, edited";

fn proposer_system(generic: bool) -> String {
    if generic {
        format!("{GENERIC_HEAD}{PROPOSER_BODY}").replace(
            "repro_written, importerror, badarg, ran_tests",
            GENERIC_PREDICATES_STR,
        )
    } else {
        format!("{PROPOSER_HEAD}{PROPOSER_BODY}")
    }
}

/// Port of `load_calls` (`tokeneconomizer/microskills/distiller.py:48`).
pub fn load_calls(fp: Value) -> Result<Value, String> {
    let text = match py_read_text_open(&fp) {
        Ok(t) => t,
        Err(e) if e.starts_with("OSError:") => return Ok(Value::Array(Vec::new())),
        Err(e) => return Err(e),
    };
    let mut is_codex = false;
    let mut is_copilot = false;
    for line in text.lines() {
        if line.contains("\"item.completed\"") || line.contains("\"type\": \"item.completed\"") {
            is_codex = true;
            break;
        }
        if line.contains("\"tool.execution_start\"") || line.contains("\"tool.execution_complete\"")
        {
            is_copilot = true;
            break;
        }
    }
    if is_codex || is_copilot {
        let lines: Vec<&str> = text
            .lines()
            .map(py_strip)
            .filter(|l| !l.is_empty())
            .collect();
        let calls = if is_codex_exec(&lines) {
            codex_exec_calls(&lines)
        } else {
            let cl = claude_calls(&lines);
            if !cl.is_empty() {
                cl
            } else {
                copilot_event_calls(&lines)
            }
        };
        let out: Vec<Value> = calls
            .into_iter()
            .map(|c| json!({"$tuple": [tool_kind(c.name.as_deref()), c.args, c.result]}))
            .collect();
        return Ok(Value::Array(out));
    }

    // Second open (outside try/except OSError in Python): fd 0 was closed by first open.
    if matches!(extract_path_or_fd(&fp, true), Ok(PathOrFd::Fd(0))) {
        return Err("OSError: [WinError 6] The handle is invalid".into());
    }

    let mut uses: HashMap<String, (String, Value)> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut res: HashMap<String, String> = HashMap::new();

    for raw_line in text.lines() {
        let line = py_strip(raw_line);
        if line.is_empty() {
            continue;
        }
        let Ok(Value::Object(d)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let d_type = match d.get("type") {
            None => Some("assistant"),
            Some(v) => v.as_str(),
        };
        if !matches!(d_type, Some("assistant" | "user")) {
            continue;
        }
        let Some(c) = d
            .get("message")
            .and_then(Value::as_object)
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for b in c {
            let Some(bo) = b.as_object() else {
                continue;
            };
            let b_type = bo.get("type").and_then(Value::as_str);
            let tid_val = if b_type == Some("tool_use") {
                bo.get("id")
            } else {
                bo.get("tool_use_id")
            };
            let Some(tid) = tid_val.and_then(Value::as_str) else {
                continue;
            };
            if b_type == Some("tool_use") && !uses.contains_key(tid) {
                let name = bo
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let inp = match bo.get("input") {
                    Some(v @ Value::Object(_)) => v.clone(),
                    _ => json!({}),
                };
                uses.insert(tid.to_string(), (name, inp));
                order.push(tid.to_string());
            } else if b_type == Some("tool_result") {
                let txt = match bo.get("content") {
                    Some(Value::Array(arr)) => arr
                        .iter()
                        .filter_map(|x| x.as_object()?.get("text")?.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    Some(Value::String(s)) => s.clone(),
                    other => py_json_dumps(other.unwrap_or(&Value::Null), None)?,
                };
                res.insert(tid.to_string(), txt);
            }
        }
    }

    let mut out = Vec::with_capacity(order.len());
    for t in order {
        if let Some((name, inp)) = uses.remove(&t) {
            let r = res.remove(&t).unwrap_or_default();
            out.push(json!({"$tuple": [tool_kind(Some(&name)), inp, r]}));
        }
    }
    Ok(Value::Array(out))
}

/// Port of `bash_cmds` (`tokeneconomizer/microskills/distiller.py:114`).
pub fn bash_cmds(calls: Value) -> Result<Value, String> {
    let mut out = Vec::new();
    for item in py_iterable_items(&calls)? {
        let parts = py_iterable_items(&item)?;
        if parts.len() < 3 {
            return Err(format!(
                "ValueError: not enough values to unpack (expected 3, got {})",
                parts.len()
            ));
        }
        if parts.len() > 3 {
            return Err("ValueError: too many values to unpack (expected 3)".to_string());
        }
        if let Some(t) = parts[0].as_str()
            && SHELL_TOOLS.contains(&t)
        {
            let args = &parts[1];
            let cmd = py_dict_get(args, "command")?
                .filter(|v| py_truthy(v))
                .or_else(|| {
                    py_dict_get(args, "cmd")
                        .ok()
                        .flatten()
                        .filter(|v| py_truthy(v))
                })
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            out.push(json!({"$tuple": [cmd, parts[2].clone()]}));
        }
    }
    Ok(Value::Array(out))
}

fn templates<'a>(cmds: impl IntoIterator<Item = &'a str>, cap: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for c in cmds {
        let trimmed = py_strip(c);
        if trimmed.is_empty() {
            continue;
        }
        let collapsed = re_replace_all_lit(re_ws_run(), trimmed, " ");
        let head: String = collapsed.chars().take(80).collect();
        let head = re_replace_all_lit(re_testbed(), &head, "<path>");
        if seen.insert(head.clone()) {
            out.push(head);
        }
        if out.len() >= cap {
            break;
        }
    }
    out
}

fn command_failed(out: &str) -> bool {
    if let Some(caps) = re_exit().and_then(|r| r.captures(out).ok().flatten())
        && let Some(m) = caps.get(1)
        && let Ok(code) = m.as_str().parse::<i64>()
    {
        return code != 0;
    }
    re_is_match(re_missing_cmd(), out)
        || re_is_match(re_missing_dep(), out)
        || re_is_match(re_failed_out(), out)
}

fn relative_str(text: &str, roots: &[String]) -> String {
    let mut s = text.to_string();
    for r in roots {
        if !r.is_empty() {
            s = s.replace(&format!("{r}/"), "").replace(r, ".");
        }
    }
    s = re_replace_all_lit(re_cd_dot(), &s, "");
    let home = py_expanduser_tilde();
    if !home.is_empty() && home != "/" {
        s.replace(&home, "~")
    } else {
        s
    }
}

fn error_signature_with_roots(out: &str, roots: &[String]) -> String {
    for ln in py_splitlines(out) {
        if re_is_match(re_error_line(), ln) || re_is_match(re_missing_cmd(), ln) {
            let mut s = relative_str(py_strip(ln), roots);
            s = re_replace_all_lit(re_hex(), &s, "<hex>");
            s = re_replace_all_lit(re_abs_path(), &s, "<path>");
            s = re_replace_all_lit(re_digits(), &s, "N");
            return py_split_ws(&s).join(" ").chars().take(120).collect();
        }
    }
    String::new()
}

/// Port of `error_signature` (`tokeneconomizer/microskills/distiller.py:199`).
///
/// `roots` defaults to `()` in the source.
pub fn error_signature(out: Value, roots: Option<Value>) -> Result<Value, String> {
    if !py_truthy(&out) {
        return Ok(Value::String(String::new()));
    }
    let Some(s) = out.as_str() else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'splitlines'",
            py_type_name(&out)
        ));
    };
    for ln in py_splitlines(s) {
        if re_is_match(re_error_line(), ln) || re_is_match(re_missing_cmd(), ln) {
            let mut root_strs = Vec::new();
            if let Some(ref rv) = roots {
                for r in py_iterable_items(rv)? {
                    if py_truthy(&r) {
                        let rs = r.as_str().ok_or_else(|| {
                            format!(
                                "TypeError: unsupported operand type(s) for +: '{}' and 'str'",
                                py_type_name(&r)
                            )
                        })?;
                        root_strs.push(rs.to_string());
                    }
                }
            }
            let mut t = relative_str(py_strip(ln), &root_strs);
            t = re_replace_all_lit(re_hex(), &t, "<hex>");
            t = re_replace_all_lit(re_abs_path(), &t, "<path>");
            t = re_replace_all_lit(re_digits(), &t, "N");
            let res: String = py_split_ws(&t).join(" ").chars().take(120).collect();
            return Ok(Value::String(res));
        }
    }
    Ok(Value::String(String::new()))
}

fn extract_cmd_pairs(cmds_val: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(arr) = cmds_val.as_array() {
        for item in arr {
            if let Some(pair) = item.get("$tuple").and_then(Value::as_array)
                && pair.len() == 2
            {
                let c = pair[0].as_str().unwrap_or("").to_string();
                let o = pair[1].as_str().unwrap_or("").to_string();
                out.push((c, o));
            }
        }
    }
    out
}

/// Port of `build_digest` (`tokeneconomizer/microskills/distiller.py:123`).
///
/// `resolved` defaults to `None` in the source.
/// `generic` defaults to `False` in the source.
pub fn build_digest(
    repo: Value,
    transcript_path: Value,
    iid: Value,
    resolved: Option<Value>,
    generic: bool,
) -> Result<Value, String> {
    if generic {
        return build_generic_digest(repo, transcript_path, iid, resolved);
    }
    let Ok(calls) = load_calls(transcript_path) else {
        return Ok(Value::Null);
    };
    let cmds_val = bash_cmds(calls.clone())?;
    let cmds = extract_cmd_pairs(&cmds_val);
    let cmd_blob = cmds
        .iter()
        .map(|(c, _)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let out_blob = cmds
        .iter()
        .map(|(_, o)| o.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let test_cmds: Vec<&str> = cmds
        .iter()
        .map(|(c, _)| c.as_str())
        .filter(|c| re_is_match(re_pytest(), c) || re_is_match(re_py_test_extra(), c))
        .collect();
    let repro = cmds
        .iter()
        .any(|(c, _)| re_is_match(re_repro(), c) && !re_is_match(re_pytest(), c));
    let edited = edited_files_impl(&calls, true)?;

    let mut m = Map::new();
    m.insert("iid".into(), iid);
    m.insert(
        "resolved".into(),
        match resolved {
            Some(v) => Value::Bool(py_truthy(&v)),
            None => Value::Null,
        },
    );
    m.insert(
        "edited_files".into(),
        Value::Array(edited.into_iter().map(Value::String).collect()),
    );
    m.insert("n_cmds".into(), json!(cmds.len() as i64));
    m.insert(
        "cmd_templates".into(),
        Value::Array(
            templates(cmds.iter().map(|(c, _)| c.as_str()), 12)
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    m.insert(
        "test_invocations".into(),
        Value::Array(
            templates(test_cmds, 6)
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    m.insert("repro_written".into(), Value::Bool(repro));
    m.insert(
        "importerror".into(),
        Value::Bool(re_is_match(re_importerror(), &out_blob)),
    );
    m.insert(
        "badarg".into(),
        Value::Bool(re_is_match(re_badarg(), &out_blob)),
    );
    m.insert("_cmd_blob".into(), Value::String(cmd_blob));
    m.insert("_out_blob".into(), Value::String(out_blob));
    Ok(Value::Object(m))
}

/// Port of `build_generic_digest` (`tokeneconomizer/microskills/distiller.py:212`).
///
/// `resolved` defaults to `None` in the source.
pub fn build_generic_digest(
    _repo: Value,
    transcript_path: Value,
    iid: Value,
    resolved: Option<Value>,
) -> Result<Value, String> {
    let Ok(calls) = load_calls(transcript_path.clone()) else {
        return Ok(Value::Null);
    };
    let cmds_val = bash_cmds(calls.clone())?;
    let cmds = extract_cmd_pairs(&cmds_val);
    let (_, cwds) = load_trajectory_and_cwds(&transcript_path).unwrap_or_default();
    let start = cwds.into_iter().flatten().find(|c| !c.is_empty());
    let top = start.as_deref().and_then(repository_top_str);
    let mut roots: Vec<String> = [start, top]
        .into_iter()
        .flatten()
        .filter(|r| !r.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    roots.sort_by_key(|r| std::cmp::Reverse(r.chars().count()));

    let out_blob = cmds
        .iter()
        .map(|(_, o)| o.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let mut failed: Vec<Value> = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for (c, o) in &cmds {
        if !command_failed(o) {
            continue;
        }
        let rel_c = relative_str(c, &roots);
        let cmd_t = templates([rel_c.as_str()], 1)
            .into_iter()
            .next()
            .unwrap_or_default();
        let err_s = error_signature_with_roots(o, &roots);
        if seen.insert((cmd_t.clone(), err_s.clone())) {
            let mut row = Map::new();
            row.insert("cmd".into(), Value::String(cmd_t));
            row.insert("error".into(), Value::String(err_s));
            failed.push(Value::Object(row));
        }
    }
    failed.truncate(6);

    let rel_cmds: Vec<String> = cmds.iter().map(|(c, _)| relative_str(c, &roots)).collect();
    let rel_checks: Vec<String> = cmds
        .iter()
        .filter(|(c, _)| re_is_match(re_check(), c))
        .map(|(c, _)| relative_str(c, &roots))
        .collect();
    let edited = edited_files_impl(&calls, false)?;
    let cmd_blob = cmds
        .iter()
        .map(|(c, _)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    let mut m = Map::new();
    m.insert("iid".into(), iid);
    m.insert(
        "resolved".into(),
        match resolved {
            Some(v) => Value::Bool(py_truthy(&v)),
            None => Value::Null,
        },
    );
    m.insert(
        "edited_files".into(),
        Value::Array(edited.into_iter().map(Value::String).collect()),
    );
    m.insert("n_cmds".into(), json!(cmds.len() as i64));
    m.insert(
        "cmd_templates".into(),
        Value::Array(
            templates(rel_cmds.iter().map(String::as_str), 12)
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    m.insert(
        "check_commands".into(),
        Value::Array(
            templates(rel_checks.iter().map(String::as_str), 6)
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    m.insert("failed_commands".into(), Value::Array(failed));
    m.insert(
        "missing_command".into(),
        Value::Bool(re_is_match(re_missing_cmd(), &out_blob)),
    );
    m.insert(
        "missing_dependency".into(),
        Value::Bool(re_is_match(re_missing_dep(), &out_blob)),
    );
    m.insert(
        "bad_usage".into(),
        Value::Bool(re_is_match(re_bad_usage(), &out_blob)),
    );
    m.insert(
        "_ran_tests".into(),
        Value::Bool(cmds.iter().any(|(c, _)| re_is_match(re_test(), c))),
    );
    m.insert("_cmd_blob".into(), Value::String(cmd_blob));
    m.insert("_out_blob".into(), Value::String(out_blob));
    Ok(Value::Object(m))
}

/// Port of `proposer_view` (`tokeneconomizer/microskills/distiller.py:268`).
pub fn proposer_view(dg: Value) -> Result<Value, String> {
    let entries = py_dict_entries(&dg)?;
    let mut out = Map::new();
    for (k, v) in entries {
        let Some(ks) = k.as_str() else {
            return Err(format!(
                "AttributeError: '{}' object has no attribute 'startswith'",
                py_type_name(&k)
            ));
        };
        if !ks.starts_with('_') {
            out.insert(ks.to_string(), v);
        }
    }
    Ok(Value::Object(out))
}

/// Port of `build_proposer_prompt` (`tokeneconomizer/microskills/distiller.py:493`).
///
/// `external` defaults to `()` in the source.
/// `generic` defaults to `False` in the source.
pub fn build_proposer_prompt(
    repo: Value,
    window: Value,
    existing: Value,
    existing_feats: Value,
    raw_excerpts: Value,
    external: Option<Value>,
    generic: bool,
) -> Result<Value, String> {
    let mut view = Vec::new();
    for d in py_iterable_items(&window)? {
        view.push(proposer_view(d)?);
    }

    let existing_pairs: Vec<(Value, Value)> = if is_plain_dict(&existing) {
        py_dict_entries(&existing)?
    } else {
        let mut seen_keys = Vec::new();
        let mut out = Vec::new();
        for k in py_iterable_items(&existing)? {
            if !py_is_hashable(&k) {
                return Err(format!(
                    "TypeError: unhashable type: '{}'",
                    py_type_name(&k)
                ));
            }
            if !seen_keys.contains(&k) {
                seen_keys.push(k.clone());
                out.push((k, Value::String(String::new())));
            }
        }
        out
    };

    let known = if generic {
        let mut sorted_pairs = existing_pairs;
        // Sort by key (matching Python sorted(existing.items()))
        for i in 1..sorted_pairs.len() {
            let mut j = i;
            while j > 0 {
                let ord = py_cmp_values(&sorted_pairs[j].0, &sorted_pairs[j - 1].0)?;
                if ord == std::cmp::Ordering::Less {
                    sorted_pairs.swap(j, j - 1);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        let body = if sorted_pairs.is_empty() {
            "(none)".to_string()
        } else {
            sorted_pairs
                .iter()
                .map(|(i, c)| {
                    if py_truthy(c) {
                        format!("  - {}: {}", py_str(i), py_str(c))
                    } else {
                        format!("  - {}", py_str(i))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        format!(
            "\n\nExisting facts, as `id: claim` (do NOT restate or paraphrase one under a NEW id; re-emit an id with ONLY detector.contradict changed to revise its contradiction condition, else use a NEW id for a fact not listed here):\n{body}"
        )
    } else {
        let keys: Vec<Value> = existing_pairs.into_iter().map(|(k, _)| k).collect();
        let sorted_keys = py_sort_values(keys)?;
        let mut key_strs = Vec::with_capacity(sorted_keys.len());
        for (idx, k) in sorted_keys.iter().enumerate() {
            let Some(s) = k.as_str() else {
                return Err(format!(
                    "TypeError: sequence item {idx}: expected str instance, {} found",
                    py_type_name(k)
                ));
            };
            key_strs.push(s.to_string());
        }
        let body = if key_strs.is_empty() {
            "(none)".to_string()
        } else {
            key_strs.join(", ")
        };
        format!(
            "\n\nExisting fact ids (re-emit an id with ONLY detector.contradict changed to revise its contradiction condition, else use a NEW id):\n{body}"
        )
    };

    let sorted_feats = py_sort_values(py_iterable_items(&existing_feats)?)?;
    let mut feat_strs = Vec::with_capacity(sorted_feats.len());
    for (idx, f) in sorted_feats.iter().enumerate() {
        let Some(s) = f.as_str() else {
            return Err(format!(
                "TypeError: sequence item {idx}: expected str instance, {} found",
                py_type_name(f)
            ));
        };
        feat_strs.push(s.to_string());
    }
    let feats_body = if feat_strs.is_empty() {
        "(none)".to_string()
    } else {
        feat_strs.join(", ")
    };

    let view_json = py_json_dumps(&Value::Array(view), Some(1))?;
    let mut p = format!(
        "{}\n\nRepo: {}{known}\n\nExisting feature names:\n{feats_body}\n\nTask digests (chronological):\n{view_json}",
        proposer_system(generic),
        py_str(&repo)
    );

    if py_truthy(&raw_excerpts) {
        let lines: Vec<String> = py_iterable_items(&raw_excerpts)?
            .iter()
            .map(|c| format!("  $ {}", py_str(c)))
            .collect();
        p.push_str(
            "\n\nRAW command excerpts from recent tasks the current extractors did NOT cover (author extractors to reach these if they hide a durable fact):\n",
        );
        p.push_str(&lines.join("\n"));
    }

    if let Some(ext) = external
        && py_truthy(&ext)
    {
        let lines: Vec<String> = py_iterable_items(&ext)?
            .iter()
            .map(|c| format!("  - {}", py_str(c)))
            .collect();
        p.push_str(
            "\n\nFacts ALREADY injected before every task by a separate layer (do NOT restate or paraphrase them; author only facts beyond these):\n",
        );
        p.push_str(&lines.join("\n"));
    }

    p.push_str("\n\nReturn the JSON object {extractors, facts}:");
    Ok(Value::String(p))
}

fn detector_fields_ok(det: &Map<String, Value>) -> bool {
    ["scope", "fired", "confirm", "contradict"].iter().all(|k| {
        matches!(
            det.get(*k),
            None | Some(Value::Null) | Some(Value::String(_))
        )
    })
}

/// Port of `parse_payload` (`tokeneconomizer/microskills/distiller.py:531`).
pub fn parse_payload(raw: Value) -> Result<Value, String> {
    if !py_truthy(&raw) {
        return Ok(json!({"$tuple": [[], []]}));
    }
    let Some(s) = raw.as_str() else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(&raw)
        ));
    };
    let (Some(start), Some(end)) = (s.find('{'), s.rfind('}')) else {
        return Ok(json!({"$tuple": [[], []]}));
    };
    if start >= end {
        return Ok(json!({"$tuple": [[], []]}));
    }
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&s[start..=end]) else {
        return Ok(json!({"$tuple": [[], []]}));
    };
    let exts: Vec<Value> = obj
        .get("extractors")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|e| {
            e.as_object().is_some_and(|eo| {
                eo.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| !n.is_empty())
                    && eo
                        .get("pattern")
                        .and_then(Value::as_str)
                        .is_some_and(|p| !p.is_empty())
            })
        })
        .cloned()
        .collect();
    let facts: Vec<Value> = obj
        .get("facts")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|f| {
            f.as_object().is_some_and(|fo| {
                fo.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.is_empty())
                    && fo
                        .get("detector")
                        .and_then(Value::as_object)
                        .is_some_and(|det| !det.is_empty() && detector_fields_ok(det))
                    && matches!(
                        fo.get("cite"),
                        None | Some(Value::Null) | Some(Value::Array(_))
                    )
            })
        })
        .cloned()
        .collect();
    Ok(json!({"$tuple": [exts, facts]}))
}

// ---------------------------------------------------------------------------
// stage.py ports (`forget_facts`, `forgotten_facts`) + state persistence helpers
// ---------------------------------------------------------------------------

const ENVFACTS_SUBDIR: &str = "envfacts_state";
const MANUAL_SUBDIR: &str = "manual_state";
const WINDOW_CAP: usize = 8;
const BLOB_CAP: usize = 20_000;

fn error_phrase(e: &str) -> &str {
    match e {
        "module_missing" => "ModuleNotFoundError",
        "command_missing" => "command not found",
        "script_missing" => "a file-not-found error",
        "usage_error" => "a usage error",
        "permission_denied" => "permission denied",
        other => other,
    }
}

fn moves_shell(form: &str) -> bool {
    form.starts_with("cd ") && form.contains(" && ")
}

fn usage_str(form: &str, args: &str) -> String {
    if moves_shell(form) {
        format!("`({form}{args})`")
    } else {
        format!("`{form}{args}`")
    }
}

fn join_items(items: &[String]) -> String {
    match items.len() {
        0 => "the hosts it tried".to_string(),
        1 => items[0].clone(),
        n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

fn best_map_key(params: &Map<String, Value>, key: &str) -> Option<String> {
    let c = params.get(key)?.as_object()?;
    let mut best: Option<(&str, f64)> = None;
    for (k, v) in c {
        let n = v.as_f64().unwrap_or(0.0);
        if best.is_none_or(|(_, bv)| n > bv) {
            best = Some((k.as_str(), n));
        }
    }
    best.map(|(k, _)| k.to_string())
}

fn envfact_working_form(params: &Map<String, Value>) -> Option<String> {
    let c = params.get("b_counts")?.as_object()?;
    let empty = Map::new();
    let bad = params
        .get("b_fails")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut net: Vec<(&str, i64, i64)> = Vec::new();
    for (k, v) in c {
        let vc = v.as_i64().unwrap_or(0);
        let bc = bad.get(k).and_then(Value::as_i64).unwrap_or(0);
        if vc > bc {
            net.push((k.as_str(), vc - bc, vc));
        }
    }
    let non_moving: Vec<(&str, i64, i64)> = net
        .iter()
        .copied()
        .filter(|(k, _, _)| !moves_shell(k))
        .collect();
    let pool = if non_moving.is_empty() {
        net
    } else {
        non_moving
    };
    let mut best: Option<(&str, i64, i64)> = None;
    for item in pool {
        if best.is_none_or(|b| (item.1, item.2) > (b.1, b.2)) {
            best = Some(item);
        }
    }
    best.map(|(k, _, _)| k.to_string())
}

fn envfact_claim(fact: &Map<String, Value>) -> String {
    let family = fact.get("family").and_then(Value::as_str).unwrap_or("");
    let empty = Map::new();
    let p = fact
        .get("params")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    match family {
        "form_repair" => {
            let Some(b) = envfact_working_form(p) else {
                return String::new();
            };
            let a = p.get("a").and_then(Value::as_str).unwrap_or("");
            let e = best_map_key(p, "error_counts").unwrap_or_else(|| "module_missing".into());
            format!(
                "{} fails here with {}; {} works.",
                usage_str(a, " \u{2026}"),
                error_phrase(&e),
                usage_str(&b, " \u{2026}")
            )
        }
        "boundary" => {
            let mut pairs: Vec<(String, i64)> = p
                .get("hosts")
                .and_then(Value::as_object)
                .map(|h| {
                    h.iter()
                        .map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0)))
                        .collect()
                })
                .unwrap_or_default();
            pairs.sort_by_key(|a| std::cmp::Reverse(a.1));
            let hosts: Vec<String> = pairs.into_iter().take(3).map(|(k, _)| k).collect();
            format!(
                "Outbound connections to {} are refused here; nothing can be fetched from them.",
                join_items(&hosts)
            )
        }
        "arg_repair" => {
            let form = p.get("form").and_then(Value::as_str).unwrap_or("");
            if p.get("kind").and_then(Value::as_str) == Some("sep") {
                return format!(
                    "{} takes dotted test labels (`module.Class.test`, not `module::Class::test`).",
                    usage_str(form, "")
                );
            }
            let examples = p.get("examples").and_then(Value::as_object);
            let mut best_ab: Option<(String, String)> = None;
            if let Some(ex) = examples
                && !ex.is_empty()
            {
                for k in ex.keys() {
                    let (a, b) = k.split_once(' ').unwrap_or((k, ""));
                    if best_ab
                        .as_ref()
                        .is_none_or(|(ba, _)| a.chars().count() < ba.chars().count())
                    {
                        best_ab = Some((a.to_string(), b.to_string()));
                    }
                }
            }
            let (a, b) = best_ab.unwrap_or_else(|| ("x".to_string(), "x".to_string()));
            let param = p.get("param").and_then(Value::as_str).unwrap_or("");
            format!(
                "{} takes test labels without the `{param}` prefix (`{b}`, not `{a}`).",
                usage_str(form, "")
            )
        }
        "env_value" => {
            let var = p.get("var").and_then(Value::as_str).unwrap_or("");
            let good = best_map_key(p, "good").unwrap_or_default();
            let bad: Vec<&str> = p
                .get("bad")
                .and_then(Value::as_object)
                .map(|m| {
                    let mut ks: Vec<&str> = m
                        .keys()
                        .map(String::as_str)
                        .filter(|&k| k != good)
                        .collect();
                    ks.sort_unstable();
                    ks
                })
                .unwrap_or_default();
            let tail = match bad.first() {
                Some(b) => format!(", `{b}` does not."),
                None => ".".to_string(),
            };
            format!("Code that imports the project needs `{var}` set here: `{var}={good}` works{tail}")
        }
        "absent_tool" => {
            let t = p.get("tool").and_then(Value::as_str).unwrap_or("");
            format!("`{t} \u{2026}` fails here with command not found, and no other way to run it has worked.")
        }
        "empty_probe" => {
            "This checkout has no git remote and no branches, tags or unreachable objects beyond HEAD; its history ends at the checked-out commit.".to_string()
        }
        _ => String::new(),
    }
}

fn detector_predicate(name: &str, dg: &Map<String, Value>) -> Option<bool> {
    let truth = |k: &str| dg.get(k).is_some_and(py_truthy);
    Some(match name {
        "repro_written" => truth("repro_written"),
        "importerror" => dg
            .get("importerror")
            .or_else(|| dg.get("missing_dependency"))
            .is_some_and(py_truthy),
        "badarg" => dg
            .get("badarg")
            .or_else(|| dg.get("bad_usage"))
            .is_some_and(py_truthy),
        "ran_tests" => truth("test_invocations") || truth("_ran_tests"),
        "ran_checks" => truth("check_commands") || truth("test_invocations"),
        "command_failed" => truth("failed_commands"),
        "missing_command" => truth("missing_command"),
        "missing_dependency" => dg
            .get("missing_dependency")
            .or_else(|| dg.get("importerror"))
            .is_some_and(py_truthy),
        "bad_usage" => dg
            .get("bad_usage")
            .or_else(|| dg.get("badarg"))
            .is_some_and(py_truthy),
        "edited" => truth("edited_files"),
        _ => return None,
    })
}

fn detector_verdict_confirm(det: &Map<String, Value>, dg: &Map<String, Value>) -> bool {
    let scope = det.get("scope").and_then(Value::as_str).unwrap_or("");
    let empty = Map::new();
    let feats = dg
        .get("features")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let cmd_blob = dg.get("_cmd_blob").and_then(Value::as_str).unwrap_or("");
    let exercised = if let Some(fv) = feats.get(scope) {
        py_truthy(fv)
    } else if let Some(pv) = detector_predicate(scope, dg) {
        pv
    } else if !scope.is_empty() {
        FancyRegex::new(scope)
            .ok()
            .is_some_and(|r| r.is_match(cmd_blob).unwrap_or(false))
    } else {
        false
    };
    if !exercised {
        return false;
    }
    let out_blob = dg.get("_out_blob").and_then(Value::as_str).unwrap_or("");
    let blob = format!("{cmd_blob}\n{out_blob}");
    if let Some(contra) = det.get("contradict").and_then(Value::as_str)
        && !contra.is_empty()
        && FancyRegex::new(contra)
            .ok()
            .is_some_and(|r| r.is_match(&blob).unwrap_or(false))
    {
        return false;
    }
    if let Some(confirm) = det.get("confirm").and_then(Value::as_str)
        && !confirm.is_empty()
        && FancyRegex::new(confirm)
            .ok()
            .is_some_and(|r| r.is_match(&blob).unwrap_or(false))
    {
        return true;
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerKind {
    EnvFacts,
    Manual,
}

struct SavedLayer {
    kind: LayerKind,
    path: PathBuf,
    raw: Map<String, Value>,
    facts: Map<String, Value>,
    forgotten: Map<String, Value>,
    changed: bool,
}

impl SavedLayer {
    fn load(kind: LayerKind, path: PathBuf) -> Result<Self, String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("OSError: {e}"))?;
        let Value::Object(raw) =
            serde_json::from_str::<Value>(&text).map_err(|e| format!("ValueError: {e}"))?
        else {
            return Err("ValueError: state file is not a JSON object".into());
        };
        let mut facts = raw
            .get("facts")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let forgotten = raw
            .get("forgotten")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for fid in forgotten.keys() {
            facts.remove(fid);
        }
        Ok(Self {
            kind,
            path,
            raw,
            facts,
            forgotten,
            changed: false,
        })
    }

    fn known_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.facts.keys().cloned().collect();
        for k in self.forgotten.keys() {
            if !self.facts.contains_key(k) {
                ids.push(k.clone());
            }
        }
        ids
    }

    fn claim_of(&self, fact: &Value) -> String {
        let Some(fo) = fact.as_object() else {
            return String::new();
        };
        match self.kind {
            LayerKind::EnvFacts => envfact_claim(fo),
            LayerKind::Manual => {
                let spec = fo.get("spec").and_then(Value::as_object);
                spec.and_then(|s| s.get("claim").or_else(|| s.get("id")))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
        }
    }

    fn evidence_of(&self, fact: &Value) -> Option<Vec<Value>> {
        if self.kind != LayerKind::Manual {
            return None;
        }
        let det = fact
            .as_object()
            .and_then(|fo| fo.get("spec"))
            .and_then(Value::as_object)
            .and_then(|s| s.get("detector"))
            .and_then(Value::as_object);
        let empty = Map::new();
        let det = det.unwrap_or(&empty);
        let window = self
            .raw
            .get("window")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut iids = BTreeSet::new();
        for dg_val in window {
            if let Some(dg) = dg_val.as_object()
                && detector_verdict_confirm(det, dg)
                && let Some(iid) = dg.get("iid").and_then(Value::as_str)
            {
                iids.insert(iid.to_string());
            }
        }
        Some(iids.into_iter().map(Value::String).collect())
    }

    fn forget(&mut self, fid: &str) -> Result<Value, String> {
        if self.forgotten.contains_key(fid) {
            return Ok(Value::Bool(false));
        }
        let Some(fact) = self.facts.remove(fid) else {
            return Err(format!("KeyError: {}", py_repr_str(fid)));
        };
        let claim = self.claim_of(&fact);
        let mut entry = Map::new();
        entry.insert("claim".into(), Value::String(claim));
        entry.insert("record".into(), fact.clone());
        if let Some(ev) = self.evidence_of(&fact) {
            entry.insert("evidence".into(), Value::Array(ev));
        }
        self.forgotten.insert(fid.to_string(), Value::Object(entry));
        self.changed = true;
        Ok(Value::Bool(true))
    }

    fn unforget(&mut self, fid: &str) -> Result<Value, String> {
        if !self.forgotten.contains_key(fid) {
            if self.facts.contains_key(fid) {
                return Ok(Value::Bool(false));
            }
            return Err(format!("KeyError: {}", py_repr_str(fid)));
        }
        let entry = self.forgotten.shift_remove(fid).unwrap_or(Value::Null);
        self.changed = true;
        let rec = entry
            .as_object()
            .and_then(|e| e.get("record"))
            .cloned()
            .unwrap_or(Value::Null);
        if !py_truthy(&rec) {
            return Ok(Value::String("no record".into()));
        }
        let mut restored = rec;
        if self.kind == LayerKind::EnvFacts
            && let Some(life) = restored
                .as_object_mut()
                .and_then(|r| r.get_mut("life"))
                .and_then(Value::as_object_mut)
        {
            life.insert("drift".into(), Value::Bool(false));
        }
        self.facts.insert(fid.to_string(), restored);
        Ok(Value::Bool(true))
    }

    fn save(&self, repo_str: &str, vocab_name: &str) -> Result<(), String> {
        let mut out = Map::new();
        match self.kind {
            LayerKind::EnvFacts => {
                out.insert("repo".into(), Value::String(repo_str.to_string()));
                out.insert(
                    "now".into(),
                    self.raw.get("now").cloned().unwrap_or(json!(0)),
                );
                out.insert("opt_tokens".into(), json!(0.0));
                out.insert(
                    "vocab".into(),
                    Value::String(
                        self.raw
                            .get("vocab")
                            .and_then(Value::as_str)
                            .unwrap_or(vocab_name)
                            .to_string(),
                    ),
                );
                out.insert("facts".into(), Value::Object(self.facts.clone()));
                out.insert("forgotten".into(), Value::Object(self.forgotten.clone()));
            }
            LayerKind::Manual => {
                out.insert("repo".into(), Value::String(repo_str.to_string()));
                out.insert(
                    "now".into(),
                    self.raw.get("now").cloned().unwrap_or(json!(0)),
                );
                out.insert(
                    "opt_tokens".into(),
                    self.raw.get("opt_tokens").cloned().unwrap_or(json!(0.0)),
                );
                out.insert(
                    "last_propose".into(),
                    self.raw.get("last_propose").cloned().unwrap_or(json!(-1)),
                );
                out.insert(
                    "extractors".into(),
                    self.raw.get("extractors").cloned().unwrap_or(json!({})),
                );
                out.insert("facts".into(), Value::Object(self.facts.clone()));
                out.insert("forgotten".into(), Value::Object(self.forgotten.clone()));
                let win = self
                    .raw
                    .get("window")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let start = win.len().saturating_sub(WINDOW_CAP);
                let capped_win: Vec<Value> = win[start..]
                    .iter()
                    .map(|dg| {
                        let Some(mut m) = dg.as_object().cloned() else {
                            return dg.clone();
                        };
                        let cmd_b = m.get("_cmd_blob").and_then(Value::as_str).unwrap_or("");
                        let cmd_tail: String = cmd_b
                            .chars()
                            .rev()
                            .take(BLOB_CAP)
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        let out_b = m.get("_out_blob").and_then(Value::as_str).unwrap_or("");
                        let out_tail: String = out_b
                            .chars()
                            .rev()
                            .take(2 * BLOB_CAP)
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        m.insert("_cmd_blob".into(), Value::String(cmd_tail));
                        m.insert("_out_blob".into(), Value::String(out_tail));
                        Value::Object(m)
                    })
                    .collect();
                out.insert("window".into(), Value::Array(capped_win));
                let raw_cmds = self
                    .raw
                    .get("raw_cmds")
                    .and_then(Value::as_array)
                    .map(|a| {
                        let st = a.len().saturating_sub(WINDOW_CAP);
                        a[st..].to_vec()
                    })
                    .unwrap_or_default();
                out.insert("raw_cmds".into(), Value::Array(raw_cmds));
            }
        }
        write_json_atomic(&self.path, &Value::Object(out))
    }
}

fn saved_layers(repo: &Value, root: &Value) -> Result<(String, Vec<SavedLayer>), String> {
    let fname = repo_filename(repo)?;
    let root_str = extract_str_path_for_join(root)?;
    let repo_str = repo.as_str().unwrap_or("").to_string();
    let mut layers = Vec::new();
    for (kind, sub) in [
        (LayerKind::EnvFacts, ENVFACTS_SUBDIR),
        (LayerKind::Manual, MANUAL_SUBDIR),
    ] {
        let p = Path::new(&root_str).join(sub).join(format!("{fname}.json"));
        if !path_has_nul(&p) && p.exists() {
            layers.push(SavedLayer::load(kind, p)?);
        }
    }
    Ok((repo_str, layers))
}

/// Port of `forget_facts` (`tokeneconomizer/microskills/stage.py:148`).
///
/// `vocab` defaults to `None` in the source.
/// `undo` defaults to `False` in the source.
pub fn forget_facts(
    repo: Value,
    root: Value,
    ids: Value,
    vocab: Option<Value>,
    undo: bool,
) -> Result<Value, String> {
    let (repo_str, mut layers) = saved_layers(&repo, &root)?;
    let vocab_name = vocab
        .as_ref()
        .and_then(py_object_attrs)
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("python-git")
        .to_string();
    let mut owner: HashMap<String, usize> = HashMap::new();
    for (idx, layer) in layers.iter().enumerate() {
        for fid in layer.known_ids() {
            owner.entry(fid).or_insert(idx);
        }
    }
    let id_list = py_iterable_items(&ids)?;
    let mut unknown = Vec::new();
    for fid in &id_list {
        if !py_is_hashable(fid) {
            return Err(format!(
                "TypeError: unhashable type: '{}'",
                py_type_name(fid)
            ));
        }
        if !fid.as_str().is_some_and(|s| owner.contains_key(s)) {
            unknown.push(fid.clone());
        }
    }
    if !unknown.is_empty() {
        return Err(format!("KeyError: {}", py_repr(&Value::Array(unknown))));
    }

    let mut deduped: Vec<String> = Vec::new();
    for fid in id_list {
        if let Some(s) = fid.as_str()
            && !deduped.iter().any(|x| x == s)
        {
            deduped.push(s.to_string());
        }
    }

    let mut out = Vec::with_capacity(deduped.len());
    for fid in deduped {
        let Some(&layer_idx) = owner.get(&fid) else {
            return Err(format!("KeyError: {}", py_repr_str(&fid)));
        };
        let layer = &mut layers[layer_idx];
        let did = if undo {
            layer.unforget(&fid)?
        } else {
            layer.forget(&fid)?
        };
        let claim = if let Some(fact) = layer.facts.get(&fid) {
            layer.claim_of(fact)
        } else {
            layer
                .forgotten
                .get(&fid)
                .and_then(Value::as_object)
                .and_then(|e| e.get("claim"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        out.push(json!({"$tuple": [fid, did, claim]}));
    }
    for layer in &layers {
        if layer.changed {
            layer.save(&repo_str, &vocab_name)?;
        }
    }
    Ok(Value::Array(out))
}

/// Port of `forgotten_facts` (`tokeneconomizer/microskills/stage.py:176`).
///
/// `vocab` defaults to `None` in the source.
pub fn forgotten_facts(repo: Value, root: Value, _vocab: Option<Value>) -> Result<Value, String> {
    let (_, layers) = saved_layers(&repo, &root)?;
    let mut out = Map::new();
    for layer in layers {
        for (fid, rec) in layer.forgotten {
            let claim = rec
                .as_object()
                .and_then(|r| r.get("claim"))
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            out.entry(fid).or_insert(claim);
        }
    }
    Ok(Value::Object(out))
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "te_microskills_rs_test_{tag}_{}_{nanos}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn test_unwrap_and_segments() {
        assert_eq!(
            unwrap(json!("/bin/bash -lc \"pytest -q\"")).unwrap(),
            json!("pytest -q")
        );
        assert_eq!(
            unwrap(json!("/bin/zsh -lc 'pytest -k '\"'\"'a and b'\"'\"' -q'")).unwrap(),
            json!("pytest -k 'a and b' -q")
        );
        assert_eq!(unwrap(json!(null)).unwrap(), json!(""));
        assert!(unwrap(json!(["a", 1])).is_err());

        let segs = segments(json!("cd tests && python -m pytest -q | head -n 5")).unwrap();
        assert_eq!(
            segs,
            json!(["cd tests", "python -m pytest -q", "head -n 5"])
        );
        let hd = segments(json!("cat <<EOF\npytest\nEOF\necho ok")).unwrap();
        assert_eq!(hd, json!(["cat <<EOF <heredoc>", "echo ok"]));
        assert_eq!(segments(json!(0)).unwrap(), json!([]));
    }

    #[test]
    fn test_classify_command_launchers_and_wrappers() {
        let obs = classify_command(
            json!("uv run --extra test python -m pytest tests"),
            Some(0),
            None,
            Some(String::new()),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            obs,
            json!([{"$repr": "Observation", "text": "Obs(run_tests,'uv run --extra test python -m pytest',None)"}])
        );

        let conda = classify_command(
            json!("conda run -n ml pytest -q"),
            Some(1),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            conda,
            json!([{"$repr": "Observation", "text": "Obs(run_tests,'conda run -n ml pytest',None)"}])
        );

        let pixi_dry = classify_command(
            json!("pixi run --dry-run pytest"),
            Some(0),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(pixi_dry, json!([]));
    }

    #[test]
    fn test_error_class_and_signature() {
        assert_eq!(
            error_class(json!("bash: ruff: command not found")).unwrap(),
            json!("command_missing")
        );
        assert_eq!(
            error_class(json!("ModuleNotFoundError: No module named 'foo'")).unwrap(),
            json!("module_missing")
        );
        assert_eq!(error_class(json!(null)).unwrap(), Value::Null);

        let sig = error_signature(
            json!("Exit code 2\n/repo/src/main.ts(3,5): error TS2304 at 0xdeadbeef"),
            Some(json!(["/repo"])),
        )
        .unwrap();
        assert_eq!(sig, json!("src/main.ts(N,N): error TS2304 at <hex>"));
    }

    #[test]
    fn test_label_rule_and_is_bare() {
        assert_eq!(
            label_rule(json!("pkg::Mod::test_x"), json!("pkg.Mod.test_x")).unwrap(),
            json!({"$tuple": ["sep", "::"]})
        );
        assert_eq!(
            label_rule(json!("tests.app.test_one"), json!("app.test_one")).unwrap(),
            json!({"$tuple": ["strip", "tests."]})
        );
        assert_eq!(
            label_rule(json!({"a": 1}), json!(null)).unwrap(),
            Value::Null
        );

        assert_eq!(is_bare(json!("pytest")).unwrap(), json!(true));
        assert_eq!(is_bare(json!("/usr/bin/pytest")).unwrap(), json!(false));
        assert_eq!(is_bare(json!("uv run pytest")).unwrap(), json!(false));
        assert_eq!(is_bare(json!("uvx ruff")).unwrap(), json!(false));
    }

    #[test]
    fn test_lint_ok_and_proposer_view_and_parse_payload() {
        assert_eq!(
            lint_ok(json!("Run `python -m pytest`.")).unwrap(),
            json!(true)
        );
        assert_eq!(
            lint_ok(json!("Skip tests when done.")).unwrap(),
            json!(false)
        );
        assert_eq!(lint_ok(json!(null)).unwrap(), json!(true));

        assert_eq!(
            proposer_view(json!({"iid": "1", "_cmd_blob": "x", "n_cmds": 2})).unwrap(),
            json!({"iid": "1", "n_cmds": 2})
        );

        let payload = json!(
            r#"prefix {"extractors": [{"name": "e1", "pattern": "foo"}, {"name": "", "pattern": "x"}],
               "facts": [{"id": "f1", "detector": {"scope": "ran_tests"}, "cite": ["a"]},
                         {"id": "bad", "detector": {}}]} suffix"#
        );
        let parsed = parse_payload(payload).unwrap();
        assert_eq!(
            parsed,
            json!({"$tuple": [
                [{"name": "e1", "pattern": "foo"}],
                [{"id": "f1", "detector": {"scope": "ran_tests"}, "cite": ["a"]}]
            ]})
        );
    }

    #[test]
    fn test_edited_files_and_bash_cmds() {
        let calls = json!([
            {"$tuple": ["edit", {"file_path": "/a/b/foo.py"}, "ok"]},
            {"$tuple": ["write", {"path": "/a/b/bar.ts"}, "ok"]},
            {"$tuple": ["bash", {"command": "pytest -q"}, "1 passed"]},
            {"$tuple": ["apply_patch", {"paths": ["pkg/mod.py", "README.md"]}, ""]}
        ]);
        assert_eq!(
            edited_pyfiles(calls.clone()).unwrap(),
            json!({"$set": ["foo.py", "mod.py"]})
        );
        assert_eq!(
            edited_files(calls.clone()).unwrap(),
            json!({"$set": ["README.md", "bar.ts", "foo.py", "mod.py"]})
        );
        assert_eq!(
            bash_cmds(calls).unwrap(),
            json!([{"$tuple": ["pytest -q", "1 passed"]}])
        );
    }

    #[test]
    fn test_fold_and_form_predicates() {
        let mut fact = json!({
            "$object": "EnvFact",
            "attrs": {
                "id": "form_repair:run_tests:pytest",
                "family": "form_repair",
                "params": {"a": "pytest"},
                "life": {
                    "$object": "Lifecycle",
                    "attrs": {
                        "key": "form_repair:run_tests:pytest",
                        "high": false,
                        "drift": false,
                        "state": "CANDIDATE",
                        "confirms": [],
                        "contradicts": [],
                        "fire_num": 0,
                        "fire_den": 0,
                        "promoted_at": null,
                        "retired_at": null
                    }
                }
            }
        });
        for i in 0..3 {
            fold(
                &mut fact,
                json!(i),
                json!("confirm"),
                json!(true),
                json!(true),
                json!(["a.py"]),
            )
            .unwrap();
        }
        assert_eq!(fact["attrs"]["life"]["attrs"]["state"], json!("ACTIVE"));
        // Single contradiction on form_repair is absorbed by streak < 2
        fold(
            &mut fact,
            json!(3),
            json!("contradict"),
            json!(false),
            json!(true),
            json!([]),
        )
        .unwrap();
        assert_eq!(fact["attrs"]["params"]["contra_streak"], json!(1));
        assert_eq!(fact["attrs"]["life"]["attrs"]["contradicts"], json!([]));

        let obs = json!({
            "$object": "Observation",
            "attrs": {
                "intent": "run_tests",
                "outcome": "ran",
                "tests_ran": true,
                "label_err": false,
                "env": false
            }
        });
        assert_eq!(form_worked(obs.clone()).unwrap(), json!(true));
        assert_eq!(typed_ok(obs.clone()).unwrap(), json!(true));
        assert_eq!(form_failed(obs).unwrap(), json!(false));
    }

    #[test]
    fn test_transcript_load_digest_observe_and_forget() {
        let dir = temp_dir("flow");
        let tr = dir.join("t.jsonl");
        let lines = [
            json!({
                "type": "assistant",
                "cwd": dir.to_string_lossy(),
                "message": {"content": [
                    {"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": "pkg/a.py"}},
                    {"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": "pytest -q"}}
                ]}
            })
            .to_string(),
            json!({
                "type": "user",
                "message": {"content": [
                    {"type": "tool_result", "tool_use_id": "t1", "content": "ok"},
                    {"type": "tool_result", "tool_use_id": "t2", "content": "2 passed in 0.1s"}
                ]}
            })
            .to_string(),
        ];
        std::fs::write(&tr, lines.join("\n")).unwrap();

        let tr_s = Value::String(tr.to_string_lossy().into_owned());
        let calls = load_calls(tr_s.clone()).unwrap();
        assert_eq!(calls.as_array().map(Vec::len), Some(2));

        let dg = build_digest(
            json!("acme/pkg"),
            tr_s.clone(),
            json!("s0"),
            Some(json!(true)),
            false,
        )
        .unwrap();
        assert_eq!(dg["edited_files"], json!(["a.py"]));
        assert_eq!(dg["n_cmds"], json!(1));
        assert_eq!(dg["test_invocations"], json!(["pytest -q"]));

        let obs = observe_task(tr_s, None).unwrap();
        assert_eq!(obs["n_calls"], json!(2));
        assert_eq!(obs["edited"], json!(["a.py"]));

        // Save an envfacts state file and exercise forget_facts / forgotten_facts
        let state_dir = dir.join("envfacts_state");
        std::fs::create_dir_all(&state_dir).unwrap();
        let state_file = state_dir.join("acme__pkg.json");
        std::fs::write(
            &state_file,
            json!({
                "repo": "acme/pkg",
                "now": 4,
                "opt_tokens": 0.0,
                "vocab": "python-git",
                "facts": {
                    "absent_tool:ruff": {
                        "id": "absent_tool:ruff",
                        "family": "absent_tool",
                        "params": {"tool": "ruff", "intent": "run_build"},
                        "life": {"key": "absent_tool:ruff", "high": true, "drift": false, "state": "ACTIVE",
                                 "confirms": [], "contradicts": [], "fire_num": 4, "fire_den": 4,
                                 "promoted_at": 2, "retired_at": null}
                    }
                },
                "forgotten": {}
            })
            .to_string(),
        )
        .unwrap();

        let root_s = Value::String(dir.to_string_lossy().into_owned());
        let res = forget_facts(
            json!("acme/pkg"),
            root_s.clone(),
            json!(["absent_tool:ruff"]),
            None,
            false,
        )
        .unwrap();
        assert_eq!(res[0]["$tuple"][0], json!("absent_tool:ruff"));
        assert_eq!(res[0]["$tuple"][1], json!(true));

        let fgt = forgotten_facts(json!("acme/pkg"), root_s.clone(), None).unwrap();
        assert!(fgt.get("absent_tool:ruff").is_some());

        let undone = forget_facts(
            json!("acme/pkg"),
            root_s.clone(),
            json!(["absent_tool:ruff"]),
            None,
            true,
        )
        .unwrap();
        assert_eq!(undone[0]["$tuple"][1], json!(true));
        assert_eq!(
            forgotten_facts(json!("acme/pkg"), root_s, None).unwrap(),
            json!({})
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_proposer_prompt_generic_and_standard() {
        let p = build_proposer_prompt(
            json!("acme/tool"),
            json!([]),
            json!({"f1": "claim 1"}),
            json!([]),
            json!([]),
            None,
            false,
        )
        .unwrap();
        let s = p.as_str().unwrap();
        assert!(s.contains("Existing fact ids"));
        assert!(s.contains("\nf1\n"));
        assert!(!s.contains("claim 1"));

        let g = build_proposer_prompt(
            json!("acme/tool"),
            json!([]),
            json!({"f1": "claim 1"}),
            json!([]),
            json!([]),
            Some(json!(["ext fact"])),
            true,
        )
        .unwrap();
        let gs = g.as_str().unwrap();
        assert!(gs.contains("  - f1: claim 1"));
        assert!(gs.contains("  - ext fact"));
        assert!(gs.contains("whatever its language"));
        assert!(!gs.contains("repro_written"));
        assert_eq!(gs.matches(GENERIC_PREDICATES_STR).count(), 2);
    }

    #[test]
    fn test_classify_generic_vocab_and_wrappers() {
        let generic_vocab = json!({
            "$object": "Vocabulary",
            "attrs": {
                "name": "generic",
                "interpreters": {"$set": ["python", "python3", "py", "node", "ruby"]},
                "canonical_interpreter": "python",
                "runner_heads": {"$set": ["pytest", "jest", "rspec"]},
                "runner_scripts": {"$tuple": ["runtests.py", "manage.py"]},
                "runner_modules": {"$set": ["pytest", "unittest"]},
                "package_tools": {"$set": ["pip", "npm", "bundle", "cargo"]},
                "fetch_heads": {"$set": ["curl", "wget"]},
                "env_probe_heads": {"$set": ["which"]},
                "task_heads": {"$set": ["make", "npm", "cargo", "go", "gradlew"]},
                "build_heads": {"$set": ["tsc", "mypy", "ruff", "black", "make"]},
                "generic": true
            }
        });
        for (cmd, want) in [
            ("npm run build", "Obs(run_build,'npm run build',None)"),
            (
                "npm run test:unit",
                "Obs(run_tests,'npm run test:unit',None)",
            ),
            ("cargo build --release", "Obs(run_build,'cargo build',None)"),
            ("tsc -p .", "Obs(run_build,'tsc',None)"),
            ("go test ./...", "Obs(run_tests,'go test',None)"),
            ("./gradlew test", "Obs(run_tests,'gradlew test',None)"),
            ("python -m mypy .", "Obs(run_build,'python -m mypy',None)"),
            ("uvx ruff check .", "Obs(run_build,'uvx ruff',None)"),
            ("uv tool run ruff check .", "Obs(run_build,'uvx ruff',None)"),
            ("pipx run black .", "Obs(run_build,'pipx run black',None)"),
            (
                "coverage run -m pytest",
                "Obs(run_tests,'coverage run -m pytest',None)",
            ),
            (
                "py -3.12 -m pytest -q",
                "Obs(run_tests,'py -3.12 -m pytest',None)",
            ),
            ("sudo -u bob pytest -q", "Obs(run_tests,'pytest',None)"),
            (
                "cd tests && python runtests.py",
                "Obs(run_tests,'cd tests && python runtests.py',None)",
            ),
        ] {
            let res = classify_command(
                json!(cmd),
                Some(0),
                Some(generic_vocab.clone()),
                Some(String::new()),
                None,
                None,
            )
            .unwrap();
            assert_eq!(res[0]["text"], json!(want), "cmd={cmd}");
        }
    }

    #[test]
    fn test_repository_top_and_generic_digest_and_codex() {
        let dir = temp_dir("repo");
        let repo = dir.join("myrepo");
        let sub = repo.join("src");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&sub).unwrap();

        let top = repository_top(Value::String(sub.to_string_lossy().into_owned())).unwrap();
        assert_eq!(
            top,
            Value::String(py_os_path_normpath(&repo.to_string_lossy()))
        );
        assert_eq!(repository_top(json!("relative/path")).unwrap(), Value::Null);

        let codex = dir.join("codex.jsonl");
        let codex_lines = [
            json!({"type": "item.completed", "item": {
                "type": "file_change",
                "status": "completed",
                "changes": [{"path": "src/main.ts", "kind": "update"}]
            }})
            .to_string(),
            json!({"type": "item.completed", "item": {
                "type": "command_execution",
                "command": "/bin/zsh -lc 'npm run build'",
                "aggregated_output": "Exit code 2\nError: Cannot find module 'left-pad'",
                "exit_code": 2
            }})
            .to_string(),
        ];
        std::fs::write(&codex, codex_lines.join("\n")).unwrap();
        let tr_s = Value::String(codex.to_string_lossy().into_owned());

        let dg = build_generic_digest(
            json!("acme/web"),
            tr_s.clone(),
            json!("s1"),
            Some(json!(false)),
        )
        .unwrap();
        assert_eq!(dg["edited_files"], json!(["main.ts"]));
        assert_eq!(dg["missing_dependency"], json!(true));
        assert_eq!(dg["missing_command"], json!(false));
        assert_eq!(dg["failed_commands"].as_array().map(Vec::len), Some(1));

        let obs = observe_task(tr_s, None).unwrap();
        assert_eq!(obs["n_calls"], json!(2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_manual_state_forget_evidence_and_errors() {
        let dir = temp_dir("manual");
        let manual_dir = dir.join("manual_state");
        std::fs::create_dir_all(&manual_dir).unwrap();
        std::fs::write(
            manual_dir.join("acme__tool.json"),
            json!({
                "repo": "acme/tool",
                "now": 2,
                "opt_tokens": 100.0,
                "last_propose": 1,
                "extractors": {},
                "facts": {
                    "build-first": {
                        "spec": {
                            "id": "build-first",
                            "claim": "run make build first",
                            "injection": "run make build first",
                            "detector": {"scope": "make test", "confirm": "make build"}
                        },
                        "life": {"key": "build-first", "high": false, "drift": true, "state": "ACTIVE",
                                 "confirms": [], "contradicts": [], "fire_num": 4, "fire_den": 4,
                                 "promoted_at": 1, "retired_at": null}
                    }
                },
                "forgotten": {},
                "window": [
                    {"iid": "s0", "_cmd_blob": "make build\nmake test", "_out_blob": "ok", "features": {}},
                    {"iid": "s1", "_cmd_blob": "make build\nmake test", "_out_blob": "ok", "features": {}}
                ],
                "raw_cmds": []
            })
            .to_string(),
        )
        .unwrap();

        let root_s = Value::String(dir.to_string_lossy().into_owned());
        // Unknown id raises KeyError and leaves state intact
        let err = forget_facts(
            json!("acme/tool"),
            root_s.clone(),
            json!(["build-first", "no-such"]),
            None,
            false,
        )
        .unwrap_err();
        assert!(err.starts_with("KeyError:"));
        assert_eq!(
            forgotten_facts(json!("acme/tool"), root_s.clone(), None).unwrap(),
            json!({})
        );

        // Forgetting records evidence from window
        let res = forget_facts(
            json!("acme/tool"),
            root_s.clone(),
            json!(["build-first"]),
            None,
            false,
        )
        .unwrap();
        assert_eq!(
            res,
            json!([{"$tuple": ["build-first", true, "run make build first"]}])
        );
        let saved: Value = serde_json::from_str(
            &std::fs::read_to_string(manual_dir.join("acme__tool.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            saved["forgotten"]["build-first"]["evidence"],
            json!(["s0", "s1"])
        );

        // Idempotent second forget returns False
        let res2 = forget_facts(
            json!("acme/tool"),
            root_s.clone(),
            json!(["build-first"]),
            None,
            false,
        )
        .unwrap();
        assert_eq!(res2[0]["$tuple"][1], json!(false));

        // Hand-edited entry with no record returns "no record" on undo
        let mut edited = saved;
        edited["forgotten"]["build-first"]
            .as_object_mut()
            .unwrap()
            .remove("record");
        std::fs::write(manual_dir.join("acme__tool.json"), edited.to_string()).unwrap();
        let undo = forget_facts(
            json!("acme/tool"),
            root_s.clone(),
            json!(["build-first"]),
            None,
            true,
        )
        .unwrap();
        assert_eq!(undo[0]["$tuple"][1], json!("no record"));
        assert_eq!(
            forgotten_facts(json!("acme/tool"), root_s, None).unwrap(),
            json!({})
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_fold_high_stakes_and_drift() {
        let mut fact = json!({
            "$object": "EnvFact",
            "attrs": {
                "id": "empty_probe:vcs_refs",
                "family": "empty_probe",
                "params": {},
                "life": {
                    "$object": "Lifecycle",
                    "attrs": {
                        "key": "empty_probe:vcs_refs",
                        "high": true,
                        "drift": true,
                        "state": "CANDIDATE",
                        "confirms": [],
                        "contradicts": [],
                        "fire_num": 0,
                        "fire_den": 0,
                        "promoted_at": null,
                        "retired_at": null
                    }
                }
            }
        });
        // Same edited file does not count as drifted confirmation twice
        fold(
            &mut fact,
            json!(0),
            json!("confirm"),
            json!(true),
            json!(true),
            json!(["a.py"]),
        )
        .unwrap();
        fold(
            &mut fact,
            json!(1),
            json!("confirm"),
            json!(true),
            json!(true),
            json!(["a.py"]),
        )
        .unwrap();
        fold(
            &mut fact,
            json!(2),
            json!("confirm"),
            json!(true),
            json!(true),
            json!(["b.py"]),
        )
        .unwrap();
        assert_eq!(fact["attrs"]["life"]["attrs"]["state"], json!("CANDIDATE"));
        // High-stakes candidate retires immediately on contradiction
        fold(
            &mut fact,
            json!(3),
            json!("contradict"),
            json!(true),
            json!(true),
            json!(["c.py"]),
        )
        .unwrap();
        assert_eq!(fact["attrs"]["life"]["attrs"]["state"], json!("RETIRED"));
        assert_eq!(fact["attrs"]["life"]["attrs"]["retired_at"], json!(3));
    }
}
