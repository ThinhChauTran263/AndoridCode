//! Pure-Rust port of DeepSeek Harness `compaction-image-offload`
//! (`packages/compaction/compaction-image-offload/src/{image-offload,projection,project-message}.ts`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::js;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
const NON_PLAIN_MARKERS: [&str; 9] = [
    "$undefined",
    "$utf16",
    "$num",
    "$bigint",
    "$date",
    "$bytes",
    "$buffer",
    "$map",
    "$set",
];

fn js_num_key(f: f64) -> u64 {
    if f.is_nan() {
        0x7ff8_0000_0000_0000
    } else if f == 0.0 {
        0.0_f64.to_bits()
    } else {
        f.to_bits()
    }
}

fn as_plain_object(v: &Value) -> Option<&Map<String, Value>> {
    let map = v.as_object()?;
    if map.len() == 1 {
        if let Some(inner) = map.get("$object").and_then(Value::as_object) {
            return Some(inner);
        }
        if map
            .keys()
            .next()
            .is_some_and(|k| NON_PLAIN_MARKERS.contains(&k.as_str()))
        {
            return None;
        }
    }
    Some(map)
}

fn is_js_record(v: &Value) -> bool {
    let Some(map) = v.as_object() else {
        return false;
    };
    !(map.len() == 1
        && map
            .keys()
            .next()
            .is_some_and(|k| matches!(k.as_str(), "$undefined" | "$utf16" | "$num" | "$bigint")))
}

