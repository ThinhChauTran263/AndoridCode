//! The Rust port of `tokeneconomizer/loopguard/`.


use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::OnceLock;

use fancy_regex::Regex;
use serde_json::{Map, Value, json};

const ENVELOPE_HISTORY: usize = 500;
const ENVELOPE_KEYS: [(&str, &str); 3] = [
    ("envelope_margin", "margin"),
    ("envelope_pct", "pct"),
    ("envelope_min_samples", "min_samples"),
];
const SLOTS: [&str; 8] = [
    "turns",
    "edit_counts",
    "edit_order",
    "error_outputs",
    "test_runs",
    "fail_sigs",
    "repeated_fail_sigs",
    "recent",
];

// ---- regex cache & helpers ----------------------------------------------------------------

fn compile_re(
    cell: &'static OnceLock<Result<Regex, String>>,
    pattern: &str,
) -> Result<&'static Regex, String> {
    cell.get_or_init(|| Regex::new(pattern).map_err(|e| format!("RuntimeError: regex: {e}")))
        .as_ref()
        .map_err(Clone::clone)
}

fn re_is_match(re: &Regex, text: &str) -> Result<bool, String> {
    re.is_match(text)
        .map_err(|e| format!("RuntimeError: regex match: {e}"))
}

fn re_split_capture(re: &Regex, text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut last = 0;
    for m in re.find_iter(text) {
        let m = m.map_err(|e| format!("RuntimeError: regex split: {e}"))?;
        out.push(text[last..m.start()].to_string());
        out.push(m.as_str().to_string());
        last = m.end();
    }
    out.push(text[last..].to_string());
    Ok(out)
}

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

fn dedup_preserve_order(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if !item.is_empty() && seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

// ---- Python value & object helpers --------------------------------------------------------

fn is_single_marker(o: &Map<String, Value>) -> Option<(&str, &Value)> {
    if o.len() != 1 {
        return None;
    }
    let (k, v) = o.iter().next()?;
    if matches!(
        k.as_str(),
        "$num" | "$int" | "$utf16" | "$tuple" | "$set" | "$bytes" | "$dict" | "$path" | "$cycle"
    ) {
        Some((k.as_str(), v))
    } else {
        None
    }
}

fn as_py_object(v: &Value) -> Option<(&str, &Map<String, Value>)> {
    let o = v.as_object()?;
    if o.len() == 2 {
        let cls = o.get("$object")?.as_str()?;
        let attrs = o.get("attrs")?.as_object()?;
        Some((cls, attrs))
    } else {
        None
    }
}

fn as_py_object_mut(v: &mut Value) -> Option<(String, &mut Map<String, Value>)> {
    let cls = {
        let o = v.as_object()?;
        if o.len() != 2 || !o.get("attrs").is_some_and(Value::is_object) {
            return None;
        }
        o.get("$object")?.as_str()?.to_string()
    };
    let attrs = v.as_object_mut()?.get_mut("attrs")?.as_object_mut()?;
    Some((cls, attrs))
}

fn is_plain_dict(v: &Value) -> bool {
    match v {
        Value::Object(o) => is_single_marker(o).is_none() && as_py_object(v).is_none(),
        _ => false,
    }
}

fn is_any_dict(v: &Value) -> bool {
    match v {
        Value::Object(o) => {
            if let Some((k, _)) = is_single_marker(o) {
                k == "$dict"
            } else {
                as_py_object(v).is_none()
            }
        }
        _ => false,
    }
}

fn py_type_name(v: &Value) -> String {
    match v {
        Value::Null => "NoneType".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(n) => if n.is_f64() { "float" } else { "int" }.into(),
        Value::String(_) => "str".into(),
        Value::Array(_) => "list".into(),
        Value::Object(o) => {
            if let Some((k, _)) = is_single_marker(o) {
                match k {
                    "$num" => "float",
                    "$int" => "int",
                    "$utf16" => "str",
                    "$tuple" => "tuple",
                    "$set" => "set",
                    "$bytes" => "bytes",
                    "$dict" => "dict",
                    "$path" => "Path",
                    _ => "object",
                }
                .into()
            } else if let Some((cls, _)) = as_py_object(v) {
                cls.to_string()
            } else {
                "dict".into()
            }
        }
    }
}

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => {
            if let Some((k, inner)) = is_single_marker(o) {
                match k {
                    "$num" => inner.as_str() != Some("-0"),
                    "$int" => inner
                        .as_str()
                        .is_some_and(|s| s.trim_start_matches('-').chars().any(|c| c != '0')),
                    "$utf16" | "$tuple" | "$set" | "$bytes" | "$dict" => {
                        inner.as_array().is_some_and(|a| !a.is_empty())
                    }
                    _ => true,
                }
            } else if as_py_object(v).is_some() {
                true
            } else {
                !o.is_empty()
            }
        }
    }
}

fn py_as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        Value::Object(o) => match is_single_marker(o)? {
            ("$num", inner) => match inner.as_str()? {
                "NaN" => Some(f64::NAN),
                "Infinity" => Some(f64::INFINITY),
                "-Infinity" => Some(f64::NEG_INFINITY),
                "-0" => Some(-0.0),
                _ => None,
            },
            ("$int", inner) => inner.as_str()?.parse::<f64>().ok(),
            _ => None,
        },
        _ => None,
    }
}

fn py_as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Value::String(s) => py_strip(s).parse::<i64>().ok(),
        _ => None,
    }
}

fn py_float_val(x: f64) -> Value {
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

fn py_is_hashable(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
        Value::Array(_) => false,
        Value::Object(o) => match is_single_marker(o) {
            Some(("$tuple", Value::Array(items))) => items.iter().all(py_is_hashable),
            Some(("$num" | "$int" | "$utf16" | "$bytes" | "$path", _)) => true,
            Some(("$set" | "$dict", _)) => false,
            _ => as_py_object(v).is_some(),
        },
    }
}

fn py_key_eq(a: &Value, b: &Value) -> bool {
    if let (Some(fa), Some(fb)) = (py_as_f64(a), py_as_f64(b)) {
        return fa == fb;
    }
    a == b
}

fn py_dict_entries(v: &Value) -> Result<Vec<(Value, Value)>, String> {
    if is_plain_dict(v)
        && let Some(o) = v.as_object()
    {
        return Ok(o
            .iter()
            .map(|(k, val)| (Value::String(k.clone()), val.clone()))
            .collect());
    }
    if let Some(o) = v.as_object()
        && let Some(("$dict", Value::Array(pairs))) = is_single_marker(o)
    {
        let mut out = Vec::with_capacity(pairs.len());
        for pair in pairs {
            if let Some(arr) = pair.as_array()
                && arr.len() == 2
            {
                out.push((arr[0].clone(), arr[1].clone()));
            }
        }
        return Ok(out);
    }
    Err(format!(
        "AttributeError: '{}' object has no attribute 'items'",
        py_type_name(v)
    ))
}

fn entries_to_dict_value(entries: Vec<(Value, Value)>) -> Value {
    if entries.iter().all(|(k, _)| k.is_string()) {
        let mut map = Map::new();
        for (k, v) in entries {
            if let Value::String(s) = k {
                map.insert(s, v);
            }
        }
        Value::Object(map)
    } else {
        let pairs: Vec<Value> = entries
            .into_iter()
            .map(|(k, v)| Value::Array(vec![k, v]))
            .collect();
        let mut outer = Map::new();
        outer.insert("$dict".to_string(), Value::Array(pairs));
        Value::Object(outer)
    }
}

fn dict_entries_set(
    entries: &mut Vec<(Value, Value)>,
    key: Value,
    val: Value,
) -> Result<(), String> {
    if !py_is_hashable(&key) {
        return Err(format!(
            "TypeError: unhashable type: '{}'",
            py_type_name(&key)
        ));
    }
    if let Some(slot) = entries.iter_mut().find(|(k, _)| py_key_eq(k, &key)) {
        slot.1 = val;
    } else {
        entries.push((key, val));
    }
    Ok(())
}

fn py_dict_set(dict: &mut Value, key: Value, val: Value) -> Result<(), String> {
    if !is_any_dict(dict) {
        return Err(format!(
            "TypeError: '{}' object does not support item assignment",
            py_type_name(dict)
        ));
    }
    if !py_is_hashable(&key) {
        return Err(format!(
            "TypeError: unhashable type: '{}'",
            py_type_name(&key)
        ));
    }
    if is_plain_dict(dict)
        && let Value::String(ref ks) = key
        && let Some(o) = dict.as_object_mut()
    {
        o.insert(ks.clone(), val);
        return Ok(());
    }
    let mut entries = py_dict_entries(dict)?;
    dict_entries_set(&mut entries, key, val)?;
    *dict = entries_to_dict_value(entries);
    Ok(())
}

fn py_dict_pop(dict: &mut Value, key: &Value, default: Value) -> Result<Value, String> {
    if !is_any_dict(dict) {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'pop'",
            py_type_name(dict)
        ));
    }
    if !py_is_hashable(key) {
        return Err(format!(
            "TypeError: unhashable type: '{}'",
            py_type_name(key)
        ));
    }
    if is_plain_dict(dict)
        && let Value::String(ks) = key
        && let Some(o) = dict.as_object_mut()
    {
        return Ok(o.shift_remove(ks).unwrap_or(default));
    }
    let mut entries = py_dict_entries(dict)?;
    let removed = if let Some(pos) = entries.iter().position(|(k, _)| py_key_eq(k, key)) {
        entries.remove(pos).1
    } else {
        default
    };
    *dict = entries_to_dict_value(entries);
    Ok(removed)
}

fn py_iter_elements(v: &Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(arr) => Ok(arr.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        Value::Object(o) => {
            if let Some((k, inner)) = is_single_marker(o) {
                match k {
                    "$tuple" | "$set" => Ok(inner.as_array().cloned().unwrap_or_default()),
                    "$bytes" => Ok(inner.as_array().cloned().unwrap_or_default()),
                    "$utf16" => {
                        let units = inner.as_array().cloned().unwrap_or_default();
                        Ok(units
                            .into_iter()
                            .map(|u| match u.as_u64().and_then(|x| u16::try_from(x).ok()) {
                                Some(code) => match String::from_utf16(&[code]) {
                                    Ok(s) => Value::String(s),
                                    Err(_) => json!({"$utf16": [code]}),
                                },
                                None => Value::String(String::new()),
                            })
                            .collect())
                    }
                    "$dict" => {
                        let pairs = inner.as_array().cloned().unwrap_or_default();
                        Ok(pairs
                            .into_iter()
                            .filter_map(|p| p.as_array().and_then(|a| a.first().cloned()))
                            .collect())
                    }
                    _ => Err(format!(
                        "TypeError: '{}' object is not iterable",
                        py_type_name(v)
                    )),
                }
            } else if as_py_object(v).is_some() {
                Err(format!(
                    "TypeError: '{}' object is not iterable",
                    py_type_name(v)
                ))
            } else {
                Ok(o.keys().cloned().map(Value::String).collect())
            }
        }
        _ => Err(format!(
            "TypeError: '{}' object is not iterable",
            py_type_name(v)
        )),
    }
}

fn py_dict_update(base: Map<String, Value>, source: &Value) -> Result<Value, String> {
    let mut entries: Vec<(Value, Value)> = base
        .into_iter()
        .map(|(k, v)| (Value::String(k), v))
        .collect();
    if is_any_dict(source) {
        for (k, v) in py_dict_entries(source)? {
            dict_entries_set(&mut entries, k, v)?;
        }
        return Ok(entries_to_dict_value(entries));
    }
    let items = py_iter_elements(source)?;
    for (idx, elem) in items.into_iter().enumerate() {
        let pair = py_iter_elements(&elem).map_err(|_| {
            format!(
                "TypeError: cannot convert dictionary update sequence element #{idx} to a sequence"
            )
        })?;
        if pair.len() != 2 {
            return Err(format!(
                "ValueError: dictionary update sequence element #{idx} has length {}; 2 is required",
                pair.len()
            ));
        }
        let mut iter = pair.into_iter();
        if let (Some(k), Some(v)) = (iter.next(), iter.next()) {
            dict_entries_set(&mut entries, k, v)?;
        }
    }
    Ok(entries_to_dict_value(entries))
}

fn py_contains_str_key(container: &Value, key: &str) -> Result<bool, String> {
    if is_plain_dict(container)
        && let Some(o) = container.as_object()
    {
        return Ok(o.contains_key(key));
    }
    if let Some(o) = container.as_object()
        && let Some((mk, inner)) = is_single_marker(o)
    {
        return match mk {
            "$dict" => Ok(py_dict_entries(container)?
                .iter()
                .any(|(k, _)| k.as_str() == Some(key))),
            "$tuple" | "$set" => Ok(inner
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(key)))),
            "$bytes" => Err("TypeError: a bytes-like object is required, not 'str'".into()),
            "$utf16" => {
                let units: Vec<u16> = inner
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|u| u.as_u64().and_then(|x| u16::try_from(x).ok()))
                    .collect();
                Ok(String::from_utf16_lossy(&units).contains(key))
            }
            _ => Err(format!(
                "TypeError: argument of type '{}' is not iterable",
                py_type_name(container)
            )),
        };
    }
    match container {
        Value::String(s) => Ok(s.contains(key)),
        Value::Array(a) => Ok(a.iter().any(|x| x.as_str() == Some(key))),
        _ => Err(format!(
            "TypeError: argument of type '{}' is not iterable",
            py_type_name(container)
        )),
    }
}

