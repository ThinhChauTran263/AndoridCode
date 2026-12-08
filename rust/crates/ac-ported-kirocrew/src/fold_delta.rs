//! The Rust port of `fold_delta.py`.


use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::js::{as_number, string_units, utf16_string};

const KIND_DELTA: &str = "delta";
const REASON_GENERATION: &str = "generation";
const REASON_SHAPE: &str = "shape";

enum PyDict<'a> {
    Plain(&'a Map<String, Value>),
    Pairs(&'a [Value]),
}

fn str_key(v: &Value, allow_empty: bool) -> Option<Vec<u16>> {
    string_units(v).filter(|u| allow_empty || !u.is_empty())
}

fn single_marker(o: &Map<String, Value>) -> Option<(&'static str, &Value)> {
    let (k, v) = (o.len() == 1).then(|| o.iter().next()).flatten()?;
    let kind = match k.as_str() {
        "$tuple" if v.is_array() => "tuple",
        "$set" if v.is_array() => "set",
        "$bytes" if v.is_array() => "bytes",
        "$utf16" if v.is_array() => "str",
        "$dict" if v.is_array() => "dict",
        "$int" if v.is_string() => "int",
        "$num" | "$float" if v.is_string() => "float",
        "$path" if v.is_string() || v.get("$bytes").is_some() => "Path",
        "$cycle" if v == &Value::Bool(true) => "object",
        _ => return None,
    };
    Some((kind, v))
}

fn is_obj_marker(o: &Map<String, Value>) -> bool {
    o.len() == 2 && o.get("$object").and_then(Value::as_str).is_some() && o.contains_key("attrs")
}

fn py_type_name(v: &Value) -> &str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(o) => single_marker(o)
            .map(|(k, _)| k)
            .or_else(|| {
                is_obj_marker(o)
                    .then(|| o.get("$object")?.as_str())
                    .flatten()
            })
            .unwrap_or("dict"),
    }
}

fn as_py_dict(v: &Value) -> Option<PyDict<'_>> {
    let Value::Object(o) = v else { return None };
    if let Some((kind, inner)) = single_marker(o) {
        return (kind == "dict")
            .then(|| inner.as_array().map(|p| PyDict::Pairs(p)))
            .flatten();
    }
    (!is_obj_marker(o)).then_some(PyDict::Plain(o))
}

fn require_dict(v: &Value) -> Result<PyDict<'_>, String> {
    as_py_dict(v).ok_or_else(|| {
        format!(
            "AttributeError: '{}' object has no attribute 'get'",
            py_type_name(v)
        )
    })
}

fn ensure_hashable(v: &Value) -> Result<(), String> {
    match py_type_name(v) {
        t @ ("list" | "set" | "dict") => Err(format!("TypeError: unhashable type: '{t}'")),
        "tuple" => v
            .get("$tuple")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .try_for_each(ensure_hashable),
        _ => Ok(()),
    }
}

fn build_dict(entries: Vec<(Value, Value)>) -> Value {
    if entries.iter().all(|(k, _)| k.is_string()) {
        Value::Object(
            entries
                .into_iter()
                .filter_map(|(k, v)| Some((k.as_str()?.to_string(), v)))
                .collect(),
        )
    } else {
        json!({ "$dict": entries.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() })
    }
}

fn pair_kv(p: &Value) -> Option<(&Value, &Value)> {
    match p.as_array()?.as_slice() {
        [k, v] => Some((k, v)),
        _ => None,
    }
}

impl<'a> PyDict<'a> {
    fn len(&self) -> usize {
        match self {
            Self::Plain(m) => m.len(),
            Self::Pairs(p) => p.len(),
        }
    }

