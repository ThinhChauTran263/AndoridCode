//! Pure-Rust port of DeepSeek Harness `agent-team` task DAG, validation,
//! task-view overlap warnings, CAS task-board state machine, and snapshot reducer.

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

const MAX_SAFE_INTEGER: f64 = ((1_u64 << 53) - 1) as f64;

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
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

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_prop<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    if is_nullish(v) {
        return Err(format!(
            "TypeError: Cannot read properties of null or undefined (reading '{key}')"
        ));
    }
    Ok(v.as_object()
        .and_then(|o| o.get(key))
        .filter(|val| !js::is_undefined(val)))
}

fn js_prop_raw(v: &Value, key: &str) -> Result<Value, String> {
    if is_nullish(v) {
        return Err(format!(
            "TypeError: Cannot read properties of null or undefined (reading '{key}')"
        ));
    }
    Ok(v.as_object()
        .and_then(|o| o.get(key))
        .cloned()
        .unwrap_or_else(js::undefined))
}

fn js_same_value_zero(a: &Value, b: &Value) -> bool {
    if js::is_undefined(a) && js::is_undefined(b) {
        return true;
    }
    if let (Some(na), Some(nb)) = (js::as_number(a), js::as_number(b)) {
        return (na.is_nan() && nb.is_nan()) || na == nb;
    }
    a == b
}

fn js_strict_eq(a: &Value, b: &Value) -> bool {
    if js::is_undefined(a) && js::is_undefined(b) {
        return true;
    }
    if let (Some(na), Some(nb)) = (js::as_number(a), js::as_number(b)) {
        return na == nb;
    }
    a == b
}

fn js_to_string(v: Option<&Value>) -> String {
    let Some(v) = v else {
        return "undefined".to_string();
    };
    if js::is_undefined(v) {
        return "undefined".to_string();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n);
    }
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(|item| {
                if is_nullish(item) {
                    String::new()
                } else {
                    js_to_string(Some(item))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
        Value::Number(_) => String::new(),
    }
}

fn js_iter_values(v: Option<&Value>, label: &str) -> Result<Vec<Value>, String> {
    let Some(val) = v else {
        return Err(format!("TypeError: {label} is not iterable"));
    };
    match val {
        Value::Array(arr) => Ok(arr.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err(format!("TypeError: {label} is not iterable")),
    }
}

fn js_require_array<'a>(v: Option<&'a Value>, label: &str) -> Result<&'a Vec<Value>, String> {
    match v {
        Some(Value::Array(arr)) => Ok(arr),
        _ => Err(format!("TypeError: {label} is not an array")),
    }
}

fn read_str_prop<'a>(v: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    Ok(js_prop(v, key)?.and_then(Value::as_str))
}

fn read_num_prop(v: &Value, key: &str) -> Result<Option<f64>, String> {
    Ok(js_prop(v, key)?.and_then(js::as_number))
}

fn required_text_check(
    value: &str,
    field: &str,
    max_length: f64,
) -> Result<String, (&'static str, String)> {
    let text = js_trim(value);
    if text.is_empty() {
        return Err((
            "TEAM_INVALID_ARGUMENT",
            format!("{field} must be non-empty"),
        ));
    }
    let utf16_len = text.encode_utf16().count() as f64;
    if utf16_len > max_length {
        return Err((
            "TEAM_INVALID_ARGUMENT",
            format!(
                "{field} exceeds {} characters",
                js::number_to_string(max_length)
            ),
        ));
    }
    Ok(text.to_string())
}

/// Port of `requiredText` (`validation.ts`).
pub fn required_text(value: String, field: String, max_length: f64) -> Result<String, String> {
    required_text_check(&value, &field, max_length)
        .map_err(|(code, msg)| format!("Error: {code}: {msg}"))
}

fn has_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn write_scope_check(value: &str) -> Result<String, (&'static str, String)> {
    let replaced = value.replace('\\', "/");
    let stripped_lead = replaced.strip_prefix("./").unwrap_or(&replaced);
    let normalized = stripped_lead.trim_end_matches('/');
    let invalid_segment = normalized
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || has_drive_prefix(normalized)
        || invalid_segment
    {
        let quoted = serde_json::to_string(value).unwrap_or_else(|_| format!("\"{value}\""));
        return Err((
            "TEAM_INVALID_WRITE_SCOPE",
            format!("invalid workspace-relative write scope {quoted}"),
        ));
    }
    Ok(normalized.to_string())
}

/// Port of `writeScope` (`validation.ts`).
pub fn write_scope(value: String) -> Result<String, String> {
    write_scope_check(&value).map_err(|(code, msg)| format!("Error: {code}: {msg}"))
}

fn graph_err_code(violation: &str) -> &'static str {
    match violation {
        "missing" => "TEAM_TASK_NOT_FOUND",
        "duplicate" => "TEAM_INVALID_ARGUMENT",
        "cycle" => "TEAM_TASK_DEPENDENCY_CYCLE",
        _ => "TEAM_INVALID_ARGUMENT",
    }
}