fn py_subscript_str(container: &Value, key: &str) -> Result<Value, String> {
    if is_plain_dict(container)
        && let Some(o) = container.as_object()
    {
        return o
            .get(key)
            .cloned()
            .ok_or_else(|| format!("KeyError: '{key}'"));
    }
    if let Some(o) = container.as_object()
        && let Some((mk, _)) = is_single_marker(o)
    {
        return match mk {
            "$dict" => py_dict_entries(container)?
                .into_iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v)
                .ok_or_else(|| format!("KeyError: '{key}'")),
            "$tuple" => Err("TypeError: tuple indices must be integers or slices, not str".into()),
            "$utf16" => Err("TypeError: string indices must be integers, not 'str'".into()),
            "$bytes" => Err("TypeError: byte indices must be integers or slices, not str".into()),
            _ => Err(format!(
                "TypeError: '{}' object is not subscriptable",
                py_type_name(container)
            )),
        };
    }
    match container {
        Value::String(_) => Err("TypeError: string indices must be integers, not 'str'".into()),
        Value::Array(_) => {
            Err("TypeError: list indices must be integers or slices, not str".into())
        }
        _ => Err(format!(
            "TypeError: '{}' object is not subscriptable",
            py_type_name(container)
        )),
    }
}

fn py_cmp_ge(a: &Value, b: &Value) -> Result<bool, String> {
    match (py_as_f64(a), py_as_f64(b)) {
        (Some(fa), Some(fb)) => Ok(fa >= fb),
        _ => Err(format!(
            "TypeError: '>=' not supported between instances of '{}' and '{}'",
            py_type_name(a),
            py_type_name(b)
        )),
    }
}

fn py_cmp_lt(a: &Value, b: &Value) -> Result<bool, String> {
    match (py_as_f64(a), py_as_f64(b)) {
        (Some(fa), Some(fb)) => Ok(fa < fb),
        _ => Err(format!(
            "TypeError: '<' not supported between instances of '{}' and '{}'",
            py_type_name(a),
            py_type_name(b)
        )),
    }
}

fn get_attr<'a>(obj: &'a Value, attr: &str) -> Result<&'a Value, String> {
    if let Some((cls, attrs)) = as_py_object(obj) {
        attrs
            .get(attr)
            .ok_or_else(|| format!("AttributeError: '{cls}' object has no attribute '{attr}'"))
    } else {
        Err(format!(
            "AttributeError: '{}' object has no attribute '{attr}'",
            py_type_name(obj)
        ))
    }
}

fn spiral_edit_churn(attrs: &Map<String, Value>) -> Result<Value, String> {
    if let Some(v) = attrs.get("edit_churn") {
        return Ok(v.clone());
    }
    let Some(ec) = attrs.get("edit_counts") else {
        return Err("AttributeError: object has no attribute 'edit_churn'".into());
    };
    let entries = py_dict_entries(ec)?;
    if entries.is_empty() {
        return Ok(json!(0));
    }
    let mut best: Option<Value> = None;
    for (_, val) in entries {
        best = match best {
            None => Some(val),
            Some(cur) => {
                if py_cmp_lt(&cur, &val)? {
                    Some(val)
                } else {
                    Some(cur)
                }
            }
        };
    }
    Ok(best.unwrap_or_else(|| json!(0)))
}

fn spiral_distinct_edit_files(attrs: &Map<String, Value>) -> Result<i64, String> {
    if let Some(v) = attrs.get("distinct_edit_files")
        && let Some(n) = py_as_i64(v)
    {
        return Ok(n);
    }
    let Some(ec) = attrs.get("edit_counts") else {
        return Err("AttributeError: object has no attribute 'distinct_edit_files'".into());
    };
    Ok(py_dict_entries(ec)?.len() as i64)
}

fn spiral_stagnation(attrs: &Map<String, Value>) -> Result<f64, String> {
    if let Some(v) = attrs.get("stagnation")
        && let Some(f) = py_as_f64(v)
    {
        return Ok(f);
    }
    let Some(fs) = attrs.get("fail_sigs") else {
        return Err("AttributeError: object has no attribute 'stagnation'".into());
    };
    let Some(rep) = attrs.get("repeated_fail_sigs").and_then(py_as_f64) else {
        return Err("AttributeError: object has no attribute 'repeated_fail_sigs'".into());
    };
    let mut total = 0.0;
    for (_, val) in py_dict_entries(fs)? {
        total += py_as_f64(&val).unwrap_or(0.0);
    }
    Ok(if total != 0.0 { rep / total } else { 0.0 })
}

fn spiral_snapshot(st: &Value) -> Result<Value, String> {
    let (_, attrs) = as_py_object(st).ok_or_else(|| {
        format!(
            "AttributeError: '{}' object has no attribute 'snapshot'",
            py_type_name(st)
        )
    })?;
    let turns = get_attr(st, "turns")?.clone();
    let edit_churn = spiral_edit_churn(attrs)?;
    let distinct = spiral_distinct_edit_files(attrs)?;
    let error_outputs = get_attr(st, "error_outputs")?.clone();
    let test_runs = get_attr(st, "test_runs")?.clone();
    let stag = (spiral_stagnation(attrs)? * 1000.0).round_ties_even() / 1000.0;
    let repeated = get_attr(st, "repeated_fail_sigs")?.clone();
    let mut m = Map::new();
    m.insert("turns".into(), turns);
    m.insert("edit_churn".into(), edit_churn);
    m.insert("distinct_edit_files".into(), json!(distinct));
    m.insert("error_outputs".into(), error_outputs);
    m.insert("test_runs".into(), test_runs);
    m.insert("stagnation".into(), py_float_val(stag));
    m.insert("repeated_fail_sigs".into(), repeated);
    Ok(Value::Object(m))
}

// ---- rules.py -----------------------------------------------------------------------------

fn default_thresholds_map() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("min_turns".into(), json!(20));
    m.insert("edit_churn".into(), json!(4));
    m.insert("distinct_edit_files".into(), json!(3));
    m.insert("error_outputs".into(), json!(6));
    m.insert("stagnation".into(), json!(0.20));
    m.insert("envelope_margin".into(), json!(1.25));
    m.insert("envelope_pct".into(), json!(90));
    m.insert("envelope_min_samples".into(), json!(5));
    m.insert("judge_confidence".into(), json!(0.7));
    m.insert("backstop_mult".into(), json!(2.5));
    m.insert("gate_min_turns".into(), json!(18));
    m.insert("gate_error_outputs".into(), json!(8));
    m
}

fn scaled_thresholds_map(level: &str) -> Map<String, Value> {
    let mut thr = default_thresholds_map();
    match level {
        "conservative" => {
            thr.insert("judge_confidence".into(), json!(0.85));
            thr.insert("envelope_margin".into(), json!(1.5));
            thr.insert("backstop_mult".into(), json!(3.5));
            thr.insert("stagnation".into(), json!(0.30));
            thr.insert("gate_min_turns".into(), json!(24));
            thr.insert("min_turns".into(), json!(28));
            thr.insert("edit_churn".into(), json!(5));
            thr.insert("error_outputs".into(), json!(8));
            thr.insert("envelope_min_samples".into(), json!(7));
        }
        "aggressive" => {
            thr.insert("judge_confidence".into(), json!(0.55));
            thr.insert("envelope_margin".into(), json!(1.0));
            thr.insert("backstop_mult".into(), json!(1.8));
            thr.insert("stagnation".into(), json!(0.12));
            thr.insert("gate_min_turns".into(), json!(12));
            thr.insert("min_turns".into(), json!(14));
            thr.insert("edit_churn".into(), json!(3));
            thr.insert("error_outputs".into(), json!(4));
            thr.insert("envelope_min_samples".into(), json!(3));
            thr.insert("nudge_on_ambiguous".into(), json!(true));
        }
        _ => {}
    }
    thr
}

fn level_as_str(level: &Option<String>) -> &str {
    match level {
        None => "default",
        Some(s) => s.as_str(),
    }
}

/// Port of `scaled_thresholds` (`tokeneconomizer/loopguard/rules.py:69`).
///
/// `level` defaults to `"default"` in the source.
pub fn scaled_thresholds(level: Option<String>) -> Result<Value, String> {
    Ok(Value::Object(scaled_thresholds_map(level_as_str(&level))))
}

/// Port of `gate_for_judge` (`tokeneconomizer/loopguard/rules.py:78`).
///
/// `thr` defaults to `None` in the source.
pub fn gate_for_judge(state: Value, thr: Option<Value>) -> Result<Value, String> {
    let thr_val = match thr {
        Some(v) if py_truthy(&v) => v,
        _ => Value::Object(default_thresholds_map()),
    };
    let turns = get_attr(&state, "turns")?;
    let gate_min_turns = py_subscript_str(&thr_val, "gate_min_turns")?;
    if py_cmp_lt(turns, &gate_min_turns)? {
        return Ok(Value::Bool(false));
    }
    let repeated = get_attr(&state, "repeated_fail_sigs")?;
    if py_cmp_ge(repeated, &json!(1))? {
        return Ok(Value::Bool(true));
    }
    let error_outputs = get_attr(&state, "error_outputs")?;
    let gate_errors = py_subscript_str(&thr_val, "gate_error_outputs")?;
    Ok(Value::Bool(py_cmp_ge(error_outputs, &gate_errors)?))
}

/// Port of `is_stuck` (`tokeneconomizer/loopguard/rules.py:93`).
///
/// `thr` defaults to `None` in the source.
pub fn is_stuck(state: Value, thr: Option<Value>) -> Result<Value, String> {
    let thr_val = match thr {
        Some(v) if py_truthy(&v) => v,
        _ => Value::Object(default_thresholds_map()),
    };
    let turns = get_attr(&state, "turns")?;
    let min_turns = py_subscript_str(&thr_val, "min_turns")?;
    if py_cmp_lt(turns, &min_turns)? {
        return Ok(Value::Bool(false));
    }
    let (_, attrs) = as_py_object(&state).ok_or_else(|| {
        format!(
            "AttributeError: '{}' object has no attribute 'edit_churn'",
            py_type_name(&state)
        )
    })?;
    let churn = spiral_edit_churn(attrs)?;
    let thr_churn = py_subscript_str(&thr_val, "edit_churn")?;
    let churny = if py_cmp_ge(&churn, &thr_churn)? {
        true
    } else {
        let distinct = json!(spiral_distinct_edit_files(attrs)?);
        let thr_distinct = py_subscript_str(&thr_val, "distinct_edit_files")?;
        py_cmp_ge(&distinct, &thr_distinct)?
    };
    let error_outputs = get_attr(&state, "error_outputs")?;
    let thr_errors = py_subscript_str(&thr_val, "error_outputs")?;
    let noisy = py_cmp_ge(error_outputs, &thr_errors)?;
    let stag = py_float_val(spiral_stagnation(attrs)?);
    let thr_stag = py_subscript_str(&thr_val, "stagnation")?;
    let repeating = py_cmp_ge(&stag, &thr_stag)?;
    Ok(Value::Bool(churny && noisy && repeating))
}

/// Port of `nudge_text` (`tokeneconomizer/loopguard/rules.py:183`).
pub fn nudge_text(state: Value) -> Result<Value, String> {
    let edit_counts_val = get_attr(&state, "edit_counts")?;
    let (_, attrs) = as_py_object(&state).ok_or_else(|| {
        format!(
            "AttributeError: '{}' object has no attribute 'edit_counts'",
            py_type_name(&state)
        )
    })?;
    let entries = py_dict_entries(edit_counts_val)?;
    let mut busiest = "one file".to_string();
    let mut best_val: Option<Value> = None;
    let mut total_edits: i64 = 0;
    for (k, v) in &entries {
        total_edits += py_as_i64(v).unwrap_or(0);
        let is_better = match &best_val {
            None => true,
            Some(cur) => py_cmp_lt(cur, v)?,
        };
        if is_better {
            best_val = Some(v.clone());
            busiest = match k {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
        }
    }
    let distinct = spiral_distinct_edit_files(attrs)?;
    let test_runs = py_as_i64(get_attr(&state, "test_runs")?).unwrap_or(0);
    let repeated = py_as_i64(get_attr(&state, "repeated_fail_sigs")?).unwrap_or(0);
    Ok(Value::String(format!(
        "Process check (automated): so far you've made {total_edits} edits across \
         {distinct} file(s) (most to `{busiest}`) and run {test_runs} verification(s), \
         and the same failure has recurred {repeated} time(s) without the tests going green. \
         This looks like a repetitive loop. Do NOT stop \u{2014} instead step back and try a \
         MATERIALLY DIFFERENT hypothesis: re-read the failing test's expectation, \
         consider a different file or root cause than the ones you've been editing, \
         and verify the new hypothesis directly before editing again."
    )))
}

// ---- envelope.py --------------------------------------------------------------------------

fn percentile(xs: &[f64], p: f64) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    if n == 1 {
        return Some(sorted[0]);
    }
    let idx = (p / 100.0) * ((n - 1) as f64);
    let lo = idx as usize;
    let frac = idx - (lo as f64);
    if lo + 1 >= n {
        return Some(sorted[n - 1]);
    }
    Some(sorted[lo] + frac * (sorted[lo + 1] - sorted[lo]))
}

fn tracker_envelope(attrs: &Map<String, Value>) -> Result<Option<f64>, String> {
    let turns_arr = attrs
        .get("resolved_turns")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "AttributeError: 'EnvelopeTracker' object has no attribute 'resolved_turns'".to_string()
        })?;
    let min_samples = attrs
        .get("min_samples")
        .and_then(py_as_i64)
        .ok_or_else(|| {
            "AttributeError: 'EnvelopeTracker' object has no attribute 'min_samples'".to_string()
        })?;
    if (turns_arr.len() as i64) < min_samples {
        return Ok(attrs.get("frozen_envelope").and_then(py_as_f64));
    }
    let xs: Vec<f64> = turns_arr.iter().filter_map(py_as_f64).collect();
    let pct = attrs.get("pct").and_then(py_as_f64).ok_or_else(|| {
        "AttributeError: 'EnvelopeTracker' object has no attribute 'pct'".to_string()
    })?;
    let margin = attrs.get("margin").and_then(py_as_f64).ok_or_else(|| {
        "AttributeError: 'EnvelopeTracker' object has no attribute 'margin'".to_string()
    })?;
    Ok(percentile(&xs, pct).map(|v| v * margin))
}

