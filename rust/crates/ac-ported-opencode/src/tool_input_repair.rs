//! Pure-Rust port of OpenCode tool input schema-guided repair (`plugin/tool-input-repair.ts`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::js;

const MAX_DEPTH: f64 = 6.0;
const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | ' '
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn js_typeof(v: &Value) -> &'static str {
    if js::is_undefined(v) {
        "undefined"
    } else if v.is_null() {
        "object"
    } else if v.is_boolean() {
        "boolean"
    } else if js::as_number(v).is_some() {
        "number"
    } else if js::string_units(v).is_some() {
        "string"
    } else if v
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.contains_key("$bigint"))
    {
        "bigint"
    } else {
        "object"
    }
}

fn is_record(v: &Value) -> bool {
    matches!(v, Value::Object(_)) && js_typeof(v) == "object"
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn as_js_string(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_owned());
    }
    js::string_units(v).map(|u| String::from_utf16_lossy(&u))
}

fn key_to_string(v: &Value) -> String {
    if js::is_undefined(v) {
        "undefined".to_owned()
    } else if v.is_null() {
        "null".to_owned()
    } else if let Some(b) = v.as_bool() {
        if b { "true" } else { "false" }.to_owned()
    } else if let Some(n) = js::as_number(v) {
        js::number_to_string(n)
    } else if let Some(s) = as_js_string(v) {
        s
    } else {
        "[object Object]".to_owned()
    }
}

fn decode_json_string(s: &str) -> Option<Value> {
    let mut de = serde_json::Deserializer::from_str(s);
    de.disable_recursion_limit();
    let val = <Value as serde::Deserialize>::deserialize(&mut de).ok()?;
    de.end().ok()?;
    Some(normalize_parsed_json(val))
}

fn normalize_parsed_json(v: Value) -> Value {
    match v {
        Value::Number(n) => n.as_f64().map(js::number).unwrap_or(Value::Number(n)),
        Value::Array(arr) => Value::Array(arr.into_iter().map(normalize_parsed_json).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, val)| (k, normalize_parsed_json(val)))
                .collect(),
        ),
        other => other,
    }
}