fn map_set_js(entries: &mut Vec<(Value, Value)>, key: Value, val: Value) {
    if let Some((_, existing)) = entries
        .iter_mut()
        .find(|(k, _)| js_same_value_zero(k, &key))
    {
        *existing = val;
    } else {
        entries.push((key, val));
    }
}

fn map_get_js<'a>(entries: &'a [(Value, Value)], key: &Value) -> Option<&'a Value> {
    entries
        .iter()
        .find(|(k, _)| js_same_value_zero(k, key))
        .map(|(_, v)| v)
}

fn check_graph_internal(
    current: &[Value],
    candidate: &Value,
) -> Result<Result<(), (&'static str, &'static str, String)>, String> {
    let mut tasks: Vec<(Value, Value)> = Vec::with_capacity(current.len() + 1);
    for t in current {
        let id = js_prop_raw(t, "id")?;
        map_set_js(&mut tasks, id, t.clone());
    }
    let cand_id = js_prop_raw(candidate, "id")?;
    map_set_js(&mut tasks, cand_id, candidate.clone());

    for (_, task) in &tasks {
        if read_str_prop(task, "status")? == Some("deleted") {
            continue;
        }
        let task_id = js_prop_raw(task, "id")?;
        let blocked_by = js_iter_values(js_prop(task, "blockedBy")?, "task.blockedBy")?;
        let mut seen: Vec<Value> = Vec::new();
        for blocker_id in &blocked_by {
            if js_strict_eq(blocker_id, &task_id) {
                return Ok(Err((
                    "cycle",
                    graph_err_code("cycle"),
                    format!(
                        "team task \"{}\" cannot block itself",
                        js_to_string(Some(&task_id))
                    ),
                )));
            }
            if seen.iter().any(|s| js_same_value_zero(s, blocker_id)) {
                return Ok(Err((
                    "duplicate",
                    graph_err_code("duplicate"),
                    format!(
                        "team task \"{}\" repeats blocker \"{}\"",
                        js_to_string(Some(&task_id)),
                        js_to_string(Some(blocker_id))
                    ),
                )));
            }
            let blocker = map_get_js(&tasks, blocker_id);
            let missing_or_deleted = match blocker {
                None => true,
                Some(b) => read_str_prop(b, "status")? == Some("deleted"),
            };
            if missing_or_deleted {
                return Ok(Err((
                    "missing",
                    graph_err_code("missing"),
                    format!(
                        "blocker task \"{}\" for \"{}\" is missing or deleted",
                        js_to_string(Some(blocker_id)),
                        js_to_string(Some(&task_id))
                    ),
                )));
            }
            seen.push(blocker_id.clone());
        }
    }

    let mut visiting: Vec<Value> = Vec::new();
    let mut visited: Vec<Value> = Vec::new();
    let mut cycle_id: Option<Value> = None;

    fn visit(
        id: &Value,
        tasks: &[(Value, Value)],
        visiting: &mut Vec<Value>,
        visited: &mut Vec<Value>,
        cycle_id: &mut Option<Value>,
    ) -> Result<(), String> {
        if cycle_id.is_some() {
            return Ok(());
        }
        if visiting.iter().any(|v| js_same_value_zero(v, id)) {
            *cycle_id = Some(id.clone());
            return Ok(());
        }
        if visited.iter().any(|v| js_same_value_zero(v, id)) {
            return Ok(());
        }
        let Some(task) = map_get_js(tasks, id) else {
            return Ok(());
        };
        if read_str_prop(task, "status")? == Some("deleted") {
            return Ok(());
        }
        visiting.push(id.clone());
        let blocked_by = js_iter_values(js_prop(task, "blockedBy")?, "task.blockedBy")?;
        for blocker_id in &blocked_by {
            visit(blocker_id, tasks, visiting, visited, cycle_id)?;
            if cycle_id.is_some() {
                return Ok(());
            }
        }
        if let Some(pos) = visiting.iter().position(|v| js_same_value_zero(v, id)) {
            visiting.remove(pos);
        }
        visited.push(id.clone());
        Ok(())
    }

    for (_, task) in &tasks {
        let tid = js_prop_raw(task, "id")?;
        visit(&tid, &tasks, &mut visiting, &mut visited, &mut cycle_id)?;
        if let Some(cid) = cycle_id {
            return Ok(Err((
                "cycle",
                graph_err_code("cycle"),
                format!(
                    "task dependency cycle includes \"{}\"",
                    js_to_string(Some(&cid))
                ),
            )));
        }
    }

    Ok(Ok(()))
}

/// Port of `checkTaskGraphCandidate` (`task-graph.ts`).
pub fn check_task_graph_candidate(current: Value, candidate: Value) -> Result<Value, String> {
    let current_arr = js_require_array(Some(&current), "current")?;
    match check_graph_internal(current_arr, &candidate)? {
        Ok(()) => Ok(json!({ "ok": true })),
        Err((violation, code, message)) => Ok(json!({
            "ok": false,
            "violation": violation,
            "code": code,
            "message": message,
        })),
    }
}