fn tracker_thresholds_map(attrs: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let base = attrs
        .get("base_thr")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            "AttributeError: 'EnvelopeTracker' object has no attribute 'base_thr'".to_string()
        })?;
    let mut thr = base.clone();
    if let Some(env) = tracker_envelope(attrs)? {
        let mult = thr.get("backstop_mult").and_then(py_as_f64).unwrap_or(2.5);
        thr.insert("backstop_turns".into(), py_float_val(env * mult));
    }
    let turns_arr = attrs
        .get("resolved_turns")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "AttributeError: 'EnvelopeTracker' object has no attribute 'resolved_turns'".to_string()
        })?;
    let min_samples = attrs
        .get("min_samples")
        .and_then(py_as_i64)
        .ok_or_else(|| {
            "AttributeError: 'EnvelopeTracker' object has no attribute 'min_samples'".to_string()
        })?;
    if (turns_arr.len() as i64) < min_samples {
        return Ok(thr);
    }
    let xs: Vec<f64> = turns_arr.iter().filter_map(py_as_f64).collect();
    let p90t = percentile(&xs, 90.0).unwrap_or(0.0);
    let clamp = |v: f64, lo: i64, hi: i64| -> i64 {
        let r = v.round_ties_even() as i64;
        lo.max(hi.min(r))
    };
    let base_gate_min = base.get("gate_min_turns").and_then(py_as_i64).unwrap_or(18);
    let base_min = base.get("min_turns").and_then(py_as_i64).unwrap_or(20);
    thr.insert(
        "gate_min_turns".into(),
        json!(clamp(0.6 * p90t, 6, base_gate_min)),
    );
    thr.insert("min_turns".into(), json!(clamp(0.6 * p90t, 8, base_min)));

    if let Some(snaps) = attrs.get("resolved_snaps").and_then(Value::as_array)
        && !snaps.is_empty()
    {
        let sig = |key: &str| -> Vec<f64> {
            snaps
                .iter()
                .map(|s| {
                    s.as_object()
                        .and_then(|o| o.get(key))
                        .and_then(py_as_f64)
                        .unwrap_or(0.0)
                })
                .collect()
        };
        let ceil_sig = |key: &str| -> i64 {
            let p90 = percentile(&sig(key), 90.0).unwrap_or(0.0);
            (p90 + 1.0).ceil() as i64
        };
        let base_ec = base.get("edit_churn").and_then(py_as_i64).unwrap_or(4);
        thr.insert(
            "edit_churn".into(),
            json!(base_ec.max(ceil_sig("edit_churn"))),
        );
        let base_df = base
            .get("distinct_edit_files")
            .and_then(py_as_i64)
            .unwrap_or(3);
        thr.insert(
            "distinct_edit_files".into(),
            json!(base_df.max(ceil_sig("distinct_edit_files"))),
        );
        let base_eo = base.get("error_outputs").and_then(py_as_i64).unwrap_or(6);
        let new_eo = base_eo.max(ceil_sig("error_outputs"));
        thr.insert("error_outputs".into(), json!(new_eo));
        let base_geo = base
            .get("gate_error_outputs")
            .and_then(py_as_i64)
            .unwrap_or(8);
        thr.insert("gate_error_outputs".into(), json!(base_geo.max(new_eo)));
        let base_stag = base.get("stagnation").and_then(py_as_f64).unwrap_or(0.2);
        let p90_stag = percentile(&sig("stagnation"), 90.0).unwrap_or(0.0);
        let r_stag = (p90_stag * 1000.0).round_ties_even() / 1000.0;
        thr.insert("stagnation".into(), py_float_val(base_stag.max(r_stag)));
    }
    Ok(thr)
}

fn store_read_envelope(store: &Value) -> Result<Option<Value>, String> {
    let Some((_, attrs)) = as_py_object(store) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'read'",
            py_type_name(store)
        ));
    };
    if let Some(docs) = attrs.get("docs")
        && let Some(o) = docs.as_object()
    {
        return Ok(o.get("envelope.json").cloned());
    }
    if let Some(base) = attrs.get("base").and_then(Value::as_str) {
        let path = Path::new(base).join("envelope.json");
        return match std::fs::read_to_string(path) {
            Ok(text) => Ok(serde_json::from_str::<Value>(&text).ok()),
            Err(_) => Ok(None),
        };
    }
    Err(format!(
        "AttributeError: '{}' object has no attribute 'read'",
        py_type_name(store)
    ))
}

fn store_write_envelope(store: &mut Value, payload: Value) -> Result<(), String> {
    let err_msg = format!(
        "AttributeError: '{}' object has no attribute 'write'",
        py_type_name(store)
    );
    let Some((_, attrs)) = as_py_object_mut(store) else {
        return Err(err_msg);
    };
    if let Some(docs) = attrs.get_mut("docs")
        && let Some(o) = docs.as_object_mut()
    {
        o.insert("envelope.json".into(), payload);
        return Ok(());
    }
    if let Some(base) = attrs
        .get("base")
        .and_then(Value::as_str)
        .map(str::to_string)
    {
        let dir = Path::new(&base);
        std::fs::create_dir_all(dir).map_err(|e| format!("OSError: {e}"))?;
        let target = dir.join("envelope.json");
        let text =
            serde_json::to_string_pretty(&payload).map_err(|e| format!("ValueError: {e}"))?;
        std::fs::write(&target, text).map_err(|e| format!("OSError: {e}"))?;
        return Ok(());
    }
    Err(err_msg)
}

/// Port of `load_envelope` (`tokeneconomizer/loopguard/envelope.py:157`).
///
/// `level` defaults to `"default"` in the source.
///
/// `overrides` defaults to `None` in the source.
pub fn load_envelope(
    store: Value,
    level: Option<String>,
    overrides: Option<Value>,
) -> Result<Value, String> {
    let doc = store_read_envelope(&store)?.filter(py_truthy);
    let level_val = match &level {
        Some(s) => Value::String(s.clone()),
        None => Value::Null,
    };
    let base_thr = scaled_thresholds_map(level_as_str(&level));
    let mut margin: Option<Value> = None;
    let mut pct: Option<Value> = None;
    let mut min_samples: Option<Value> = None;
    if let Some(ov) = overrides.filter(py_truthy) {
        for (key, arg) in ENVELOPE_KEYS {
            if py_contains_str_key(&ov, key)? {
                let val = py_subscript_str(&ov, key)?;
                match arg {
                    "margin" => margin = Some(val),
                    "pct" => pct = Some(val),
                    "min_samples" => min_samples = Some(val),
                    _ => {}
                }
            }
        }
    }
    let resolved_margin = match margin {
        Some(v) if py_truthy(&v) => v,
        _ => base_thr
            .get("envelope_margin")
            .cloned()
            .unwrap_or(json!(1.25)),
    };
    let resolved_pct = match pct {
        Some(v) if !v.is_null() => v,
        _ => base_thr.get("envelope_pct").cloned().unwrap_or(json!(90)),
    };
    let resolved_min = match min_samples {
        Some(v) if !v.is_null() => v,
        _ => base_thr
            .get("envelope_min_samples")
            .cloned()
            .unwrap_or(json!(5)),
    };
    let mut resolved_turns = Vec::new();
    let mut resolved_snaps = Vec::new();
    if let Some(obj) = doc.as_ref().and_then(Value::as_object) {
        if let Some(arr) = obj.get("resolved_turns").and_then(Value::as_array) {
            for x in arr {
                if py_truthy(x)
                    && let Some(n) = py_as_i64(x)
                {
                    resolved_turns.push(json!(n));
                }
            }
        }
        if let Some(arr) = obj.get("resolved_snaps").and_then(Value::as_array) {
            for s in arr {
                if is_any_dict(s) {
                    resolved_snaps.push(s.clone());
                }
            }
        }
    }
    let mut attrs = Map::new();
    attrs.insert("level".into(), level_val);
    attrs.insert("base_thr".into(), Value::Object(base_thr));
    attrs.insert("margin".into(), resolved_margin);
    attrs.insert("pct".into(), resolved_pct);
    attrs.insert("min_samples".into(), resolved_min);
    attrs.insert("frozen_envelope".into(), Value::Null);
    attrs.insert("resolved_turns".into(), Value::Array(resolved_turns));
    attrs.insert("resolved_snaps".into(), Value::Array(resolved_snaps));
    let mut obj = Map::new();
    obj.insert("$object".into(), Value::String("EnvelopeTracker".into()));
    obj.insert("attrs".into(), Value::Object(attrs));
    Ok(Value::Object(obj))
}

/// Port of `thresholds` (`tokeneconomizer/loopguard/envelope.py:167`).
///
/// `overrides` defaults to `None` in the source.
pub fn thresholds(tracker: Value, overrides: Option<Value>) -> Result<Value, String> {
    let Some((_, attrs)) = as_py_object(&tracker) else {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'thresholds'",
            py_type_name(&tracker)
        ));
    };
    if !attrs.contains_key("base_thr") {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'thresholds'",
            py_type_name(&tracker)
        ));
    }
    let thr = tracker_thresholds_map(attrs)?;
    let env_key_set: HashSet<&str> = ENVELOPE_KEYS.iter().map(|(k, _)| *k).collect();
    if let Some(ov) = overrides.filter(py_truthy) {
        let items = py_dict_entries(&ov)?;
        let mut entries: Vec<(Value, Value)> = thr
            .into_iter()
            .map(|(k, v)| (Value::String(k), v))
            .collect();
        let mut has_backstop_mult = false;
        for (k, v) in items {
            if k.as_str() == Some("backstop_mult") {
                has_backstop_mult = true;
            }
            if !k.as_str().is_some_and(|s| env_key_set.contains(s)) {
                dict_entries_set(&mut entries, k, v)?;
            }
        }
        if has_backstop_mult
            && let Some(env) = tracker_envelope(attrs)?
            && let Some((_, mult_val)) = entries
                .iter()
                .find(|(k, _)| k.as_str() == Some("backstop_mult"))
            && let Some(mult) = py_as_f64(mult_val)
        {
            dict_entries_set(
                &mut entries,
                Value::String("backstop_turns".into()),
                py_float_val(env * mult),
            )?;
        }
        return Ok(entries_to_dict_value(entries));
    }
    Ok(Value::Object(thr))
}

/// Port of `base_thresholds` (`tokeneconomizer/loopguard/envelope.py:179`).
///
/// `level` defaults to `"default"` in the source.
///
/// `overrides` defaults to `None` in the source.
pub fn base_thresholds(level: Option<String>, overrides: Option<Value>) -> Result<Value, String> {
    let thr = scaled_thresholds_map(level_as_str(&level));
    match overrides {
        Some(ov) if py_truthy(&ov) => py_dict_update(thr, &ov),
        _ => Ok(Value::Object(thr)),
    }
}

/// Port of `save_envelope` (`tokeneconomizer/loopguard/envelope.py:187`).
pub fn save_envelope(store: &mut Value, tracker: Value) -> Result<(), String> {
    let has_store =
        as_py_object(store).is_some_and(|(_, a)| a.contains_key("docs") || a.contains_key("base"));
    if !has_store {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'write'",
            py_type_name(store)
        ));
    }
    let level = get_attr(&tracker, "level")?.clone();
    let turns = get_attr(&tracker, "resolved_turns")?
        .as_array()
        .cloned()
        .ok_or_else(|| "TypeError: 'resolved_turns' is not subscriptable".to_string())?;
    let snaps = get_attr(&tracker, "resolved_snaps")?
        .as_array()
        .cloned()
        .ok_or_else(|| "TypeError: 'resolved_snaps' is not subscriptable".to_string())?;
    let tail = |v: Vec<Value>| -> Vec<Value> {
        let start = v.len().saturating_sub(ENVELOPE_HISTORY);
        v.into_iter().skip(start).collect()
    };
    let mut payload = Map::new();
    payload.insert("level".into(), level);
    payload.insert("resolved_turns".into(), Value::Array(tail(turns)));
    payload.insert("resolved_snaps".into(), Value::Array(tail(snaps)));
    store_write_envelope(store, Value::Object(payload))
}

/// Port of `record_turn` (`tokeneconomizer/loopguard/envelope.py:194`).
///
/// `level` defaults to `"default"` in the source.
///
/// `stopped_normally` defaults to `True` in the source.
///
/// `overrides` defaults to `None` in the source.
pub fn record_turn(
    mut store: Value,
    guard: Value,
    level: Option<String>,
    stopped_normally: Option<bool>,
    overrides: Option<Value>,
) -> Result<Value, String> {
    let has_store =
        as_py_object(&store).is_some_and(|(_, a)| a.contains_key("docs") || a.contains_key("base"));
    if !has_store {
        return Err(format!(
            "AttributeError: '{}' object has no attribute 'locked'",
            py_type_name(&store)
        ));
    }
    let mut tracker = load_envelope(store.clone(), level, overrides)?;
    let cum_turns = get_attr(&guard, "cum_turns")?.clone();
    let cum_turns_i = py_as_i64(&cum_turns).unwrap_or(0);
    let aborted = py_truthy(get_attr(&guard, "aborted")?);
    let last_verify_failed = py_truthy(get_attr(&guard, "last_verify_failed")?);
    let last_verify = py_as_i64(get_attr(&guard, "last_verify")?).unwrap_or(0);
    let last_edit = py_as_i64(get_attr(&guard, "last_edit")?).unwrap_or(0);
    let stopped_ok = stopped_normally.unwrap_or(false);
    let resolved = stopped_ok
        && !aborted
        && cum_turns_i != 0
        && !(last_verify_failed && last_verify > last_edit);
    let snap = spiral_snapshot(get_attr(&guard, "whole")?)?;
    if resolved
        && py_truthy(&cum_turns)
        && let Some((_, t_attrs)) = as_py_object_mut(&mut tracker)
    {
        if let Some(arr) = t_attrs
            .get_mut("resolved_turns")
            .and_then(Value::as_array_mut)
        {
            arr.push(cum_turns);
        }
        if py_truthy(&snap)
            && let Some(arr) = t_attrs
                .get_mut("resolved_snaps")
                .and_then(Value::as_array_mut)
        {
            arr.push(snap);
        }
    }
    save_envelope(&mut store, tracker.clone())?;
    Ok(tracker)
}