fn as_canonical_index(v: &Value) -> Option<u64> {
    let f = v.as_number()?.as_f64()?;
    let ok = f.is_finite()
        && f.fract() == 0.0
        && (0.0..=MAX_SAFE_INTEGER).contains(&f)
        && !(f == 0.0 && f.is_sign_negative());
    ok.then_some(f as u64)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_to_f64(v: Option<&Value>) -> f64 {
    let Some(v) = v else { return f64::NAN };
    if let Some(n) = js::as_number(v) {
        return n;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(*b),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

fn read_prop<'a>(v: &'a Value, prop: &str) -> Result<Option<&'a Value>, String> {
    if v.is_null() {
        return Err(format!(
            "TypeError: Cannot read properties of null (reading '{prop}')"
        ));
    }
    if js::is_undefined(v) {
        return Err(format!(
            "TypeError: Cannot read properties of undefined (reading '{prop}')"
        ));
    }
    Ok(as_plain_object(v).and_then(|o| o.get(prop)))
}

fn index_events(events: Option<&Value>, idx: f64) -> Result<Option<&Value>, String> {
    let key = || js::number_to_string(idx);
    let Some(ev) = events else {
        return Err(format!(
            "TypeError: Cannot read properties of undefined (reading '{}')",
            key()
        ));
    };
    if ev.is_null() {
        return Err(format!(
            "TypeError: Cannot read properties of null (reading '{}')",
            key()
        ));
    }
    if js::is_undefined(ev) {
        return Err(format!(
            "TypeError: Cannot read properties of undefined (reading '{}')",
            key()
        ));
    }
    if let Some(arr) = ev.as_array() {
        if idx.is_finite() && idx.fract() == 0.0 && idx >= 0.0 && (idx as usize as f64) == idx {
            return Ok(arr.get(idx as usize));
        }
        return Ok(None);
    }
    Ok(as_plain_object(ev).and_then(|o| o.get(&key())))
}

fn read_messages_map(context: &Value) -> Result<HashMap<u64, Value>, String> {
    let Some(entries) = read_prop(context, "messages")?.and_then(Value::as_array) else {
        return Err("TypeError: context.messages is not iterable".into());
    };
    let mut map = HashMap::with_capacity(entries.len());
    for entry in entries {
        let seq = read_prop(entry, "seq")?;
        let msg = read_prop(entry, "message")?;
        if let Some(n) = seq.and_then(js::as_number) {
            map.insert(js_num_key(n), msg.cloned().unwrap_or_else(js::undefined));
        }
    }
    Ok(map)
}

/// Port of `offloadMessageImages` (`project-message.ts`).
pub fn offload_message_images(message: Value, indexes: Vec<f64>) -> Result<Value, String> {
    let blocks = match read_prop(&message, "content")? {
        None => {
            return Err(
                "TypeError: Cannot read properties of undefined (reading 'entries')".into(),
            );
        }
        Some(v) if js::is_undefined(v) => {
            return Err(
                "TypeError: Cannot read properties of undefined (reading 'entries')".into(),
            );
        }
        Some(Value::Null) => {
            return Err("TypeError: Cannot read properties of null (reading 'entries')".into());
        }
        Some(Value::Array(arr)) => arr,
        Some(_) => return Err("TypeError: blocks.entries is not a function".into()),
    };

    let (mut image_index, mut selected) = (0usize, 0usize);
    let mut next_blocks = Vec::with_capacity(blocks.len());
    for block in blocks {
        let block_type = read_prop(block, "type")?.and_then(Value::as_str);
        let mut projected = block.clone();
        if block_type == Some("image") {
            if indexes
                .get(selected)
                .is_some_and(|&t| (image_index as f64) == t)
            {
                if read_prop(block, "offloaded")? == Some(&Value::Bool(true)) {
                    return Err(format!(
                        "image/offload: image index {image_index} is already offloaded"
                    ));
                }
                if let Some(obj) = projected.as_object_mut() {
                    if obj.len() == 1
                        && let Some(Value::Object(inner)) = obj.get_mut("$object")
                    {
                        inner.insert("offloaded".into(), Value::Bool(true));
                    } else {
                        obj.insert("offloaded".into(), Value::Bool(true));
                    }
                }
                selected += 1;
            }
            image_index += 1;
        }
        next_blocks.push(projected);
    }

    if selected != indexes.len() {
        let missing = indexes
            .get(selected)
            .copied()
            .map(js::number_to_string)
            .unwrap_or_else(|| "undefined".into());
        return Err(format!(
            "image/offload: image index {missing} does not exist"
        ));
    }

    let mut out = as_plain_object(&message).cloned().unwrap_or_default();
    out.insert("content".into(), Value::Array(next_blocks));
    Ok(Value::Object(out))
}

/// Port of `imageOffloadProjection.project` (`projection.ts`).
pub fn project_image_offload(data: Value, context: Value) -> Result<Vec<Value>, String> {
    let bad_data = || "image/offload: data must contain a nonempty targets array".to_string();
    let bad_target =
        || "image/offload: each target must contain a seq and nonempty imageIndexes".to_string();
    let bad_indexes = || {
        "image/offload: imageIndexes must be strictly increasing non-negative safe integers"
            .to_string()
    };

    let data_map = as_plain_object(&data).ok_or_else(bad_data)?;
    let targets = data_map
        .get("targets")
        .and_then(Value::as_array)
        .filter(|t| data_map.len() == 1 && !t.is_empty())
        .ok_or_else(bad_data)?;

    let existing = read_messages_map(&context)?;
    let mut nodes = HashSet::new();
    match read_prop(&context, "nodes")? {
        None | Some(Value::Null | Value::String(_)) => {}
        Some(v) if js::is_undefined(v) => {}
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(n) = js::as_number(item) {
                    nodes.insert(js_num_key(n));
                }
            }
        }
        Some(_) => return Err("TypeError: context.nodes is not iterable".into()),
    }

    let mut seen = HashSet::with_capacity(targets.len());
    let mut out = Vec::with_capacity(targets.len());
    for target in targets {
        let tmap = as_plain_object(target)
            .filter(|m| m.len() == 2)
            .ok_or_else(bad_target)?;
        let seq = tmap
            .get("seq")
            .and_then(as_canonical_index)
            .ok_or_else(bad_target)?;
        let raw_idx = tmap
            .get("imageIndexes")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .ok_or_else(bad_target)?;
        if !seen.insert(seq) {
            return Err(format!("image/offload: duplicate target seq {seq}"));
        }
        if !nodes.contains(&js_num_key(seq as f64)) {
            return Err(format!(
                "image/offload: target seq {seq} is not a current surface node"
            ));
        }

        let base_seq = js_to_f64(read_prop(&context, "baseSeq")?);
        let source = index_events(read_prop(&context, "events")?, (seq as f64) - base_seq)?;
        let stype = source
            .and_then(as_plain_object)
            .and_then(|o| o.get("type"))
            .and_then(Value::as_str);
        if stype != Some("user/message") && stype != Some("tool/result") {
            return Err(format!(
                "image/offload: target seq {seq} must be user/message or tool/result"
            ));
        }

        let mut prev: i64 = -1;
        let mut parsed = Vec::with_capacity(raw_idx.len());
        for raw in raw_idx {
            let idx = as_canonical_index(raw).ok_or_else(bad_indexes)?;
            if (idx as i64) <= prev {
                return Err(bad_indexes());
            }
            prev = idx as i64;
            parsed.push(idx as f64);
        }

        let message = match existing
            .get(&js_num_key(seq as f64))
            .filter(|v| !is_nullish(v))
        {
            Some(m) => m.clone(),
            None => {
                let ev = source.ok_or_else(|| {
                    format!("image/offload: target seq {seq} must be user/message or tool/result")
                })?;
                let ev_data = read_prop(ev, "data")?
                    .cloned()
                    .unwrap_or_else(js::undefined);
                if stype == Some("user/message") {
                    ev_data
                } else {
                    read_prop(&ev_data, "message")?
                        .cloned()
                        .unwrap_or_else(js::undefined)
                }
            }
        };

        let projected = offload_message_images(message, parsed)?;
        let mut entry = Map::new();
        entry.insert("seq".into(), Value::from(seq));
        entry.insert("message".into(), projected);
        out.push(Value::Object(entry));
    }
    Ok(out)
}