    fn get_str(&self, key: &str) -> Option<&'a Value> {
        match self {
            Self::Plain(m) => m.get(key),
            Self::Pairs(ps) => ps
                .iter()
                .filter_map(pair_kv)
                .find_map(|(k, v)| (k.as_str() == Some(key)).then_some(v)),
        }
    }

    fn get_val(&self, key: &Value) -> Result<Option<&'a Value>, String> {
        ensure_hashable(key)?;
        Ok(match self {
            Self::Plain(m) => key.as_str().and_then(|s| m.get(s)),
            Self::Pairs(ps) => ps
                .iter()
                .filter_map(pair_kv)
                .find_map(|(k, v)| py_eq(k, key).then_some(v)),
        })
    }

    fn without_and_set(&self, drop_key: &str, set_key: &str, set_val: Value) -> Value {
        let mut entries: Vec<(Value, Value)> = match self {
            Self::Plain(m) => m
                .iter()
                .filter(|(k, _)| k.as_str() != drop_key)
                .map(|(k, v)| (Value::String(k.clone()), v.clone()))
                .collect(),
            Self::Pairs(ps) => ps
                .iter()
                .filter_map(pair_kv)
                .filter(|(k, _)| k.as_str() != Some(drop_key))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        };
        if let Some((_, slot)) = entries
            .iter_mut()
            .find(|(k, _)| k.as_str() == Some(set_key))
        {
            *slot = set_val;
        } else {
            entries.push((Value::String(set_key.into()), set_val));
        }
        build_dict(entries)
    }
}

#[derive(Clone, Copy)]
enum PyNum<'a> {
    Int(i64),
    Big(&'a str),
    Float(f64),
}

fn as_py_num(v: &Value) -> Option<PyNum<'_>> {
    match v {
        Value::Bool(b) => Some(PyNum::Int(i64::from(*b))),
        Value::Number(n) if !n.is_f64() => n.as_i64().map(PyNum::Int),
        Value::Object(o) if o.len() == 1 => {
            if let Some(s) = o.get("$int").and_then(Value::as_str) {
                return Some(s.parse::<i64>().map_or(PyNum::Big(s), PyNum::Int));
            }
            if let Some(s) = o.get("$float").and_then(Value::as_str) {
                return Some(PyNum::Float(s.parse().unwrap_or(f64::NAN)));
            }
            as_number(v).map(PyNum::Float)
        }
        _ => as_number(v).map(PyNum::Float),
    }
}

fn py_num_eq(a: PyNum<'_>, b: PyNum<'_>) -> bool {
    let min_i = i64::MIN as f64;
    let f_eq_i = |f: f64, i: i64| {
        f.is_finite() && f.fract() == 0.0 && f >= min_i && f < -min_i && (f as i64) == i
    };
    let f_eq_b = |f: f64, s: &str| {
        f.is_finite() && f.fract() == 0.0 && {
            let txt = format!("{f:.0}");
            (if txt == "-0" { "0" } else { txt.as_str() }) == s
        }
    };
    match (a, b) {
        (PyNum::Int(x), PyNum::Int(y)) => x == y,
        (PyNum::Float(x), PyNum::Float(y)) => x == y,
        (PyNum::Big(x), PyNum::Big(y)) => x == y,
        (PyNum::Int(i), PyNum::Float(f)) | (PyNum::Float(f), PyNum::Int(i)) => f_eq_i(f, i),
        (PyNum::Int(i), PyNum::Big(s)) | (PyNum::Big(s), PyNum::Int(i)) => {
            s.parse().ok() == Some(i)
        }
        (PyNum::Float(f), PyNum::Big(s)) | (PyNum::Big(s), PyNum::Float(f)) => f_eq_b(f, s),
    }
}