// ---- state.py -----------------------------------------------------------------------------

fn canon_tool_str(name: &str) -> &str {
    match name.to_lowercase().as_str() {
        "bash" | "shell" | "powershell" => "bash",
        "read" | "view" => "view",
        "grep" => "grep",
        "glob" => "glob",
        "edit" | "multiedit" | "str_replace" | "apply_patch" => "edit",
        "write" | "create" => "create",
        _ => {
            if name.is_empty() {
                "?"
            } else {
                name
            }
        }
    }
}

/// Port of `canon_tool` (`tokeneconomizer/loopguard/state.py:49`).
pub fn canon_tool(name: Value) -> Result<Value, String> {
    if !py_truthy(&name) {
        return Ok(Value::String("?".into()));
    }
    match &name {
        Value::String(s) => Ok(Value::String(canon_tool_str(s).to_string())),
        Value::Object(o) => match is_single_marker(o) {
            Some(("$utf16", _)) => Ok(name),
            Some(("$bytes", _)) => Ok(name),
            _ => Err(format!(
                "AttributeError: '{}' object has no attribute 'lower'",
                py_type_name(&name)
            )),
        },
        _ => Err(format!(
            "AttributeError: '{}' object has no attribute 'lower'",
            py_type_name(&name)
        )),
    }
}

fn basename_str(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    let norm = p.replace('\\', "/");
    let trimmed = norm.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or("").to_string()
}

/// Port of `basename` (`tokeneconomizer/loopguard/state.py:118`).
pub fn basename(p: Value) -> Result<Value, String> {
    if !py_truthy(&p) {
        return Ok(Value::String(String::new()));
    }
    match &p {
        Value::String(s) => Ok(Value::String(basename_str(s))),
        Value::Object(o) => match is_single_marker(o) {
            Some(("$utf16", Value::Array(units))) => {
                let mut u16s: Vec<u16> = units
                    .iter()
                    .filter_map(|u| u.as_u64().and_then(|x| u16::try_from(x).ok()))
                    .map(|c| if c == b'\\' as u16 { b'/' as u16 } else { c })
                    .collect();
                while u16s.last() == Some(&(b'/' as u16)) {
                    u16s.pop();
                }
                let start = u16s
                    .iter()
                    .rposition(|&c| c == b'/' as u16)
                    .map_or(0, |i| i + 1);
                let tail = &u16s[start..];
                Ok(match String::from_utf16(tail) {
                    Ok(s) => Value::String(s),
                    Err(_) => json!({"$utf16": tail}),
                })
            }
            Some(("$bytes", _)) => {
                Err("TypeError: a bytes-like object is required, not 'str'".into())
            }
            _ => Err(format!(
                "AttributeError: '{}' object has no attribute 'replace'",
                py_type_name(&p)
            )),
        },
        _ => Err(format!(
            "AttributeError: '{}' object has no attribute 'replace'",
            py_type_name(&p)
        )),
    }
}

fn make_tuple(items: Vec<Value>) -> Value {
    let mut m = Map::new();
    m.insert("$tuple".into(), Value::Array(items));
    Value::Object(m)
}

fn parse_json_line(line: &Value) -> Option<Map<String, Value>> {
    let owned: String;
    let text: &str = match line {
        Value::String(s) => s.as_str(),
        Value::Object(o) => match is_single_marker(o) {
            Some(("$bytes", Value::Array(arr))) => {
                let bytes: Vec<u8> = arr
                    .iter()
                    .filter_map(|b| b.as_u64().map(|x| x as u8))
                    .collect();
                owned = String::from_utf8(bytes).ok()?;
                &owned
            }
            _ => return None,
        },
        _ => return None,
    };
    let parsed: Value = serde_json::from_str(text).ok()?;
    match parsed {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

fn default_pending_info() -> Value {
    json!({"name": "?", "args": {}})
}

fn truthy_or(v: Option<&Value>, fallback: Value) -> Value {
    match v {
        Some(x) if py_truthy(x) => x.clone(),
        _ => fallback,
    }
}

/// Port of `completed_calls` (`tokeneconomizer/loopguard/state.py:53`).
pub fn completed_calls(line: Value, pend: &mut Value) -> Result<Value, String> {
    let Some(ev) = parse_json_line(&line) else {
        return Ok(Value::Array(Vec::new()));
    };
    let t = ev.get("type").and_then(Value::as_str);
    let mut out: Vec<Value> = Vec::new();
    match t {
        Some("item.completed") => {
            let item = truthy_or(ev.get("item"), Value::Object(Map::new()));
            let item_obj = item.as_object().ok_or_else(|| {
                format!(
                    "AttributeError: '{}' object has no attribute 'get'",
                    py_type_name(&item)
                )
            })?;
            match item_obj.get("type").and_then(Value::as_str) {
                Some("command_execution") => {
                    let mut args = Map::new();
                    args.insert(
                        "command".into(),
                        truthy_or(item_obj.get("command"), Value::String(String::new())),
                    );
                    let agg = truthy_or(
                        item_obj.get("aggregated_output"),
                        Value::String(String::new()),
                    );
                    out.push(make_tuple(vec![
                        Value::String("bash".into()),
                        Value::Object(args),
                        agg,
                    ]));
                }
                Some("file_change") => {
                    let changes = truthy_or(item_obj.get("changes"), Value::Array(Vec::new()));
                    let elems = py_iter_elements(&changes)?;
                    let mut paths = Vec::new();
                    for c in &elems {
                        if let Some(co) = c.as_object()
                            && let Some(p) = co.get("path")
                            && py_truthy(p)
                        {
                            paths.push(p.clone());
                        }
                    }
                    let first_path = paths
                        .first()
                        .cloned()
                        .unwrap_or_else(|| Value::String(String::new()));
                    let mut args = Map::new();
                    args.insert("path".into(), first_path);
                    args.insert("paths".into(), Value::Array(paths));
                    args.insert("changes".into(), changes);
                    out.push(make_tuple(vec![
                        Value::String("edit".into()),
                        Value::Object(args),
                        Value::String(String::new()),
                    ]));
                }
                _ => {}
            }
            return Ok(Value::Array(out));
        }
        Some("tool.execution_start") => {
            let empty = Map::new();
            let d = ev.get("data").and_then(Value::as_object).unwrap_or(&empty);
            let call_id = d.get("toolCallId").cloned().unwrap_or(Value::Null);
            let mut info = Map::new();
            info.insert(
                "name".into(),
                d.get("toolName").cloned().unwrap_or(Value::Null),
            );
            info.insert(
                "args".into(),
                truthy_or(d.get("arguments"), Value::Object(Map::new())),
            );
            py_dict_set(pend, call_id, Value::Object(info))?;
            return Ok(Value::Array(out));
        }
        Some("tool.execution_complete") => {
            let empty = Map::new();
            let d = ev.get("data").and_then(Value::as_object).unwrap_or(&empty);
            let call_id = d.get("toolCallId").cloned().unwrap_or(Value::Null);
            let info = py_dict_pop(pend, &call_id, default_pending_info())?;
            let res = truthy_or(d.get("result"), Value::Object(Map::new()));
            let c = if let Some(ro) = res.as_object() {
                ro.get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            } else {
                String::new()
            };
            let info_name = py_subscript_str(&info, "name")?;
            let info_args = match info.as_object() {
                Some(io) => truthy_or(io.get("args"), Value::Object(Map::new())),
                None => {
                    return Err(format!(
                        "AttributeError: '{}' object has no attribute 'get'",
                        py_type_name(&info)
                    ));
                }
            };
            out.push(make_tuple(vec![
                canon_tool(info_name)?,
                info_args,
                Value::String(c),
            ]));
            return Ok(Value::Array(out));
        }
        Some("assistant") => {
            let msg = truthy_or(ev.get("message"), Value::Object(Map::new()));
            let msg_obj = msg.as_object().ok_or_else(|| {
                format!(
                    "AttributeError: '{}' object has no attribute 'get'",
                    py_type_name(&msg)
                )
            })?;
            let content = truthy_or(msg_obj.get("content"), Value::Array(Vec::new()));
            for b in py_iter_elements(&content)? {
                if let Some(bo) = b.as_object()
                    && bo.get("type").and_then(Value::as_str) == Some("tool_use")
                {
                    let id = bo.get("id").cloned().unwrap_or(Value::Null);
                    let mut info = Map::new();
                    info.insert(
                        "name".into(),
                        bo.get("name").cloned().unwrap_or(Value::Null),
                    );
                    info.insert(
                        "args".into(),
                        truthy_or(bo.get("input"), Value::Object(Map::new())),
                    );
                    py_dict_set(pend, id, Value::Object(info))?;
                }
            }
            return Ok(Value::Array(out));
        }
        Some("user") => {
            let msg = truthy_or(ev.get("message"), Value::Object(Map::new()));
            let msg_obj = msg.as_object().ok_or_else(|| {
                format!(
                    "AttributeError: '{}' object has no attribute 'get'",
                    py_type_name(&msg)
                )
            })?;
            let content = truthy_or(msg_obj.get("content"), Value::Array(Vec::new()));
            for b in py_iter_elements(&content)? {
                if let Some(bo) = b.as_object()
                    && bo.get("type").and_then(Value::as_str) == Some("tool_result")
                {
                    let id = bo.get("tool_use_id").cloned().unwrap_or(Value::Null);
                    let info = py_dict_pop(pend, &id, default_pending_info())?;
                    let c = match bo.get("content") {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Array(blocks)) => {
                            let mut parts = Vec::new();
                            for x in blocks {
                                if let Some(xo) = x.as_object() {
                                    match xo.get("text") {
                                        None => parts.push(String::new()),
                                        Some(Value::String(s)) => parts.push(s.clone()),
                                        Some(other) => {
                                            return Err(format!(
                                                "TypeError: sequence item: expected str instance, {} found",
                                                py_type_name(other)
                                            ));
                                        }
                                    }
                                }
                            }
                            parts.join("\n")
                        }
                        _ => String::new(),
                    };
                    let info_name = py_subscript_str(&info, "name")?;
                    let info_args = match info.as_object() {
                        Some(io) => truthy_or(io.get("args"), Value::Object(Map::new())),
                        None => {
                            return Err(format!(
                                "AttributeError: '{}' object has no attribute 'get'",
                                py_type_name(&info)
                            ));
                        }
                    };
                    out.push(make_tuple(vec![
                        canon_tool(info_name)?,
                        info_args,
                        Value::String(c),
                    ]));
                }
            }
            return Ok(Value::Array(out));
        }
        _ => {}
    }
    Ok(Value::Array(out))
}

// ---- shlex (CPython shlex.shlex faithful port) --------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShlexEscaped {
    Word,
    Quote(char),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShlexState {
    Space,
    Word,
    Punct,
    Quote(char),
    Escape(ShlexEscaped),
    Eof,
}

fn is_shlex_wordchar(c: char, posix: bool, punctuation_chars: &str) -> bool {
    if punctuation_chars.contains(c) {
        return false;
    }
    if c.is_ascii_alphanumeric() || c == '_' {
        return true;
    }
    if posix
        && matches!(
            c,
            'ß' | 'à'..='ö' | 'ø'..='ÿ' | 'À'..='Ö' | 'Ø'..='Þ'
        )
    {
        return true;
    }
    !punctuation_chars.is_empty() && matches!(c, '~' | '-' | '.' | '/' | '*' | '?' | '=')
}

fn shlex_lex(
    text: &str,
    posix: bool,
    comments: bool,
    whitespace: &str,
    punctuation_chars: &str,
    whitespace_split: bool,
) -> Result<Vec<String>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos: usize = 0;
    let mut state = ShlexState::Space;
    let mut pushback_chars: Vec<char> = Vec::new();
    let mut pushback_tokens: VecDeque<String> = VecDeque::new();
    let mut out = Vec::new();
    let commenters = if comments { "#" } else { "" };

    loop {
        if let Some(tok) = pushback_tokens.pop_front() {
            out.push(tok);
            continue;
        }
        let mut quoted = false;
        let mut token = String::new();
        loop {
            let nextchar: Option<char> =
                if !punctuation_chars.is_empty() && !pushback_chars.is_empty() {
                    pushback_chars.pop()
                } else if pos < chars.len() {
                    let c = chars[pos];
                    pos += 1;
                    Some(c)
                } else {
                    None
                };
            match state {
                ShlexState::Eof => {
                    token.clear();
                    break;
                }
                ShlexState::Space => match nextchar {
                    None => {
                        state = ShlexState::Eof;
                        break;
                    }
                    Some(c) if whitespace.contains(c) => {
                        if !token.is_empty() || (posix && quoted) {
                            break;
                        }
                    }
                    Some(c) if commenters.contains(c) => {
                        while pos < chars.len() {
                            let ch = chars[pos];
                            pos += 1;
                            if ch == '\n' {
                                break;
                            }
                        }
                    }
                    Some('\\') if posix => {
                        state = ShlexState::Escape(ShlexEscaped::Word);
                    }
                    Some(c) if is_shlex_wordchar(c, posix, punctuation_chars) => {
                        token.push(c);
                        state = ShlexState::Word;
                    }
                    Some(c) if punctuation_chars.contains(c) => {
                        token.push(c);
                        state = ShlexState::Punct;
                    }
                    Some(c @ ('\'' | '"')) => {
                        if !posix {
                            token.push(c);
                        }
                        state = ShlexState::Quote(c);
                    }
                    Some(c) if whitespace_split => {
                        token.push(c);
                        state = ShlexState::Word;
                    }
                    Some(c) => {
                        token.push(c);
                        break;
                    }
                },
                ShlexState::Quote(q) => {
                    quoted = true;
                    match nextchar {
                        None => return Err("ValueError: No closing quotation".into()),
                        Some(c) if c == q => {
                            if !posix {
                                token.push(c);
                                state = ShlexState::Space;
                                break;
                            }
                            state = ShlexState::Word;
                        }
                        Some('\\') if posix && q == '"' => {
                            state = ShlexState::Escape(ShlexEscaped::Quote(q));
                        }
                        Some(c) => token.push(c),
                    }
                }
                ShlexState::Escape(esc_state) => match nextchar {
                    None => return Err("ValueError: No escaped character".into()),
                    Some(c) => {
                        if let ShlexEscaped::Quote(q) = esc_state
                            && c != '\\'
                            && c != q
                        {
                            token.push('\\');
                        }
                        token.push(c);
                        state = match esc_state {
                            ShlexEscaped::Word => ShlexState::Word,
                            ShlexEscaped::Quote(q) => ShlexState::Quote(q),
                        };
                    }
                },
                ShlexState::Word | ShlexState::Punct => match nextchar {
                    None => {
                        state = ShlexState::Eof;
                        break;
                    }
                    Some(c) if whitespace.contains(c) => {
                        state = ShlexState::Space;
                        if !token.is_empty() || (posix && quoted) {
                            break;
                        }
                    }
                    Some(c) if commenters.contains(c) => {
                        while pos < chars.len() {
                            let ch = chars[pos];
                            pos += 1;
                            if ch == '\n' {
                                break;
                            }
                        }
                        if posix {
                            state = ShlexState::Space;
                            if !token.is_empty() || quoted {
                                break;
                            }
                        }
                    }
                    Some(c) if state == ShlexState::Punct => {
                        if punctuation_chars.contains(c) {
                            token.push(c);
                        } else {
                            if !whitespace.contains(c) {
                                pushback_chars.push(c);
                            }
                            state = ShlexState::Space;
                            break;
                        }
                    }
                    Some(c @ ('\'' | '"')) if posix => {
                        state = ShlexState::Quote(c);
                    }
                    Some('\\') if posix => {
                        state = ShlexState::Escape(ShlexEscaped::Word);
                    }
                    Some(c)
                        if is_shlex_wordchar(c, posix, punctuation_chars)
                            || matches!(c, '\'' | '"')
                            || (whitespace_split && !punctuation_chars.contains(c)) =>
                    {
                        token.push(c);
                    }
                    Some(c) => {
                        if !punctuation_chars.is_empty() {
                            pushback_chars.push(c);
                        } else {
                            pushback_tokens.push_front(c.to_string());
                        }
                        state = ShlexState::Space;
                        if !token.is_empty() || (posix && quoted) {
                            break;
                        }
                    }
                },
            }
        }
        if (posix && !quoted && token.is_empty()) || (!posix && token.is_empty()) {
            break;
        }
        out.push(token);
    }
    Ok(out)
}

