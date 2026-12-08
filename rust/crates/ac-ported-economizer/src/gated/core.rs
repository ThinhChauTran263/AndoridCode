//! The Rust port of `tokeneconomizer/` (`config.py`, `ledger.py`, `names.py`, `pricing.py`).


use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::pynum::Num;

const OVERHEAD_KEYS: [&str; 6] = [
    "optimizer_tokens",
    "untool_classify_tokens",
    "untool_judge_tokens",
    "codex_untool_adapt_tokens",
    "spiral_judge_tokens",
    "spiral_nudge_writer_tokens",
];

#[derive(Clone, Copy, Debug)]
struct ModelWeights {
    input: f64,
    cache_read: f64,
    cache_write: f64,
    output: f64,
    cache_write_1h: Option<f64>,
}

const WEIGHTS_CLAUDE: ModelWeights = ModelWeights {
    input: 1.0,
    cache_read: 0.10,
    cache_write: 1.25,
    output: 5.0,
    cache_write_1h: Some(2.0),
};

fn lookup_model_weights(key: &str) -> Option<ModelWeights> {
    let claude = |cr: f64| ModelWeights {
        input: 1.0,
        cache_read: cr,
        cache_write: 1.25,
        output: 5.0,
        cache_write_1h: Some(2.0),
    };
    let std = |cr: f64, cw: f64, out: f64| ModelWeights {
        input: 1.0,
        cache_read: cr,
        cache_write: cw,
        output: out,
        cache_write_1h: None,
    };
    match key {
        "claude-haiku-4-5" | "claude-opus-4-6" | "claude-opus-4-7" | "claude-opus-4-8"
        | "claude-opus-5" | "claude-sonnet-4-5" | "claude-sonnet-4-6" | "claude-sonnet-5" => {
            Some(claude(0.10))
        }
        "gemini-2.5-pro" => Some(std(0.096, 0.0, 8.0)),
        "gemini-3-flash-preview"
        | "gemini-3.1-pro-preview"
        | "gemini-3.5-flash"
        | "gemini-3.1-flash-lite" => Some(std(0.10, 0.0, 6.0)),
        "gemini-3.6-flash" | "gemini-3.8-flash" => Some(std(0.10, 0.0, 5.0)),
        "gemini-3.5-flash-lite" => Some(std(0.10, 0.0, 8.333)),
        "gemini-4-argon" | "gemini-4-carbon" | "gemini-4-hydrogen" => Some(std(0.05, 0.0, 5.0)),
        "gpt-5-mini" => Some(std(0.08, 0.0, 8.0)),
        "gpt-5.3-codex" => Some(std(0.0971, 0.0, 8.0)),
        "gpt-5.4" | "gpt-5.5" => Some(std(0.10, 0.0, 6.0)),
        "gpt-5.4-mini" | "mai-code-1-flash-picker" => Some(std(0.0933, 0.0, 6.0)),
        "gpt-5.6-luna" | "gpt-5.6-sol" => Some(std(0.10, 1.25, 6.0)),
        "gpt-5.6-terra" => Some(std(0.10, 1.248, 6.0)),
        "gpt-5" | "gpt-5.1" | "gpt-5-codex" | "gpt-5.1-codex" | "gpt-5.1-codex-max"
        | "gpt-5.2-codex" => Some(std(0.10, 1.0, 8.0)),
        "codex-mini-latest" => Some(std(0.25, 1.0, 4.0)),
        "gpt-6-astra" | "gpt-6-luna" | "gpt-6-sol" => Some(std(0.10, 1.25, 5.0)),
        "gpt-6.1-sol" | "gpt-6.1-terra" | "gpt-6.2-astra" | "gpt-6.2-sol" => {
            Some(std(0.05, 1.25, 5.0))
        }
        _ => None,
    }
}