fn py_eq(a: &Value, b: &Value) -> bool {
    let seq_eq = |xs: &[Value], ys: &[Value]| {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| py_eq(x, y))
    };
    match (as_py_num(a), as_py_num(b)) {
        (Some(na), Some(nb)) => return py_num_eq(na, nb),
        (Some(_), None) | (None, Some(_)) => return false,
        (None, None) => {}
    }
    if let (Some(da), Some(db)) = (as_py_dict(a), as_py_dict(b)) {
        return da.len() == db.len()
            && match da {
                PyDict::Plain(ma) => ma
                    .iter()
                    .all(|(k, v)| db.get_str(k).is_some_and(|w| py_eq(v, w))),
                PyDict::Pairs(pa) => pa.iter().all(|p| {
                    pair_kv(p).is_some_and(|(k, v)| {
                        db.get_val(k).ok().flatten().is_some_and(|w| py_eq(v, w))
                    })
                }),
            };
    }
    match (a, b) {
        (Value::Array(xs), Value::Array(ys)) => seq_eq(xs, ys),
        (Value::Object(oa), Value::Object(ob)) => match (single_marker(oa), single_marker(ob)) {
            (Some(("tuple", Value::Array(xs))), Some(("tuple", Value::Array(ys)))) => {
                seq_eq(xs, ys)
            }
            (Some(("set", Value::Array(xs))), Some(("set", Value::Array(ys)))) => {
                xs.iter().all(|x| ys.iter().any(|y| py_eq(x, y)))
                    && ys.iter().all(|y| xs.iter().any(|x| py_eq(x, y)))
            }
            _ => oa == ob,
        },
        _ => a == b,
    }
}

fn py_getattr<'a>(obj: &'a Value, attr: &str) -> Option<&'a Value> {
    let Value::Object(o) = obj else { return None };
    is_obj_marker(o)
        .then(|| as_py_dict(o.get("attrs")?)?.get_str(attr))
        .flatten()
}

fn py_int_or_zero(v: Option<&Value>) -> Result<i64, String> {
    let Some(val) = v else { return Ok(0) };
    if matches!(val, Value::Null)
        || val.as_str() == Some("")
        || val.as_array().is_some_and(Vec::is_empty)
        || as_py_dict(val).is_some_and(|d| d.len() == 0)
    {
        return Ok(0);
    }
    match as_py_num(val) {
        Some(PyNum::Int(i)) => Ok(i),
        Some(PyNum::Float(f)) if f.is_finite() => Ok(f.trunc() as i64),
        Some(PyNum::Float(_)) => {
            Err("OverflowError: cannot convert float infinity to integer".into())
        }
        Some(PyNum::Big(s)) => s.parse().map_err(|_| "OverflowError: int too large".into()),
        None => val
            .as_str()
            .ok_or_else(|| {
                format!(
                    "TypeError: int() argument must be a real number, not '{}'",
                    py_type_name(val)
                )
            })?
            .trim()
            .parse()
            .map_err(|_| format!("ValueError: invalid literal for int(): {val}")),
    }
}

type IndexedWork<'a> = (Vec<Vec<u16>>, HashMap<Vec<u16>, &'a Value>);

fn index_work(value: &Value) -> Result<Option<IndexedWork<'_>>, String> {
    let Some(Value::Array(items)) = require_dict(value)?.get_str("items") else {
        return Ok(None);
    };
    let (mut order, mut by_id) = (
        Vec::with_capacity(items.len()),
        HashMap::with_capacity(items.len()),
    );
    for item in items {
        let Some(id) = as_py_dict(item)
            .and_then(|d| d.get_str("item_id"))
            .and_then(|v| str_key(v, false))
        else {
            return Ok(None);
        };
        if by_id.contains_key(&id) {
            return Ok(None);
        }
        order.push(id.clone());
        by_id.insert(id, item);
    }
    Ok(Some((order, by_id)))
}

fn generation_key(value: &Value) -> Result<Option<Vec<u16>>, String> {
    Ok(require_dict(value)?
        .get_str("conductor")
        .and_then(as_py_dict)
        .and_then(|c| c.get_str("generation"))
        .and_then(|g| str_key(g, true)))
}

/// Port of `chained` (`fold_delta.py:64`).
pub fn chained(event: serde_json::Value, held: i64) -> Result<serde_json::Value, String> {
    if py_getattr(&event, "kind").and_then(Value::as_str) == Some(KIND_DELTA) {
        let _ = py_int_or_zero(py_getattr(&event, "base_revision"))? == held;
    }
    Ok(event)
}