fn shlex_split(cmd: &str) -> Result<Vec<String>, String> {
    shlex_lex(cmd, true, false, " \t\r\n", "", true)
}

// ---- shell_edits.py -----------------------------------------------------------------------

fn heredoc_start_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(?<!<)<<(?!<)-?\s*(['\x22]?)([A-Za-z_]\w*)\1")
}

fn source_file_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(
        &RE,
        r"(?i)\.(?:py|pyi|pyx|pxd|js|jsx|mjs|cjs|ts|tsx|rs|go|java|kt|kts|scala|c|cc|cpp|cxx|h|hh|hpp|rb|php|cs|swift|m|mm|sh|bash|zsh|lua|jl|ex|exs|erl|hs|ml|clj|sql|toml|ya?ml|json|cfg|ini|conf|md|rst|html?|css|scss|vue|svelte|xml|gradle|properties|in)(?=\n?\z)",
    )
}

fn python_cmd_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(?:^|[\s/;&|(])python\d?(?:\.\d+)?\b")
}

fn py_open_lit_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(
        &RE,
        r"open\(\s*(['\x22])([^'\x22\n]+)\1\s*,\s*(['\x22])([^'\x22]*)\3",
    )
}

fn py_open_var_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"open\(\s*([A-Za-z_]\w*)\s*,\s*(['\x22])([^'\x22]*)\2")
}

fn py_write_path_lit_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(
        &RE,
        r"(?:pathlib\.)?Path\(\s*(['\x22])([^'\x22\n]+)\1\s*\)\.write_(?:text|bytes)\(",
    )
}

fn py_write_path_var_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"\b([A-Za-z_]\w*)\.write_(?:text|bytes)\(")
}

fn patch_file_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(?m)^\*\*\* (?:Update|Add|Delete) File:\s*(.+?)\s*$")
}

fn sed_inplace_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"\A(?:-[a-zA-Z]*i|--in-place)")
}

fn env_assign_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"\A\w+=")
}

fn py_quote_lit_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"['\x22]([^'\x22\n]+)['\x22]")
}

fn not_scratch(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with("/dev/")
        && !path.starts_with("/proc/")
        && !path.starts_with("/tmp/")
}

fn unquote_word(t: &str) -> String {
    let bytes = t.as_bytes();
    if bytes.len() >= 2 && bytes[0] == bytes[bytes.len() - 1] && matches!(bytes[0], b'\'' | b'"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn split_heredocs(cmd: &str) -> Result<(String, Vec<String>), String> {
    let re = heredoc_start_re()?;
    let mut shell: Vec<&str> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();
    let mut tag: Option<String> = None;
    let mut body: Vec<&str> = Vec::new();
    for line in cmd.split('\n') {
        if let Some(ref end_tag) = tag {
            if py_strip(line) == end_tag.as_str() {
                bodies.push(body.join("\n"));
                tag = None;
                body.clear();
            } else {
                body.push(line);
            }
            continue;
        }
        shell.push(line);
        if let Some(caps) = re
            .captures(line)
            .map_err(|e| format!("RuntimeError: regex: {e}"))?
            && let Some(g) = caps.get(2)
        {
            tag = Some(g.as_str().to_string());
        }
    }
    if tag.is_some() {
        bodies.push(body.join("\n"));
    }
    Ok((shell.join("\n"), bodies))
}

fn shell_tokens(text: &str) -> Result<Vec<String>, String> {
    shlex_lex(text, false, true, " \t\r", "();<>|&\n", true)
}

fn is_shell_op(t: &str) -> bool {
    matches!(
        t,
        "&&" | "||" | ";" | ";;" | "|" | "|&" | "&" | "\n" | "(" | ")"
    )
}

fn is_shell_out(t: &str) -> bool {
    matches!(t, ">" | ">>" | ">|" | "&>" | "&>>")
}

fn is_shell_skip(t: &str) -> bool {
    matches!(t, "<" | "<<" | "<<<" | "<&" | ">&" | "<>")
}

fn is_py_isdigit(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '\u{00b2}' | '\u{00b3}' | '\u{00b9}'))
}

fn shell_commands(shell: &str) -> (Vec<Vec<String>>, Vec<String>) {
    let streams: Vec<Vec<String>> = match shell_tokens(shell) {
        Ok(toks) => vec![toks],
        Err(_) => {
            let mut s = Vec::new();
            for line in shell.split('\n') {
                if let Ok(mut toks) = shell_tokens(line) {
                    toks.push("\n".to_string());
                    s.push(toks);
                }
            }
            s
        }
    };
    let mut cmds = Vec::new();
    let mut writes = Vec::new();
    for toks in streams {
        let mut cur: Vec<String> = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            let t = toks[i].as_str();
            if is_shell_op(t) {
                if !cur.is_empty() {
                    cmds.push(std::mem::take(&mut cur));
                }
            } else if is_shell_out(t) || is_shell_skip(t) {
                if cur.last().is_some_and(|last| is_py_isdigit(last)) {
                    cur.pop();
                }
                if is_shell_out(t) && i + 1 < toks.len() && !is_shell_op(&toks[i + 1]) {
                    writes.push(unquote_word(&toks[i + 1]));
                }
                i += 1;
            } else {
                cur.push(unquote_word(t));
            }
            i += 1;
        }
        if !cur.is_empty() {
            cmds.push(cur);
        }
    }
    (cmds, writes)
}

fn short_script_flag(t: &str, script_letters: &str, stop_letters: &str) -> Option<&'static str> {
    if t.starts_with("--") || t.chars().count() < 2 {
        return None;
    }
    let mut chars = t.chars();
    let _ = chars.next();
    while let Some(c) = chars.next() {
        if stop_letters.contains(c) {
            return None;
        }
        if script_letters.contains(c) {
            return Some(if chars.as_str().is_empty() {
                "next"
            } else {
                "inline"
            });
        }
    }
    None
}

fn sed_script_flag(t: &str) -> Option<&'static str> {
    if matches!(t, "--expression" | "--file") {
        return Some("next");
    }
    if t.starts_with("--expression=") || t.starts_with("--file=") {
        return Some("inline");
    }
    short_script_flag(t, "ef", "i")
}

const PERL_VALUE_LETTERS: &str = "IMmxdDCF";

fn perl_script_flag(t: &str) -> Option<&'static str> {
    short_script_flag(t, "eE", "iIMmxdDCF")
}

fn perl_inplace_flag(t: &str) -> bool {
    if !t.starts_with('-') || t.starts_with("--") {
        return false;
    }
    for c in t.chars().skip(1) {
        if c == 'i' {
            return true;
        }
        if matches!(c, 'e' | 'E') || PERL_VALUE_LETTERS.contains(c) {
            return false;
        }
    }
    false
}

fn inplace_files<F, G>(tokens: &[String], inplace_flag: F, script_flag: G) -> Vec<String>
where
    F: Fn(&str) -> bool,
    G: Fn(&str) -> Option<&'static str>,
{
    if tokens.len() <= 1 || !tokens[1..].iter().any(|t| inplace_flag(t)) {
        return Vec::new();
    }
    let mut files = Vec::new();
    let mut have_script = false;
    let mut skip = false;
    for t in &tokens[1..] {
        if skip {
            skip = false;
            have_script = true;
            continue;
        }
        if t.is_empty() || t.starts_with('-') {
            let where_ = if t.is_empty() { None } else { script_flag(t) };
            match where_ {
                Some("next") => skip = true,
                Some("inline") => have_script = true,
                _ => {}
            }
            continue;
        }
        if !have_script {
            have_script = true;
            continue;
        }
        files.push(t.clone());
    }
    files
}

fn mode_writes(mode: &str) -> bool {
    mode.chars().any(|c| matches!(c, 'w' | 'a' | 'x' | '+'))
}

fn py_writes(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for caps in py_open_lit_re()?.captures_iter(text) {
        let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
        if let (Some(path), Some(mode)) = (caps.get(2), caps.get(4))
            && mode_writes(mode.as_str())
        {
            out.push(path.as_str().to_string());
        }
    }
    let mut variables = Vec::new();
    for caps in py_open_var_re()?.captures_iter(text) {
        let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
        if let (Some(var), Some(mode)) = (caps.get(1), caps.get(3))
            && mode_writes(mode.as_str())
        {
            variables.push(var.as_str().to_string());
        }
    }
    for caps in py_write_path_lit_re()?.captures_iter(text) {
        let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
        if let Some(path) = caps.get(2) {
            out.push(path.as_str().to_string());
        }
    }
    for caps in py_write_path_var_re()?.captures_iter(text) {
        let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
        if let Some(var) = caps.get(1) {
            variables.push(var.as_str().to_string());
        }
    }
    let quote_re = py_quote_lit_re()?;
    for var in dedup_preserve_order(variables) {
        let esc = fancy_regex::escape(&var);
        let assign_re = Regex::new(&format!(
            r"\b{esc}\s*=\s*(?:(?:pathlib\.)?Path\(\s*)?(['\x22])([^'\x22\n]+)\1"
        ))
        .map_err(|e| format!("RuntimeError: regex: {e}"))?;
        let loop_re = Regex::new(&format!(r"\bfor\s+{esc}\s+in\s+[\[(]([^\])]*)[\])]"))
            .map_err(|e| format!("RuntimeError: regex: {e}"))?;
        let mut paths = Vec::new();
        for caps in assign_re.captures_iter(text) {
            let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
            if let Some(p) = caps.get(2) {
                paths.push(p.as_str().to_string());
            }
        }
        if let Some(loop_caps) = loop_re
            .captures(text)
            .map_err(|e| format!("RuntimeError: regex: {e}"))?
            && let Some(inner) = loop_caps.get(1)
        {
            for caps in quote_re.captures_iter(inner.as_str()) {
                let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
                if let Some(p) = caps.get(1) {
                    paths.push(p.as_str().to_string());
                }
            }
        }
        if paths.is_empty() {
            out.push("(script)".to_string());
        } else {
            out.extend(paths);
        }
    }
    Ok(out)
}

fn is_git_value_opt(t: &str) -> bool {
    matches!(
        t,
        "-C" | "-c"
            | "--git-dir"
            | "--work-tree"
            | "--namespace"
            | "--config-env"
            | "--attr-source"
    )
}

fn git_args(tokens: &[String]) -> &[String] {
    let Some(first) = tokens.first() else {
        return &[];
    };
    if first.rsplit('/').next() != Some("git") {
        return &[];
    }
    let mut i = 1;
    while i < tokens.len() && tokens[i].starts_with('-') {
        i += if is_git_value_opt(&tokens[i]) { 2 } else { 1 };
    }
    if i <= tokens.len() { &tokens[i..] } else { &[] }
}

fn restored_paths(tokens: &[String]) -> Vec<String> {
    let args = git_args(tokens);
    if args.len() < 2 || !matches!(args[0].as_str(), "checkout" | "restore") {
        return Vec::new();
    }
    let rest: &[String] = if let Some(idx) = args.iter().position(|a| a == "--") {
        &args[idx + 1..]
    } else if args[0] == "restore" {
        &args[1..]
    } else {
        &[]
    };
    rest.iter()
        .filter(|t| !t.starts_with('-'))
        .cloned()
        .collect()
}

fn wrapper_value_opts(cmd: &str) -> Option<&'static [&'static str]> {
    match cmd {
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
        "timeout" => Some(&["-s", "-k", "--signal", "--kill-after"]),
        "nice" => Some(&["-n", "--adjustment"]),
        "time" => Some(&["-f", "-o", "--format", "--output"]),
        "command" | "nohup" => Some(&[]),
        _ => None,
    }
}