fn weights_to_value(w: ModelWeights, claude_order: bool) -> Value {
    let mut map = Map::new();
    map.insert("input".into(), json!(w.input));
    map.insert("cache_read".into(), json!(w.cache_read));
    map.insert("cache_write".into(), json!(w.cache_write));
    if claude_order {
        if let Some(cw1h) = w.cache_write_1h {
            map.insert("cache_write_1h".into(), json!(cw1h));
        }
        map.insert("output".into(), json!(w.output));
    } else {
        map.insert("output".into(), json!(w.output));
        if let Some(cw1h) = w.cache_write_1h {
            map.insert("cache_write_1h".into(), json!(cw1h));
        }
    }
    Value::Object(map)
}

fn is_marker_object(map: &Map<String, Value>) -> bool {
    if map.len() != 1 {
        return false;
    }
    matches!(
        map.keys().next().map(String::as_str),
        Some(
            "$num"
                | "$int"
                | "$utf16"
                | "$tuple"
                | "$set"
                | "$frozenset"
                | "$bytes"
                | "$bytearray"
                | "$dict"
                | "$cycle"
                | "$object"
                | "$undefined"
        )
    )
}

fn as_py_dict(v: &Value) -> Option<&Map<String, Value>> {
    match v {
        Value::Object(map) if !is_marker_object(map) => Some(map),
        _ => None,
    }
}

fn is_py_dict_any(v: &Value) -> bool {
    match v {
        Value::Object(map) => {
            !is_marker_object(map) || (map.len() == 1 && map.contains_key("$dict"))
        }
        _ => false,
    }
}

fn py_dict_get<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    if let Some(map) = as_py_dict(v) {
        return Ok(map.get(key));
    }
    if let Value::Object(map) = v
        && map.len() == 1
        && let Some(Value::Array(pairs)) = map.get("$dict")
    {
        for pair in pairs {
            if let Value::Array(kv) = pair
                && kv.len() == 2
                && kv[0].as_str() == Some(key)
            {
                return Ok(Some(&kv[1]));
            }
        }
        return Ok(None);
    }
    Err("AttributeError: object has no attribute 'get'".into())
}

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i != 0
            } else if let Some(u) = n.as_u64() {
                u != 0
            } else {
                n.as_f64().is_some_and(|f| f != 0.0)
            }
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(Value::String(s)) = map.get("$num") {
                    return s != "-0";
                }
                if let Some(Value::String(s)) = map.get("$int") {
                    return s != "0";
                }
                if let Some(Value::Array(a)) = map
                    .get("$utf16")
                    .or_else(|| map.get("$tuple"))
                    .or_else(|| map.get("$set"))
                    .or_else(|| map.get("$frozenset"))
                    .or_else(|| map.get("$bytes"))
                    .or_else(|| map.get("$dict"))
                {
                    return !a.is_empty();
                }
            }
            !map.is_empty()
        }
    }
}

fn py_as_num(v: &Value) -> Option<Num> {
    match v {
        Value::Bool(b) => Some(Num::Int(i64::from(*b))),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(Num::Int(i))
            } else if let Some(u) = n.as_u64() {
                i64::try_from(u)
                    .map(Num::Int)
                    .or(Ok::<Num, ()>(Num::Float(u as f64)))
                    .ok()
            } else {
                n.as_f64().map(Num::Float)
            }
        }
        Value::Object(map) if map.len() == 1 => {
            if let Some(Value::String(s)) = map.get("$num") {
                match s.as_str() {
                    "NaN" => Some(Num::Float(f64::NAN)),
                    "Infinity" => Some(Num::Float(f64::INFINITY)),
                    "-Infinity" => Some(Num::Float(f64::NEG_INFINITY)),
                    "-0" => Some(Num::Float(-0.0)),
                    _ => None,
                }
            } else if let Some(Value::String(digits)) = map.get("$int") {
                digits
                    .parse::<i64>()
                    .map(Num::Int)
                    .or_else(|_| digits.parse::<f64>().map(Num::Float))
                    .ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn num_to_value(n: Num) -> Value {
    match n {
        Num::Int(i) => json!(i),
        Num::Float(x) => float_to_value(x),
    }
}

fn float_to_value(x: f64) -> Value {
    if x.is_nan() {
        json!({"$num": "NaN"})
    } else if x.is_infinite() {
        json!({"$num": if x > 0.0 { "Infinity" } else { "-Infinity" }})
    } else if x == 0.0 && x.is_sign_negative() {
        json!({"$num": "-0"})
    } else {
        json!(x)
    }
}

fn py_len(v: &Value) -> Result<usize, String> {
    match v {
        Value::String(s) => Ok(s.chars().count()),
        Value::Array(a) => Ok(a.len()),
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(Value::Array(a)) = map
                    .get("$utf16")
                    .or_else(|| map.get("$tuple"))
                    .or_else(|| map.get("$set"))
                    .or_else(|| map.get("$frozenset"))
                    .or_else(|| map.get("$bytes"))
                    .or_else(|| map.get("$bytearray"))
                    .or_else(|| map.get("$dict"))
                {
                    return Ok(a.len());
                }
                if map.contains_key("$num") || map.contains_key("$int") {
                    return Err("TypeError: object has no len()".into());
                }
            }
            Ok(map.len())
        }
        _ => Err("TypeError: object has no len()".into()),
    }
}