/// Port of `value_after` (`fold_delta.py:85`).
pub fn value_after(
    held: Option<serde_json::Value>,
    held_revision: i64,
    event: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let whole = py_getattr(&event, "value")
        .filter(|v| as_py_dict(v).is_some_and(|d| d.len() > 0))
        .cloned();
    if py_getattr(&event, "kind").and_then(Value::as_str) == Some(KIND_DELTA)
        && let Some(held_val) = held
    {
        let base = py_int_or_zero(py_getattr(&event, "base_revision"))?;
        if base == held_revision
            && base > 0
            && let Some(ops) = py_getattr(&event, "delta")
            && as_py_dict(ops).is_some()
            && let Some(applied) = apply_work(held_val, ops.clone())?
        {
            return Ok(applied);
        }
    }
    Ok(whole.unwrap_or(Value::Null))
}

/// Port of `generation_of` (`fold_delta.py:131`).
pub fn generation_of(value: serde_json::Value) -> Result<String, String> {
    match generation_key(&value)? {
        Some(units) => String::from_utf16(&units)
            .map_err(|_| "UnicodeError: lone surrogate in generation".into()),
        None => Ok(String::new()),
    }
}

/// Port of `snapshot_reason` (`fold_delta.py:141`).
pub fn snapshot_reason(
    before: serde_json::Value,
    after: serde_json::Value,
) -> Result<String, String> {
    if generation_key(&before)?.unwrap_or_default() != generation_key(&after)?.unwrap_or_default() {
        return Ok(REASON_GENERATION.into());
    }
    if index_work(&before)?.is_none() || index_work(&after)?.is_none() {
        return Ok(REASON_SHAPE.into());
    }
    Ok(String::new())
}

/// Port of `diff_work` (`fold_delta.py:154`).
pub fn diff_work(
    before: serde_json::Value,
    after: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let (ib, ia) = (index_work(&before)?, index_work(&after)?);
    let (Some((old_order, old)), Some((new_order, new))) = (ib, ia) else {
        return Err("ValueError: a work render without unique item ids has no delta".into());
    };
    let header = require_dict(&after)?.without_and_set(
        "items",
        "order",
        Value::Array(new_order.iter().map(|u| utf16_string(u)).collect()),
    );
    let changed: Vec<(Value, Value)> = new_order
        .iter()
        .filter_map(|id| {
            let &item = new.get(id)?;
            old.get(id)
                .is_none_or(|p| !py_eq(p, item))
                .then(|| (utf16_string(id), item.clone()))
        })
        .collect();
    let remove: Vec<Value> = old_order
        .iter()
        .filter(|id| !new.contains_key(*id))
        .map(|u| utf16_string(u))
        .collect();
    Ok(json!({ "header": header, "items": build_dict(changed), "remove": remove }))
}