fn js_parse_number(raw: &str) -> f64 {
    let s = raw.trim_matches(is_js_ws);
    if s.is_empty() {
        return 0.0;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return f64::NAN;
        }
        return parse_radix_f64(hex, 16);
    }
    if let Some(bin) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
        if bin.is_empty() || !bin.bytes().all(|b| b == b'0' || b == b'1') {
            return f64::NAN;
        }
        return parse_radix_f64(bin, 2);
    }
    if let Some(oct) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) {
        if oct.is_empty() || !oct.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
            return f64::NAN;
        }
        return parse_radix_f64(oct, 8);
    }
    let body = s
        .strip_prefix('+')
        .or_else(|| s.strip_prefix('-'))
        .unwrap_or(s);
    if body == "Infinity" {
        return if s.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    if !is_js_decimal_literal(body) {
        return f64::NAN;
    }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

fn parse_radix_f64(digits: &str, radix: u32) -> f64 {
    if let Ok(v) = u128::from_str_radix(digits, radix) {
        return v as f64;
    }
    let base = radix as f64;
    let mut acc = 0.0f64;
    for b in digits.bytes() {
        let d = match b {
            b'0'..=b'9' => (b - b'0') as f64,
            b'a'..=b'f' => (b - b'a' + 10) as f64,
            b'A'..=b'F' => (b - b'A' + 10) as f64,
            _ => return f64::NAN,
        };
        acc = acc * base + d;
    }
    acc
}

fn is_js_decimal_literal(body: &str) -> bool {
    let bytes = body.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let (mantissa, exp) = match body.find(['e', 'E']) {
        Some(idx) => (&body[..idx], Some(&body[idx + 1..])),
        None => (body, None),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (mantissa, None),
    };
    if int_part.is_empty() && frac_part.is_none_or(str::is_empty) {
        return false;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if let Some(f) = frac_part
        && !f.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    if let Some(e) = exp {
        let e = e
            .strip_prefix('+')
            .or_else(|| e.strip_prefix('-'))
            .unwrap_or(e);
        if e.is_empty() || !e.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    true
}

fn is_safe_integer(n: f64) -> bool {
    n.is_finite() && n.fract() == 0.0 && n.abs() <= MAX_SAFE_INT
}

/// Port of `resolveToolAlias` (`tool-input-repair.ts`).
pub fn resolve_tool_alias(tool_name: String) -> Result<Option<String>, String> {
    Ok(match tool_name.as_str() {
        "bash" | "Bash" => Some("shell".to_owned()),
        _ => None,
    })
}

/// Port of `formatRepairNote` (`tool-input-repair.ts`).
pub fn format_repair_note(
    called: String,
    tool: String,
    expression: String,
    aliased: bool,
    in_program: bool,
) -> Result<Option<String>, String> {
    if !in_program && !aliased {
        return Ok(None);
    }
    let body = if !in_program {
        format!(
            "There is no \"{called}\" tool, so this ran as \"{tool}\". Call \"{tool}\" next time."
        )
    } else if aliased {
        format!(
            "There is no \"{called}\" tool, so this ran inside execute as {expression}(input). Call it there next time."
        )
    } else {
        format!(
            "{called} is a Code Mode tool, so this ran inside execute as {expression}(input). Call it there next time."
        )
    };
    Ok(Some(format!("<tool-repair>\n{body}\n</tool-repair>")))
}

/// Port of `renameCwd` (`tool-input-repair.ts`).
pub fn rename_cwd(input: serde_json::Value) -> Result<serde_json::Value, String> {
    Ok(rename_cwd_inner(input))
}

fn rename_cwd_inner(input: Value) -> Value {
    if !is_record(&input) {
        return input;
    }
    let Value::Object(map) = input else {
        return input;
    };
    if !map.contains_key("cwd") || map.contains_key("workdir") {
        return Value::Object(map);
    }
    let mut cwd_val = js::undefined();
    let mut out = Map::new();
    for (k, v) in map {
        if k == "cwd" {
            cwd_val = v;
        } else {
            out.insert(k, v);
        }
    }
    out.insert("workdir".to_owned(), cwd_val);
    Value::Object(out)
}

/// Port of `repairToolInput` (`tool-input-repair.ts`).
pub fn repair_tool_input(
    tool: String,
    input: serde_json::Value,
    schema: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut next = if tool == "shell" {
        rename_cwd_inner(input)
    } else {
        input
    };
    if is_record(&schema) && schema.get("type").and_then(Value::as_str) == Some("object") {
        next = repair_inner(&next, &schema, &schema, 0.0);
    }
    Ok(next)
}

/// Port of `repair` (`tool-input-repair.ts`).
pub fn repair(
    value: serde_json::Value,
    schema: serde_json::Value,
    root: serde_json::Value,
    depth: f64,
) -> Result<serde_json::Value, String> {
    Ok(repair_inner(&value, &schema, &root, depth))
}

struct FieldSpec<'a> {
    schema: Option<&'a Value>,
    drops_null: bool,
    drops_empty: bool,
}

enum Node<'a> {
    None,
    Ref {
        defs: &'static str,
        name: String,
    },
    Types {
        types: HashSet<String>,
        narrowed: Value,
    },
    Union {
        types: HashSet<String>,
        candidate: &'a Value,
    },
    Number {
        integer: bool,
    },
    Boolean,
    Object {
        fields: HashMap<&'a str, FieldSpec<'a>>,
        required: Vec<String>,
        closed: bool,
        extra: Option<&'a Value>,
    },
    Array {
        tuple: Option<Vec<Option<&'a Value>>>,
        rest: Option<&'a Value>,
        wrap: Option<&'a Value>,
    },
}

fn compile<'a>(schema: &'a Value) -> Node<'a> {
    let Value::Object(map) = schema else {
        return Node::None;
    };

    if let Some(ref_val) = map.get("$ref")
        && let Some(ref_str) = as_js_string(ref_val)
    {
        let defs = if let Some(tail) = ref_str.strip_prefix("#/$defs/")
            && !tail.is_empty()
            && !tail.contains('/')
        {
            Some(("$defs", tail))
        } else if let Some(tail) = ref_str.strip_prefix("#/definitions/")
            && !tail.is_empty()
            && !tail.contains('/')
        {
            Some(("definitions", tail))
        } else {
            None
        };
        let Some((defs, tail)) = defs else {
            return Node::None;
        };
        let name = tail.replace("~1", "/").replace("~0", "~");
        return Node::Ref { defs, name };
    }

    let schema_type = map.get("type");
    if let Some(Value::Array(type_list)) = schema_type {
        let non_null: Vec<&Value> = type_list
            .iter()
            .filter(|t| t.as_str() != Some("null"))
            .collect();
        if non_null.len() != 1 {
            return Node::None;
        }
        let types: HashSet<String> = type_list
            .iter()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect();
        let mut narrowed = map.clone();
        narrowed.insert("type".to_owned(), non_null[0].clone());
        return Node::Types {
            types,
            narrowed: Value::Object(narrowed),
        };
    }

    if schema_type.is_none_or(js::is_undefined) {
        let any_of = map.get("anyOf").and_then(Value::as_array);
        let one_of = map.get("oneOf").and_then(Value::as_array);
        if any_of.is_some() && one_of.is_some() {
            return Node::None;
        }
        let Some(branches) = any_of.or(one_of) else {
            return Node::None;
        };
        if !branches.iter().all(is_record) {
            return Node::None;
        }
        let candidates: Vec<&Value> = branches
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) != Some("null"))
            .collect();
        if candidates.len() != 1 {
            return Node::None;
        }
        let types: HashSet<String> = branches
            .iter()
            .filter_map(|b| b.get("type").and_then(Value::as_str).map(str::to_owned))
            .collect();
        return Node::Union {
            types,
            candidate: candidates[0],
        };
    }

    match schema_type.and_then(Value::as_str) {
        Some("number") => Node::Number { integer: false },
        Some("integer") => Node::Number { integer: true },
        Some("boolean") => Node::Boolean,
        Some("object") => compile_object(map),
        Some("array") => compile_array(map),
        _ => Node::None,
    }
}

