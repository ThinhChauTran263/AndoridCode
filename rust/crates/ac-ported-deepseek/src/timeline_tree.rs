//! Pure-Rust port of DeepSeek Harness `timeline` (`tasks.ts`, `periods.ts`, and `policy.ts` / `records.ts` helpers).

#![forbid(unsafe_code)]

use std::cmp::Ordering;

use crate::{js, utf16};
use serde_json::{Map, Value, json};

/// Reports and the sidebar never operate below minute resolution.
pub const MINUTE_MS: f64 = 60_000.0;
/// Display window in milliseconds (7 days).
pub const HISTORY_MS: f64 = 7.0 * 24.0 * 60.0 * MINUTE_MS;
/// Default interval period (15 minutes).
pub const DEFAULT_REPORT_INTERVAL_MS: f64 = 15.0 * MINUTE_MS;
/// Default rollup factors (`[4, 4]` -> 15m, 1h, 4h).
pub const DEFAULT_REPORT_ROLLUP_FACTORS: [f64; 2] = [4.0, 4.0];
/// Status values accepted in saved task data.
pub const STATUSES: [&str; 6] = ["pending", "active", "paused", "blocked", "done", "retired"];
/// Priority values the user can choose.
pub const PRIORITIES: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// The four categories shown on a segmented progress bar.
pub const PROGRESS_STATES: [&str; 4] = ["done", "active", "pending", "blocked"];

const MAX_TIMESTAMP_MS: f64 = 8_640_000_000_000_000.0;
const DAY_MS: f64 = 86_400_000.0;
const HOUR_MS: f64 = 3_600_000.0;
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

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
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

fn read_prop<'a>(v: &'a Value, prop: &str) -> Result<Option<&'a Value>, String> {
    if is_nullish(v) {
        return Err(format!(
            "TypeError: Cannot read properties of nullish (reading '{prop}')"
        ));
    }
    if let Value::Array(arr) = v {
        return Ok(prop.parse::<usize>().ok().and_then(|idx| arr.get(idx)));
    }
    Ok(as_plain_object(v).and_then(|o| o.get(prop)))
}

fn prop_value(v: &Value, prop: &str) -> Result<Value, String> {
    if let Value::Array(arr) = v
        && prop == "length"
    {
        return Ok(js::number(arr.len() as f64));
    }
    Ok(read_prop(v, prop)?.cloned().unwrap_or_else(js::undefined))
}

fn trim_units(units: &[u16]) -> &[u16] {
    let ws = |u: &u16| {
        matches!(
            u,
            0x0009..=0x000D | 0x0020 | 0x00A0 | 0x1680 | 0x2000..=0x200A
                | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
        )
    };
    let s = units.iter().position(|u| !ws(u)).unwrap_or(units.len());
    let e = units[s..]
        .iter()
        .rposition(|u| !ws(u))
        .map_or(s, |i| s + i + 1);
    &units[s..e]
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
            let u = utf16::units(s);
            let tr = trim_units(&u);
            if tr.is_empty() {
                return 0.0;
            }
            let Ok(t) = String::from_utf16(tr) else {
                return f64::NAN;
            };
            let b = t.strip_prefix(['+', '-']).unwrap_or(&t);
            match t.parse::<f64>() {
                Ok(n) if n.is_finite() => n,
                Ok(n)
                    if n.is_infinite()
                        && b.len() == 8
                        && b.starts_with('I')
                        && b[1..].bytes().all(|c| c.is_ascii_lowercase()) =>
                {
                    n
                }
                _ => f64::NAN,
            }
        }
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => {
            if is_nullish(&a[0]) {
                0.0
            } else {
                js_to_f64(Some(&a[0]))
            }
        }
        _ => f64::NAN,
    }
}

fn js_truthy(v: &Value) -> bool {
    !is_nullish(v)
        && v.as_bool().unwrap_or(true)
        && js::as_number(v).is_none_or(|n| n != 0.0 && !n.is_nan())
        && js::string_units(v).is_none_or(|u| !u.is_empty())
}

fn js_eq(a: &Value, b: &Value, sz: bool) -> bool {
    if js::is_undefined(a) && js::is_undefined(b) {
        return true;
    }
    if let (Some(na), Some(nb)) = (js::as_number(a), js::as_number(b)) {
        return (sz && na.is_nan() && nb.is_nan()) || na == nb;
    }
    if let (Some(ua), Some(ub)) = (js::string_units(a), js::string_units(b)) {
        return ua == ub;
    }
    a == b
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == 0.0 && b == 0.0 && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == 0.0 && b == 0.0 && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

fn round_fixed_2(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 1e21 {
        return x;
    }
    let bits = x.abs().to_bits();
    let (exp, frac) = (((bits >> 52) & 0x7ff) as i32, bits & ((1u64 << 52) - 1));
    let r: u128 = if exp == 0 && frac == 0 {
        0
    } else {
        let (m, e) = if exp == 0 {
            (frac as u128, -1074)
        } else {
            (((1u64 << 52) | frac) as u128, exp - 1075)
        };
        let sh = e + 2;
        if sh >= 0 {
            (m * 25) << (sh as u32)
        } else if -sh >= 128 {
            0
        } else {
            let (n, s) = (m * 25, (-sh) as u32);
            (n >> s) + ((n >> (s - 1)) & 1)
        }
    };
    format!(
        "{}{}.{:02}",
        if x < 0.0 { "-" } else { "" },
        r / 100,
        r % 100
    )
    .parse::<f64>()
    .unwrap_or(f64::NAN)
}

fn iter_js_items(v: &Value, label: &str) -> Result<Vec<Value>, String> {
    if let Value::Array(arr) = v {
        return Ok(arr.clone());
    }
    if let Some(u) = js::string_units(v) {
        let (mut out, mut i) = (Vec::new(), 0);
        while i < u.len() {
            let pair = (0xD800..=0xDBFF).contains(&u[i])
                && u.get(i + 1).is_some_and(|c| (0xDC00..=0xDFFF).contains(c));
            let step = if pair { 2 } else { 1 };
            out.push(js::utf16_string(&u[i..i + step]));
            i += step;
        }
        return Ok(out);
    }
    Err(format!("TypeError: {label} is not iterable"))
}

fn js_slice_end(len: usize, end: &Value) -> usize {
    if js::is_undefined(end) {
        return len;
    }
    let n = js_to_f64(Some(end));
    if n.is_nan() || n == 0.0 {
        return 0;
    }
    if n.is_infinite() {
        return if n.is_sign_positive() { len } else { 0 };
    }
    let t = n.trunc();
    if t < 0.0 {
        ((len as f64) + t).max(0.0) as usize
    } else {
        (t as usize).min(len)
    }
}

fn v8_sort<T>(items: &mut [T], mut compare: impl FnMut(&T, &T) -> f64) {
    let n = items.len();
    if n < 2 {
        return;
    }
    if n >= 64 {
        items.sort_by(|a, b| compare(a, b).partial_cmp(&0.0).unwrap_or(Ordering::Equal));
        return;
    }
    let (mut run, desc) = (2, compare(&items[1], &items[0]) < 0.0);
    while run < n && desc == (compare(&items[run], &items[run - 1]) < 0.0) {
        run += 1;
    }
    if desc {
        items[..run].reverse();
    }
    for start in run..n {
        let (mut lo, mut hi) = (0, start);
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            if compare(&items[start], &items[mid]) < 0.0 {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        items[lo..=start].rotate_right(1);
    }
}

fn map_get<'a, V>(m: &'a [(Value, V)], k: &Value) -> Option<&'a V> {
    m.iter().find(|(x, _)| js_eq(x, k, true)).map(|(_, v)| v)
}

fn map_set<V>(m: &mut Vec<(Value, V)>, k: Value, v: V) {
    if let Some((_, slot)) = m.iter_mut().find(|(x, _)| js_eq(x, &k, true)) {
        *slot = v;
    } else {
        m.push((k, v));
    }
}

fn zod_err(msg: &str) -> String {
    format!("ZodError: {msg}")
}