/// Port of `offloadOldestImages` pure target selection (`image-offload.ts`).
pub fn select_oldest_offload_targets(
    context: Value,
    source_event_seqs: Vec<f64>,
    count: f64,
) -> Result<Vec<Value>, String> {
    let projected = read_messages_map(&context)?;
    let mut remaining = count;
    let mut targets = Vec::new();

    for seq in source_event_seqs {
        if remaining == 0.0 {
            break;
        }
        let base_seq = js_to_f64(read_prop(&context, "baseSeq")?);
        let Some(event) = index_events(read_prop(&context, "events")?, seq - base_seq)? else {
            continue;
        };
        if js::is_undefined(event) {
            continue;
        }
        let etype = read_prop(event, "type")?.and_then(Value::as_str);
        if etype != Some("user/message") && etype != Some("tool/result") {
            continue;
        }

        let message = match projected.get(&js_num_key(seq)).filter(|v| !is_nullish(v)) {
            Some(m) => Some(m),
            None => match read_prop(event, "data")? {
                Some(d) if etype == Some("user/message") => Some(d),
                Some(d) if !is_nullish(d) => read_prop(d, "message")?,
                _ => None,
            },
        };
        let Some(blocks) = message
            .filter(|m| !is_nullish(m))
            .and_then(as_plain_object)
            .and_then(|o| o.get("content"))
            .and_then(Value::as_array)
        else {
            continue;
        };

        let mut image_indexes = Vec::new();
        let mut image_index = 0u64;
        for block in blocks {
            if remaining == 0.0 {
                break;
            }
            if is_js_record(block)
                && let Some(obj) = as_plain_object(block)
                && obj.get("type").and_then(Value::as_str) == Some("image")
            {
                if obj.get("offloaded") != Some(&Value::Bool(true)) {
                    image_indexes.push(Value::from(image_index));
                    remaining -= 1.0;
                }
                image_index += 1;
            }
        }
        if !image_indexes.is_empty() {
            let mut target = Map::new();
            target.insert("seq".into(), js::number(seq));
            target.insert("imageIndexes".into(), Value::Array(image_indexes));
            targets.push(Value::Object(target));
        }
    }
    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offloads_selected_images_and_rejects_duplicates_or_missing() {
        let msg = json!({
            "id": "m1",
            "content": [
                {"type": "text", "text": "before"},
                {"type": "image", "name": "a"},
                {"type": "image", "name": "b"},
                {"type": "image", "name": "c"}
            ]
        });
        let res = offload_message_images(msg, vec![1.0]);
        assert_eq!(
            res,
            Ok(json!({
                "id": "m1",
                "content": [
                    {"type": "text", "text": "before"},
                    {"type": "image", "name": "a"},
                    {"type": "image", "name": "b", "offloaded": true},
                    {"type": "image", "name": "c"}
                ]
            }))
        );
        if let Ok(after) = res {
            assert_eq!(
                offload_message_images(after.clone(), vec![1.0]),
                Err("image/offload: image index 1 is already offloaded".into())
            );
            assert!(offload_message_images(after, vec![0.0, 2.0]).is_ok());
        }
        assert_eq!(
            offload_message_images(json!({"content": [{"type": "image"}]}), vec![2.0]),
            Err("image/offload: image index 2 does not exist".into())
        );
    }

    #[test]
    fn projects_and_validates_image_offload_events() {
        let ctx = json!({
            "nodes": [0, 1], "baseSeq": 0, "messages": [],
            "events": [
                {"type": "user/message", "seq": 0, "data": {"id": "u0", "content": [{"type": "image"}, {"type": "image"}]}},
                {"type": "assistant/message", "seq": 1, "data": {"message": {"content": [{"type": "image"}]}}}
            ]
        });
        assert!(
            project_image_offload(
                json!({"targets": [{"seq": 0, "imageIndexes": [1]}]}),
                ctx.clone()
            )
            .is_ok()
        );
        assert!(project_image_offload(json!({"targets": []}), ctx.clone()).is_err());
        assert!(
            project_image_offload(
                json!({"targets": [{"seq": 0, "imageIndexes": [1, 0]}]}),
                ctx.clone()
            )
            .is_err()
        );
        assert!(
            project_image_offload(json!({"targets": [{"seq": 1, "imageIndexes": [0]}]}), ctx)
                .is_err()
        );
    }

    #[test]
    fn selects_oldest_retained_input_images_in_request_order() {
        let ctx = json!({
            "baseSeq": 0,
            "events": [
                {"type": "assistant/message", "seq": 0, "data": {"message": {"content": [{"type": "image"}]}}},
                {"type": "user/message", "seq": 1, "data": {"content": [{"type": "image"}, {"type": "image"}]}},
                {"type": "tool/result", "seq": 2, "data": {"message": {"content": [{"type": "image"}]}}}
            ],
            "messages": [{"seq": 1, "message": {"content": [{"type": "image", "offloaded": true}, {"type": "image"}]}}]
        });
        assert_eq!(
            select_oldest_offload_targets(ctx, vec![0.0, 1.0, 2.0], 2.0),
            Ok(vec![
                json!({"seq": 1, "imageIndexes": [1]}),
                json!({"seq": 2, "imageIndexes": [0]})
            ])
        );
    }
}
