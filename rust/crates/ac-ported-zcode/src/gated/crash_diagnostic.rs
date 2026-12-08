//! The Rust port of `packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts`.


use regex::{Captures, Regex};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const AGENT_CRASH_ERROR_DETAIL_MAX_LENGTH: usize = 4_000;
const WINDOWS_NATIVE_OUT_OF_MEMORY_EXIT_CODE: u32 = 0xe000_0008;

const JS_WS: &str = "\t\n\x0B\x0C\r \u{00A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";
const JS_DOT: &str = "[^\n\r\u{2028}\u{2029}]";

const NODE_ERRNO_CODES: &[&str] = &[
    "E2BIG",
    "EACCES",
    "EADDRGETNETWORKPARAMS",
    "EADDRINUSE",
    "EADDRNOTAVAIL",
    "EAFNOSUPPORT",
    "EAGAIN",
    "EAI_ADDRFAMILY",
    "EAI_AGAIN",
    "EAI_BADFLAGS",
    "EAI_BADHINTS",
    "EAI_CANCELED",
    "EAI_FAIL",
    "EAI_FAMILY",
    "EAI_MEMORY",
    "EAI_NODATA",
    "EAI_NONAME",
    "EAI_OVERFLOW",
    "EAI_PROTOCOL",
    "EAI_SERVICE",
    "EAI_SOCKTYPE",
    "EALREADY",
    "EBADF",
    "EBADFAMILY",
    "EBADFLAGS",
    "EBADHINTS",
    "EBADMSG",
    "EBADNAME",
    "EBADQUERY",
    "EBADRESP",
    "EBADSTR",
    "EBUSY",
    "ECANCELED",
    "ECANCELLED",
    "ECHARSET",
    "ECHILD",
    "ECONNABORTED",
    "ECONNREFUSED",
    "ECONNRESET",
    "EDEADLK",
    "EDESTADDRREQ",
    "EDESTRUCTION",
    "EDOM",
    "EDQUOT",
    "EEXIST",
    "EFAULT",
    "EFBIG",
    "EFILE",
    "EFORMERR",
    "EFTYPE",
    "EHOSTDOWN",
    "EHOSTUNREACH",
    "EIDRM",
    "EILSEQ",
    "EINPROGRESS",
    "EINTR",
    "EINVAL",
    "EIO",
    "EISCONN",
    "EISDIR",
    "ELOADIPHLPAPI",
    "ELOOP",
    "EMFILE",
    "EMLINK",
    "EMSGSIZE",
    "EMULTIHOP",
    "ENAMETOOLONG",
    "ENETDOWN",
    "ENETRESET",
    "ENETUNREACH",
    "ENFILE",
    "ENOBUFS",
    "ENODATA",
    "ENODEV",
    "ENOENT",
    "ENOEXEC",
    "ENOLCK",
    "ENOLINK",
    "ENOMEM",
    "ENOMSG",
    "ENONAME",
    "ENONET",
    "ENOPROTOOPT",
    "ENOSPC",
    "ENOSR",
    "ENOSTR",
    "ENOSYS",
    "ENOTCONN",
    "ENOTDIR",
    "ENOTEMPTY",
    "ENOTFOUND",
    "ENOTIMP",
    "ENOTINITIALIZED",
    "ENOTSOCK",
    "ENOTSUP",
    "ENOTTY",
    "ENXIO",
    "EOPNOTSUPP",
    "EOVERFLOW",
    "EPERM",
    "EPIPE",
    "EPROTO",
    "EPROTONOSUPPORT",
    "EPROTOTYPE",
    "ERANGE",
    "EREFUSED",
    "EREMOTEIO",
    "EROFS",
    "ESERVFAIL",
    "ESHUTDOWN",
    "ESOCKTNOSUPPORT",
    "ESPIPE",
    "ESRCH",
    "ESTALE",
    "ETIME",
    "ETIMEDOUT",
    "ETIMEOUT",
    "ETXTBSY",
    "EUNATCH",
    "EWOULDBLOCK",
    "EXDEV",
];