fn parse_str(v: &Value, trim: bool, min: usize, max: usize) -> Result<Value, String> {
    let u = js::string_units(v).ok_or_else(|| zod_err("string"))?;
    let s = if trim { trim_units(&u) } else { &u };
    if s.len() < min || s.len() > max {
        return Err(zod_err("len"));
    }
    Ok(js::utf16_string(s))
}

fn parse_num(v: &Value, lo: Option<(f64, bool)>, hi: Option<f64>) -> Result<Value, String> {
    let n = js::as_number(v)
        .filter(|n| n.is_finite())
        .ok_or_else(|| zod_err("num"))?;
    if lo.is_some_and(|(m, ex)| if ex { n <= m } else { n < m }) || hi.is_some_and(|m| n > m) {
        return Err(zod_err("range"));
    }
    Ok(js::number(n))
}

fn parse_field(key: &str, v: &Value) -> Result<Value, String> {
    let opt_null =
        |f: fn(&Value) -> Result<Value, String>| if v.is_null() { Ok(Value::Null) } else { f(v) };
    let one_of = |a: &[&str]| {
        v.as_str()
            .filter(|s| a.contains(s))
            .map(|s| json!(s))
            .ok_or_else(|| zod_err(key))
    };
    match key {
        "id" => parse_str(v, true, 1, 80),
        "parent" => opt_null(|x| parse_str(x, true, 1, 80)),
        "title" => parse_str(v, true, 1, 120),
        "description" => parse_str(v, false, 0, 320),
        "status" => one_of(&STATUSES),
        "done" => {
            let a = v
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or_else(|| zod_err("done"))?;
            Ok(json!([
                parse_num(&a[0], Some((0.0, false)), None)?,
                parse_num(&a[1], Some((0.0, true)), None)?
            ]))
        }
        "timeShare" | "weight" => parse_num(v, Some((0.0, true)), None),
        "remaining" => opt_null(|x| parse_num(x, Some((0.0, false)), None)),
        "mode" => one_of(&["serial", "parallel"]),
        "note" => parse_str(v, false, 0, 400),
        "details" => parse_str(v, false, 0, 4000),
        "priority" => {
            if v.is_null() {
                Ok(Value::Null)
            } else {
                one_of(&PRIORITIES)
            }
        }
        "createdAt" | "updatedAt" => parse_num(v, None, None),
        "subtree" => v.as_bool().map(Value::Bool).ok_or_else(|| zod_err("bool")),
        "at" => parse_num(v, Some((0.0, false)), Some(MAX_TIMESTAMP_MS)),
        "progress" => parse_num(v, Some((0.0, false)), Some(1.0)),
        "previousProgress" => opt_null(|x| parse_num(x, Some((0.0, false)), Some(1.0))),
        "history" => Ok(Value::Array(
            v.as_array()
                .ok_or_else(|| zod_err("history"))?
                .iter()
                .map(parse_revision)
                .collect::<Result<_, _>>()?,
        )),
        _ => Err(zod_err(key)),
    }
}

fn parse_schema_obj(
    obj: &Map<String, Value>,
    keys: &[&str],
    defaults: &[(&str, Value)],
) -> Result<Map<String, Value>, String> {
    if obj.keys().any(|k| !keys.contains(&k.as_str())) {
        return Err(zod_err("strict"));
    }
    let mut out = Map::new();
    for &k in keys {
        let val = match obj.get(k) {
            Some(v) if !js::is_undefined(v) => parse_field(k, v)?,
            _ => defaults
                .iter()
                .find(|(dk, _)| *dk == k)
                .map(|(_, d)| d.clone())
                .ok_or_else(|| zod_err(k))?,
        };
        out.insert(k.into(), val);
    }
    Ok(out)
}

fn parse_revision(v: &Value) -> Result<Value, String> {
    const K: [&str; 12] = [
        "parent",
        "title",
        "description",
        "status",
        "done",
        "note",
        "details",
        "priority",
        "at",
        "progress",
        "previousProgress",
        "weight",
    ];
    Ok(Value::Object(parse_schema_obj(
        as_plain_object(v).ok_or_else(|| zod_err("rev"))?,
        &K,
        &[("priority", Value::Null)],
    )?))
}

fn parse_patch(v: &Value) -> Result<Map<String, Value>, String> {
    const K: [&str; 12] = [
        "id",
        "parent",
        "title",
        "description",
        "status",
        "done",
        "timeShare",
        "remaining",
        "mode",
        "note",
        "details",
        "subtree",
    ];
    let obj = as_plain_object(v).ok_or_else(|| zod_err("patch"))?;
    if obj.keys().any(|k| !K.contains(&k.as_str())) {
        return Err(zod_err("strict"));
    }
    let mut out = Map::new();
    out.insert(
        "id".into(),
        parse_field("id", obj.get("id").ok_or_else(|| zod_err("id"))?)?,
    );
    for &k in &K[1..] {
        if let Some(val) = obj.get(k).filter(|v| !js::is_undefined(v)) {
            out.insert(k.into(), parse_field(k, val)?);
        }
    }
    Ok(out)
}

fn parse_task_object(raw: &Map<String, Value>) -> Result<Value, String> {
    const K: [&str; 15] = [
        "id",
        "parent",
        "title",
        "description",
        "status",
        "done",
        "timeShare",
        "remaining",
        "mode",
        "note",
        "details",
        "priority",
        "createdAt",
        "updatedAt",
        "history",
    ];
    Ok(Value::Object(parse_schema_obj(
        raw,
        &K,
        &[("priority", Value::Null), ("history", json!([]))],
    )?))
}

fn display_id(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => js::string_units(v)
            .map(|u| String::from_utf16_lossy(&u))
            .unwrap_or_default(),
    }
}

fn normalize_for_json(v: &Value) -> Option<Value> {
    if js::is_undefined(v) {
        return None;
    }
    if let Some(n) = js::as_number(v) {
        return Some(if n.is_finite() {
            js::number(if n == 0.0 { 0.0 } else { n })
        } else {
            Value::Null
        });
    }
    if let Some(u) = js::string_units(v) {
        return Some(js::utf16_string(&u));
    }
    match v {
        Value::Array(a) => Some(Value::Array(
            a.iter()
                .map(|x| normalize_for_json(x).unwrap_or(Value::Null))
                .collect(),
        )),
        Value::Object(_) => Some(Value::Object(
            as_plain_object(v)
                .into_iter()
                .flatten()
                .filter_map(|(k, val)| normalize_for_json(val).map(|nv| (k.clone(), nv)))
                .collect(),
        )),
        other => Some(other.clone()),
    }
}

fn with_fields(obj: &Value, updates: &[(&str, Value)]) -> Value {
    let mut map = as_plain_object(obj).cloned().unwrap_or_default();
    for (k, v) in updates {
        map.insert((*k).into(), v.clone());
    }
    Value::Object(map)
}

#[derive(Clone)]
struct Parts {
    frac: [f64; 4],
    leaves: [f64; 4],
    titles: [Vec<Value>; 4],
}

#[derive(Clone)]
struct Measure {
    progress: f64,
    remaining: Value,
    status: Value,
    parts: Option<Parts>,
}

impl Measure {
    fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("progress".into(), js::number(self.progress));
        m.insert("remaining".into(), self.remaining.clone());
        m.insert("status".into(), self.status.clone());
        if let Some(p) = &self.parts {
            let mut pm = Map::new();
            for (i, state) in PROGRESS_STATES.iter().enumerate() {
                pm.insert((*state).into(), json!({ "fraction": js::number(p.frac[i]), "leaves": js::number(p.leaves[i]), "titles": p.titles[i] }));
            }
            m.insert("parts".into(), Value::Object(pm));
        }
        Value::Object(m)
    }
}

fn rem_idx(status: &str) -> usize {
    match status {
        "active" => 1,
        "blocked" => 3,
        _ => 2,
    }
}