fn py_str_arg(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Object(map) if map.len() == 1 && map.contains_key("$utf16") => {
            Err("TypeError: lone surrogate in string".into())
        }
        _ => Err("TypeError: expected string or bytes-like object".into()),
    }
}

fn unsafe_repo_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(r#"[<>:"/\\|?*]+"#).unwrap_or_else(|_| unreachable!())
    })
}

fn claude_cache_read_re_55() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(r"claude-(?:opus|sonnet)-5-5\b").unwrap_or_else(|_| unreachable!())
    })
}

fn claude_cache_read_re_fable() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(r"claude-(?:fable|mythos)-5-[12]\b").unwrap_or_else(|_| unreachable!())
    })
}

fn claude_weights(key: &str) -> ModelWeights {
    let name = key.replace('.', "-");
    if claude_cache_read_re_55().is_match(&name) {
        return ModelWeights {
            cache_read: 0.05,
            ..WEIGHTS_CLAUDE
        };
    }
    if claude_cache_read_re_fable().is_match(&name) {
        return ModelWeights {
            cache_read: 0.025,
            ..WEIGHTS_CLAUDE
        };
    }
    WEIGHTS_CLAUDE
}

/// Port of `needs_optimizer` (`tokeneconomizer/config.py:103`).
pub fn needs_optimizer(config: serde_json::Value) -> Result<serde_json::Value, String> {
    // Plain JSON dicts/primitives lack Python attribute `.injection`; dataclass instances
    // serialized through `pyconv` arrive as `{"$object": ...}` or fail with AttributeError.
    let obj = match &config {
        Value::Object(map) if map.len() == 1 && map.contains_key("$object") => {
            map.get("$object").and_then(Value::as_object)
        }
        _ => None,
    };
    let Some(fields) = obj else {
        return Err("AttributeError: object has no attribute 'injection'".into());
    };
    let inj = fields
        .get("injection")
        .and_then(Value::as_object)
        .ok_or_else(|| "AttributeError: object has no attribute 'injection'".to_string())?;
    let inj_enabled = inj.get("enabled").is_some_and(py_truthy);
    let inj_profile = inj.get("profile").and_then(Value::as_str).unwrap_or("");
    let inj_paid = inj_enabled && inj_profile.contains("distiller");
    if inj_paid {
        return Ok(Value::Bool(true));
    }
    let tooling = fields
        .get("tooling")
        .and_then(Value::as_object)
        .ok_or_else(|| "AttributeError: object has no attribute 'tooling'".to_string())?;
    if tooling.get("judge").is_some_and(py_truthy) {
        return Ok(Value::Bool(true));
    }
    let spiral = fields
        .get("spiral")
        .and_then(Value::as_object)
        .ok_or_else(|| "AttributeError: object has no attribute 'spiral'".to_string())?;
    let guard = spiral.get("guard").is_some_and(py_truthy);
    let judge = spiral.get("judge").is_some_and(py_truthy);
    let nudge_llm = spiral.get("nudge_llm").is_some_and(py_truthy);
    Ok(Value::Bool(guard && (judge || nudge_llm)))
}