fn compile_object<'a>(map: &'a Map<String, Value>) -> Node<'a> {
    let required_vals: &[Value] = map
        .get("required")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let required: Vec<String> = required_vals.iter().map(key_to_string).collect();
    let required_strings: HashSet<&str> = required_vals.iter().filter_map(Value::as_str).collect();
    let patterned = map.get("patternProperties").is_some_and(is_record);
    let composed = map.get("allOf").is_some_and(Value::is_array)
        || map.get("anyOf").is_some_and(Value::is_array)
        || map.get("oneOf").is_some_and(Value::is_array);

    let mut fields = HashMap::new();
    if let Some(props_val) = map.get("properties")
        && is_record(props_val)
        && let Value::Object(props) = props_val
    {
        for (key, prop) in props {
            if !is_record(prop) {
                fields.insert(
                    key.as_str(),
                    FieldSpec {
                        schema: None,
                        drops_null: false,
                        drops_empty: false,
                    },
                );
                continue;
            }
            let prop_type = prop.get("type").and_then(as_js_string);
            let has_kw = prop.as_object().is_some_and(|pm| {
                [
                    "anyOf", "oneOf", "allOf", "enum", "const", "$ref", "nullable",
                ]
                .iter()
                .any(|kw| pm.contains_key(*kw))
            });
            let drops_null = !required_strings.contains(key.as_str())
                && prop_type.as_deref().is_some_and(|t| t != "null")
                && !composed
                && !has_kw;
            let drops_empty = drops_null && prop_type.as_deref() != Some("object");
            fields.insert(
                key.as_str(),
                FieldSpec {
                    schema: Some(prop),
                    drops_null,
                    drops_empty,
                },
            );
        }
    }

    let addl = map.get("additionalProperties");
    Node::Object {
        fields,
        required,
        closed: addl == Some(&Value::Bool(false)) && !patterned && !composed,
        extra: (!patterned)
            .then_some(addl.filter(|v| is_record(v)))
            .flatten(),
    }
}