fn visit_measure(
    id: &Value,
    mode: &Value,
    children: &[(Value, Vec<Value>)],
    result: &mut Vec<(Value, Measure)>,
    visiting: &mut Vec<Value>,
    with_parts: bool,
) -> Result<Option<Measure>, String> {
    let Some(rows) = map_get(children, id) else {
        return Ok(None);
    };
    if visiting.iter().any(|v| js_eq(v, id, true)) {
        return Err("RangeError: Maximum call stack size exceeded".into());
    }
    visiting.push(id.clone());

    let mut values: Vec<(Value, Measure)> = Vec::with_capacity(rows.len());
    for task in rows {
        let (tid, tmode) = (prop_value(task, "id")?, prop_value(task, "mode")?);
        let mut m = match visit_measure(&tid, &tmode, children, result, visiting, with_parts)? {
            Some(v) => v,
            None => {
                let status = prop_value(task, "status")?;
                let is_done = status.as_str() == Some("done");
                let progress = if is_done {
                    1.0
                } else {
                    let done = prop_value(task, "done")?;
                    js_to_f64(Some(&prop_value(&done, "0")?))
                        / js_to_f64(Some(&prop_value(&done, "1")?))
                };
                let remaining = if is_done {
                    js::number(0.0)
                } else {
                    prop_value(task, "remaining")?
                };
                Measure {
                    progress,
                    remaining,
                    status,
                    parts: None,
                }
            }
        };
        if with_parts && m.parts.is_none() {
            let s = m.status.as_str().unwrap_or("");
            let r = rem_idx(s);
            let mut frac = [0.0; 4];
            frac[0] = m.progress;
            frac[r] = 1.0 - m.progress;
            let mut leaves = [0.0; 4];
            let mut titles: [Vec<Value>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            let li = if s == "done" { 0 } else { r };
            leaves[li] = 1.0;
            titles[li].push(prop_value(task, "title")?);
            m.parts = Some(Parts {
                frac,
                leaves,
                titles,
            });
        }
        map_set(result, tid, m.clone());
        values.push((task.clone(), m));
    }

    let mut largest = f64::NEG_INFINITY;
    let mut total = 0.0;
    for task in rows {
        largest = js_max(largest, js_to_f64(Some(&prop_value(task, "timeShare")?)));
    }
    for (task, _) in &values {
        total += js_to_f64(Some(&prop_value(task, "timeShare")?)) / largest;
    }

    let has = |s: &str| values.iter().any(|(_, v)| v.status.as_str() == Some(s));
    let status = if values
        .iter()
        .all(|(_, v)| v.status.as_str() == Some("done"))
    {
        "done"
    } else if has("active") {
        "active"
    } else if has("blocked") {
        "blocked"
    } else if has("paused") {
        "paused"
    } else {
        "pending"
    };
    let progress = if status == "done" {
        1.0
    } else {
        let mut w = 0.0;
        for (task, item) in &values {
            w += (js_to_f64(Some(&prop_value(task, "timeShare")?)) / largest) * item.progress;
        }
        js_min(0.9999, w / total)
    };
    let remaining = if values.iter().any(|(_, item)| item.remaining.is_null()) {
        Value::Null
    } else {
        let durs = values.iter().map(|(_, item)| {
            if is_nullish(&item.remaining) {
                0.0
            } else {
                js_to_f64(Some(&item.remaining))
            }
        });
        js::number(if mode.as_str() == Some("parallel") {
            durs.fold(f64::NEG_INFINITY, js_max)
        } else {
            durs.sum()
        })
    };
    let parts = if with_parts {
        let (mut frac, mut leaves) = ([0.0; 4], [0.0; 4]);
        let mut titles: [Vec<Value>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for (task, item) in &values {
            let ts = js_to_f64(Some(&prop_value(task, "timeShare")?));
            if let Some(cp) = &item.parts {
                for i in 0..4 {
                    frac[i] += (ts / largest / total) * cp.frac[i];
                    leaves[i] += cp.leaves[i];
                    titles[i].extend(
                        cp.titles[i]
                            .iter()
                            .take(6usize.saturating_sub(titles[i].len()))
                            .cloned(),
                    );
                }
            }
        }
        frac[0] = progress;
        let rest = frac[1] + frac[2] + frac[3];
        for f in frac.iter_mut().skip(1) {
            *f = if rest == 0.0 {
                0.0
            } else {
                (*f / rest) * (1.0 - progress)
            };
        }
        if rest == 0.0 {
            frac[rem_idx(status)] = 1.0 - progress;
        }
        Some(Parts {
            frac,
            leaves,
            titles,
        })
    } else {
        None
    };

    visiting.pop();
    let val = Measure {
        progress,
        remaining,
        status: json!(status),
        parts,
    };
    map_set(result, id.clone(), val.clone());
    Ok(Some(val))
}

fn measure_all_map(tasks_val: &Value, with_parts: bool) -> Result<Vec<(Value, Measure)>, String> {
    let mut children: Vec<(Value, Vec<Value>)> = Vec::new();
    for task in iter_js_items(tasks_val, "tasks")? {
        if prop_value(&task, "status")?.as_str() == Some("retired") {
            continue;
        }
        let parent = prop_value(&task, "parent")?;
        if let Some((_, siblings)) = children.iter_mut().find(|(k, _)| js_eq(k, &parent, true)) {
            siblings.push(task);
        } else {
            children.push((parent, vec![task]));
        }
    }
    let (mut result, mut visiting) = (Vec::new(), Vec::new());
    visit_measure(
        &Value::Null,
        &json!("serial"),
        &children,
        &mut result,
        &mut visiting,
        with_parts,
    )?;
    Ok(result)
}

fn visit_prio(
    task: &Value,
    by_id: &[(Value, Value)],
    result: &mut Vec<(Value, Value)>,
    visiting: &mut Vec<Value>,
) -> Result<Value, String> {
    let id = prop_value(task, "id")?;
    if let Some(existing) = map_get(result, &id) {
        return Ok(if is_nullish(existing) {
            Value::Null
        } else {
            existing.clone()
        });
    }
    if visiting.iter().any(|v| js_eq(v, &id, true)) {
        return Err("RangeError: Maximum call stack size exceeded".into());
    }
    visiting.push(id.clone());
    let pid = prop_value(task, "parent")?;
    let parent = if pid.is_null() {
        None
    } else {
        map_get(by_id, &pid).cloned()
    };
    let own = prop_value(task, "priority")?;
    let prio = if !is_nullish(&own) {
        own
    } else if let Some(p) = parent {
        visit_prio(&p, by_id, result, visiting)?
    } else {
        Value::Null
    };
    visiting.pop();
    map_set(result, id, prio.clone());
    Ok(prio)
}

fn priorities_of_map(tasks_val: &Value) -> Result<Vec<(Value, Value)>, String> {
    let tasks = tasks_val
        .as_array()
        .ok_or_else(|| "TypeError: tasks.map is not a function".to_string())?;
    let mut by_id = Vec::new();
    for task in tasks {
        map_set(&mut by_id, prop_value(task, "id")?, task.clone());
    }
    let (mut result, mut visiting) = (Vec::new(), Vec::new());
    for task in tasks {
        visit_prio(task, &by_id, &mut result, &mut visiting)?;
    }
    Ok(result)
}

/// Port of `minuteAt` (`policy.ts:124`).
pub fn minute_at(time: f64) -> Result<f64, String> {
    Ok((time / MINUTE_MS).floor() * MINUTE_MS)
}

fn apply_one_patch(
    patch: &Map<String, Value>,
    before: Option<Value>,
    at: f64,
    source: Option<&str>,
) -> Result<Value, String> {
    let id = patch.get("id").cloned().unwrap_or(Value::Null);
    let bprop = |k: &str| before.as_ref().map(|b| prop_value(b, k)).transpose();
    let bor = |k: &str, d: Value| -> Result<Value, String> {
        Ok(bprop(k)?.filter(|v| !is_nullish(v)).unwrap_or(d))
    };
    let pick = |k: &str, d: Value| patch.get(k).cloned().map_or_else(|| bor(k, d), Ok);

    let done_val = pick("done", json!([0, 1]))?;
    let (d0, d1) = (
        js_to_f64(Some(&prop_value(&done_val, "0")?)),
        js_to_f64(Some(&prop_value(&done_val, "1")?)),
    );
    if d0 > d1 {
        return Err("Completed units cannot exceed total units".into());
    }
    let b_status = bprop("status")?;
    let status_val = match patch.get("status") {
        Some(s) => s.clone(),
        None if !patch.contains_key("done") => b_status
            .clone()
            .filter(|v| !is_nullish(v))
            .unwrap_or_else(|| json!("pending")),
        None if d0 == d1 => json!("done"),
        None if d0 > 0.0 => json!("active"),
        None => json!("pending"),
    };
    let s_str = status_val.as_str();
    let has_note = patch
        .get("note")
        .and_then(js::string_units)
        .is_some_and(|u| !trim_units(&u).is_empty());

    if before.is_some()
        && ["status", "done", "parent", "timeShare", "remaining"]
            .iter()
            .any(|k| patch.contains_key(*k))
        && !has_note
    {
        return Err(format!(
            "Task {} needs a note explaining its change",
            display_id(&id)
        ));
    }
    if source == Some("edit")
        && matches!(s_str, Some("blocked" | "paused" | "retired"))
        && !has_note
        && b_status.as_ref().and_then(Value::as_str) != s_str
    {
        return Err(format!("Task {} needs a reason", display_id(&id)));
    }
    if b_status.as_ref().and_then(Value::as_str) == Some("retired") && !patch.contains_key("status")
    {
        return Err("Restoring a task needs an explicit status".into());
    }

    let mut cand = Map::new();
    cand.insert("id".into(), id);
    cand.insert(
        "title".into(),
        patch
            .get("title")
            .cloned()
            .or(bprop("title")?)
            .unwrap_or_else(js::undefined),
    );
    for (k, d) in [
        ("parent", Value::Null),
        ("description", json!("")),
        ("timeShare", json!(1)),
        ("mode", json!("serial")),
        ("note", json!("")),
        ("details", json!("")),
    ] {
        cand.insert(k.into(), pick(k, d)?);
    }
    for (k, d) in [
        ("priority", Value::Null),
        ("history", json!([])),
        ("createdAt", js::number(at)),
    ] {
        cand.insert(k.into(), bor(k, d)?);
    }
    cand.insert("status".into(), status_val.clone());
    cand.insert(
        "done".into(),
        if s_str == Some("done") {
            json!([js::number(d1), js::number(d1)])
        } else {
            done_val
        },
    );
    cand.insert(
        "remaining".into(),
        if s_str == Some("done") {
            js::number(0.0)
        } else {
            pick("remaining", Value::Null)?
        },
    );
    cand.insert("updatedAt".into(), js::number(at));

    let task = parse_task_object(&cand)?;
    let done0 = task
        .get("done")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(js::as_number)
        .unwrap_or(0.0);
    if s_str == Some("pending") && done0 != 0.0 {
        return Err("Pending tasks cannot have completed units".into());
    }
    if s_str == Some("done")
        && patch
            .get("remaining")
            .is_some_and(|r| js::as_number(r) != Some(0.0))
    {
        return Err("Done tasks have no remaining work".into());
    }
    Ok(task)
}

/// Port of `patchTasks` (`tasks.ts:43`).
pub fn patch_tasks(
    previous: Value,
    input: Value,
    at: f64,
    limit: f64,
    source: Value,
) -> Result<Vec<Value>, String> {
    let source_str = if js::is_undefined(&source) {
        Some("edit")
    } else {
        source.as_str()
    };
    let input_arr = input.as_array().ok_or_else(|| zod_err("array"))?;
    if input_arr.is_empty()
        || (input_arr.len() as f64)
            .partial_cmp(&limit)
            .is_none_or(|o| o.is_gt())
    {
        return Err(zod_err("batch size"));
    }
    let patches: Vec<Map<String, Value>> = input_arr
        .iter()
        .map(parse_patch)
        .collect::<Result<_, _>>()?;
    let prev_arr = previous
        .as_array()
        .ok_or_else(|| "TypeError: previous.map is not a function".to_string())?;
    let mut tasks: Vec<(Value, Value)> = Vec::new();
    for task in prev_arr {
        map_set(&mut tasks, prop_value(task, "id")?, task.clone());
    }

    let mut seen: Vec<Value> = Vec::new();
    for patch in &patches {
        let id = patch.get("id").cloned().unwrap_or(Value::Null);
        if patch.get("subtree") == Some(&Value::Bool(true))
            && patch.get("status").and_then(Value::as_str) != Some("retired")
        {
            return Err(
                "subtree:true requires status:\"retired\" and a note to retire the branch".into(),
            );
        }
        if seen.iter().any(|s| js_eq(s, &id, true)) {
            return Err(format!("Duplicate task {}", display_id(&id)));
        }
        seen.push(id.clone());
        let task = apply_one_patch(patch, map_get(&tasks, &id).cloned(), at, source_str)?;
        map_set(&mut tasks, id, task);
    }

    if (tasks.len() as f64) > limit {
        return Err(format!(
            "At most {} tasks per tree",
            js::number_to_string(limit)
        ));
    }
    let parent_of = |tasks: &[(Value, Value)], id: &Value| -> Result<Value, String> {
        prop_value(
            map_get(tasks, id).ok_or_else(|| format!("Unknown parent {}", display_id(id)))?,
            "parent",
        )
    };
    for (_, task) in &tasks {
        let mut ancestors = vec![prop_value(task, "id")?];
        let mut parent = prop_value(task, "parent")?;
        while !parent.is_null() {
            if ancestors.iter().any(|a| js_eq(a, &parent, true)) {
                return Err("Task tree contains a cycle".into());
            }
            ancestors.push(parent.clone());
            parent = parent_of(&tasks, &parent)?;
        }
    }
    for patch in &patches {
        if patch.get("status").and_then(Value::as_str) != Some("retired")
            || patch.get("subtree") != Some(&Value::Bool(true))
        {
            continue;
        }
        let pid = patch.get("id").cloned().unwrap_or(Value::Null);
        let snap: Vec<Value> = tasks.iter().map(|(_, v)| v.clone()).collect();
        for task in snap {
            let mut parent = prop_value(&task, "parent")?;
            while !parent.is_null() {
                if js_eq(&parent, &pid, true) {
                    map_set(
                        &mut tasks,
                        prop_value(&task, "id")?,
                        with_fields(
                            &task,
                            &[("status", json!("retired")), ("updatedAt", js::number(at))],
                        ),
                    );
                    break;
                }
                parent = parent_of(&tasks, &parent)?;
            }
        }
    }
    let snap: Vec<Value> = tasks.iter().map(|(_, v)| v.clone()).collect();
    for task in snap {
        let tid = prop_value(&task, "id")?;
        let cur = map_get(&tasks, &tid).cloned().unwrap_or(task);
        if prop_value(&cur, "status")?.as_str() == Some("retired") {
            continue;
        }
        let pid = prop_value(&cur, "parent")?;
        if !pid.is_null()
            && map_get(&tasks, &pid)
                .map(|p| prop_value(p, "status"))
                .transpose()?
                .as_ref()
                .and_then(Value::as_str)
                == Some("retired")
        {
            return Err("Retire the subtree or move its children".into());
        }
        let mut has_child = false;
        for (_, child) in &tasks {
            if js_eq(&prop_value(child, "parent")?, &tid, true)
                && prop_value(child, "status")?.as_str() != Some("retired")
            {
                has_child = true;
                break;
            }
        }
        if !has_child {
            continue;
        }
        if let Some(p) = patches
            .iter()
            .find(|p| p.get("id").is_some_and(|i| js_eq(i, &tid, true)))
            && (p.contains_key("done") || p.contains_key("remaining") || p.contains_key("status"))
        {
            return Err(format!(
                "Group {} derives progress and status from children. Keep the group; retry with state changes only on its leaves.",
                display_id(&tid)
            ));
        }
        map_set(
            &mut tasks,
            tid,
            with_fields(&cur, &[("done", json!([0, 1])), ("remaining", Value::Null)]),
        );
    }

    let result: Vec<Value> = tasks.into_iter().map(|(_, v)| v).collect();
    let measures = measure_all_map(&Value::Array(result.clone()), false)?;
    let mut out = Vec::with_capacity(result.len());
    for task in result {
        let tid = prop_value(&task, "id")?;
        if let Some(m) = map_get(&measures, &tid)
            && !js_eq(&m.status, &prop_value(&task, "status")?, false)
        {
            out.push(with_fields(&task, &[("status", m.status.clone())]));
        } else {
            out.push(task);
        }
    }
    Ok(out)
}

fn task_snapshot(task: &Value, measure: Option<&Measure>) -> Result<Map<String, Value>, String> {
    let ts = prop_value(task, "status")?;
    let status = if ts.as_str() == Some("retired") {
        json!("retired")
    } else {
        measure
            .map(|m| m.status.clone())
            .filter(|v| !is_nullish(v))
            .unwrap_or(ts)
    };
    let progress = match measure {
        Some(m) => js::number(m.progress),
        None => {
            let done = prop_value(task, "done")?;
            js::number(
                js_to_f64(Some(&prop_value(&done, "0")?))
                    / js_to_f64(Some(&prop_value(&done, "1")?)),
            )
        }
    };
    let mut s = Map::new();
    for k in ["parent", "title", "description"] {
        s.insert(k.into(), prop_value(task, k)?);
    }
    s.insert("status".into(), status);
    s.insert("progress".into(), progress);
    s.insert(
        "done".into(),
        Value::Array(iter_js_items(&prop_value(task, "done")?, "task.done")?),
    );
    s.insert("weight".into(), prop_value(task, "timeShare")?);
    s.insert("note".into(), prop_value(task, "note")?);
    s.insert("details".into(), json!(""));
    s.insert("priority".into(), prop_value(task, "priority")?);
    Ok(s)
}

/// Port of `recordTaskHistory` (`tasks.ts:167`).
pub fn record_task_history(previous: Value, tasks: Value, at: f64) -> Result<Vec<Value>, String> {
    let prev_arr = previous
        .as_array()
        .ok_or_else(|| "TypeError: previous.map is not a function".to_string())?;
    let mut before = Vec::new();
    for task in prev_arr {
        map_set(&mut before, prop_value(task, "id")?, task.clone());
    }
    let old_measures = measure_all_map(&previous, false)?;
    let measures = measure_all_map(&tasks, false)?;
    let tasks_arr = tasks
        .as_array()
        .ok_or_else(|| "TypeError: tasks.map is not a function".to_string())?;

    let mut out = Vec::with_capacity(tasks_arr.len());
    for task in tasks_arr {
        let tid = prop_value(task, "id")?;
        let old = map_get(&before, &tid);
        let current = task_snapshot(task, map_get(&measures, &tid))?;
        let prior = match old {
            None => None,
            Some(o) => Some(task_snapshot(
                o,
                map_get(&old_measures, &prop_value(o, "id")?),
            )?),
        };
        let history = match old
            .map(|o| prop_value(o, "history"))
            .transpose()?
            .filter(|v| !is_nullish(v))
        {
            Some(h) => h,
            None => prop_value(task, "history")?,
        };
        let old_det = old
            .map(|o| prop_value(o, "details"))
            .transpose()?
            .filter(|v| !is_nullish(v))
            .unwrap_or_else(|| json!(""));
        let task_det = prop_value(task, "details")?;
        let det_changed = !js_eq(&task_det, &old_det, false);
        let next_history = if !det_changed
            && normalize_for_json(&Value::Object(current.clone()))
                == prior
                    .as_ref()
                    .and_then(|p| normalize_for_json(&Value::Object(p.clone())))
        {
            history
        } else {
            let mut items = iter_js_items(&history, "history")?;
            let mut rev = current;
            let preview = if !det_changed {
                json!("")
            } else if let Some(u) = js::string_units(&task_det) {
                js::utf16_string(utf16::slice_units(&u, 0, 400))
            } else if let Value::Array(a) = &task_det {
                Value::Array(a.iter().take(400).cloned().collect())
            } else {
                return Err("TypeError: task.details.slice is not a function".into());
            };
            rev.insert("details".into(), preview);
            rev.insert("at".into(), js::number(at));
            rev.insert(
                "previousProgress".into(),
                prior
                    .as_ref()
                    .and_then(|p| p.get("progress"))
                    .filter(|v| !is_nullish(v))
                    .cloned()
                    .unwrap_or(Value::Null),
            );
            items.push(Value::Object(rev));
            Value::Array(items)
        };
        out.push(with_fields(task, &[("history", next_history)]));
    }
    Ok(out)
}

/// Port of `prioritiesOf` (`tasks.ts:213`), returning ordered `[id, priority]` pairs.
pub fn priorities_of(tasks: Value) -> Result<Vec<Value>, String> {
    Ok(priorities_of_map(&tasks)?
        .into_iter()
        .map(|(k, v)| Value::Array(vec![k, v]))
        .collect())
}

/// Port of `prioritizedTasks` (`tasks.ts:233`).
pub fn prioritized_tasks(trees: Value, limit: Value) -> Result<Vec<Value>, String> {
    let tree_arr = trees
        .as_array()
        .ok_or_else(|| "TypeError: trees.flatMap is not a function".to_string())?;
    let effective_limit = if js::is_undefined(&limit) {
        js::number(12.0)
    } else {
        limit
    };
    let mut rows: Vec<Value> = Vec::new();
    for tree in tree_arr {
        let tree_tasks = prop_value(tree, "tasks")?;
        let priorities = priorities_of_map(&tree_tasks)?;
        let tasks_arr = tree_tasks
            .as_array()
            .ok_or_else(|| "TypeError: tree.tasks.filter is not a function".to_string())?;
        let mut parents: Vec<Value> = Vec::new();
        for task in tasks_arr {
            if prop_value(task, "status")?.as_str() != Some("retired") {
                let p = prop_value(task, "parent")?;
                if !parents.iter().any(|x| js_eq(x, &p, true)) {
                    parents.push(p);
                }
            }
        }
        let tree_id = prop_value(tree, "id")?;
        for task in tasks_arr {
            let (tid, status) = (prop_value(task, "id")?, prop_value(task, "status")?);
            if parents.iter().any(|p| js_eq(p, &tid, true))
                || !matches!(status.as_str(), Some("active" | "pending"))
            {
                continue;
            }
            let Some(prio) = map_get(&priorities, &tid)
                .filter(|v| !is_nullish(v))
                .cloned()
            else {
                continue;
            };
            rows.push(json!({ "tree": tree_id, "task": tid, "title": prop_value(task, "title")?, "priority": prio, "status": status }));
        }
    }
    if rows.len() >= 2 {
        for r in &rows {
            if js::string_units(&prop_value(r, "priority")?).is_none() {
                return Err("TypeError: a.priority.localeCompare is not a function".into());
            }
        }
        v8_sort(&mut rows, |a, b| {
            let pa = a.get("priority").and_then(Value::as_str).unwrap_or("");
            let pb = b.get("priority").and_then(Value::as_str).unwrap_or("");
            match pa.cmp(pb) {
                Ordering::Less => -1.0,
                Ordering::Equal => 0.0,
                Ordering::Greater => 1.0,
            }
        });
    }
    rows.truncate(js_slice_end(rows.len(), &effective_limit));
    Ok(rows)
}

/// Port of `measureAll` (`tasks.ts:265`), returning ordered `[id_or_null, measure]` pairs.
pub fn measure_all(tasks: Value, with_parts: Value) -> Result<Vec<Value>, String> {
    let wp = !js::is_undefined(&with_parts) && js_truthy(&with_parts);
    Ok(measure_all_map(&tasks, wp)?
        .into_iter()
        .map(|(k, v)| Value::Array(vec![k, v.to_value()]))
        .collect())
}

/// Port of `mergeRanges` (`periods.ts:12`).
pub fn merge_ranges(ranges: Value) -> Result<Vec<Value>, String> {
    let mut items = iter_js_items(&ranges, "ranges")?;
    if items.len() >= 2 {
        for item in &items {
            let _ = read_prop(item, "0")?;
        }
        v8_sort(&mut items, |a, b| {
            js_to_f64(read_prop(a, "0").ok().flatten())
                - js_to_f64(read_prop(b, "0").ok().flatten())
        });
    }
    let mut result: Vec<(Value, Value)> = Vec::new();
    for item in items {
        let pair = iter_js_items(&item, "range")?;
        let s_val = pair.first().cloned().unwrap_or_else(js::undefined);
        let e_val = pair.get(1).cloned().unwrap_or_else(js::undefined);
        let (start, end) = (js_to_f64(Some(&s_val)), js_to_f64(Some(&e_val)));
        if end <= start {
            continue;
        }
        if let Some((_, last_e)) = result.last_mut() {
            let le = js_to_f64(Some(last_e));
            if start <= le {
                *last_e = js::number(js_max(le, end));
                continue;
            }
        }
        result.push((s_val, e_val));
    }
    Ok(result
        .into_iter()
        .map(|(s, e)| Value::Array(vec![s, e]))
        .collect())
}

/// Port of `activeRanges` (`periods.ts:30`).
pub fn active_ranges(activity: Value, start: f64, end: f64) -> Result<Vec<Value>, String> {
    let mut combined = iter_js_items(&prop_value(&activity, "ranges")?, "activity.ranges")?;
    let open = prop_value(&activity, "open")?;
    if !open.is_null() {
        combined.push(Value::Array(vec![open, js::number(end)]));
    }
    let mut clipped: Vec<Value> = Vec::new();
    for item in combined {
        let pair = iter_js_items(&item, "range")?;
        let (ca, cb) = (
            js_max(js_to_f64(pair.first()), start),
            js_min(js_to_f64(pair.get(1)), end),
        );
        if cb > ca {
            clipped.push(Value::Array(vec![js::number(ca), js::number(cb)]));
        }
    }
    merge_ranges(Value::Array(clipped))
}

/// Port of `reportRanges` (`periods.ts:48`).
pub fn report_ranges(report: Value, activity: Value) -> Result<Value, String> {
    let ranges = prop_value(&report, "ranges")?;
    if !is_nullish(&ranges) {
        return Ok(ranges);
    }
    if js::is_undefined(&activity) {
        return Ok(js::undefined());
    }
    let rep_start = js_to_f64(Some(&prop_value(&report, "start")?));
    if rep_start >= js_to_f64(Some(&prop_value(&activity, "start")?)) {
        Ok(Value::Array(active_ranges(
            activity,
            rep_start,
            js_to_f64(Some(&prop_value(&report, "end")?)),
        )?))
    } else {
        Ok(js::undefined())
    }
}

/// Port of `savedPeriod` (`periods.ts:58`).
pub fn saved_period(report: Value) -> Result<Option<f64>, String> {
    let Ok(Value::String(policy_str)) = prop_value(&report, "policy") else {
        return Ok(None);
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&policy_str) else {
        return Ok(None);
    };
    if arr.is_empty() || arr.len() > 5 {
        return Ok(None);
    }
    let mut values = Vec::with_capacity(arr.len());
    for item in &arr {
        let Some(n) = js::as_number(item).filter(|&x| x.is_finite() && x > 0.0 && x <= DAY_MS)
        else {
            return Ok(None);
        };
        values.push(n);
    }
    let Ok(level_val) = prop_value(&report, "level") else {
        return Ok(None);
    };
    let level_num = js_to_f64(Some(&level_val));
    if level_num >= (values.len() as f64) {
        return Ok(None);
    }
    let end = js_slice_end(values.len(), &js::number(level_num + 1.0));
    let Some((&first, rest)) = values[..end].split_first() else {
        return Ok(None);
    };
    Ok(Some(
        rest.iter().fold(first, |acc, &f| js::math_round(acc * f)),
    ))
}

/// Port of `reportPeriods` (`periods.ts:73`).
pub fn report_periods(policy: Value) -> Result<Vec<f64>, String> {
    let mut period = js_to_f64(Some(&prop_value(&policy, "intervalMs")?));
    let factors = iter_js_items(
        &prop_value(&policy, "rollupFactors")?,
        "policy.rollupFactors",
    )?;
    let mut periods = Vec::with_capacity(factors.len() + 1);
    periods.push(period);
    for factor in factors {
        period = js::math_round(period * js_to_f64(Some(&factor)));
        periods.push(period);
    }
    Ok(periods)
}

/// Port of `validReportPeriods` (`periods.ts:90`).
pub fn valid_report_periods(periods: Vec<f64>) -> Result<bool, String> {
    let Some(&base) = periods.first() else {
        return Ok(false);
    };
    if base.partial_cmp(&DAY_MS).is_none_or(|o| o.is_gt()) || periods.len() > 5 {
        return Ok(false);
    }
    for (index, &period) in periods.iter().enumerate() {
        let prev = if index == 0 { 0.0 } else { periods[index - 1] };
        let safe = period.is_finite() && period.fract() == 0.0 && period.abs() <= MAX_SAFE_INTEGER;
        if !safe
            || !(MINUTE_MS..=HISTORY_MS).contains(&period)
            || period.partial_cmp(&prev).is_none_or(|o| o.is_le())
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Port of `formatPeriod` (`periods.ts:103`).
pub fn format_period(ms: f64) -> Result<String, String> {
    let (unit, size) = if ms >= DAY_MS {
        ("d", DAY_MS)
    } else if ms >= HOUR_MS {
        ("h", HOUR_MS)
    } else if ms >= MINUTE_MS {
        ("m", MINUTE_MS)
    } else {
        ("s", 1_000.0)
    };
    Ok(format!(
        "{}{unit}",
        js::number_to_string(round_fixed_2(ms / size))
    ))
}

/// Port of `formatDuration` (`periods.ts:120`).
pub fn format_duration(ms: f64) -> Result<String, String> {
    let s = js_max(0.0, (ms / 1_000.0).floor());
    if s < 60.0 {
        return Ok(format!("{}s", js::number_to_string(s)));
    }
    if s < 3_600.0 {
        return Ok(format!(
            "{}m {}s",
            js::number_to_string((s / 60.0).floor()),
            js::number_to_string(s % 60.0)
        ));
    }
    Ok(format!(
        "{}h {}m",
        js::number_to_string((s / 3_600.0).floor()),
        js::number_to_string(((s % 3_600.0) / 60.0).floor())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(entries: &'a [Value], key: &Value) -> Option<&'a Value> {
        entries
            .iter()
            .find(|pair| pair.get(0) == Some(key))
            .and_then(|pair| pair.get(1))
    }

    #[test]
    fn patch_tasks_infers_status_and_rejects_invalid_batches_atomically() {
        let Ok(tasks) = patch_tasks(
            json!([]),
            json!([
                {"id": "group", "title": "Group"},
                {"id": "middle", "title": "Middle", "parent": "group"},
                {"id": "leaf", "title": "Leaf", "parent": "middle", "done": [2, 2]},
                {"id": "other", "title": "Other"}
            ]),
            1.0,
            4.0,
            js::undefined(),
        ) else {
            panic!("initial patch_tasks failed");
        };
        assert_eq!(tasks[2]["status"], json!("done"));
        assert_eq!(tasks[0]["status"], json!("done"));

        for (batch, needle) in [
            (
                json!([{"id": "other", "title": "First"}, {"id": "other", "title": "Second"}]),
                "Duplicate task",
            ),
            (
                json!([{"id": "leaf", "status": "pending", "note": "Reopened."}]),
                "Pending tasks",
            ),
            (
                json!([{"id": "leaf", "remaining": 1, "note": "Still due."}]),
                "Done tasks",
            ),
            (
                json!([{"id": "extra", "title": "Extra"}]),
                "At most 4 tasks",
            ),
            (
                json!([{"id": "middle", "status": "retired", "note": "Removed."}]),
                "Retire the subtree",
            ),
        ] {
            let Err(err) = patch_tasks(
                Value::Array(tasks.clone()),
                batch,
                2.0,
                4.0,
                js::undefined(),
            ) else {
                panic!("expected error containing {needle}");
            };
            assert!(err.contains(needle), "got: {err}");
        }

        let Err(reason_err) = patch_tasks(
            json!([]),
            json!([{"id": "blocked", "title": "Blocked", "status": "blocked"}]),
            2.0,
            4.0,
            js::undefined(),
        ) else {
            panic!("expected reason error");
        };
        assert!(reason_err.contains("needs a reason"));

        assert!(
            patch_tasks(
                json!([]),
                json!([{"id": "blocked", "title": "Blocked", "status": "blocked"}]),
                2.0,
                4.0,
                json!("checkpoint"),
            )
            .is_ok()
        );

        let Ok(retired) = patch_tasks(
            Value::Array(tasks),
            json!([{"id": "group", "status": "retired", "subtree": true, "note": "Moved."}]),
            2.0,
            4.0,
            js::undefined(),
        ) else {
            panic!("subtree retire failed");
        };
        let statuses: Vec<&str> = retired
            .iter()
            .filter_map(|t| t["status"].as_str())
            .collect();
        assert_eq!(statuses, vec!["retired", "retired", "retired", "pending"]);

        let Err(restore_err) = patch_tasks(
            Value::Array(retired.clone()),
            json!([{"id": "leaf", "title": "Renamed"}]),
            3.0,
            4.0,
            js::undefined(),
        ) else {
            panic!("expected explicit status error");
        };
        assert!(restore_err.contains("explicit status"));

        let Ok(restored) = patch_tasks(
            Value::Array(retired),
            json!([{"id": "group", "status": "paused", "note": "Resume later"}]),
            3.0,
            4.0,
            js::undefined(),
        ) else {
            panic!("explicit restore failed");
        };
        assert_eq!(restored[0]["status"], json!("paused"));
    }

    #[test]
    fn patch_tasks_rejects_cycles_unknown_parents_and_group_edits() {
        let Ok(tasks) = patch_tasks(
            json!([]),
            json!([{"id": "a", "title": "A"}, {"id": "b", "parent": "a", "title": "B"}]),
            1000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("setup failed");
        };
        let Err(cyc) = patch_tasks(
            Value::Array(tasks.clone()),
            json!([{"id": "a", "parent": "b", "note": "Move"}]),
            2000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("expected cycle error");
        };
        assert!(cyc.contains("cycle"));

        let Err(grp) = patch_tasks(
            Value::Array(tasks.clone()),
            json!([{"id": "a", "done": [1, 2], "note": "Estimate"}]),
            2000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("expected group edit error");
        };
        assert!(grp.contains("Keep the group"));

        let Err(sub) = patch_tasks(
            Value::Array(tasks),
            json!([{"id": "a", "subtree": true, "note": "Superseded"}]),
            2000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("expected subtree status error");
        };
        assert!(sub.contains("requires status"));

        let Ok(leaf) = patch_tasks(
            json!([]),
            json!([{"id": "group", "title": "Review", "status": "done"}]),
            1000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("leaf setup failed");
        };
        let Ok(group) = patch_tasks(
            Value::Array(leaf),
            json!([{"id": "child", "parent": "group", "title": "Check", "status": "pending"}]),
            2000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("child attach failed");
        };
        assert_eq!(group[0]["status"], json!("pending"));
        assert_eq!(group[0]["done"], json!([0, 1]));
    }

    #[test]
    fn measure_all_computes_nested_weighted_progress_subtask_shares_and_parts() {
        let Ok(tasks) = patch_tasks(
            json!([]),
            json!([
                {"id": "group", "title": "Group", "timeShare": 4},
                {"id": "done", "parent": "group", "title": "Done", "status": "done", "timeShare": 1},
                {"id": "active", "parent": "group", "title": "Active", "done": [1, 2], "timeShare": 3},
                {"id": "blocked", "title": "Blocked", "status": "blocked", "done": [1, 4], "timeShare": 2, "note": "Waiting."},
                {"id": "paused", "title": "Paused", "status": "paused", "done": [1, 2], "timeShare": 1, "note": "Hold."},
                {"id": "pending", "title": "Pending", "timeShare": 1},
                {"id": "retired", "title": "Retired", "status": "retired", "timeShare": 100, "note": "Removed."}
            ]),
            1000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("setup failed");
        };

        let Ok(measured_parts) = measure_all(Value::Array(tasks.clone()), json!(true)) else {
            panic!("measure_all with parts failed");
        };
        let Some(overall) = lookup(&measured_parts, &Value::Null) else {
            panic!("missing root measure");
        };
        assert_eq!(overall["progress"], json!(0.4375));
        assert_eq!(
            overall["parts"],
            json!({
                "done": {"fraction": 0.4375, "leaves": 1, "titles": ["Done"]},
                "active": {"fraction": 0.1875, "leaves": 1, "titles": ["Active"]},
                "pending": {"fraction": 0.1875, "leaves": 2, "titles": ["Paused", "Pending"]},
                "blocked": {"fraction": 0.1875, "leaves": 1, "titles": ["Blocked"]}
            })
        );

        let Ok(measured_plain) = measure_all(Value::Array(tasks), js::undefined()) else {
            panic!("measure_all without parts failed");
        };
        let Some(plain_root) = lookup(&measured_plain, &Value::Null) else {
            panic!("missing plain root measure");
        };
        assert!(plain_root.get("parts").is_none());

        // Splitting a task preserves sibling share.
        let Ok(plan) = patch_tasks(
            json!([]),
            json!([
                {"id": "digitize", "title": "Digitize", "timeShare": 3},
                {"id": "publish", "title": "Publish", "timeShare": 1, "status": "done"}
            ]),
            1.0,
            10.0,
            js::undefined(),
        ) else {
            panic!("plan failed");
        };
        let Ok(split) = patch_tasks(
            Value::Array(plan.clone()),
            json!([
                {"id": "prepare", "parent": "digitize", "title": "Prepare", "timeShare": 1},
                {"id": "scan", "parent": "digitize", "title": "Scan", "timeShare": 2},
                {"id": "extract", "parent": "digitize", "title": "Extract", "timeShare": 4},
                {"id": "check", "parent": "digitize", "title": "Check", "timeShare": 1}
            ]),
            2.0,
            10.0,
            js::undefined(),
        ) else {
            panic!("split failed");
        };
        let Ok(m_plan) = measure_all(Value::Array(plan), js::undefined()) else {
            panic!("measure plan failed");
        };
        let Ok(m_split) = measure_all(Value::Array(split.clone()), js::undefined()) else {
            panic!("measure split failed");
        };
        assert_eq!(
            lookup(&m_plan, &Value::Null).map(|m| &m["progress"]),
            Some(&json!(0.25))
        );
        assert_eq!(
            lookup(&m_split, &Value::Null).map(|m| &m["progress"]),
            Some(&json!(0.25))
        );

        let Ok(updated) = patch_tasks(
            Value::Array(split),
            json!([{"id": "scan", "status": "done", "note": "Scanned."}]),
            3.0,
            10.0,
            js::undefined(),
        ) else {
            panic!("scan update failed");
        };
        let Ok(m_upd) = measure_all(Value::Array(updated), js::undefined()) else {
            panic!("measure updated failed");
        };
        assert_eq!(
            lookup(&m_upd, &json!("digitize")).map(|m| &m["progress"]),
            Some(&json!(0.25))
        );
        let upd_root = lookup(&m_upd, &Value::Null)
            .and_then(|m| m["progress"].as_f64())
            .unwrap_or(0.0);
        assert!((upd_root - 0.4375).abs() < 1e-14, "got {upd_root}");
    }

    #[test]
    fn measure_all_handles_parallel_extreme_weights_headroom_and_title_cap() {
        let Ok(par) = patch_tasks(
            json!([]),
            json!([
                {"id": "root", "title": "Restore", "mode": "parallel"},
                {"id": "read", "parent": "root", "title": "Read", "status": "done", "timeShare": 1},
                {"id": "resume", "parent": "root", "title": "Resume", "status": "active", "done": [1, 2], "timeShare": 3, "remaining": 10}
            ]),
            1000.0,
            20.0,
            js::undefined(),
        ) else {
            panic!("parallel setup failed");
        };
        let Ok(m_par) = measure_all(Value::Array(par), js::undefined()) else {
            panic!("measure parallel failed");
        };
        assert_eq!(
            lookup(&m_par, &Value::Null),
            Some(&json!({"progress": 0.625, "remaining": 10, "status": "active"}))
        );

        // Status-confirmation headroom cap.
        let Ok(headroom_tasks) = patch_tasks(
            json!([]),
            json!([{"id": "x", "title": "X", "status": "active", "done": [1, 1]}]),
            1.0,
            10.0,
            js::undefined(),
        ) else {
            panic!("headroom setup failed");
        };
        let Ok(m_head) = measure_all(Value::Array(headroom_tasks), json!(true)) else {
            panic!("measure headroom failed");
        };
        let Some(hr) = lookup(&m_head, &Value::Null) else {
            panic!("missing headroom root");
        };
        assert_eq!(hr["progress"], json!(0.9999));
        assert_eq!(hr["parts"]["done"]["leaves"], json!(0));
        let active_frac = hr["parts"]["active"]["fraction"].as_f64().unwrap_or(0.0);
        assert!((active_frac - 0.0001).abs() < 1e-12);

        // Extreme weights.
        for weight in [5e-324_f64, 1e308_f64] {
            let Ok(wt_tasks) = patch_tasks(
                json!([]),
                json!([
                    {"id": "first", "title": "First", "status": "done", "timeShare": weight},
                    {"id": "second", "title": "Second", "done": [1, 2], "timeShare": weight}
                ]),
                1.0,
                10.0,
                js::undefined(),
            ) else {
                panic!("extreme weight setup failed");
            };
            let Ok(m_wt) = measure_all(Value::Array(wt_tasks), json!(true)) else {
                panic!("measure extreme weight failed");
            };
            assert_eq!(
                lookup(&m_wt, &Value::Null).map(|m| &m["progress"]),
                Some(&json!(0.75))
            );
        }

        // 12 active leaves cap preview titles at 6.
        let mut patches = vec![json!({"id": "group", "title": "Group"})];
        for i in 0..12 {
            patches.push(json!({
                "id": format!("work-{i}"),
                "parent": if i < 8 { json!("group") } else { Value::Null },
                "title": format!("Work {}", i + 1),
                "status": "active"
            }));
        }
        let Ok(many) = patch_tasks(json!([]), Value::Array(patches), 1.0, 20.0, js::undefined())
        else {
            panic!("many setup failed");
        };
        let Ok(m_many) = measure_all(Value::Array(many), json!(true)) else {
            panic!("measure many failed");
        };
        assert_eq!(
            lookup(&m_many, &Value::Null).map(|m| &m["parts"]["active"]),
            Some(&json!({
                "fraction": 1,
                "leaves": 12,
                "titles": ["Work 1", "Work 2", "Work 3", "Work 4", "Work 5", "Work 6"]
            }))
        );

        assert_eq!(measure_all(json!([]), json!(true)), Ok(vec![]));
    }

    #[test]
    fn priorities_and_history_work_across_trees() {
        let Ok(mut tasks) = patch_tasks(
            json!([]),
            json!([
                {"id": "later", "title": "Later"},
                {"id": "urgent", "title": "Urgent"},
                {"id": "closed", "title": "Closed", "status": "done"}
            ]),
            1.0,
            3.0,
            js::undefined(),
        ) else {
            panic!("priority setup failed");
        };
        tasks[0]["priority"] = json!("P2");
        tasks[1]["priority"] = json!("P0");
        tasks[2]["priority"] = json!("P0");

        let Ok(prio_entries) = priorities_of(Value::Array(tasks.clone())) else {
            panic!("priorities_of failed");
        };
        assert_eq!(lookup(&prio_entries, &json!("urgent")), Some(&json!("P0")));

        let Ok(queue) = prioritized_tasks(
            json!([
                {"id": "one", "tasks": [tasks[0].clone()]},
                {"id": "two", "tasks": [tasks[1].clone(), tasks[2].clone()]}
            ]),
            json!(1),
        ) else {
            panic!("prioritized_tasks failed");
        };
        assert_eq!(
            queue,
            vec![
                json!({"tree": "two", "task": "urgent", "title": "Urgent", "priority": "P0", "status": "pending"})
            ]
        );

        // Record history: initial, no-op, and details truncation at 400 UTF-16 units.
        let Ok(h1) = record_task_history(json!([]), Value::Array(tasks.clone()), 100.0) else {
            panic!("h1 failed");
        };
        assert_eq!(h1[0]["history"].as_array().map(Vec::len), Some(1));
        let Ok(h2) = record_task_history(Value::Array(h1.clone()), Value::Array(h1.clone()), 200.0)
        else {
            panic!("h2 failed");
        };
        assert_eq!(h2[0]["history"].as_array().map(Vec::len), Some(1));
        let mut changed = h2.clone();
        changed[0]["details"] = json!("x".repeat(500));
        let Ok(h3) = record_task_history(Value::Array(h2), Value::Array(changed), 300.0) else {
            panic!("h3 failed");
        };
        assert_eq!(h3[0]["history"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            h3[0]["history"][1]["details"].as_str().map(str::len),
            Some(400)
        );
    }

    #[test]
    fn periods_rollups_ranges_and_formatters_match_spec() {
        assert_eq!(
            report_periods(json!({
                "intervalMs": DEFAULT_REPORT_INTERVAL_MS,
                "rollupFactors": DEFAULT_REPORT_ROLLUP_FACTORS
            })),
            Ok(vec![900_000.0, 3_600_000.0, 14_400_000.0])
        );
        assert_eq!(
            report_periods(json!({"intervalMs": 60001, "rollupFactors": [2.5, 2]})),
            Ok(vec![60001.0, 150003.0, 300006.0])
        );
        assert_eq!(
            valid_report_periods(vec![900_000.0, 3_600_000.0, 14_400_000.0]),
            Ok(true)
        );
        assert_eq!(valid_report_periods(vec![]), Ok(false));
        assert_eq!(valid_report_periods(vec![59_999.0]), Ok(false));
        assert_eq!(valid_report_periods(vec![60_000.0, 60_000.0]), Ok(false));
        assert_eq!(
            valid_report_periods(vec![60_000.0, HISTORY_MS + 1.0]),
            Ok(false)
        );

        assert_eq!(
            saved_period(json!({"level": 2, "policy": "[60000,5,3]"})),
            Ok(Some(900_000.0))
        );
        assert_eq!(
            saved_period(json!({"level": 3, "policy": "[60000,5,3]"})),
            Ok(None)
        );
        assert_eq!(
            saved_period(json!({"level": 0, "policy": "legacy-policy"})),
            Ok(None)
        );

        let activity =
            json!({"start": 0, "olderWorkMs": 0, "ranges": [[0, 24000]], "open": 3624000});
        assert_eq!(
            active_ranges(
                json!({"start": 0, "olderWorkMs": 0, "ranges": [[0, 24000]], "open": null}),
                1000.0,
                60000.0
            ),
            Ok(vec![json!([1000, 24000])])
        );
        assert_eq!(
            report_ranges(json!({"start": 0, "end": 3660000}), activity.clone()),
            Ok(json!([[0, 24000], [3624000, 3660000]]))
        );
        assert_eq!(
            report_ranges(
                json!({"start": 0, "end": 3660000, "ranges": [[0, 60000]]}),
                activity
            ),
            Ok(json!([[0, 60000]]))
        );
        assert_eq!(
            report_ranges(json!({"start": 0, "end": 3660000}), js::undefined()),
            Ok(js::undefined())
        );

        assert_eq!(minute_at(125_432.0), Ok(120_000.0));
        assert_eq!(format_period(900_000.0), Ok("15m".into()));
        assert_eq!(format_period(3_600_000.0), Ok("1h".into()));
        assert_eq!(format_period(14_400_000.0), Ok("4h".into()));
        assert_eq!(format_period(86_400_000.0), Ok("1d".into()));
        assert_eq!(format_period(125.0), Ok("0.13s".into()));
        assert_eq!(format_duration(59_000.0), Ok("59s".into()));
        assert_eq!(format_duration(125_000.0), Ok("2m 5s".into()));
        assert_eq!(format_duration(3_660_000.0), Ok("1h 1m".into()));
    }
}