/// Port of `overhead` (`tokeneconomizer/ledger.py:33`).
pub fn overhead(row: serde_json::Value) -> Result<serde_json::Value, String> {
    let mut total = Num::Int(0);
    for k in OVERHEAD_KEYS {
        let val = py_dict_get(&row, k)?;
        if let Some(v) = val
            && let Some(n) = py_as_num(v)
        {
            total = total + n;
        }
    }
    Ok(num_to_value(total))
}

/// Port of `effective_exec` (`tokeneconomizer/ledger.py:38`).
pub fn effective_exec(row: serde_json::Value) -> Result<serde_json::Value, String> {
    effective_tokens(row, None)
}

/// Port of `repo_filename` (`tokeneconomizer/names.py:7`).
pub fn repo_filename(repo: serde_json::Value) -> Result<serde_json::Value, String> {
    if let Value::Object(map) = &repo
        && map.len() == 1
        && let Some(Value::Array(units)) = map.get("$utf16")
    {
        // Preserve lone surrogates through `$utf16` replacement:
        let mut out_units: Vec<u16> = Vec::with_capacity(units.len());
        let mut in_unsafe = false;
        for u in units {
            let code = u
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(|| "TypeError: invalid utf16 unit".to_string())?;
            let is_unsafe = matches!(
                code,
                0x003C | 0x003E | 0x003A | 0x0022 | 0x002F | 0x005C | 0x007C | 0x003F | 0x002A
            );
            if is_unsafe {
                if !in_unsafe {
                    out_units.push(b'_' as u16);
                    out_units.push(b'_' as u16);
                    in_unsafe = true;
                }
            } else {
                in_unsafe = false;
                out_units.push(code);
            }
        }
        while matches!(out_units.last(), Some(0x002E | 0x0020)) {
            out_units.pop();
        }
        if out_units.is_empty() {
            return Ok(Value::String("repo".into()));
        }
        if let Ok(s) = String::from_utf16(&out_units) {
            return Ok(Value::String(s));
        }
        return Ok(json!({"$utf16": out_units}));
    }
    let s = py_str_arg(&repo)?;
    let replaced = unsafe_repo_re().replace_all(&s, "__");
    let trimmed = replaced.trim_end_matches(['.', ' ']);
    Ok(Value::String(if trimmed.is_empty() {
        "repo".to_string()
    } else {
        trimmed.to_string()
    }))
}

/// Port of `resolve_model` (`tokeneconomizer/pricing.py:176`).
pub fn resolve_model(rec: serde_json::Value) -> Result<serde_json::Value, String> {
    if !is_py_dict_any(&rec) {
        return Ok(Value::Null);
    }
    if let Some(m) = py_dict_get(&rec, "model")?
        && py_truthy(m)
    {
        if let Value::String(s) = m {
            if let Some((_, tail)) = s.rsplit_once('/') {
                let head = tail.split_once(':').map_or(tail, |(h, _)| h);
                return Ok(Value::String(head.to_string()));
            }
            return Ok(Value::String(s.clone()));
        }
        if let Value::Object(map) = m
            && map.len() == 1
            && let Some(Value::Array(units)) = map.get("$utf16")
        {
            let raw: Vec<u16> = units
                .iter()
                .filter_map(|u| u.as_u64().and_then(|v| u16::try_from(v).ok()))
                .collect();
            if let Some(slash_pos) = raw.iter().rposition(|&c| c == b'/' as u16) {
                let tail = &raw[slash_pos + 1..];
                let end = tail
                    .iter()
                    .position(|&c| c == b':' as u16)
                    .unwrap_or(tail.len());
                let slice = &tail[..end];
                if let Ok(s) = String::from_utf16(slice) {
                    return Ok(Value::String(s));
                }
                return Ok(json!({"$utf16": slice}));
            }
            return Ok(m.clone());
        }
        // In Python `"/" in m` raises TypeError for non-iterable, or checks membership for list/dict/tuple/set!
        match m {
            Value::Array(items) => {
                if items.iter().any(|x| x.as_str() == Some("/")) {
                    return Err("AttributeError: 'list' object has no attribute 'rsplit'".into());
                }
                return Ok(m.clone());
            }
            Value::Object(map) if !is_marker_object(map) => {
                if map.contains_key("/") {
                    return Err("AttributeError: 'dict' object has no attribute 'rsplit'".into());
                }
                return Ok(m.clone());
            }
            Value::Object(map) if map.len() == 1 => {
                if let Some(Value::Array(items)) = map
                    .get("$tuple")
                    .or_else(|| map.get("$set"))
                    .or_else(|| map.get("$frozenset"))
                {
                    if items.iter().any(|x| x.as_str() == Some("/")) {
                        return Err("AttributeError: object has no attribute 'rsplit'".into());
                    }
                    return Ok(m.clone());
                }
                return Err("TypeError: argument of type is not iterable".into());
            }
            _ => return Err("TypeError: argument of type is not iterable".into()),
        }
    }
    let agent_val = py_dict_get(&rec, "agent")?;
    let agent_str = match agent_val {
        None | Some(Value::Null) => String::new(),
        Some(v) if !py_truthy(v) => String::new(),
        Some(Value::String(s)) => s.to_lowercase(),
        Some(_) => return Err("AttributeError: object has no attribute 'lower'".into()),
    };
    if agent_str == "codex" {
        Ok(Value::String("gpt-5.6-sol".into()))
    } else {
        Ok(Value::Null)
    }
}