fn compile_array<'a>(map: &'a Map<String, Value>) -> Node<'a> {
    let prefix_items = map.get("prefixItems").and_then(Value::as_array);
    let items_arr = map.get("items").and_then(Value::as_array);
    let tuple_raw = prefix_items.or(items_arr);
    let rest_val = if tuple_raw.is_some() {
        if prefix_items.is_some() {
            map.get("items")
        } else {
            map.get("additionalItems")
        }
    } else {
        map.get("items")
    };
    let tuple = tuple_raw.map(|arr| {
        arr.iter()
            .map(|m| {
                let eff = if is_nullish(m) { rest_val } else { Some(m) };
                eff.filter(|v| is_record(v))
            })
            .collect()
    });
    let rest = rest_val.filter(|v| is_record(v));
    let wrap = if tuple_raw.is_none() {
        map.get("items").filter(|v| is_record(v))
    } else {
        None
    };
    Node::Array { tuple, rest, wrap }
}

fn repair_inner(value: &Value, schema: &Value, root: &Value, depth: f64) -> Value {
    if depth > MAX_DEPTH || !is_record(schema) {
        return value.clone();
    }
    match compile(schema) {
        Node::None => value.clone(),
        Node::Ref { defs, name } => {
            if is_record(root)
                && let Some(defs_obj) = root.get(defs)
                && is_record(defs_obj)
                && let Some(target) = defs_obj.get(&name)
                && is_record(target)
            {
                return repair_inner(value, target, root, depth + 1.0);
            }
            value.clone()
        }
        Node::Types { types, narrowed } => {
            if (value.is_null() && types.contains("null")) || types.contains(js_typeof(value)) {
                return value.clone();
            }
            repair_inner(value, &narrowed, root, depth + 1.0)
        }
        Node::Union { types, candidate } => {
            if value.is_null() || types.contains(js_typeof(value)) {
                return value.clone();
            }
            repair_inner(value, candidate, root, depth + 1.0)
        }
        Node::Number { integer } => {
            let Some(s) = as_js_string(value) else {
                return value.clone();
            };
            if s.trim_matches(is_js_ws).is_empty() {
                return value.clone();
            }
            let parsed = js_parse_number(&s);
            if parsed.is_finite() && (!integer || is_safe_integer(parsed)) {
                js::number(parsed)
            } else {
                value.clone()
            }
        }
        Node::Boolean => match value.as_str() {
            Some("true") => Value::Bool(true),
            Some("false") => Value::Bool(false),
            _ => value.clone(),
        },
        Node::Object {
            fields,
            required,
            closed,
            extra,
        } => {
            let parsed_owned = if let Some(s) = as_js_string(value) {
                decode_json_string(&s)
            } else {
                None
            };
            let parsed = parsed_owned.as_ref().unwrap_or(value);
            if !is_record(parsed) {
                return value.clone();
            }
            let Value::Object(parsed_map) = parsed else {
                return value.clone();
            };
            let is_closed = closed && required.iter().all(|k| parsed_map.contains_key(k));
            let mut out = Map::new();
            for (key, current) in parsed_map {
                let field = fields.get(key.as_str());
                let field_schema = match field {
                    Some(f) => f.schema,
                    None if is_closed => None,
                    None => extra,
                };
                let drop = match field {
                    Some(f) => {
                        if current.is_null() {
                            f.drops_null
                        } else {
                            f.drops_empty
                                && is_record(current)
                                && current.as_object().is_some_and(Map::is_empty)
                        }
                    }
                    None => is_closed,
                };
                if drop {
                    continue;
                }
                let next = match field_schema {
                    Some(s) => repair_inner(current, s, root, depth + 1.0),
                    None => current.clone(),
                };
                out.insert(key.clone(), next);
            }
            Value::Object(out)
        }
        Node::Array { tuple, rest, wrap } => {
            let parsed_owned = if let Some(s) = as_js_string(value) {
                decode_json_string(&s)
            } else {
                None
            };
            let parsed = parsed_owned.as_ref().unwrap_or(value);
            if let Value::Array(arr) = parsed {
                let repaired: Vec<Value> = arr
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let member = tuple
                            .as_ref()
                            .and_then(|t| t.get(i).copied())
                            .unwrap_or(rest);
                        match member {
                            Some(s) => repair_inner(item, s, root, depth + 1.0),
                            None => item.clone(),
                        }
                    })
                    .collect();
                return Value::Array(repaired);
            }
            let Some(wrap_schema) = wrap else {
                return value.clone();
            };
            let repaired = repair_inner(value, wrap_schema, root, depth + 1.0);
            let compatible = match wrap_schema.get("type").and_then(Value::as_str) {
                Some("object") => is_record(&repaired),
                Some("array") => repaired.is_array(),
                Some("integer") => js::as_number(&repaired).is_some_and(is_safe_integer),
                Some("number") => js::as_number(&repaired).is_some_and(f64::is_finite),
                Some("string") => js_typeof(&repaired) == "string",
                Some("boolean") => js_typeof(&repaired) == "boolean",
                _ => false,
            };
            if compatible {
                Value::Array(vec![repaired])
            } else {
                value.clone()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_aliases_formats_notes_and_renames_shell_cwd() {
        assert_eq!(resolve_tool_alias("bash".into()), Ok(Some("shell".into())));
        assert_eq!(resolve_tool_alias("Bash".into()), Ok(Some("shell".into())));
        assert_eq!(resolve_tool_alias("edit".into()), Ok(None));

        assert_eq!(
            format_repair_note("bash".into(), "shell".into(), "tools.shell".into(), true, false),
            Ok(Some(
                "<tool-repair>\nThere is no \"bash\" tool, so this ran as \"shell\". Call \"shell\" next time.\n</tool-repair>".into()
            ))
        );
        assert_eq!(
            format_repair_note("shell".into(), "shell".into(), "tools.shell".into(), false, false),
            Ok(None)
        );

        let shell_schema = json!({
            "type": "object",
            "properties": {
                "command": {"type": "string"},
                "workdir": {"type": "string"}
            },
            "additionalProperties": false
        });
        assert_eq!(
            repair_tool_input(
                "shell".into(),
                json!({"command": "pwd", "cwd": "/w"}),
                shell_schema.clone()
            ),
            Ok(json!({"command": "pwd", "workdir": "/w"}))
        );
        assert_eq!(
            repair_tool_input(
                "other".into(),
                json!({"command": "pwd", "cwd": "/w"}),
                shell_schema
            ),
            Ok(json!({"command": "pwd"}))
        );
    }

    #[test]
    fn repairs_stringified_containers_coercions_nulls_tuples_dicts_and_refs() {
        let schema = json!({
            "type": "object",
            "properties": {
                "count": {"$ref": "#/$defs/integer"},
                "enabled": {"$ref": "#/definitions/boolean"},
                "escaped": {"$ref": "#/$defs/a~1b~0c"},
                "nullable": {"anyOf": [{"type": "number"}, {"type": "null"}]},
                "optional": {"type": "string"},
                "placeholder": {"type": "integer"},
                "pair": {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "boolean"}], "items": {"type": "number"}},
                "tags": {"type": "array", "items": {"type": "string"}},
                "counts": {"type": "object", "additionalProperties": {"$ref": "#/$defs/integer"}}
            },
            "$defs": {
                "integer": {"type": "integer"},
                "a/b~c": {"type": "integer"}
            },
            "definitions": {
                "boolean": {"type": "boolean"}
            },
            "additionalProperties": false
        });
        let input = json!({
            "count": "42",
            "enabled": "false",
            "escaped": "7",
            "nullable": "2.5",
            "optional": null,
            "placeholder": {},
            "pair": ["2", "true", "3.5"],
            "tags": "single",
            "counts": {"first": "9"},
            "extra": "drop-me"
        });
        assert_eq!(
            repair_tool_input("test".into(), input, schema),
            Ok(json!({
                "count": 42,
                "enabled": false,
                "escaped": 7,
                "nullable": 2.5,
                "pair": [2, true, 3.5],
                "tags": ["single"],
                "counts": {"first": 9}
            }))
        );
    }

    #[test]
    fn keeps_undeclared_keys_when_required_key_is_missing() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "oldString": {"type": "string"}
            },
            "required": ["path", "oldString"],
            "additionalProperties": false
        });
        let input = json!({"path": "a.rs", "old_string": "x"});
        assert_eq!(
            repair_tool_input("edit".into(), input.clone(), schema),
            Ok(input)
        );
    }
}