fn scopes_overlap(left: &str, right: &str) -> bool {
    left == right
        || (left.starts_with(right) && left.as_bytes().get(right.len()) == Some(&b'/'))
        || (right.starts_with(left) && right.as_bytes().get(left.len()) == Some(&b'/'))
}

fn task_ready_lazy(state: &Value, task: &Value) -> Result<bool, String> {
    let blocked_by = js_require_array(js_prop(task, "blockedBy")?, "task.blockedBy")?;
    for id in blocked_by {
        let tasks = js_require_array(js_prop(state, "tasks")?, "state.tasks")?;
        let mut completed = false;
        for candidate in tasks {
            let cid = js_prop_raw(candidate, "id")?;
            if js_strict_eq(&cid, id) {
                completed = read_str_prop(candidate, "status")? == Some("completed");
                break;
            }
        }
        if !completed {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Port of `taskReady` (`task-view.ts`).
pub fn task_ready(state: Value, task: Value) -> Result<bool, String> {
    task_ready_lazy(&state, &task)
}

fn project_task_view_lazy(state: &Value, task: &Value) -> Result<Value, String> {
    let status_val = js_prop_raw(task, "status")?;
    let status_str = status_val.as_str();
    let task_id = js_prop_raw(task, "id")?;

    let mut warnings: Vec<String> = Vec::new();
    let mut seen_warnings: HashSet<String> = HashSet::new();
    if matches!(status_str, Some("pending" | "in_progress")) {
        let tasks = js_iter_values(js_prop(state, "tasks")?, "state.tasks")?;
        for other in &tasks {
            let other_id = js_prop_raw(other, "id")?;
            if js_strict_eq(&other_id, &task_id) {
                continue;
            }
            if read_str_prop(other, "status")? != Some("in_progress") {
                continue;
            }
            let task_scopes_arr =
                js_require_array(js_prop(task, "writeScopes")?, "task.writeScopes")?;
            let other_scopes_arr =
                js_require_array(js_prop(other, "writeScopes")?, "other.writeScopes")?;
            let mut overlaps = false;
            for left_v in task_scopes_arr {
                let left = left_v
                    .as_str()
                    .ok_or_else(|| "TypeError: left.startsWith is not a function".to_string())?;
                for right_v in other_scopes_arr {
                    let right = right_v.as_str().ok_or_else(|| {
                        "TypeError: right.startsWith is not a function".to_string()
                    })?;
                    if scopes_overlap(left, right) {
                        overlaps = true;
                        break;
                    }
                }
                if overlaps {
                    break;
                }
            }
            if overlaps {
                let w = format!(
                    "write scopes overlap with {}",
                    js_to_string(Some(&other_id))
                );
                if seen_warnings.insert(w.clone()) {
                    warnings.push(w);
                }
            }
        }
    }

    let revision = js_prop_raw(task, "revision")?;
    let subject = js_prop_raw(task, "subject")?;
    let description = js_prop_raw(task, "description")?;
    let blocked_by_arr = js_iter_values(js_prop(task, "blockedBy")?, "task.blockedBy")?;
    let write_scopes_arr = js_iter_values(js_prop(task, "writeScopes")?, "task.writeScopes")?;
    let owner_id = js_prop(task, "ownerId")?.cloned();
    let owner_name = js_prop(task, "ownerName")?.cloned();
    let ready = status_str == Some("pending") && task_ready_lazy(state, task)?;

    let mut out = Map::new();
    out.insert("id".to_string(), task_id);
    out.insert("revision".to_string(), revision);
    out.insert("subject".to_string(), subject);
    out.insert("description".to_string(), description);
    out.insert("status".to_string(), status_val);
    out.insert("blockedBy".to_string(), Value::Array(blocked_by_arr));
    out.insert("writeScopes".to_string(), Value::Array(write_scopes_arr));
    if let Some(oid) = owner_id {
        out.insert("ownerId".to_string(), oid);
    }
    if let Some(oname) = owner_name {
        out.insert("ownerName".to_string(), oname);
    }
    out.insert("ready".to_string(), Value::Bool(ready));
    out.insert(
        "writeScopeWarnings".to_string(),
        Value::Array(warnings.into_iter().map(Value::String).collect()),
    );
    Ok(Value::Object(out))
}

/// Port of `projectTaskView` (`task-view.ts`).
pub fn project_task_view(state: Value, task: Value) -> Result<Value, String> {
    project_task_view_lazy(&state, &task)
}

fn err_result(code: &str, message: impl Into<String>) -> Value {
    json!({
        "ok": false,
        "code": code,
        "message": message.into(),
    })
}

fn check_enabled(state: &Value) -> Result<bool, String> {
    Ok(js_prop(state, "enabled")? == Some(&Value::Bool(true)))
}

fn validate_dependencies(
    values: &[Value],
    tasks: &[Value],
    self_id: Option<&Value>,
) -> Result<Result<Vec<Value>, (&'static str, String)>, String> {
    let mut seen: Vec<Value> = Vec::new();
    let mut result: Vec<Value> = Vec::with_capacity(values.len());
    for val in values {
        if let Some(sid) = self_id
            && js_strict_eq(val, sid)
        {
            return Ok(Err((
                "TEAM_TASK_DEPENDENCY_CYCLE",
                "a team task cannot block itself".to_string(),
            )));
        }
        if seen.iter().any(|s| js_same_value_zero(s, val)) {
            return Ok(Err((
                "TEAM_INVALID_ARGUMENT",
                format!("duplicate blocker \"{}\"", js_to_string(Some(val))),
            )));
        }
        let mut found_active = false;
        for candidate in tasks {
            let cid = js_prop_raw(candidate, "id")?;
            if js_strict_eq(&cid, val) {
                found_active = read_str_prop(candidate, "status")? != Some("deleted");
                break;
            }
        }
        if !found_active {
            return Ok(Err((
                "TEAM_TASK_NOT_FOUND",
                format!("blocker task \"{}\" not found", js_to_string(Some(val))),
            )));
        }
        seen.push(val.clone());
        result.push(val.clone());
    }
    Ok(Ok(result))
}

fn normalize_write_scopes(
    values: &[Value],
) -> Result<Result<Vec<Value>, (&'static str, String)>, String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for raw in values {
        let Some(s) = raw.as_str() else {
            return Err("TypeError: value.replaceAll is not a function".to_string());
        };
        match write_scope_check(s) {
            Ok(norm) => {
                if seen.insert(norm.clone()) {
                    out.push(Value::String(norm));
                }
            }
            Err(e) => return Ok(Err(e)),
        }
    }
    Ok(Ok(out))
}

fn without_owner(task: &Value) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    if let Some(obj) = task.as_object() {
        for (k, v) in obj {
            if k != "ownerId" && k != "ownerName" {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(out)
}

/// Port of `createTeamTask` (`task-board.ts`).
pub fn create_team_task(state: Value, max_tasks: f64, request: Value) -> Result<Value, String> {
    if !check_enabled(&state)? {
        return Ok(err_result(
            "TEAM_DISABLED",
            "enable Agent Teams for this Session before using the task board",
        ));
    }
    let tasks = js_require_array(js_prop(&state, "tasks")?, "state.tasks")?;
    let mut active_count = 0usize;
    for t in tasks {
        if read_str_prop(t, "status")? != Some("deleted") {
            active_count += 1;
        }
    }
    if (active_count as f64) >= max_tasks {
        return Ok(err_result(
            "TEAM_TASK_LIMIT",
            format!(
                "Team task limit {} reached",
                js::number_to_string(max_tasks)
            ),
        ));
    }
    let next_num_val = js_prop_raw(&state, "nextTaskNumber")?;
    let id = format!("task-{}", js_to_string(Some(&next_num_val)));
    let id_val = Value::String(id.clone());
    for t in tasks {
        let tid = js_prop_raw(t, "id")?;
        if js_strict_eq(&tid, &id_val) {
            return Ok(err_result(
                "TEAM_TASK_LIMIT",
                "Team task id space exhausted",
            ));
        }
    }

    let subject_raw = js_prop(&request, "subject")?
        .and_then(Value::as_str)
        .ok_or_else(|| "TypeError: value.trim is not a function".to_string())?;
    let subject = match required_text_check(subject_raw, "subject", 200.0) {
        Ok(v) => v,
        Err((code, msg)) => return Ok(err_result(code, msg)),
    };
    let desc_raw = js_prop(&request, "description")?
        .and_then(Value::as_str)
        .ok_or_else(|| "TypeError: value.trim is not a function".to_string())?;
    let description = match required_text_check(desc_raw, "description", 16_384.0) {
        Ok(v) => v,
        Err((code, msg)) => return Ok(err_result(code, msg)),
    };

    let blocked_by_in = match js_prop(&request, "blockedBy")? {
        None => Vec::new(),
        Some(v) if is_nullish(v) => Vec::new(),
        Some(v) => js_iter_values(Some(v), "request.blockedBy")?,
    };
    let blocked_by = match validate_dependencies(&blocked_by_in, tasks, None)? {
        Ok(v) => v,
        Err((code, msg)) => return Ok(err_result(code, msg)),
    };

    let write_scopes_in = match js_prop(&request, "writeScopes")? {
        None => Vec::new(),
        Some(v) if is_nullish(v) => Vec::new(),
        Some(v) => js_iter_values(Some(v), "request.writeScopes")?,
    };
    let write_scopes = match normalize_write_scopes(&write_scopes_in)? {
        Ok(v) => v,
        Err((code, msg)) => return Ok(err_result(code, msg)),
    };

    let task = json!({
        "id": id,
        "revision": 1,
        "subject": subject,
        "description": description,
        "status": "pending",
        "blockedBy": blocked_by,
        "writeScopes": write_scopes,
    });

    if let Err((_, code, msg)) = check_graph_internal(tasks, &task)? {
        return Ok(err_result(code, msg));
    }
    let view = project_task_view_lazy(&state, &task)?;
    Ok(json!({
        "ok": true,
        "task": task,
        "view": view,
    }))
}

/// Port of `getTeamTask` (`task-board.ts`).
pub fn get_team_task(state: Value, id: String) -> Result<Value, String> {
    if !check_enabled(&state)? {
        return Ok(err_result(
            "TEAM_DISABLED",
            "enable Agent Teams for this Session before using the task board",
        ));
    }
    let tasks = js_require_array(js_prop(&state, "tasks")?, "state.tasks")?;
    let id_val = Value::String(id.clone());
    for candidate in tasks {
        let cid = js_prop_raw(candidate, "id")?;
        if js_strict_eq(&cid, &id_val) {
            let view = project_task_view_lazy(&state, candidate)?;
            return Ok(json!({ "ok": true, "view": view }));
        }
    }
    Ok(err_result(
        "TEAM_TASK_NOT_FOUND",
        format!("team task \"{id}\" not found"),
    ))
}

/// Port of `listTeamTasks` (`task-board.ts`).
pub fn list_team_tasks(state: Value) -> Result<Value, String> {
    if !check_enabled(&state)? {
        return Ok(err_result(
            "TEAM_DISABLED",
            "enable Agent Teams for this Session before using the task board",
        ));
    }
    let tasks = js_require_array(js_prop(&state, "tasks")?, "state.tasks")?;
    let mut views = Vec::new();
    for task in tasks {
        if read_str_prop(task, "status")? != Some("deleted") {
            views.push(project_task_view_lazy(&state, task)?);
        }
    }
    Ok(json!({ "ok": true, "tasks": views }))
}

/// Port of `updateTeamTask` (`task-board.ts`).
pub fn update_team_task(
    state: Value,
    caller_id: String,
    caller_name: String,
    root_id: String,
    root_name: String,
    request: Value,
    descendants: Value,
) -> Result<Value, String> {
    if !check_enabled(&state)? {
        return Ok(err_result(
            "TEAM_DISABLED",
            "enable Agent Teams for this Session before using the task board",
        ));
    }
    let tasks = js_require_array(js_prop(&state, "tasks")?, "state.tasks")?;
    let req_task_id = js_prop_raw(&request, "taskId")?;

    let mut current_opt: Option<&Value> = None;
    for task in tasks {
        let tid = js_prop_raw(task, "id")?;
        if js_strict_eq(&tid, &req_task_id) {
            current_opt = Some(task);
            break;
        }
    }
    let Some(current) = current_opt else {
        return Ok(err_result(
            "TEAM_TASK_NOT_FOUND",
            format!(
                "team task \"{}\" not found",
                js_to_string(Some(&req_task_id))
            ),
        ));
    };

    let current_id = js_prop_raw(current, "id")?;
    let current_id_str = js_to_string(Some(&current_id));
    let current_rev_val = js_prop_raw(current, "revision")?;
    let expected_rev_val = js_prop_raw(&request, "expectedRevision")?;
    if !js_strict_eq(&current_rev_val, &expected_rev_val) {
        return Ok(err_result(
            "TEAM_TASK_STALE_REVISION",
            format!(
                "stale team task \"{current_id_str}\" revision {}; current revision is {}",
                js_to_string(Some(&expected_rev_val)),
                js_to_string(Some(&current_rev_val))
            ),
        ));
    }

    let current_status_val = js_prop_raw(current, "status")?;
    let current_status = current_status_val.as_str();
    if current_status == Some("deleted") {
        return Ok(err_result(
            "TEAM_TASK_DELETED",
            format!("team task \"{current_id_str}\" is deleted"),
        ));
    }

    let lead = caller_id == root_id;
    let current_owner_id = js_prop(current, "ownerId")?;
    let caller_id_val = Value::String(caller_id.clone());
    let owner = current_owner_id.is_some_and(|oid| js_strict_eq(oid, &caller_id_val));
    let unauthorized = || {
        err_result(
            "TEAM_TASK_UNAUTHORIZED",
            "task mutation requires its owner or Team Lead",
        )
    };

    let action_val = js_prop_raw(&request, "action")?;
    let action = action_val.as_str();
    let mut next: Map<String, Value> = match action {
        Some("claim") => {
            if let Some(oid) = current_owner_id
                && !js_strict_eq(oid, &caller_id_val)
            {
                return Ok(err_result(
                    "TEAM_TASK_ALREADY_CLAIMED",
                    format!("team task \"{current_id_str}\" is owned by another member"),
                ));
            }
            if current_status != Some("pending") {
                return Ok(err_result(
                    "TEAM_TASK_BLOCKED",
                    format!(
                        "team task \"{current_id_str}\" is {}; claim requires pending",
                        js_to_string(Some(&current_status_val))
                    ),
                ));
            }
            if !task_ready_lazy(&state, current)? {
                return Ok(err_result(
                    "TEAM_TASK_BLOCKED",
                    format!(
                        "team task \"{current_id_str}\" has unfinished dependencies; complete them before claiming"
                    ),
                ));
            }
            let mut m = without_owner(current)?;
            m.insert(
                "status".to_string(),
                Value::String("in_progress".to_string()),
            );
            m.insert("ownerId".to_string(), Value::String(caller_id.clone()));
            if caller_name != caller_id {
                m.insert("ownerName".to_string(), Value::String(caller_name));
            }
            m
        }
        Some("release") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            if current_status != Some("in_progress") {
                return Ok(err_result(
                    "TEAM_TASK_INVALID_TRANSITION",
                    "only an in-progress task can be released",
                ));
            }
            let mut m = without_owner(current)?;
            m.insert("status".to_string(), Value::String("pending".to_string()));
            m
        }
        Some("edit") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            let req_subject = js_prop(&request, "subject")?;
            let req_desc = js_prop(&request, "description")?;
            let req_scopes = js_prop(&request, "writeScopes")?;
            if req_subject.is_none() && req_desc.is_none() && req_scopes.is_none() {
                return Ok(err_result(
                    "TEAM_INVALID_ARGUMENT",
                    "task edit requires subject, description, or write_scopes",
                ));
            }
            let mut m = current.as_object().cloned().unwrap_or_default();
            if let Some(sub_val) = req_subject {
                let Some(s) = sub_val.as_str() else {
                    return Err("TypeError: value.trim is not a function".to_string());
                };
                match required_text_check(s, "subject", 200.0) {
                    Ok(v) => {
                        m.insert("subject".to_string(), Value::String(v));
                    }
                    Err((code, msg)) => return Ok(err_result(code, msg)),
                }
            }
            if let Some(desc_val) = req_desc {
                let Some(s) = desc_val.as_str() else {
                    return Err("TypeError: value.trim is not a function".to_string());
                };
                match required_text_check(s, "description", 16_384.0) {
                    Ok(v) => {
                        m.insert("description".to_string(), Value::String(v));
                    }
                    Err((code, msg)) => return Ok(err_result(code, msg)),
                }
            }
            if let Some(scopes_val) = req_scopes {
                let arr = js_iter_values(Some(scopes_val), "request.writeScopes")?;
                match normalize_write_scopes(&arr)? {
                    Ok(v) => {
                        m.insert("writeScopes".to_string(), Value::Array(v));
                    }
                    Err((code, msg)) => return Ok(err_result(code, msg)),
                }
            }
            m
        }
        Some("set_dependencies") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            let Some(blocked_val) = js_prop(&request, "blockedBy")? else {
                return Ok(err_result(
                    "TEAM_INVALID_ARGUMENT",
                    "set_dependencies requires blocked_by",
                ));
            };
            let arr = js_iter_values(Some(blocked_val), "request.blockedBy")?;
            let deps = match validate_dependencies(&arr, tasks, Some(&current_id))? {
                Ok(v) => v,
                Err((code, msg)) => return Ok(err_result(code, msg)),
            };
            let mut m = current.as_object().cloned().unwrap_or_default();
            m.insert("blockedBy".to_string(), Value::Array(deps));
            m
        }
        Some("complete") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            if current_status != Some("in_progress") {
                return Ok(err_result(
                    "TEAM_TASK_INVALID_TRANSITION",
                    "only an in-progress task can complete",
                ));
            }
            let mut m = current.as_object().cloned().unwrap_or_default();
            m.insert("status".to_string(), Value::String("completed".to_string()));
            m
        }
        Some("reopen") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            if current_status != Some("completed") {
                return Ok(err_result(
                    "TEAM_TASK_INVALID_TRANSITION",
                    "only a completed task can reopen",
                ));
            }
            let mut m = without_owner(current)?;
            m.insert("status".to_string(), Value::String("pending".to_string()));
            m
        }
        Some("reassign") => {
            if !lead {
                return Ok(err_result(
                    "TEAM_LEAD_REQUIRED",
                    "only the Team Lead can reassign tasks",
                ));
            }
            if !matches!(current_status, Some("pending" | "in_progress")) {
                return Ok(err_result(
                    "TEAM_TASK_INVALID_TRANSITION",
                    "only a pending or in-progress task can be reassigned",
                ));
            }
            let Some(target_owner_val) = js_prop(&request, "owner")? else {
                let mut m = without_owner(current)?;
                m.insert("status".to_string(), Value::String("pending".to_string()));
                return finalize_update(&state, tasks, m, &current_rev_val);
            };
            if !task_ready_lazy(&state, current)? {
                return Ok(err_result(
                    "TEAM_TASK_BLOCKED",
                    format!("team task \"{current_id_str}\" is blocked"),
                ));
            }
            let root_id_val = Value::String(root_id);
            let mut m = without_owner(current)?;
            m.insert(
                "status".to_string(),
                Value::String("in_progress".to_string()),
            );
            if js_strict_eq(target_owner_val, &root_id_val) {
                m.insert("ownerId".to_string(), target_owner_val.clone());
                m.insert("ownerName".to_string(), Value::String(root_name));
            } else {
                let desc_arr = js_require_array(Some(&descendants), "descendants")?;
                let mut found_member: Option<&Value> = None;
                for entry in desc_arr {
                    let eid = js_prop_raw(entry, "id")?;
                    if js_strict_eq(&eid, target_owner_val) {
                        found_member = Some(entry);
                        break;
                    }
                }
                let Some(member) = found_member else {
                    return Ok(err_result(
                        "TEAM_MEMBER_NOT_FOUND",
                        format!(
                            "agent \"{}\" is not a continuable descendant of this task board's root",
                            js_to_string(Some(target_owner_val))
                        ),
                    ));
                };
                m.insert("ownerId".to_string(), target_owner_val.clone());
                if let Some(path) = js_prop(member, "path")? {
                    m.insert("ownerName".to_string(), path.clone());
                }
            }
            m
        }
        Some("delete") => {
            if !lead && !owner {
                return Ok(unauthorized());
            }
            for task in tasks {
                if read_str_prop(task, "status")? == Some("deleted") {
                    continue;
                }
                let tid = js_prop_raw(task, "id")?;
                if js_strict_eq(&tid, &current_id) {
                    continue;
                }
                let blocked_by = js_require_array(js_prop(task, "blockedBy")?, "task.blockedBy")?;
                if blocked_by
                    .iter()
                    .any(|b| js_same_value_zero(b, &current_id))
                {
                    return Ok(err_result(
                        "TEAM_TASK_HAS_DEPENDENTS",
                        format!(
                            "team task \"{current_id_str}\" still blocks \"{}\"",
                            js_to_string(Some(&tid))
                        ),
                    ));
                }
            }
            let mut m = current.as_object().cloned().unwrap_or_default();
            m.insert("status".to_string(), Value::String("deleted".to_string()));
            m
        }
        _ => {
            return Ok(err_result(
                "TEAM_INVALID_ARGUMENT",
                format!(
                    "unsupported task action {}",
                    js_to_string(Some(&action_val))
                ),
            ));
        }
    };

    let next_rev = js_add_one(&current_rev_val);
    next.insert("revision".to_string(), next_rev);
    finalize_update_ready(&state, tasks, next)
}

