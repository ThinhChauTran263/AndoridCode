//! The Rust port of `packages/model-option-map/src/merge-patch.ts`.


use serde_json::{Map, Value};

fn is_plain_obj(v: &Value) -> bool {
    match v {
        Value::Object(m) => {
            !(m.len() == 1 && (m.contains_key("$num") || m.contains_key("$undefined")))
        }
        _ => false,
    }
}

fn object_entries(v: &Value) -> Result<Vec<(String, Value)>, String> {
    match v {
        Value::Null => Err("TypeError: Cannot convert undefined or null to object".into()),
        Value::Object(m) if m.len() == 1 && m.contains_key("$undefined") => {
            Err("TypeError: Cannot convert undefined or null to object".into())
        }
        Value::Object(m) if m.len() == 1 && m.contains_key("$num") => Ok(Vec::new()),
        Value::Object(m) => Ok(m.iter().map(|(k, val)| (k.clone(), val.clone())).collect()),
        Value::Array(a) => Ok(a
            .iter()
            .enumerate()
            .map(|(i, val)| (i.to_string(), val.clone()))
            .collect()),
        Value::String(s) => Ok(s
            .encode_utf16()
            .enumerate()
            .map(|(i, u)| {
                (
                    i.to_string(),
                    Value::String(
                        char::from_u32(u32::from(u)).map_or_else(String::new, |c| c.to_string()),
                    ),
                )
            })
            .collect()),
        Value::Bool(_) | Value::Number(_) => Ok(Vec::new()),
    }
}

fn collect_written_paths(patch: &Value, prefix: &[String]) -> Result<Vec<Vec<String>>, String> {
    let mut paths = Vec::new();
    for (key, value) in object_entries(patch)? {
        let mut path = prefix.to_vec();
        path.push(key);
        if is_plain_obj(&value) && value.as_object().is_some_and(|m| !m.is_empty()) {
            paths.extend(collect_written_paths(&value, &path)?);
        } else {
            paths.push(path);
        }
    }
    Ok(paths)
}

fn paths_overlap(left: &[String], right: &[String]) -> bool {
    left.iter().zip(right.iter()).all(|(a, b)| a == b)
}

fn format_path(path: &[String]) -> String {
    if path.is_empty() {
        "$".into()
    } else {
        format!("$.{}", path.join("."))
    }
}

fn clone_json(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(clone_json).collect()),
        Value::Object(m) if is_plain_obj(v) => {
            let mut out = Map::new();
            for (k, val) in m {
                out.insert(k.clone(), clone_json(val));
            }
            Value::Object(out)
        }
        _ => v.clone(),
    }
}

fn merge_object(target: &Value, patch: &Value) -> Result<Value, String> {
    let mut cloned = clone_json(target);
    let entries = object_entries(patch)?;
    let Some(result) = cloned.as_object_mut().filter(|_| is_plain_obj(target)) else {
        // Non-object target (e.g. boolean/number/string/null/array):
        // in JS `delete prim[k]` is a no-op; setting `prim[k] = v` in strict mode throws TypeError.
        for (key, patch_val) in entries {
            if target.is_null() {
                return Err(format!(
                    "TypeError: Cannot set/delete property '{key}' of null"
                ));
            }
            if !patch_val.is_null() {
                if let Value::Array(arr) = &mut cloned
                    && let Ok(idx) = key.parse::<usize>()
                {
                    if idx >= arr.len() {
                        arr.resize(idx + 1, Value::Null);
                    }
                    arr[idx] = clone_json(&patch_val);
                    continue;
                }
                return Err(format!(
                    "TypeError: Cannot create property '{key}' on primitive"
                ));
            }
        }
        return Ok(cloned);
    };
    for (key, patch_val) in entries {
        if patch_val.is_null() {
            result.shift_remove(&key);
            continue;
        }
        if is_plain_obj(&patch_val) {
            let next_target = result
                .get(&key)
                .filter(|v| is_plain_obj(v))
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new()));
            result.insert(key, merge_object(&next_target, &patch_val)?);
            continue;
        }
        result.insert(key, clone_json(&patch_val));
    }
    Ok(cloned)
}

fn js_str(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(m)) if m.len() == 1 && m.contains_key("$undefined") => {
            "undefined".into()
        }
        Some(other) => other.to_string(),
    }
}

/// Port of `applyOrderedJsonMergePatches` (`packages/model-option-map/src/merge-patch.ts:13`).
pub fn apply_ordered_json_merge_patches(
    body: serde_json::Value,
    patches: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let items: Vec<Value> = match patches {
        Value::Array(a) => a,
        Value::String(s) => s.chars().map(|c| Value::String(c.to_string())).collect(),
        _ => return Err("TypeError: patches is not iterable".into()),
    };
    let mut owned_paths: Vec<(String, Vec<String>)> = Vec::new();
    let mut result = clone_json(&body);
    for named_patch in items {
        let patch_val = match &named_patch {
            Value::Null => return Err("TypeError: Cannot read properties of null".into()),
            Value::Object(m) if m.len() == 1 && m.contains_key("$undefined") => {
                return Err("TypeError: Cannot read properties of undefined".into());
            }
            Value::Object(m) => m
                .get("patch")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({"$undefined": true})),
            _ => serde_json::json!({"$undefined": true}),
        };
        let option = match &named_patch {
            Value::Object(m) => js_str(m.get("option")),
            _ => "undefined".into(),
        };
        let paths = collect_written_paths(&patch_val, &[])?;
        for path in paths {
            if let Some((prev_opt, _)) = owned_paths.iter().find(|(_, p)| paths_overlap(p, &path)) {
                return Err(format!(
                    "Error: Model option maps write conflicting JSON path {}: {} and {}",
                    format_path(&path),
                    prev_opt,
                    option
                ));
            }
            owned_paths.push((option.clone(), path));
        }
        result = merge_object(&result, &patch_val)?;
    }
    Ok(result)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_merge_and_conflict() {
        let body = json!({"a": 1, "nested": {"x": 10, "drop": true}});
        let patches = json!([
            {"option": "optA", "patch": {"nested": {"drop": null, "y": 20}}},
            {"option": "optB", "patch": {"b": 2}}
        ]);
        let merged = apply_ordered_json_merge_patches(body, patches).unwrap();
        assert_eq!(
            merged,
            json!({"a": 1, "nested": {"x": 10, "y": 20}, "b": 2})
        );

        let conflict = apply_ordered_json_merge_patches(
            json!({}),
            json!([
                {"option": "optA", "patch": {"a": {"b": 1}}},
                {"option": "optB", "patch": {"a": 2}}
            ]),
        );
        assert!(conflict.is_err());
    }
}