/// Port of `weights_for` (`tokeneconomizer/pricing.py:197`).
pub fn weights_for(rec: serde_json::Value) -> Result<serde_json::Value, String> {
    if !is_py_dict_any(&rec) {
        return Ok(weights_to_value(WEIGHTS_CLAUDE, true));
    }
    let mid = resolve_model(rec.clone())?;
    if !py_truthy(&mid) {
        return Ok(weights_to_value(WEIGHTS_CLAUDE, true));
    }
    let mid_str = match &mid {
        Value::String(s) => s.clone(),
        Value::Object(map) if map.len() == 1 && map.contains_key("$utf16") => {
            return Err(format!(
                "ValueError: pricing: no weight entry for billed model {mid}"
            ));
        }
        _ => return Err("AttributeError: object has no attribute 'lower'".into()),
    };
    let key = mid_str.to_lowercase();
    if let Some(w) = lookup_model_weights(&key) {
        return Ok(weights_to_value(w, false));
    }
    if key.contains("claude") {
        return Ok(weights_to_value(claude_weights(&key), true));
    }
    let agent = py_dict_get(&rec, "agent")?.cloned().unwrap_or(Value::Null);
    Err(format!(
        "ValueError: pricing: no weight entry for billed model {mid_str:?} (agent={agent}). Add it to pricing.MODEL_WEIGHTS (from the vendor's published price list)."
    ))
}

/// Port of `has_breakdown` (`tokeneconomizer/pricing.py:226`).
pub fn has_breakdown(rec: serde_json::Value) -> Result<serde_json::Value, String> {
    if !is_py_dict_any(&rec) {
        return Ok(Value::Bool(false));
    }
    let has = matches!(py_dict_get(&rec, "input_tokens")?, Some(v) if !v.is_null());
    Ok(Value::Bool(has))
}

fn py_int_cast(v: &Value) -> Result<i64, String> {
    if !py_truthy(v) {
        return Ok(0);
    }
    match v {
        Value::Bool(b) => Ok(i64::from(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(u) = n.as_u64() {
                i64::try_from(u).map_err(|_| "OverflowError: int too large".to_string())
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    return Err(
                        "OverflowError: cannot convert float infinity/NaN to integer".into(),
                    );
                }
                Ok(f.trunc() as i64)
            } else {
                Err("ValueError: invalid number".into())
            }
        }
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("ValueError: invalid literal for int() with base 10: {s:?}")),
        Value::Object(map) if map.len() == 1 => {
            if let Some(Value::String(tag)) = map.get("$num") {
                match tag.as_str() {
                    "NaN" => Err("ValueError: cannot convert float NaN to integer".into()),
                    "Infinity" | "-Infinity" => {
                        Err("OverflowError: cannot convert float infinity to integer".into())
                    }
                    "-0" => Ok(0),
                    _ => Err("TypeError: invalid number marker".into()),
                }
            } else if let Some(Value::String(digits)) = map.get("$int") {
                digits
                    .parse::<i64>()
                    .map_err(|_| "OverflowError: int beyond i64".to_string())
            } else {
                Err("TypeError: int() argument must be a string, a bytes-like object or a real number".into())
            }
        }
        _ => Err(
            "TypeError: int() argument must be a string, a bytes-like object or a real number"
                .into(),
        ),
    }
}