fn past_wrapper<'a>(tokens: &'a [String], takes_value: &[&str]) -> &'a [String] {
    let mut i = 1;
    while i < tokens.len() && tokens[i].starts_with('-') {
        let t = tokens[i].as_str();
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
        let char_len = t.chars().count();
        for (idx, letter) in t.chars().skip(1).enumerate() {
            let flag = format!("-{letter}");
            if takes_value.contains(&flag.as_str()) {
                if idx + 2 == char_len {
                    i += 1;
                }
                break;
            }
        }
    }
    if tokens.first().map(String::as_str) == Some("timeout") {
        i += 1;
    }
    if i <= tokens.len() { &tokens[i..] } else { &[] }
}

fn bare_commands(cmds: &[Vec<String>]) -> Result<Vec<Vec<String>>, String> {
    let env_re = env_assign_re()?;
    let mut out = Vec::new();
    for cmd in cmds {
        let mut slice: &[String] = cmd.as_slice();
        while !slice.is_empty() {
            if let Some(opts) = wrapper_value_opts(&slice[0]) {
                slice = past_wrapper(slice, opts);
            } else if slice[0] == "rtk" && slice.len() > 1 {
                slice = if slice[1] == "proxy" && slice.len() > 2 {
                    &slice[2..]
                } else {
                    &slice[1..]
                };
            } else if re_is_match(env_re, &slice[0])? {
                slice = &slice[1..];
            } else {
                break;
            }
        }
        if !slice.is_empty() {
            out.push(slice.to_vec());
        }
    }
    Ok(out)
}