fn js_add_one(v: &Value) -> Value {
    if let Some(n) = js::as_number(v) {
        return js::number(n + 1.0);
    }
    match v {
        Value::String(s) => Value::String(format!("{s}1")),
        Value::Null => js::number(1.0),
        Value::Bool(b) => js::number(if *b { 2.0 } else { 1.0 }),
        _ => js::number(f64::NAN),
    }
}

fn finalize_update(
    state: &Value,
    tasks: &[Value],
    mut next: Map<String, Value>,
    current_rev_val: &Value,
) -> Result<Value, String> {
    next.insert("revision".to_string(), js_add_one(current_rev_val));
    finalize_update_ready(state, tasks, next)
}

fn finalize_update_ready(
    state: &Value,
    tasks: &[Value],
    next: Map<String, Value>,
) -> Result<Value, String> {
    let task_val = Value::Object(next);
    if let Err((_, code, msg)) = check_graph_internal(tasks, &task_val)? {
        return Ok(err_result(code, msg));
    }
    let view = project_task_view_lazy(state, &task_val)?;
    Ok(json!({
        "ok": true,
        "task": task_val,
        "view": view,
    }))
}

fn js_math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else {
        a
    }
}

fn parse_numeric_task_id(id: &str) -> Option<f64> {
    let digits = id.strip_prefix("task-")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<f64>().ok()
}