/// Port of `cache_write_1h_tokens` (`tokeneconomizer/pricing.py:232`).
pub fn cache_write_1h_tokens(usage: serde_json::Value) -> Result<serde_json::Value, String> {
    if !is_py_dict_any(&usage) {
        return Ok(json!(0));
    }
    let mut n_val = py_dict_get(&usage, "cache_creation_1h_input_tokens")?;
    if n_val.is_none() || n_val.is_some_and(Value::is_null) {
        n_val = match py_dict_get(&usage, "cache_creation")? {
            Some(split) if is_py_dict_any(split) => {
                py_dict_get(split, "ephemeral_1h_input_tokens")?
            }
            _ => None,
        };
    }
    let n_res = match n_val {
        None => Ok(0),
        Some(v) => py_int_cast(v),
    };
    let n = match n_res {
        Ok(i) => i,
        Err(e) if e.starts_with("TypeError:") || e.starts_with("ValueError:") => {
            return Ok(json!(0));
        }
        Err(e) => return Err(e),
    };
    let total_res = match py_dict_get(&usage, "cache_creation_input_tokens")? {
        None => Ok(0),
        Some(v) => py_int_cast(v),
    };
    let total = match total_res {
        Ok(i) => i,
        Err(e) if e.starts_with("TypeError:") || e.starts_with("ValueError:") => {
            return Ok(json!(0));
        }
        Err(e) => return Err(e),
    };
    Ok(json!(0_i64.max(n.min(total))))
}

fn require_weight_num(w: &Value, key: &str) -> Result<Num, String> {
    if !is_py_dict_any(w) {
        return Err("TypeError: object is not subscriptable".into());
    }
    let v = py_dict_get(w, key)?.ok_or_else(|| format!("KeyError: {key:?}"))?;
    py_as_num(v).ok_or_else(|| "TypeError: unsupported operand type(s) for *".into())
}

fn weight_or(w: &Value, key: &str, fallback: Num) -> Result<Num, String> {
    match py_dict_get(w, key)? {
        Some(v) => {
            py_as_num(v).ok_or_else(|| "TypeError: unsupported operand type(s) for *".into())
        }
        None => Ok(fallback),
    }
}

fn token_field_num(rec: &Value, key: &str) -> Result<Num, String> {
    let val = py_dict_get(rec, key)?;
    match val {
        None => Ok(Num::Int(0)),
        Some(v) if !py_truthy(v) => Ok(Num::Int(0)),
        Some(v) => {
            py_as_num(v).ok_or_else(|| "TypeError: unsupported operand type(s) for *".into())
        }
    }
}

/// Port of `effective_tokens` (`tokeneconomizer/pricing.py:252`).
pub fn effective_tokens(
    rec: serde_json::Value,
    weights: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let w = match weights {
        Some(v) if !v.is_null() => v,
        _ => weights_for(rec.clone())?,
    };
    let breakdown = matches!(has_breakdown(rec.clone())?, Value::Bool(true));
    if breakdown {
        let it = token_field_num(&rec, "input_tokens")?;
        let cr = token_field_num(&rec, "cache_read_input_tokens")?;
        let cw = token_field_num(&rec, "cache_creation_input_tokens")?;
        let ot = token_field_num(&rec, "output_tokens")?;
        let cw1h_val = cache_write_1h_tokens(rec.clone())?;
        let cw1h = py_as_num(&cw1h_val).unwrap_or(Num::Int(0));
        let w_input = require_weight_num(&w, "input")?;
        let w_cr = require_weight_num(&w, "cache_read")?;
        let w_cw = require_weight_num(&w, "cache_write")?;
        let w_cw1h = weight_or(&w, "cache_write_1h", w_cw)?;
        let w_out = require_weight_num(&w, "output")?;
        let total =
            (it * w_input) + (cr * w_cr) + ((cw - cw1h) * w_cw) + (cw1h * w_cw1h) + (ot * w_out);
        return Ok(num_to_value(total));
    }
    if is_py_dict_any(&rec)
        && let Some(tt) = py_dict_get(&rec, "tokens_total")?
        && let Some(n) = py_as_num(tt)
    {
        return Ok(num_to_value(n));
    }
    Ok(json!(0))
}