fn value_as_cmd_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => match is_single_marker(o) {
            Some(("$utf16", Value::Array(units))) => {
                let u16s: Vec<u16> = units
                    .iter()
                    .filter_map(|u| u.as_u64().and_then(|x| u16::try_from(x).ok()))
                    .collect();
                Some(String::from_utf16_lossy(&u16s))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Port of `shell_revert_targets` (`tokeneconomizer/loopguard/shell_edits.py:283`).
pub fn shell_revert_targets(cmd: Value) -> Result<Value, String> {
    let Some(s) = value_as_cmd_str(&cmd) else {
        return Ok(Value::Array(Vec::new()));
    };
    if py_strip(&s).is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let (shell, _) = split_heredocs(&s)?;
    let (cmds, _) = shell_commands(&shell);
    let mut names = Vec::new();
    for tokens in bare_commands(&cmds)? {
        for p in restored_paths(&tokens) {
            if not_scratch(&p) {
                names.push(basename_str(&p));
            }
        }
    }
    Ok(Value::Array(
        dedup_preserve_order(names)
            .into_iter()
            .map(Value::String)
            .collect(),
    ))
}

/// Port of `shell_edit_targets` (`tokeneconomizer/loopguard/shell_edits.py:295`).
pub fn shell_edit_targets(cmd: Value) -> Result<Value, String> {
    let Some(s) = value_as_cmd_str(&cmd) else {
        return Ok(Value::Array(Vec::new()));
    };
    if py_strip(&s).is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    let src_re = source_file_re()?;
    let sed_re = sed_inplace_re()?;
    let patch_re = patch_file_re()?;
    let (shell, bodies) = split_heredocs(&s)?;
    let (cmds, writes) = shell_commands(&shell);
    let mut found = Vec::new();
    for w in writes {
        if re_is_match(src_re, &w)? {
            found.push(w);
        }
    }
    for tokens in bare_commands(&cmds)? {
        let head = tokens[0].rsplit('/').next().unwrap_or("");
        match head {
            "sed" => {
                found.extend(inplace_files(
                    &tokens,
                    |t| re_is_match(sed_re, t).unwrap_or(false),
                    sed_script_flag,
                ));
            }
            "perl" => {
                found.extend(inplace_files(&tokens, perl_inplace_flag, perl_script_flag));
            }
            "tee" => {
                for t in &tokens[1..] {
                    if !t.starts_with('-') && re_is_match(src_re, t)? {
                        found.push(t.clone());
                    }
                }
            }
            "apply_patch" => {
                let mut combined = bodies.clone();
                combined.push(tokens[1..].join(" "));
                let hay = combined.join("\n");
                let mut matched = Vec::new();
                for caps in patch_re.captures_iter(&hay) {
                    let caps = caps.map_err(|e| format!("RuntimeError: regex: {e}"))?;
                    if let Some(f) = caps.get(1) {
                        matched.push(f.as_str().to_string());
                    }
                }
                if matched.is_empty() {
                    found.push("(patch)".to_string());
                } else {
                    found.extend(matched);
                }
            }
            "patch" => found.push("(patch)".to_string()),
            _ if git_args(&tokens).first().map(String::as_str) == Some("apply") => {
                found.push("(patch)".to_string());
            }
            _ => found.extend(restored_paths(&tokens)),
        }
    }
    if re_is_match(python_cmd_re()?, &shell)? {
        let mut all = Vec::with_capacity(bodies.len() + 1);
        all.push(shell);
        all.extend(bodies);
        found.extend(py_writes(&all.join("\n"))?);
    }
    let names: Vec<String> = found
        .into_iter()
        .filter(|p| p.starts_with('(') || not_scratch(p))
        .map(|p| {
            if p.starts_with('(') {
                p
            } else {
                basename_str(&p)
            }
        })
        .collect();
    Ok(Value::Array(
        dedup_preserve_order(names)
            .into_iter()
            .map(Value::String)
            .collect(),
    ))
}

/// Port of `fold_shell_edits` (`tokeneconomizer/loopguard/shell_edits.py:325`).
pub fn fold_shell_edits(st: &mut Value, names: Value) -> Result<(), String> {
    let items = py_iter_elements(&names)?;
    for b in items {
        let err_order = format!(
            "AttributeError: '{}' object has no attribute 'edit_order'",
            py_type_name(st)
        );
        let Some((cls, attrs)) = as_py_object_mut(st) else {
            return Err(err_order);
        };
        let order = attrs.get_mut("edit_order").ok_or_else(|| {
            format!("AttributeError: '{cls}' object has no attribute 'edit_order'")
        })?;
        match order.as_array_mut() {
            Some(arr) => arr.push(b.clone()),
            None => {
                return Err(format!(
                    "AttributeError: '{}' object has no attribute 'append'",
                    py_type_name(order)
                ));
            }
        }
        let counts = attrs.get_mut("edit_counts").ok_or_else(|| {
            format!("AttributeError: '{cls}' object has no attribute 'edit_counts'")
        })?;
        let cur = if is_any_dict(counts) {
            py_dict_entries(counts)?
                .into_iter()
                .find(|(k, _)| py_key_eq(k, &b))
                .map(|(_, v)| v)
                .unwrap_or_else(|| json!(0))
        } else {
            return Err(format!(
                "AttributeError: '{}' object has no attribute 'get'",
                py_type_name(counts)
            ));
        };
        let next = py_as_i64(&cur).ok_or_else(|| {
            format!(
                "TypeError: unsupported operand type(s) for +: '{}' and 'int'",
                py_type_name(&cur)
            )
        })? + 1;
        py_dict_set(counts, b, json!(next))?;
    }
    if py_truthy(&names) {
        let err_recent = format!(
            "AttributeError: '{}' object has no attribute 'recent'",
            py_type_name(st)
        );
        let Some((cls, attrs)) = as_py_object_mut(st) else {
            return Err(err_recent);
        };
        let recent = attrs
            .get_mut("recent")
            .ok_or_else(|| format!("AttributeError: '{cls}' object has no attribute 'recent'"))?;
        if py_truthy(recent) {
            let slice: Vec<Value> = match &names {
                Value::Array(a) => a.iter().take(4).cloned().collect(),
                Value::String(s) => s
                    .chars()
                    .take(4)
                    .map(|c| Value::String(c.to_string()))
                    .collect(),
                Value::Object(o) => match is_single_marker(o) {
                    Some(("$tuple", Value::Array(a))) => a.iter().take(4).cloned().collect(),
                    Some(("$set", _)) => {
                        return Err("TypeError: 'set' object is not subscriptable".into());
                    }
                    _ => return Err("TypeError: unhashable type: 'slice'".into()),
                },
                _ => {
                    return Err(format!(
                        "TypeError: '{}' object is not subscriptable",
                        py_type_name(&names)
                    ));
                }
            };
            let total_len = match &names {
                Value::Array(a) => a.len(),
                Value::String(s) => s.chars().count(),
                Value::Object(o) => match is_single_marker(o) {
                    Some(("$tuple", Value::Array(a))) => a.len(),
                    _ => 0,
                },
                _ => 0,
            };
            let mut joined = Vec::with_capacity(slice.len());
            for x in slice {
                match x {
                    Value::String(s) => joined.push(s),
                    other => {
                        return Err(format!(
                            "TypeError: sequence item: expected str instance, {} found",
                            py_type_name(&other)
                        ));
                    }
                }
            }
            let shown = format!(
                "{}{}",
                joined.join(", "),
                if total_len > 4 { ", ..." } else { "" }
            );
            if let Some(arr) = recent.as_array_mut()
                && let Some(last) = arr.last_mut()
            {
                let last_str = match &*last {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                *last = Value::String(format!("{last_str}  [edits {shown}]"));
            }
        }
    }
    Ok(())
}

// ---- turn.py ------------------------------------------------------------------------------

const RTK_WORDS: &str = r"rtk(?:\s+proxy)?";
const MAKE_VALUE: &str = r"(?:\$\s*\w+|[^\s\-]\S*)";
const JS_RUNNERS: &str = r"(?:jest|vitest|mocha|ava|playwright\s+test)";

fn options_pattern(value: &str) -> String {
    format!(r"(?-i:(?:\s+(?:{value}\s+{MAKE_VALUE}|(?!{value}\s)-[-\w]+(?:=(?:\$\s*\w+|\S*))?))*)")
}

fn verify_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    RE.get_or_init(|| {
        let python = r"python\d?(?:\.\d+)?(?-i:(?:\s+(?:-[bBdEiIOPqsSuvx]+|-[WX]\s*[^\s\-]\S*))*)";
        let gradle_exclude = r"(?-i:-x|--exclude-task)";
        let gradle_tasks = format!(
            r"(?:\s+(?:{gradle_exclude}\s+\S+|(?!{gradle_exclude}\s)\S+))*\s+"
        );
        let unless_mvn_skips = r"(?![^;&|\n]*\s(?-i:(?:-D\s*|--define[=\s]\s*)(?:skipTests|maven\.test\.skip(?:\.exec)?)(?:=(?i:true))?)(?!\S))";
        let npm_test = format!(
            r"npm{}\s+(?:(?:run(?:-script)?\s+)?test|t|tst)",
            options_pattern(r"(?:-[wC]|--(?:workspace|prefix|loglevel|script-shell|userconfig))")
        );
        let pnpm_test = format!(
            r"pnpm{}\s+(?:(?:run\s+)?test|t|tst|(?:exec\s+)?{JS_RUNNERS})",
            options_pattern(
                r"(?:-[FC]|--(?:filter|filter-prod|dir|workspace-packages|env-file|reporter|loglevel|test-pattern|changed-files-ignore-pattern))"
            )
        );
        let yarn_test = format!(
            r"yarn{}(?:\s+workspace\s+{MAKE_VALUE})?\s+(?:run\s+)?(?:test|{JS_RUNNERS})",
            options_pattern(r"--cwd")
        );
        let pat = format!(
            r"(?i)\A(?:^|[\s;&|(])(?:(?:~?/)?(?:[\w.\-]+/)*{python}\s+)?(?:~?/)?(?:[\w.\-]+/)*(?:pytest|py\.test|tox|nox|{python}\s+-m\s+(?:pytest|unittest|tox|nox)|(?:-m\s+)?coverage\s+run(?:\s+(?:--(?:rcfile|source|omit|include|data-file|context|concurrency|debug|save-signal)(?:=|\s+)\S+|-[-\w]+))*\s+(?:-m\s+(?:pytest|unittest)|(?:[\w.\-]+/)*(?:manage\.py\s+test|runtests(?:\.py)?))|manage\.py\s+test|runtests(?:\.py)?|{JS_RUNNERS}|{npm_test}|{pnpm_test}|{yarn_test}|bun\s+(?:run\s+)?test|go\s+test|cargo\s+(?:test|nextest)|(?:mvn|mvnw|\./mvnw){unless_mvn_skips}\s+(?:\S+\s+)*test|(?:gradle|gradlew|\./gradlew){gradle_tasks}(?!-)(?:\S*:)?test(?!:)|make(?-i:(?:\s+(?:-[CfIjloW]\s*{MAKE_VALUE}|--(?:directory|file|makefile|include-dir|jobs|load-average|old-file|assume-old|what-if|new-file|assume-new)\s+{MAKE_VALUE}|-(?![CfIoW]|[jl][^\s\-])[-\w]+(?:=(?:\$\s*\w+|\S*))?|\w+=(?:\$\s*\w+|\S*)))*)\s+(?:test|check)|trial|nosetests|{python}\s+-m\s+(?:nose|django\s+test)|ctest|rspec|phpunit|dotnet\s+test|swift\s+test|mix\s+test|rake(?:\s+\w+=\S*)*\s+(?:test|spec)(?::[\w:]+)?|rails\s+test(?::[\w:]+)?|ruby(?-i:\s+(?:-[Ir](?:\S+|\s+[^\s\-]\S*)|-C\s*\S+|-W[0-2]?(?::\S+)?|--[\w\-]+(?:=\S+)?|-[abdf-zABDF-Z]+))*\s+(?:[\w.\-~]*/)*(?:test_[\w.\-]*|[\w.\-]*_(?:test|spec))\.rb|deno\s+test|node\s+--test|bazel\s+test|(?:\./)?bin/test|hatch\s+test(?!(?:\s+(?!--(?:\s|$))\S+)*?\s+(?:--show|-[rpca]*s[rpca]*)(?:\s|$)))(?![\w.\-/])"
        );
        Regex::new(&pat).map_err(|e| format!("RuntimeError: verify regex: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn quoted_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"'[^']*'|\x22(?:\\.|[^\x22\\])*\x22")
}

fn sep_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(&&|\|\||\|&|(?<!>)\||;|\n)")
}

fn not_a_run_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(
        &RE,
        r"\s(?:-h|--help|--version|--collect-only|--co|--list\S*|--fixtures(?:-per-test)?|--funcargs|--markers|--setup-plan|--setup-only|--cache-show(?:=\S*)?)(?!\S)",
    )
}

fn prefix_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    RE.get_or_init(|| {
        let launcher_options = concat!(
            r"(?:--with(?:-editable|-requirements)?|--extra|--(?:only-|no-)?group|",
            r"--python|-p|--package|--project|--directory|--env-file|--index|",
            r"--pyproject)(?:=|\s+)[^\s-]\S*",
            r"|--|--?[A-Za-z][\w-]*(?:=\S+)?"
        );
        let pat = format!(
            concat!(
                r"\A\s*(?:(?:\w+=\S*|nohup|command(?:\s+-p)?(?:\s+--)?|",
                r"time(?:\s+(?:-[fo](?:\s+\S+|\S+)|--(?:format|output)(?:=|\s+)\S+|-[pvaq]+|--(?:portability|verbose|append|quiet)))*|",
                r"exec(?:\s+(?:-a\s*[^\s-]\S*|-[cl]+))*(?:\s+--)?|",
                r"sudo(?:\s+(?:-\w*[ugpCDRrtTU]\s*[^\s-]\S*|--(?:user|group|prompt|close-from|chdir|chroot|role|type|command-timeout|other-user)(?:=|\s+)\S+|-[-\w]*(?:=\S*)?))*|",
                r"nice(?:\s+(?:-n\s*|--adjustment(?:=|\s+))?[-+]?\d+)?|",
                r"env(?:\s+(?:(?:-[uC]|--unset|--chdir)(?:=|\s*)[^\s-]\S*|-[-\w]*))*|",
                r"timeout(?:\s+(?:-\S+|[A-Z]+|\d\S*))+|",
                r"(?:conda|mamba|micromamba)\s+run(?:\s+(?:(?:-[npr]|--name|--prefix|--root-prefix|--cwd)(?:=|\s*)[^\s-]\S*|-[-\w]*))*|",
                r"pixi\s+run(?:\s+(?:(?:-[epmws]|--(?:environment|platform|manifest-path|workspace|script|config-file|auth-file|concurrent-downloads|concurrent-solves|pinning-strategy|pypi-keyring-provider|tls-root-certs))(?:=|\s*)[^\s-]\S*|(?!-[A-Za-z]*n[A-Za-z]*(?:\s|$)|--dry-run(?:\s|$))-[-\w]*(?:=\S*)?))*|",
                r"(?:(?:uv|poetry|pipenv|pdm|hatch|rye)\s+run|npx|bunx|(?:npm|pnpm|yarn)\s+(?:exec|dlx)|bundle\s+exec|xvfb-run)(?:\s+(?:{lo}))*|",
                r"{rtk}(?=\s+\S)|",
                r"dotenv(?:\s+(?!--(?:\s|$))\S+)*\s+--)\s+)*"
            ),
            lo = launcher_options,
            rtk = RTK_WORDS,
        );
        Regex::new(&pat).map_err(|e| format!("RuntimeError: prefix regex: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn report_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"\A\s*(?:echo|printf|true|:|exit)(?:\s|$)")
}

fn drive_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(?<![\w/])[A-Za-z]:/")
}

fn exe_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"(?i)\.exe(?=\s|$)")
}

fn py_launcher_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    compile_re(&RE, r"\A(\s*)(?:\S*/)?py(?:\s+-(?:V:\S+|3\S*))?(?=\s)")
}

fn run_failed_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    RE.get_or_init(|| {
        let vstest_total = r",[ \t]+Skipped:[ \t]*\d+,[ \t]+Total:[ \t]*\d+\b";
        let mtp_counts = r"(?:[ \t]+-[ \t]+[^\r\n]+)?[ \t]*\r?\n[ \t]+total:[ \t]+\d+[ \t]*\r?\n";
        let mtp_skipped = r"[ \t]*\r?\n[ \t]+skipped:[ \t]+\d+[ \t]*\r?$";
        let parts = [
            r"\b[1-9]\d* (?:failed|errors?)\b.*\bin \d+(?:\.\d+)?s\b".to_string(),
            r"^FAILED \((?:failures|errors)=".to_string(),
            r"^tests finished:.*\b[1-9]\d* (?:failed|exceptions?)\b".to_string(),
            r"^# fail [1-9]".to_string(),
            r"^Tests:.*\b[1-9]\d* failed\b".to_string(),
            r"^\s*Tests\s+[1-9]\d* failed\b".to_string(),
            r"^\s*[1-9]\d* failing\b".to_string(),
            r"^\s*[1-9]\d* failed\s*$".to_string(),
            r"^(?:--- FAIL: |FAIL\t|FAIL$)".to_string(),
            r"^test result: FAILED".to_string(),
            format!(r"^[ \t]*Failed![ \t]+-[ \t]+Failed:[ \t]*[1-9]\d*,[ \t]+Passed:[ \t]*\d+{vstest_total}"),
            format!(r"^[ \t]*Test run summary: Failed!{mtp_counts}[ \t]+failed:[ \t]+[1-9]\d*[ \t]*\r?\n[ \t]+succeeded:[ \t]+\d+{mtp_skipped}"),
            r"\b\d+ examples?, [1-9]\d* failures?\b".to_string(),
            r"^(?:FAILURES|ERRORS)!\s*$".to_string(),
            r"^\d+% tests passed, [1-9]\d* tests failed out of \d+".to_string(),
            r"^\d+ (?:runs|tests), \d+ assertions, (?:[1-9]\d* failures, \d+ errors|\d+ failures, [1-9]\d* errors)\b".to_string(),
            r"Tests run: \d+, Failures: (?:[1-9]|0, Errors: [1-9])".to_string(),
            r"BUILD FAIL(?:URE|ED)".to_string(),
        ];
        Regex::new(&format!("(?m){}", parts.join("|")))
            .map_err(|e| format!("RuntimeError: run_failed regex: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn run_passed_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    RE.get_or_init(|| {
        let vstest_total = r",[ \t]+Skipped:[ \t]*\d+,[ \t]+Total:[ \t]*\d+\b";
        let mtp_counts = r"(?:[ \t]+-[ \t]+[^\r\n]+)?[ \t]*\r?\n[ \t]+total:[ \t]+\d+[ \t]*\r?\n";
        let mtp_skipped = r"[ \t]*\r?\n[ \t]+skipped:[ \t]+\d+[ \t]*\r?$";
        let parts = [
            r"\b\d+ passed\b.*\bin \d+(?:\.\d+)?s\b".to_string(),
            r"^OK(?: \(.*\))?\s*$".to_string(),
            r"^tests finished: \d+ passed".to_string(),
            r"^# fail 0\b".to_string(),
            r"^Tests:\s+\d+ passed".to_string(),
            r"^\s*Tests\s+\d+ passed".to_string(),
            r"^\s*\d+ passing\b".to_string(),
            r"^\s*\d+ passed \(\d+(?:\.\d+)?(?:ms|s|m|h)\)".to_string(),
            r"^ok\s+\S+\s+(?:\d+(?:\.\d+)?s|\(cached\))".to_string(),
            r"^test result: ok\.".to_string(),
            format!(r"^[ \t]*Passed![ \t]+-[ \t]+Failed:[ \t]*0,[ \t]+Passed:[ \t]*[1-9]\d*{vstest_total}"),
            format!(r"^[ \t]*Test run summary: Passed!{mtp_counts}[ \t]+failed:[ \t]+0[ \t]*\r?\n[ \t]+succeeded:[ \t]+[1-9]\d*{mtp_skipped}"),
            r"^OK, but (?:there were issues|some tests were skipped|incomplete, skipped, or risky tests)!".to_string(),
            r"^100% tests passed(?:, 0 tests failed)? out of [1-9]\d*".to_string(),
            r"\b\d+ examples?, 0 failures\b".to_string(),
            r"^\d+ (?:runs|tests), \d+ assertions, 0 failures, 0 errors\b".to_string(),
            r"BUILD SUCCESS".to_string(),
        ];
        Regex::new(&format!("(?m){}", parts.join("|")))
            .map_err(|e| format!("RuntimeError: run_passed regex: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn os_path_basename(p: &str) -> &str {
    #[cfg(windows)]
    {
        let rest =
            if p.len() >= 2 && p.as_bytes()[1] == b':' && p.as_bytes()[0].is_ascii_alphabetic() {
                &p[2..]
            } else {
                p
            };
        rest.rsplit(['/', '\\']).next().unwrap_or(rest)
    }
    #[cfg(not(windows))]
    {
        p.rsplit('/').next().unwrap_or(p)
    }
}

fn pieces(cmd: &str) -> Result<(Vec<String>, bool), String> {
    let parts = shlex_split(cmd).unwrap_or_default();
    let effective = if parts.len() >= 3
        && matches!(
            os_path_basename(&parts[0]),
            "sh" | "bash" | "zsh" | "dash" | "ksh"
        )
        && parts[1].starts_with('-')
        && parts[1].contains('c')
    {
        parts[2].as_str()
    } else {
        cmd
    };
    let (shell, _) = split_heredocs(effective)?;
    let masked = quoted_re()?.replace_all(&shell, "Q");
    let unbraced: String = masked
        .chars()
        .map(|c| {
            if matches!(c, '(' | ')' | '{' | '}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut pcs = re_split_capture(sep_re()?, &unbraced)?;
    while pcs.len() > 1 && pcs.last().is_some_and(|s| py_strip(s).is_empty()) {
        pcs.truncate(pcs.len() - 2);
    }
    Ok((pcs, shell.contains("pipefail")))
}

fn is_quiet_head(h: &str) -> bool {
    matches!(
        h,
        "cat"
            | "head"
            | "tail"
            | "less"
            | "more"
            | "wc"
            | "sort"
            | "uniq"
            | "cut"
            | "tr"
            | "nl"
            | "column"
            | "ls"
            | "tree"
            | "pwd"
            | "stat"
            | "file"
            | "du"
            | "which"
            | "type"
            | "whereis"
            | "grep"
            | "egrep"
            | "fgrep"
            | "rg"
            | "ag"
            | "jq"
            | "find"
            | "echo"
            | "printf"
            | "true"
            | ":"
            | "cd"
            | "pushd"
            | "popd"
            | "export"
            | "source"
            | "."
            | "set"
            | "sed"
            | "git"
    )
}

fn is_quiet(stage: &str) -> Result<bool, String> {
    let padded = format!("{} ", py_strip(stage));
    let stripped = prefix_re()?.replace_all(&padded, "");
    let words: Vec<&str> = stripped
        .split(is_py_space)
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return Ok(true);
    }
    let head = os_path_basename(words[0]);
    if !is_quiet_head(head) {
        return Ok(false);
    }
    if head == "git" {
        return Ok(words.len() > 1
            && matches!(
                words[1],
                "show"
                    | "diff"
                    | "log"
                    | "status"
                    | "grep"
                    | "ls-files"
                    | "blame"
                    | "rev-parse"
                    | "branch"
            ));
    }
    if head == "sed" {
        let sed_re = sed_inplace_re()?;
        for w in &words[1..] {
            if re_is_match(sed_re, w)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if head == "find" {
        return Ok(!words[1..]
            .iter()
            .any(|&w| matches!(w, "-delete" | "-exec" | "-execdir" | "-ok")));
    }
    Ok(true)
}

/// Port of `exit_status_covers` (`tokeneconomizer/loopguard/turn.py:241`).
pub fn exit_status_covers(cmd: Value) -> Result<Value, String> {
    let Some(s) = value_as_cmd_str(&cmd) else {
        return Ok(Value::Bool(false));
    };
    if py_strip(&s).is_empty() {
        return Ok(Value::Bool(false));
    }
    let (pcs, pipefail) = pieces(&s)?;
    let mut i = 0;
    while i + 1 < pcs.len() {
        let sep = pcs[i + 1].as_str();
        if sep != "&&" && !(pipefail && matches!(sep, "|" | "|&")) && !is_quiet(&pcs[i])? {
            return Ok(Value::Bool(false));
        }
        i += 2;
    }
    Ok(Value::Bool(true))
}

fn posix_spelling(stage: &str) -> Result<String, String> {
    let slashed = stage.replace('\\', "/");
    let no_drive = drive_re()?.replace_all(&slashed, "/");
    Ok(exe_re()?.replace_all(&no_drive, "").into_owned())
}

fn as_run(stage: &str) -> Result<String, String> {
    let pos = posix_spelling(stage)?;
    let no_prefix = prefix_re()?.replace_all(&pos, "");
    Ok(py_launcher_re()?
        .replace_all(&no_prefix, "${1}python")
        .into_owned())
}

fn status_rank(s: &str) -> u8 {
    match s {
        "own" => 0,
        "hidden" => 1,
        "mixed" => 2,
        _ => 0,
    }
}

/// Port of `status_of_tests` (`tokeneconomizer/loopguard/turn.py:281`).
pub fn status_of_tests(cmd: Value) -> Result<Value, String> {
    let Some(s) = value_as_cmd_str(&cmd) else {
        return Ok(Value::Null);
    };
    let (pcs, pipefail) = pieces(&s)?;
    let v_re = verify_re()?;
    let nar_re = not_a_run_re()?;
    let rep_re = report_re()?;
    let mut found: Option<&'static str> = None;
    let mut i = 0;
    while i < pcs.len() {
        let stage = &pcs[i];
        if re_is_match(v_re, &as_run(stage)?)? && !re_is_match(nar_re, stage)? {
            let mut status = "own";
            let mut j = i + 1;
            while j + 1 < pcs.len() {
                let sep = pcs[j].as_str();
                let then = pcs[j + 1].as_str();
                if sep == "&&" || (pipefail && matches!(sep, "|" | "|&")) {
                    j += 2;
                    continue;
                }
                if matches!(sep, "|" | "|&" | "||") {
                    status = "hidden";
                    break;
                }
                if !re_is_match(rep_re, then)? {
                    status = "mixed";
                    break;
                }
                status = "hidden";
                j += 2;
            }
            if found.is_none_or(|cur| status_rank(status) > status_rank(cur)) {
                found = Some(status);
            }
        }
        i += 2;
    }
    Ok(match found {
        Some(s) => Value::String(s.into()),
        None => Value::Null,
    })
}

/// Port of `runner_verdict` (`tokeneconomizer/loopguard/turn.py:373`).
pub fn runner_verdict(text: Value) -> Result<Value, String> {
    if !py_truthy(&text) {
        return Ok(Value::Null);
    }
    let Some(s) = value_as_cmd_str(&text) else {
        return Err(format!(
            "TypeError: expected string or bytes-like object, got '{}'",
            py_type_name(&text)
        ));
    };
    if re_is_match(run_failed_re()?, &s)? {
        return Ok(Value::Bool(true));
    }
    if re_is_match(run_passed_re()?, &s)? {
        return Ok(Value::Bool(false));
    }
    Ok(Value::Null)
}

/// Port of `state_to_dict` (`tokeneconomizer/loopguard/turn.py:386`).
pub fn state_to_dict(st: Value) -> Result<Value, String> {
    let mut out = Map::new();
    for k in SLOTS {
        out.insert(k.to_string(), get_attr(&st, k)?.clone());
    }
    Ok(Value::Object(out))
}

/// Port of `state_from_dict` (`tokeneconomizer/loopguard/turn.py:390`).
pub fn state_from_dict(d: Value) -> Result<Value, String> {
    if py_truthy(&d) {
        for k in SLOTS {
            if py_contains_str_key(&d, k)? {
                let _ = py_subscript_str(&d, k)?;
            }
        }
    }
    Ok(json!({"$repr": "SpiralState"}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn mock_state(
        turns: i64,
        edits: Map<String, Value>,
        errors: i64,
        test_runs: i64,
        fail_sigs: Map<String, Value>,
        repeated: i64,
    ) -> Value {
        json!({
            "$object": "SpiralState",
            "attrs": {
                "turns": turns,
                "edit_counts": Value::Object(edits),
                "edit_order": [],
                "error_outputs": errors,
                "test_runs": test_runs,
                "fail_sigs": Value::Object(fail_sigs),
                "repeated_fail_sigs": repeated,
                "recent": ["  1: $ pytest"]
            }
        })
    }

    #[test]
    fn test_scaled_and_base_thresholds() {
        let def = scaled_thresholds(Some("default".into())).unwrap();
        assert_eq!(def["min_turns"], 20);
        assert_eq!(def["envelope_margin"], 1.25);

        let agg = scaled_thresholds(Some("aggressive".into())).unwrap();
        assert_eq!(agg["nudge_on_ambiguous"], true);
        assert_eq!(agg["min_turns"], 14);

        let cons = scaled_thresholds(Some("conservative".into())).unwrap();
        assert_eq!(cons["min_turns"], 28);

        let unk = scaled_thresholds(Some("unknown".into())).unwrap();
        assert_eq!(unk, def);
        assert_eq!(scaled_thresholds(None).unwrap(), def);

        let base = base_thresholds(Some("default".into()), Some(json!({"min_turns": 5}))).unwrap();
        assert_eq!(base["min_turns"], 5);
        assert_eq!(base_thresholds(None, Some(json!({}))).unwrap(), def);
        assert!(base_thresholds(Some("default".into()), Some(json!(true))).is_err());
        assert!(base_thresholds(Some("default".into()), Some(json!("x"))).is_err());
    }

    #[test]
    fn test_gate_is_stuck_and_nudge() {
        let mut edits = Map::new();
        edits.insert("a.py".into(), json!(5));
        let mut sigs = Map::new();
        for i in 0..5 {
            sigs.insert(format!("sig{i}"), json!(1));
        }
        let st = mock_state(30, edits, 8, 3, sigs, 2);
        assert_eq!(gate_for_judge(st.clone(), None).unwrap(), json!(true));
        assert_eq!(is_stuck(st.clone(), None).unwrap(), json!(true));
        let txt = nudge_text(st).unwrap();
        let s = txt.as_str().unwrap();
        assert!(s.contains("5 edits across 1 file(s) (most to `a.py`)"));
        assert!(s.contains("3 verification(s)"));
        assert!(s.contains("2 time(s)"));
        assert!(gate_for_judge(json!({}), None).is_err());
        assert!(is_stuck(json!("x"), None).is_err());
    }

    #[test]
    fn test_canon_tool_and_basename() {
        assert_eq!(canon_tool(json!("Bash")).unwrap(), json!("bash"));
        assert_eq!(canon_tool(json!("PowerShell")).unwrap(), json!("bash"));
        assert_eq!(canon_tool(json!("Read")).unwrap(), json!("view"));
        assert_eq!(canon_tool(json!("Write")).unwrap(), json!("create"));
        assert_eq!(canon_tool(json!("MultiEdit")).unwrap(), json!("edit"));
        assert_eq!(canon_tool(json!("Custom")).unwrap(), json!("Custom"));
        assert_eq!(canon_tool(json!(null)).unwrap(), json!("?"));
        assert_eq!(canon_tool(json!([])).unwrap(), json!("?"));
        assert!(canon_tool(json!(["a"])).is_err());

        assert_eq!(
            basename(json!(r"C:\repo\pkg\mod.py")).unwrap(),
            json!("mod.py")
        );
        assert_eq!(basename(json!("dir/sub///")).unwrap(), json!("sub"));
        assert_eq!(basename(json!(null)).unwrap(), json!(""));
        assert!(basename(json!({"a": 1})).is_err());
    }

    #[test]
    fn test_completed_calls_all_schemas() {
        let mut pend = json!({});
        let line1 = json!(
            r#"{"type":"tool.execution_start","data":{"toolCallId":"c1","toolName":"Bash","arguments":{"command":"pytest"}}}"#
        );
        assert_eq!(completed_calls(line1, &mut pend).unwrap(), json!([]));
        let line2 = json!(
            r#"{"type":"tool.execution_complete","data":{"toolCallId":"c1","result":{"content":"ok"}}}"#
        );
        let res = completed_calls(line2, &mut pend).unwrap();
        assert_eq!(
            res,
            json!([{"$tuple": ["bash", {"command": "pytest"}, "ok"]}])
        );
        assert_eq!(pend, json!({}));

        let claude_use = json!(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"u1","name":"Read","input":{"file_path":"a.py"}}]}}"#
        );
        assert_eq!(completed_calls(claude_use, &mut pend).unwrap(), json!([]));
        let claude_res = json!(
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"u1","content":[{"text":"line1"},{"text":"line2"}]}]}}"#
        );
        let res2 = completed_calls(claude_res, &mut pend).unwrap();
        assert_eq!(
            res2,
            json!([{"$tuple": ["view", {"file_path": "a.py"}, "line1\nline2"]}])
        );

        let codex = json!(
            r#"{"type":"item.completed","item":{"type":"command_execution","command":"go test","aggregated_output":"ok"}}"#
        );
        let res3 = completed_calls(codex, &mut pend).unwrap();
        assert_eq!(
            res3,
            json!([{"$tuple": ["bash", {"command": "go test"}, "ok"]}])
        );
    }

    #[test]
    fn test_shell_edit_and_revert_targets() {
        assert_eq!(
            shell_edit_targets(json!("sed -i 's/a/b/' src/app.py")).unwrap(),
            json!(["app.py"])
        );
        assert_eq!(
            shell_edit_targets(json!("perl -0777pi -e 's/a/b/' lib/x.rs")).unwrap(),
            json!(["x.rs"])
        );
        assert_eq!(
            shell_edit_targets(json!("echo hi > src/main.py && echo log > out.log")).unwrap(),
            json!(["main.py"])
        );
        assert_eq!(
            shell_edit_targets(json!("python3 -c \"open('pkg/mod.py', 'w').write('x')\"")).unwrap(),
            json!(["mod.py"])
        );
        assert_eq!(
            shell_revert_targets(json!("git checkout -q -- apps/web/AGENTS.md")).unwrap(),
            json!(["AGENTS.md"])
        );
        assert_eq!(
            shell_edit_targets(json!("git checkout -q -- apps/web/AGENTS.md")).unwrap(),
            json!(["AGENTS.md"])
        );
        assert_eq!(
            shell_edit_targets(json!(
                "apply_patch <<'PATCH'\n*** Update File: a/b.py\nPATCH"
            ))
            .unwrap(),
            json!(["b.py"])
        );
    }

    #[test]
    fn test_fold_shell_edits() {
        let mut st = mock_state(1, Map::new(), 0, 0, Map::new(), 0);
        fold_shell_edits(&mut st, json!(["a.py", "b.py"])).unwrap();
        assert_eq!(st["attrs"]["edit_order"], json!(["a.py", "b.py"]));
        assert_eq!(st["attrs"]["edit_counts"], json!({"a.py": 1, "b.py": 1}));
        assert_eq!(
            st["attrs"]["recent"][0],
            json!("  1: $ pytest  [edits a.py, b.py]")
        );
        let mut plain = json!({});
        assert!(fold_shell_edits(&mut plain, json!([])).is_ok());
        assert!(fold_shell_edits(&mut plain, json!(["a.py"])).is_err());
    }

    #[test]
    fn test_exit_status_covers_and_status_of_tests() {
        assert_eq!(
            exit_status_covers(json!("npx playwright test spec.ts")).unwrap(),
            json!(true)
        );
        assert_eq!(
            exit_status_covers(json!("cd apps/web; npx vitest run a.test.ts")).unwrap(),
            json!(true)
        );
        assert_eq!(
            exit_status_covers(json!("python repro.py 2>&1 | tail -20")).unwrap(),
            json!(false)
        );
        assert_eq!(
            exit_status_covers(json!("set -o pipefail; python repro.py | tail -5")).unwrap(),
            json!(true)
        );
        assert_eq!(
            exit_status_covers(json!("sed -i 's/a/b/' x.ts; npm test")).unwrap(),
            json!(false)
        );
        assert_eq!(exit_status_covers(json!("")).unwrap(), json!(false));

        assert_eq!(
            status_of_tests(json!(
                r"C:\repo\.venv\Scripts\python.exe -m pytest tests -q"
            ))
            .unwrap(),
            json!("own")
        );
        assert_eq!(
            status_of_tests(json!("py -3.12 -m pytest tests")).unwrap(),
            json!("own")
        );
        assert_eq!(
            status_of_tests(json!("pytest -q | tail -5")).unwrap(),
            json!("hidden")
        );
        assert_eq!(
            status_of_tests(json!("pytest -q; git diff")).unwrap(),
            json!("mixed")
        );
        assert_eq!(
            status_of_tests(json!("pytest --collect-only")).unwrap(),
            json!(null)
        );
        assert_eq!(
            status_of_tests(json!("mvn test -DskipTests")).unwrap(),
            json!(null)
        );
        assert_eq!(
            status_of_tests(json!("./gradlew build -x test")).unwrap(),
            json!(null)
        );
        assert_eq!(
            status_of_tests(json!("./gradlew :app:test")).unwrap(),
            json!("own")
        );
        assert_eq!(
            status_of_tests(json!("hatch test --show")).unwrap(),
            json!(null)
        );
        assert_eq!(
            status_of_tests(json!("hatch test -- -s")).unwrap(),
            json!("own")
        );
    }

    #[test]
    fn test_runner_verdict() {
        assert_eq!(
            runner_verdict(json!("2 failed, 3 passed in 1.2s")).unwrap(),
            json!(true)
        );
        assert_eq!(
            runner_verdict(json!("5 passed in 0.4s")).unwrap(),
            json!(false)
        );
        assert_eq!(
            runner_verdict(json!("Passed!  - Failed:     0, Passed:    12, Skipped:     1, Total:    13, Duration: 1 s")).unwrap(),
            json!(false)
        );
        assert_eq!(
            runner_verdict(json!("Passed!  - Failed:     0, Passed:     0, Skipped:     1, Total:    1, Duration: 1 s")).unwrap(),
            json!(null)
        );
        assert_eq!(runner_verdict(json!(null)).unwrap(), json!(null));
        assert!(runner_verdict(json!({"a": 1})).is_err());
    }

    #[test]
    fn test_state_dict_and_envelope_roundtrip() {
        let st = mock_state(4, Map::new(), 1, 2, Map::new(), 0);
        let d = state_to_dict(st).unwrap();
        assert_eq!(d["turns"], 4);
        assert_eq!(d["test_runs"], 2);
        assert!(state_to_dict(json!("x")).is_err());

        assert_eq!(
            state_from_dict(json!(null)).unwrap(),
            json!({"$repr": "SpiralState"})
        );
        assert_eq!(
            state_from_dict(json!({"turns": 5})).unwrap(),
            json!({"$repr": "SpiralState"})
        );
        assert!(state_from_dict(json!(true)).is_err());

        let mut store = json!({"$object": "_Store", "attrs": {"docs": {}}});
        let guard = json!({
            "$object": "TurnGuard",
            "attrs": {
                "cum_turns": 10,
                "aborted": false,
                "last_verify_failed": false,
                "last_verify": 10,
                "last_edit": 5,
                "whole": mock_state(10, Map::new(), 0, 1, Map::new(), 0)
            }
        });
        let tracker = record_turn(
            store.clone(),
            guard,
            Some("default".into()),
            Some(true),
            None,
        )
        .unwrap();
        assert_eq!(tracker["attrs"]["resolved_turns"], json!([10]));
        save_envelope(&mut store, tracker.clone()).unwrap();
        let loaded = load_envelope(store, Some("default".into()), None).unwrap();
        assert_eq!(loaded["attrs"]["resolved_turns"], json!([10]));
        let thr = thresholds(loaded, Some(json!({"min_turns": 12}))).unwrap();
        assert_eq!(thr["min_turns"], 12);
    }
}