struct Patterns {
    sensitive_assignment: Regex,
    auth_scheme: Regex,
    cookie: Regex,
    api_key: Regex,
    uuid: Regex,
    stack_location: Regex,
    pid_assignment: Regex,
    posix_home: Regex,
    windows_home: Regex,
    windows_abs_path: Regex,
    posix_abs_path: Regex,
    known_path_placeholder: Regex,
    whitespace_run: Regex,
    oom_line: Regex,
    noise_patterns: Vec<Regex>,
    explicit_code: Regex,
    implicit_code: Regex,
    sqlite_value: Regex,
    experimental_warning: Regex,
    error_prefix: Regex,
    error_keyword: Regex,
    error_match: Regex,
    fatal_prefix: Regex,
}

static PATTERNS: OnceLock<Patterns> = OnceLock::new();

fn compile(pat: &str) -> Result<Regex, String> {
    Regex::new(pat).map_err(|e| format!("regex compile error: {e}"))
}

fn patterns() -> Result<&'static Patterns, String> {
    if let Some(p) = PATTERNS.get() {
        return Ok(p);
    }
    let path_excl = format!("{JS_WS}\"'`()\\[\\]{{}}<>");
    let abs_excl = format!("{path_excl}:");
    let built = Patterns {
        sensitive_assignment: compile(&format!(
            r#"(["']?(?i-u:api[-_]?key|authorization|cookie|credential|password|secret|token)["']?[{JS_WS}]*[:=][{JS_WS}]*)(?:"[^"]*"|'[^']*'|[^,{JS_WS};}}]+)"#
        ))?,
        auth_scheme: compile(&format!(
            r#"(?-u:\b)((?i-u:Bearer|Basic))[{JS_WS}]+[A-Za-z0-9._~+/=-]+"#
        ))?,
        cookie: compile(&format!(
            r#"(["']?(?i-u:(?:set-)?cookie)["']?[{JS_WS}]*[:=][{JS_WS}]*)(?:(")(?:\\{JS_DOT}|[^"\\])*"|(')(?:\\{JS_DOT}|[^'\\])*'|[^\r\n]*)"#
        ))?,
        api_key: compile(r#"(?-u:\b)((?i-u:sk-))[A-Za-z0-9_-]{16,}(?-u:\b)"#)?,
        uuid: compile(
            r#"(?-u:\b)[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-5][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}(?-u:\b)"#,
        )?,
        stack_location: compile(r#":[0-9]+:[0-9]+"#)?,
        pid_assignment: compile(&format!(
            r#"(?-u:\b)(?i-u:pid)[{JS_WS}]*[:=][{JS_WS}]*[0-9]+(?-u:\b)"#
        ))?,
        posix_home: compile(&format!(r#"/(?:Users|home)/[^/{path_excl}]+"#))?,
        windows_home: compile(&format!(
            r#"(?-u:\b)[A-Za-z]:[\\/]+(?i-u:Users)[\\/]+[^\\/{path_excl}]+"#
        ))?,
        windows_abs_path: compile(&format!(
            r#"(?-u:\b)[A-Za-z]:[\\/](?:[^\\/{abs_excl}]+[\\/])*[^\\/{abs_excl}]+"#
        ))?,
        posix_abs_path: compile(&format!(r#"/(?:[^/{abs_excl}]+/)*[^/{abs_excl}]+"#))?,
        known_path_placeholder: compile(&format!(r#"<(?:workspace|home)>[^{path_excl}]*"#))?,
        whitespace_run: compile(&format!(r#"[{JS_WS}]+"#))?,
        oom_line: compile(
            r#"(?-u:\b)(?i-u:JavaScript heap out of memory|Reached heap limit)(?-u:\b)"#,
        )?,
        noise_patterns: vec![
            compile(r#"(?i-u:\[Object\])"#)?,
            compile(r#"\A(?i-u:node:(?:events|internal))(?-u:\b)"#)?,
            compile(&format!(r#"\A(?i-u:at)[{JS_WS}]+"#))?,
            compile(&format!(
                r#"\A[0-9]+:[{JS_WS}]*(?i-u:0x)[0-9a-fA-F]+(?-u:\b)"#
            ))?,
            compile(r#"\A\[[0-9]+:(?i-u:0x)[0-9a-fA-F]+\]"#)?,
            compile(&format!(r#"\A<---{JS_DOT}*--->\z"#))?,
            compile(&format!(
                r#"\A-+[{JS_WS}]*(?i-u:Native stack trace|JS stacktrace)[{JS_WS}]*-+\z"#
            ))?,
            compile(&format!(
                r#"\A\((?i-u:node):[0-9]+\)[{JS_WS}]*(?i-u:ExperimentalWarning:)"#
            ))?,
            compile(&format!(
                r#"\A\((?i-u:Use `){JS_DOT}*(?i-u:--trace-warnings){JS_DOT}*\)\z"#
            ))?,
            compile(&format!(
                r#"\A(?:(?i-u:throw er;)|(?i-u:Emitted )['"](?i-u:error)['"](?i-u: event on ){JS_DOT}*(?i-u: instance at:))\z"#
            ))?,
            compile(&format!(r#"\A[}}\]][{JS_WS}]*,?\z"#))?,
            compile(r#"\A(?:\{|\[)\z"#)?,
            compile(&format!(
                r#"\A["']?[A-Za-z0-9_-]+["']?[{JS_WS}]*:[{JS_WS}]*(?:\{{|\[)\z"#
            ))?,
            compile(&format!(
                r#"\A["']?[A-Za-z0-9_$-]+["']?[{JS_WS}]*:[{JS_WS}]*(?:'[^']*'|"[^"]*"|-?[0-9][0-9.eE+-]*|(?i-u:true|false|null|undefined|\*{{3}}REDACTED\*{{3}})|<[A-Za-z0-9_-]+>|\[[A-Za-z0-9_ ]+\])[{JS_WS}]*,?\z"#
            ))?,
        ],
        explicit_code: compile(&format!(
            r#"(?-u:\b)(?i-u:code):[{JS_WS}]*["']?([A-Za-z][A-Za-z0-9_]+)(?-u:\b)"#
        ))?,
        implicit_code: compile(
            r#"(?-u:\b)(?:[A-Z]+_ERR_[A-Z0-9_]+|ERR_[A-Z0-9_]+|SQLITE_[A-Z0-9_]+|E[A-Z0-9_]{2,})(?-u:\b)"#,
        )?,
        sqlite_value: compile(&format!(
            r#"(?-u:\b)(?i-u:SQLiteError)(?-u:\b)|(?-u:\b)(?i-u:SQLite)[{JS_WS}]+(?i-u:migration|database|initialization|lock)(?-u:\b)|(?-u:\b)(?i-u:database (?:is locked|disk image is malformed))(?-u:\b)"#
        ))?,
        experimental_warning: compile(r#"(?i-u:ExperimentalWarning:)"#)?,
        error_prefix: compile(&format!(
            r#"\A(?:[A-Za-z_$][A-Za-z0-9_$]*Error|Error):[{JS_WS}]*"#
        ))?,
        error_keyword: compile(r#"(?-u:\b)(?i-u:Exception|fatal|panic|process exited)(?-u:\b)"#)?,
        error_match: compile(&format!(
            r#"\A([A-Za-z_$][A-Za-z0-9_$]*Error|Error):[{JS_WS}]*({JS_DOT}*)\z"#
        ))?,
        fatal_prefix: compile(&format!(r#"\A(?i-u:FATAL ERROR:)[{JS_WS}]*"#))?,
    };
    Ok(PATTERNS.get_or_init(|| built))
}

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn js_to_u32(x: f64) -> u32 {
    if !x.is_finite() || x == 0.0 {
        return 0;
    }
    x.trunc().rem_euclid(4_294_967_296.0) as u32
}

fn truncate_utf16(value: &str, max_units: usize) -> String {
    if value.len() <= max_units {
        return value.to_string();
    }
    let units = crate::gated::utf16::units(value);
    if units.len() > max_units {
        crate::gated::utf16::slice(&units, 0, max_units)
    } else {
        value.to_string()
    }
}

fn truncate_agent_crash_detail(value: &str) -> String {
    truncate_utf16(value, AGENT_CRASH_ERROR_DETAIL_MAX_LENGTH)
}

fn js_replace_first_str(haystack: &str, needle: &str, repl: &str) -> String {
    let Some(pos) = haystack.find(needle) else {
        return haystack.to_string();
    };
    let end = pos + needle.len();
    let mut out = String::with_capacity(haystack.len() + repl.len());
    out.push_str(&haystack[..pos]);
    if !repl.contains('$') {
        out.push_str(repl);
    } else {
        let mut chars = repl.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '$' {
                match chars.peek().copied() {
                    Some('$') => {
                        chars.next();
                        out.push('$');
                    }
                    Some('&') => {
                        chars.next();
                        out.push_str(needle);
                    }
                    Some('`') => {
                        chars.next();
                        out.push_str(&haystack[..pos]);
                    }
                    Some('\'') => {
                        chars.next();
                        out.push_str(&haystack[end..]);
                    }
                    _ => out.push('$'),
                }
            } else {
                out.push(c);
            }
        }
    }
    out.push_str(&haystack[end..]);
    out
}

fn redact_remaining_absolute_paths(value: &str, p: &Patterns) -> String {
    let mut protected_paths: Vec<String> = Vec::new();
    let protected_value = p
        .known_path_placeholder
        .replace_all(value, |caps: &Captures| {
            let idx = protected_paths.len();
            protected_paths.push(caps.get(0).map_or("", |m| m.as_str()).to_string());
            format!("ZCODE_REDACTED_PATH_{idx}_TOKEN")
        });
    let redacted = p.windows_abs_path.replace_all(&protected_value, "<path>");
    let redacted = p.posix_abs_path.replace_all(&redacted, "<path>");
    let mut result = redacted.into_owned();
    for (idx, protected_path) in protected_paths.iter().enumerate() {
        let token = format!("ZCODE_REDACTED_PATH_{idx}_TOKEN");
        result = js_replace_first_str(&result, &token, protected_path);
    }
    result
}

fn redact_secrets_with(value: &str, p: &Patterns) -> String {
    let s1 = p.auth_scheme.replace_all(value, "$1 <redacted>");
    let s2 = p.cookie.replace_all(&s1, |caps: &Captures| {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        if let Some(quote) = caps.get(2).or_else(|| caps.get(3)) {
            let q = quote.as_str();
            format!("{prefix}{q}<redacted>{q}")
        } else {
            format!("{prefix}<redacted>")
        }
    });
    let s3 = p.sensitive_assignment.replace_all(&s2, |caps: &Captures| {
        let whole = caps.get(0).map_or("", |m| m.as_str());
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let quote = whole
            .get(prefix.len()..)
            .and_then(|rest| rest.chars().next());
        if quote == Some('"') || quote == Some('\'') {
            let q = quote.unwrap_or('"');
            format!("{prefix}{q}<redacted>{q}")
        } else {
            format!("{prefix}<redacted>")
        }
    });
    p.api_key.replace_all(&s3, "$1<redacted>").into_owned()
}

fn sanitize_detail_with(value: &str, workspace_path: &str, p: &Patterns) -> String {
    let without_workspace = if workspace_path.is_empty() {
        value.to_string()
    } else {
        value.replace(workspace_path, "<workspace>")
    };
    let s1 = p.windows_home.replace_all(&without_workspace, "<home>");
    let s2 = p.posix_home.replace_all(&s1, "<home>");
    let s3 = redact_remaining_absolute_paths(&s2, p);
    let s4 = redact_secrets_with(&s3, p);
    truncate_agent_crash_detail(&s4)
}

fn normalize_fingerprint_source(value: &str, p: &Patterns) -> String {
    let s0 = value.replace('\\', "/");
    let s1 = p.uuid.replace_all(&s0, "<uuid>");
    let s2 = p.stack_location.replace_all(&s1, ":<line>:<column>");
    let s3 = p.pid_assignment.replace_all(&s2, "pid=<pid>");
    let s4 = p.windows_abs_path.replace_all(&s3, "<path>");
    let s5 = p.posix_abs_path.replace_all(&s4, "<path>");
    let s6 = p.whitespace_run.replace_all(&s5, " ");
    truncate_utf16(js_trim(&s6), 1_000)
}

fn normalize_summary(value: &str) -> String {
    let replaced = value.replace('\\', "/");
    truncate_agent_crash_detail(js_trim(&replaced))
}

fn is_diagnostic_noise(line: &str, p: &Patterns) -> bool {
    p.noise_patterns.iter().any(|re| re.is_match(line))
}

fn is_errno_code(code: &str) -> bool {
    NODE_ERRNO_CODES.binary_search(&code).is_ok()
}

fn is_known_implicit_error_code(code: &str) -> bool {
    is_errno_code(code) || code.contains("ERR_") || code.starts_with("SQLITE_")
}

fn extract_error_code(value: &str, p: &Patterns) -> String {
    if let Some(caps) = p.explicit_code.captures(value)
        && let Some(m) = caps.get(1)
    {
        let upper = m.as_str().to_ascii_uppercase();
        if !matches!(
            upper.as_str(),
            "ERROR" | "UNDEFINED" | "NULL" | "TRUE" | "FALSE"
        ) {
            return upper;
        }
    }
    for m in p.implicit_code.find_iter(value) {
        let code = m.as_str();
        if is_known_implicit_error_code(code) {
            return code.to_string();
        }
    }
    String::new()
}

fn is_sqlite_diagnostic(value: &str, error_code: &str, p: &Patterns) -> bool {
    error_code
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("SQLITE_"))
        || p.sqlite_value.is_match(value)
}

fn classify_diagnostic(
    value: &str,
    error_code: &str,
    has_useful_summary: bool,
    p: &Patterns,
) -> &'static str {
    if p.oom_line.is_match(value) {
        return "oom";
    }
    if is_sqlite_diagnostic(value, error_code, p) {
        return "sqlite";
    }
    if is_errno_code(error_code) {
        return "errno";
    }
    if has_useful_summary {
        "generic"
    } else {
        "none"
    }
}

fn create_fingerprint_with(parts: &[&str], p: &Patterns) -> String {
    let joined = parts
        .iter()
        .map(|part| normalize_fingerprint_source(part, p))
        .collect::<Vec<_>>()
        .join("|");
    let digest = Sha256::digest(joined.as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn format_exit_code(exit_code: f64) -> String {
    format!("0x{:08X}", js_to_u32(exit_code))
}

fn split_crlf(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            out.push(&s[start..end]);
            start = i + 1;
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

fn js_value_to_string(v: &Value) -> String {
    if crate::gated::js::is_undefined(v) {
        return "undefined".to_string();
    }
    if let Some(n) = crate::gated::js::as_number(v) {
        return crate::gated::js::number_to_string(n);
    }
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Number(_) => String::new(),
        Value::Array(arr) => arr
            .iter()
            .map(|item| {
                if item.is_null() || crate::gated::js::is_undefined(item) {
                    String::new()
                } else {
                    js_value_to_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn is_nullish(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(val) => crate::gated::js::is_undefined(val),
    }
}

fn build_diagnostic_value(
    error_name: String,
    error_code: String,
    error_message: String,
    error_stack: String,
    diagnostic_class: &str,
    error_fingerprint: String,
) -> Value {
    let mut map = Map::new();
    map.insert("errorName".to_string(), Value::String(error_name));
    map.insert("errorCode".to_string(), Value::String(error_code));
    map.insert("errorMessage".to_string(), Value::String(error_message));
    map.insert("errorStack".to_string(), Value::String(error_stack));
    map.insert(
        "diagnosticClass".to_string(),
        Value::String(diagnostic_class.to_string()),
    );
    map.insert(
        "errorFingerprint".to_string(),
        Value::String(error_fingerprint),
    );
    Value::Object(map)
}

/// Port of `classifyAgentProcessExitCause` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:24`).
pub fn classify_agent_process_exit_cause(exit_code: Option<f64>) -> Result<Option<String>, String> {
    let Some(code) = exit_code else {
        return Ok(None);
    };
    if !code.is_finite() {
        return Ok(None);
    }
    if js_to_u32(code) == WINDOWS_NATIVE_OUT_OF_MEMORY_EXIT_CODE {
        Ok(Some("native_out_of_memory".to_string()))
    } else {
        Ok(None)
    }
}

/// Port of `redactAgentDiagnosticSecrets` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:246`).
pub fn redact_agent_diagnostic_secrets(value: String) -> Result<String, String> {
    let p = patterns()?;
    Ok(redact_secrets_with(&value, p))
}

/// Port of `sanitizeAgentCrashDetail` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:267`).
pub fn sanitize_agent_crash_detail(
    value: String,
    workspace_path: String,
) -> Result<String, String> {
    let p = patterns()?;
    Ok(sanitize_detail_with(&value, &workspace_path, p))
}

/// Port of `createAgentCrashFingerprint` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:370`).
pub fn create_agent_crash_fingerprint(parts: Vec<String>) -> Result<String, String> {
    let p = patterns()?;
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    Ok(create_fingerprint_with(&refs, p))
}

fn is_js_truthy(v: &Value) -> bool {
    if crate::gated::js::is_undefined(v) {
        return false;
    }
    if let Some(n) = crate::gated::js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Number(_) => false,
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn require_string_prop(v: Option<&Value>, name: &str) -> Result<String, String> {
    match v {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) if !other.is_null() && !crate::gated::js::is_undefined(other) => {
            Err(format!("TypeError: {name}.replace is not a function"))
        }
        _ => Err("TypeError: Cannot read properties of undefined (reading 'replace')".to_string()),
    }
}

/// Port of `parseAgentProcessExitDiagnostic` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:381`).
pub fn parse_agent_process_exit_diagnostic(event: Value) -> Result<Value, String> {
    let p = patterns()?;
    if event.is_null() || crate::gated::js::is_undefined(&event) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let obj = event.as_object();
    let get = |k: &str| obj.and_then(|m| m.get(k));

    let stderr_joined = match get("stderrTail") {
        None | Some(Value::Null) => String::new(),
        Some(v) if crate::gated::js::is_undefined(v) => String::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                if item.is_null() || crate::gated::js::is_undefined(item) {
                    String::new()
                } else {
                    js_value_to_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(_) => return Err("TypeError: event.stderrTail.join is not a function".to_string()),
    };
    let workspace_path = get("workspacePath")
        .filter(|v| is_js_truthy(v))
        .map(js_value_to_string)
        .unwrap_or_default();
    let error_stack = sanitize_detail_with(&stderr_joined, &workspace_path, p);

    let exit_code_val = get("exitCode");
    let exit_code_num = exit_code_val.and_then(crate::gated::js::as_number);
    if classify_agent_process_exit_cause(exit_code_num)?.as_deref() == Some("native_out_of_memory")
    {
        let code = exit_code_num.unwrap_or(0.0);
        let error_message = format!(
            "Native memory allocation failed (exit code {})",
            format_exit_code(code)
        );
        let fp = create_fingerprint_with(
            &["AgentOutOfMemory", "ERR_OUT_OF_MEMORY", &error_message, ""],
            p,
        );
        return Ok(build_diagnostic_value(
            "AgentOutOfMemory".to_string(),
            "ERR_OUT_OF_MEMORY".to_string(),
            error_message,
            error_stack,
            "oom",
            fp,
        ));
    }

    let lines: Vec<&str> = split_crlf(&error_stack)
        .into_iter()
        .map(js_trim)
        .filter(|line| !line.is_empty())
        .collect();
    let useful_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| !is_diagnostic_noise(line, p))
        .collect();
    let oom_line = useful_lines
        .iter()
        .copied()
        .find(|line| p.oom_line.is_match(line));
    let stack_error_code = extract_error_code(&error_stack, p);
    let sqlite_line = useful_lines.iter().copied().find(|line| {
        !p.experimental_warning.is_match(line) && is_sqlite_diagnostic(line, &stack_error_code, p)
    });
    let errno_line = useful_lines
        .iter()
        .copied()
        .find(|line| is_errno_code(&extract_error_code(line, p)));
    let error_line = oom_line
        .or(sqlite_line)
        .or(errno_line)
        .or_else(|| {
            useful_lines
                .iter()
                .copied()
                .find(|line| p.error_prefix.is_match(line))
        })
        .or_else(|| {
            useful_lines
                .iter()
                .copied()
                .find(|line| p.error_keyword.is_match(line))
        })
        .or_else(|| useful_lines.first().copied());

    let error_match = error_line.and_then(|line| p.error_match.captures(line));
    let error_name = if oom_line.is_some() {
        "AgentOutOfMemory".to_string()
    } else if let Some(m) = error_match.as_ref().and_then(|c| c.get(1)) {
        m.as_str().to_string()
    } else {
        "AgentProcessExit".to_string()
    };

    let code_str = if is_nullish(exit_code_val) {
        "null".to_string()
    } else {
        exit_code_val
            .map(js_value_to_string)
            .unwrap_or_else(|| "null".to_string())
    };
    let signal_val = get("signal");
    let signal_str = if is_nullish(signal_val) {
        "null".to_string()
    } else {
        signal_val
            .map(js_value_to_string)
            .unwrap_or_else(|| "null".to_string())
    };
    let fallback_message =
        format!("Agent process exited unexpectedly (code={code_str}, signal={signal_str})");

    let primary_msg = if let Some(oom) = oom_line {
        Some(p.fatal_prefix.replace(oom, "").into_owned())
    } else {
        error_match
            .as_ref()
            .and_then(|c| c.get(2))
            .map(|m| js_trim(m.as_str()).to_string())
    };
    let chosen_msg = primary_msg
        .filter(|s| !s.is_empty())
        .or_else(|| error_line.filter(|s| !s.is_empty()).map(str::to_string))
        .unwrap_or(fallback_message);
    let error_message = normalize_summary(&chosen_msg);

    let combined = format!("{error_message}\n{error_stack}");
    let error_code = if oom_line.is_some() {
        "ERR_OUT_OF_MEMORY".to_string()
    } else {
        extract_error_code(&combined, p)
    };
    let diagnostic_class = classify_diagnostic(&combined, &error_code, error_line.is_some(), p);
    let first_at_line = lines
        .iter()
        .copied()
        .find(|line| line.starts_with("at "))
        .unwrap_or("");
    let fp = create_fingerprint_with(
        &[&error_name, &error_code, &error_message, first_at_line],
        p,
    );
    Ok(build_diagnostic_value(
        error_name,
        error_code,
        error_message,
        error_stack,
        diagnostic_class,
        fp,
    ))
}

/// Port of `parseAgentProcessSpawnDiagnostic` (`packages/shared/src/agent-crash-diagnostic/agentCrashDiagnostic.ts:457`).
pub fn parse_agent_process_spawn_diagnostic(event: Value) -> Result<Value, String> {
    let p = patterns()?;
    if event.is_null() || crate::gated::js::is_undefined(&event) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let obj = event.as_object();
    let get = |k: &str| obj.and_then(|m| m.get(k));

    let error_name = match get("errorName") {
        Some(v) if is_js_truthy(v) => match v {
            Value::String(s) => s.clone(),
            _ => return Err("TypeError: errorName.replace is not a function".to_string()),
        },
        _ => "Error".to_string(),
    };
    let error_code = match get("errorCode") {
        None | Some(Value::Null) => String::new(),
        Some(v) if crate::gated::js::is_undefined(v) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err("TypeError: errorCode.replace is not a function".to_string()),
    };
    let raw_message = require_string_prop(get("errorMessage"), "errorMessage")?;
    let raw_stack = match get("errorStack") {
        None | Some(Value::Null) => String::new(),
        Some(v) if crate::gated::js::is_undefined(v) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err("TypeError: errorStack.replace is not a function".to_string()),
    };
    let workspace_path = get("workspacePath")
        .filter(|v| is_js_truthy(v))
        .map(js_value_to_string)
        .unwrap_or_default();

    let error_message = sanitize_detail_with(&raw_message, &workspace_path, p);
    let error_stack = sanitize_detail_with(&raw_stack, &workspace_path, p);
    let combined = format!("{error_message}\n{error_stack}");
    let diagnostic_class =
        classify_diagnostic(&combined, &error_code, !error_message.is_empty(), p);
    let first_at_line = split_crlf(&error_stack)
        .into_iter()
        .find(|line| js_trim(line).starts_with("at "))
        .unwrap_or("");
    let fp = create_fingerprint_with(
        &[&error_name, &error_code, &error_message, first_at_line],
        p,
    );
    Ok(build_diagnostic_value(
        error_name,
        error_code,
        error_message,
        error_stack,
        diagnostic_class,
        fp,
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn errno_table_is_sorted() {
        assert!(NODE_ERRNO_CODES.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn classifies_native_oom_exit_codes() {
        assert_eq!(
            classify_agent_process_exit_cause(Some(0xe000_0008u32 as f64))
                .ok()
                .flatten()
                .as_deref(),
            Some("native_out_of_memory")
        );
        assert_eq!(
            classify_agent_process_exit_cause(Some(-536_870_904.0))
                .ok()
                .flatten()
                .as_deref(),
            Some("native_out_of_memory")
        );
        assert_eq!(
            classify_agent_process_exit_cause(Some(1.0)).ok().flatten(),
            None
        );
        assert_eq!(classify_agent_process_exit_cause(None).ok().flatten(), None);
        assert_eq!(
            classify_agent_process_exit_cause(Some(f64::NAN))
                .ok()
                .flatten(),
            None
        );
    }

    #[test]
    fn redacts_secrets_in_order() {
        let input = "Authorization: Bearer tok123; set-cookie: \"sid=abc\"; api_key=\"xyz\"; sk-1234567890abcdef";
        let out = redact_agent_diagnostic_secrets(input.to_string()).unwrap_or_default();
        assert_eq!(
            out,
            "Authorization: <redacted> <redacted>; set-cookie: \"<redacted>\"; api_key=\"<redacted>\"; sk-<redacted>"
        );
    }

    #[test]
    fn sanitizes_paths_and_truncates_utf16() {
        let out = sanitize_agent_crash_detail(
            "fail at /Users/alice/proj/file.ts and /opt/app/bin".to_string(),
            "/Users/alice/proj".to_string(),
        )
        .unwrap_or_default();
        assert_eq!(out, "fail at <workspace>/file.ts and <path>");

        let long = "😀".repeat(2500);
        let trunc = sanitize_agent_crash_detail(long, String::new()).unwrap_or_default();
        assert_eq!(crate::gated::utf16::units(&trunc).len(), 4_000);
    }

    #[test]
    fn parses_exit_and_spawn_diagnostics() {
        let oom = parse_agent_process_exit_diagnostic(json!({
            "exitCode": 3758096392u64,
            "signal": null,
            "stderrTail": ["old noise"],
            "workspacePath": "/work"
        }))
        .unwrap_or(Value::Null);
        assert_eq!(oom["errorName"], "AgentOutOfMemory");
        assert_eq!(oom["errorCode"], "ERR_OUT_OF_MEMORY");
        assert_eq!(oom["diagnosticClass"], "oom");

        let spawn = parse_agent_process_spawn_diagnostic(json!({
            "errorName": "",
            "errorCode": "ENOENT",
            "errorMessage": "spawn /usr/bin/node ENOENT",
            "errorStack": "Error: spawn ENOENT\n    at ChildProcess.spawn (/app/index.js:12:34)",
            "workspacePath": "/app"
        }))
        .unwrap_or(Value::Null);
        assert_eq!(spawn["errorName"], "Error");
        assert_eq!(spawn["diagnosticClass"], "errno");
        assert_eq!(spawn["errorFingerprint"].as_str().map(str::len), Some(16));
    }
}