/// Port of `applyTeamTaskSnapshot` (`projection.ts`).
pub fn apply_team_task_snapshot(state: Value, task: Value) -> Result<Value, String> {
    let tasks = js_require_array(js_prop(&state, "tasks")?, "state.tasks")?;
    let task_id_val = js_prop_raw(&task, "id")?;

    let mut found_idx: Option<usize> = None;
    for (idx, candidate) in tasks.iter().enumerate() {
        let cid = js_prop_raw(candidate, "id")?;
        if js_strict_eq(&cid, &task_id_val) {
            found_idx = Some(idx);
            break;
        }
    }

    let task_rev_val = js_prop_raw(&task, "revision")?;
    let id_display = js_to_string(Some(&task_id_val));
    if let Some(idx) = found_idx {
        let prior_rev_val = js_prop_raw(&tasks[idx], "revision")?;
        let expected = js_add_one(&prior_rev_val);
        if !js_strict_eq(&task_rev_val, &expected) {
            return Err(format!(
                "Error: team task \"{id_display}\" revision is not contiguous"
            ));
        }
    } else if !js_strict_eq(&task_rev_val, &Value::from(1)) {
        return Err(format!(
            "Error: team task \"{id_display}\" must begin at revision 1"
        ));
    }

    if let Err((_, _, msg)) = check_graph_internal(tasks, &task)? {
        return Err(format!("Error: {msg}"));
    }

    let mut next_task_number_val = js_prop_raw(&state, "nextTaskNumber")?;
    let id_as_str = js_to_string(Some(&task_id_val));
    if let Some(number) = parse_numeric_task_id(&id_as_str) {
        let cur_num = read_num_prop(&state, "nextTaskNumber")?.unwrap_or(f64::NAN);
        let bumped = if number == MAX_SAFE_INTEGER {
            number
        } else {
            number + 1.0
        };
        next_task_number_val = js::number(js_math_max(cur_num, bumped));
    }

    let mut next_tasks = tasks.clone();
    if let Some(idx) = found_idx {
        next_tasks[idx] = task;
    } else {
        next_tasks.push(task);
    }

    let enabled_val = match js_prop(&state, "enabled")? {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Bool(true),
    };

    let mut out = state.as_object().cloned().unwrap_or_default();
    out.insert("enabled".to_string(), enabled_val);
    out.insert("tasks".to_string(), Value::Array(next_tasks));
    out.insert("nextTaskNumber".to_string(), next_task_number_val);
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_text_and_write_scopes() {
        assert_eq!(
            required_text("  build feature  ".to_string(), "subject".to_string(), 200.0),
            Ok("build feature".to_string())
        );
        assert!(required_text("   ".to_string(), "subject".to_string(), 200.0).is_err());
        assert_eq!(write_scope("./src\\nested///".to_string()), Ok("src/nested".to_string()));
        for bad in ["", ".", "..", "/root", "C:\\root", "a//b", "a/../b"] {
            assert!(write_scope(bad.to_string()).is_err(), "must reject {bad}");
        }
    }

    #[test]
    fn detects_cycles_missing_deps_and_overlap_warnings() {
        let t1 = json!({
            "id": "task-1", "revision": 1, "subject": "a", "description": "a",
            "status": "in_progress", "ownerId": "w1", "ownerName": "alpha",
            "blockedBy": [], "writeScopes": ["src"]
        });
        let t2 = json!({
            "id": "task-2", "revision": 1, "subject": "b", "description": "b",
            "status": "pending", "blockedBy": ["task-1"], "writeScopes": ["src/feature"]
        });
        let Ok(cycle) = check_task_graph_candidate(
            json!([t1, t2]),
            json!({
                "id": "task-1", "revision": 2, "subject": "a", "description": "a",
                "status": "in_progress", "blockedBy": ["task-2"], "writeScopes": ["src"]
            }),
        ) else {
            panic!("graph check must succeed");
        };
        assert_eq!(cycle["ok"], json!(false));
        assert_eq!(cycle["violation"], json!("cycle"));
        assert_eq!(cycle["code"], json!("TEAM_TASK_DEPENDENCY_CYCLE"));

        let state = json!({
            "enabled": true, "id": "lead", "tasks": [t1, t2], "nextTaskNumber": 3
        });
        let Ok(view) = project_task_view(state, t2) else {
            panic!("project_task_view must succeed");
        };
        assert_eq!(view["ready"], json!(false));
        assert_eq!(
            view["writeScopeWarnings"],
            json!(["write scopes overlap with task-1"])
        );
    }

    #[test]
    fn enforces_cas_revisions_and_transitions() {
        let mut state = json!({
            "enabled": true, "id": "lead", "tasks": [], "nextTaskNumber": 1
        });
        let Ok(created) = create_team_task(
            state.clone(),
            10.0,
            json!({
                "subject": "Ship Wave C",
                "description": "Port agent team DAG",
                "writeScopes": ["./src", "src/", "src\\"]
            }),
        ) else {
            panic!("create must succeed");
        };
        assert_eq!(created["ok"], json!(true));
        assert_eq!(created["task"]["writeScopes"], json!(["src"]));
        let Ok(next_state) = apply_team_task_snapshot(state, created["task"].clone()) else {
            panic!("apply must succeed");
        };
        state = next_state;
        assert_eq!(state["nextTaskNumber"], json!(2));

        let Ok(claimed) = update_team_task(
            state.clone(),
            "w1".to_string(),
            "alpha".to_string(),
            "lead".to_string(),
            "lead".to_string(),
            json!({"taskId": "task-1", "expectedRevision": 1, "action": "claim"}),
            json!([]),
        ) else {
            panic!("claim must succeed");
        };
        assert_eq!(claimed["ok"], json!(true));
        assert_eq!(claimed["task"]["revision"], json!(2));
        assert_eq!(claimed["task"]["status"], json!("in_progress"));
        assert_eq!(claimed["task"]["ownerName"], json!("alpha"));

        let Ok(stale) = update_team_task(
            state,
            "w1".to_string(),
            "alpha".to_string(),
            "lead".to_string(),
            "lead".to_string(),
            json!({"taskId": "task-1", "expectedRevision": 99, "action": "claim"}),
            json!([]),
        ) else {
            panic!("stale check must succeed");
        };
        assert_eq!(stale["ok"], json!(false));
        assert_eq!(stale["code"], json!("TEAM_TASK_STALE_REVISION"));
    }
}