/// Port of `apply_work` (`fold_delta.py:176`).
pub fn apply_work(
    value: serde_json::Value,
    ops: serde_json::Value,
) -> Result<Option<serde_json::Value>, String> {
    let ops_dict = require_dict(&ops)?;
    let (Some(header), Some(items), Some(remove)) = (
        ops_dict.get_str("header").and_then(as_py_dict),
        ops_dict.get_str("items").and_then(as_py_dict),
        ops_dict.get_str("remove").and_then(Value::as_array),
    ) else {
        return Ok(None);
    };
    let Some(Value::Array(order)) = header.get_str("order") else {
        return Ok(None);
    };
    let Some((_, held)) = index_work(&value)? else {
        return Ok(None);
    };
    let mut gone = HashSet::with_capacity(remove.len());
    for entry in remove {
        ensure_hashable(entry)?;
        if let Some(key) = str_key(entry, false) {
            gone.insert(key);
        }
    }
    let mut result_items = Vec::with_capacity(order.len());
    for entry in order {
        if let Some(sent) = items.get_val(entry)? {
            result_items.push(sent.clone());
        } else if let Some(key) = str_key(entry, false)
            && let Some(&kept) = held.get(&key)
            && !gone.contains(&key)
        {
            result_items.push(kept.clone());
        } else {
            return Ok(None);
        }
    }
    Ok(Some(header.without_and_set(
        "order",
        "items",
        Value::Array(result_items),
    )))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn err<T>(r: Result<T, String>) -> String {
        r.err().unwrap_or_default()
    }

    #[test]
    fn generation_and_snapshot_reason() {
        let a = json!({"conductor": {"generation": "g1"}, "items": [{"item_id": "a"}]});
        let b = json!({"conductor": {"generation": "g2"}, "items": [{"item_id": "a"}]});
        let dup = json!({"conductor": {"generation": "g1"}, "items": [{"item_id": "a"}, {"item_id": "a"}]});
        assert_eq!(generation_of(a.clone()), Ok("g1".into()));
        assert_eq!(generation_of(json!({})), Ok(String::new()));
        assert!(err(generation_of(json!(0))).starts_with("AttributeError:"));
        assert!(err(generation_of(json!({"$tuple": [1]}))).contains("'tuple'"));
        assert_eq!(snapshot_reason(a.clone(), b), Ok("generation".into()));
        assert_eq!(snapshot_reason(a.clone(), dup), Ok("shape".into()));
        assert_eq!(snapshot_reason(a.clone(), a), Ok(String::new()));
    }

    #[test]
    fn diff_and_apply_roundtrip() {
        let before = json!({"omitted": 1, "items": [{"item_id": "a", "f": true, "n": 1}, {"item_id": "b", "n": 2}, {"item_id": "old"}]});
        let after = json!({"omitted": 2, "items": [{"item_id": "a", "f": 1, "n": 1.0}, {"item_id": "b", "n": 20}, {"item_id": "new"}]});
        let ops = diff_work(before.clone(), after).unwrap();
        assert!(ops["items"].get("a").is_none());
        assert_eq!(ops["remove"], json!(["old"]));
        let applied = apply_work(before, ops).unwrap().unwrap();
        assert_eq!(applied["omitted"], json!(2));
        assert_eq!(applied["items"][1]["n"], json!(20));
        assert_eq!(applied["items"][2]["item_id"], json!("new"));
    }

    #[test]
    fn apply_work_errors_and_holes() {
        let base = json!({"items": [{"item_id": "a"}]});
        let bad_rem = json!({"header": {"order": ["a"]}, "items": {}, "remove": [[]]});
        let bad_ord = json!({"header": {"order": [[]]}, "items": {}, "remove": []});
        let hole = json!({"header": {"order": ["missing"]}, "items": {}, "remove": []});
        assert_eq!(apply_work(json!(["x"]), json!({})), Ok(None));
        assert!(err(apply_work(json!({}), json!(null))).starts_with("AttributeError:"));
        assert!(err(apply_work(base.clone(), bad_rem)).starts_with("TypeError:"));
        assert!(err(apply_work(base.clone(), bad_ord)).starts_with("TypeError:"));
        assert_eq!(apply_work(base, hole), Ok(None));
    }

    #[test]
    fn py_eq_and_event_helpers() {
        let held = json!({"items": [{"item_id": "a"}]});
        let ev = json!({"$object": "FoldAdvanced", "attrs": {"kind": "delta", "base_revision": 2, "delta": {"header": {"order": ["a"]}, "items": {}, "remove": []}}});
        let (big_i, near_f) = (
            json!(9_007_199_254_740_993_i64),
            json!(9_007_199_254_740_992.0),
        );
        let (big_s, f_1e21) = (json!({"$int": "1000000000000000000000"}), json!(1e21_f64));
        let (d1, d2) = (
            json!({"$dict": [[1, "x"], ["a", 2]]}),
            json!({"$dict": [["a", 2.0], [true, "x"]]}),
        );
        assert!(py_eq(&json!(true), &json!(1)));
        assert!(py_eq(&json!(false), &json!({"$num": "-0"})));
        assert!(!py_eq(&json!({"$num": "NaN"}), &json!({"$num": "NaN"})));
        assert!(!py_eq(&big_i, &near_f));
        assert!(py_eq(&big_s, &f_1e21));
        assert!(py_eq(&d1, &d2));
        assert_eq!(chained(json!({"a": 1}), 5), Ok(json!({"a": 1})));
        assert_eq!(
            value_after(None, 1, json!({"kind": "delta"})),
            Ok(Value::Null)
        );
        assert_eq!(value_after(Some(held.clone()), 2, ev), Ok(held));
    }
}