/// Port of `approx_tokens` (`tokeneconomizer/pricing.py:275`).
pub fn approx_tokens(text: serde_json::Value) -> Result<serde_json::Value, String> {
    let n = py_len(&text)?;
    let est = (n / 4).max(1);
    Ok(json!(est))
}

/// Port of `runner_effective_or_approx` (`tokeneconomizer/pricing.py:280`).
pub fn runner_effective_or_approx(
    _runner: serde_json::Value,
    prompt: serde_json::Value,
    raw: serde_json::Value,
    real: serde_json::Value,
) -> Result<serde_json::Value, String> {
    if !real.is_null() {
        return Ok(real);
    }
    let p = approx_tokens(prompt)?
        .as_i64()
        .ok_or_else(|| "TypeError: invalid prompt token count".to_string())?;
    let r = approx_tokens(raw)?
        .as_i64()
        .ok_or_else(|| "TypeError: invalid raw token count".to_string())?;
    Ok(json!(p + 5 * r))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn repo_filename_sanitizes_separators_and_trailing_dots() {
        assert_eq!(
            repo_filename(json!("owner/repo")).ok(),
            Some(json!("owner__repo"))
        );
        assert_eq!(
            repo_filename(json!("C:\\a\\b. ")).ok(),
            Some(json!("C__a__b"))
        );
        assert_eq!(
            repo_filename(json!(".dotfiles")).ok(),
            Some(json!(".dotfiles"))
        );
        assert_eq!(repo_filename(json!("...")).ok(), Some(json!("repo")));
    }

    #[test]
    fn resolve_and_weights_cover_claude_and_codex() {
        assert_eq!(
            resolve_model(json!({"model": "anthropic/claude-sonnet-5.5:nitro"})).ok(),
            Some(json!("claude-sonnet-5.5"))
        );
        let w = weights_for(json!({"model": "claude-sonnet-5.5"})).ok();
        assert_eq!(
            w.as_ref()
                .and_then(|v| v.get("cache_read"))
                .and_then(Value::as_f64),
            Some(0.05)
        );
        assert_eq!(
            resolve_model(json!({"agent": "codex"})).ok(),
            Some(json!("gpt-5.6-sol"))
        );
        assert!(weights_for(json!({"model": "unknown-model-xyz"})).is_err());
    }

    #[test]
    fn effective_tokens_and_overhead_compute_accurately() {
        let rec = json!({
            "model": "claude-sonnet-5",
            "input_tokens": 1000,
            "cache_read_input_tokens": 10000,
            "cache_creation_input_tokens": 400,
            "cache_creation_1h_input_tokens": 100,
            "output_tokens": 200
        });
        // 1000*1 + 10000*0.1 + 300*1.25 + 100*2.0 + 200*5 = 1000+1000+375+200+1000 = 3575.0
        assert_eq!(effective_tokens(rec, None).ok(), Some(json!(3575.0)));
        assert_eq!(
            overhead(json!({"optimizer_tokens": 50, "spiral_judge_tokens": 25})).ok(),
            Some(json!(75))
        );
    }

    #[test]
    fn approx_tokens_matches_python_floor_div() {
        assert_eq!(approx_tokens(json!("hello world!")).ok(), Some(json!(3)));
        assert_eq!(approx_tokens(json!("")).ok(), Some(json!(1)));
        assert!(approx_tokens(json!(42)).is_err());
    }
}
