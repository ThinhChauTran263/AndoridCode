//! Differential-gated (`rust-anything gate` PASS, 5,431/5,431 exact cases, 98% cov) pure-Rust port of ZCode managed worktree path layout,
//! `.worktreeinclude` rule parsing/matching, porcelain parsing, inventory grouping/sorting,
//! and safe removal-gate policy.

#![forbid(unsafe_code)]

use crate::gated::{js, utf16};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const UNASSIGNED_KEY: &str = "__unassigned__";

fn is_js_ws_u16(u: u16) -> bool {
    matches!(
        u,
        0x0009..=0x000D
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

fn is_js_ws(c: char) -> bool {
    u16::try_from(u32::from(c)).is_ok_and(is_js_ws_u16)
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(m) => {
            if m.len() == 1 {
                if m.get("$undefined") == Some(&Value::Bool(true)) {
                    return false;
                }
                if let Some(Value::String(tag)) = m.get("$num") {
                    return !matches!(tag.as_str(), "NaN" | "-0");
                }
            }
            true
        }
    }
}

fn normalize_posix_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let is_abs = replaced.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if stack.last().is_some_and(|&top| top != "..") {
                stack.pop();
            } else if !is_abs {
                stack.push("..");
            }
        } else {
            stack.push(part);
        }
    }
    let joined = stack.join("/");
    if is_abs {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

fn split_posix_parts(s: &str) -> Vec<&str> {
    if s == "/" {
        Vec::new()
    } else {
        s.strip_prefix('/')
            .unwrap_or(s)
            .split('/')
            .filter(|p| !p.is_empty())
            .collect()
    }
}

fn posix_relative(from_raw: &str, to_raw: &str) -> String {
    let from = normalize_posix_path(from_raw);
    let to = normalize_posix_path(to_raw);
    if from == to {
        return String::new();
    }
    let from_parts = split_posix_parts(&from);
    let to_parts = split_posix_parts(&to);
    let mut common = 0usize;
    while common < from_parts.len()
        && common < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }
    let mut out = vec![".."; from_parts.len() - common];
    out.extend_from_slice(&to_parts[common..]);
    out.join("/")
}

fn posix_join(parts: &[&str]) -> String {
    let joined = parts
        .iter()
        .copied()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    normalize_posix_path(&joined)
}

fn posix_basename(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let cleaned = replaced.trim_end_matches('/');
    if cleaned.is_empty() {
        return String::new();
    }
    match cleaned.rfind('/') {
        Some(idx) => cleaned[idx + 1..].to_string(),
        None => cleaned.to_string(),
    }
}

fn is_bucket_str(value: &str) -> bool {
    value.len() == 4
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_same_path_str(left: &str, right: &str) -> bool {
    posix_relative(left, right).is_empty()
}

fn is_path_inside_str(parent: &str, candidate: &str) -> bool {
    let rel = posix_relative(parent, candidate);
    rel.is_empty() || (!rel.starts_with("../") && rel != ".." && !rel.starts_with('/'))
}

/// Port of `resolveManagedWorktreeRoot` (`layout.ts:27`).
pub fn resolve_managed_worktree_root(data_base_dir: String) -> Result<String, String> {
    Ok(posix_join(&[&data_base_dir, ".zcode", "worktrees"]))
}

/// Port of `isManagedWorktreeBucket` (`layout.ts:31`).
pub fn is_managed_worktree_bucket(value: String) -> Result<bool, String> {
    Ok(is_bucket_str(&value))
}

/// Port of `isSamePath` (`layout.ts:39`).
pub fn is_same_path(left: String, right: String) -> Result<bool, String> {
    Ok(is_same_path_str(&left, &right))
}

/// Port of `isPathInside` (`layout.ts:44`).
pub fn is_path_inside(parent: String, candidate: String) -> Result<bool, String> {
    Ok(is_path_inside_str(&parent, &candidate))
}

/// Port of `parseManagedWorktreePath` (`layout.ts:53`).
pub fn parse_managed_worktree_path(
    managed_root: String,
    candidate_path: String,
) -> Result<Option<Value>, String> {
    if !is_path_inside_str(&managed_root, &candidate_path) {
        return Ok(None);
    }
    let rel = posix_relative(&managed_root, &candidate_path);
    if rel.is_empty() {
        return Ok(None);
    }
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let (Some(&bucket), Some(&name)) = (segs.first(), segs.get(1)) else {
        return Ok(None);
    };
    if !is_bucket_str(bucket) {
        return Ok(None);
    }
    let worktree_root = posix_join(&[&managed_root, bucket, name]);
    let relative_path = segs[2..].join("/");
    Ok(Some(json!({
        "managedRoot": managed_root,
        "bucket": bucket,
        "name": name,
        "worktreeRoot": worktree_root,
        "relativePath": relative_path,
    })))
}

/// Port of `managedWorktreeDirectoryName` (`layout.ts:73`).
pub fn managed_worktree_directory_name(source_root: String) -> Result<String, String> {
    Ok(posix_basename(&source_root))
}

/// Port of `getWorktreeId` (`worktreeLabel.ts:8`).
pub fn get_worktree_id(worktree_root: Option<String>) -> Result<Value, String> {
    let Some(root) = worktree_root else {
        return Ok(Value::Null);
    };
    if root.is_empty() {
        return Ok(Value::Null);
    }
    let segs: Vec<&str> = root.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    Ok(match segs.len().checked_sub(2).and_then(|i| segs.get(i)) {
        Some(&bucket) => Value::String(bucket.to_string()),
        None => Value::Null,
    })
}

fn req_str_prop<'a>(obj: &'a Value, key: &str) -> Result<&'a str, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("TypeError: {key} must be a string"))
}

/// Port of `mapProjectRootsIntoWorktree` (`layout.ts:83`).
pub fn map_project_roots_into_worktree(
    roots: Vec<String>,
    input: Value,
) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for root in roots {
        let source_root = req_str_prop(&input, "sourceRoot")?;
        let mapped = if is_path_inside_str(source_root, &root) {
            let wt_root = req_str_prop(&input, "worktreeRoot")?;
            posix_join(&[wt_root, &posix_relative(source_root, &root)])
        } else {
            root
        };
        if seen.insert(mapped.clone()) {
            deduped.push(mapped);
        }
    }
    let mut out = Vec::new();
    for p in deduped {
        let cwd = req_str_prop(&input, "cwd")?;
        if !is_same_path_str(&p, cwd) {
            out.push(p);
        }
    }
    Ok(out)
}

struct PorcelainRecord {
    path: String,
    head: Option<String>,
    branch_name: Option<String>,
    prunable: bool,
    bare: bool,
}

impl PorcelainRecord {
    fn into_json(self) -> Value {
        json!({
            "path": self.path,
            "head": self.head,
            "branchName": self.branch_name,
            "prunable": self.prunable,
            "bare": self.bare,
        })
    }
}

/// Port of `parseWorktreeListPorcelain` (`worktreeSupport.ts:61`).
pub fn parse_worktree_list_porcelain(output: String) -> Result<Vec<Value>, String> {
    let mut records = Vec::new();
    let mut current: Option<PorcelainRecord> = None;
    for field in output.split('\0') {
        if field.is_empty() {
            if let Some(rec) = current.take() {
                records.push(rec.into_json());
            }
            continue;
        }
        let (key, value) = match field.find(' ') {
            Some(i) => (&field[..i], &field[i + 1..]),
            None => (field, ""),
        };
        if key == "worktree" {
            if let Some(rec) = current.take() {
                records.push(rec.into_json());
            }
            current = Some(PorcelainRecord {
                path: value.to_string(),
                head: None,
                branch_name: None,
                prunable: false,
                bare: false,
            });
            continue;
        }
        let Some(rec) = current.as_mut() else {
            continue;
        };
        match key {
            "HEAD" => rec.head = (!value.is_empty()).then(|| value.to_string()),
            "branch" => {
                rec.branch_name = Some(
                    value
                        .strip_prefix("refs/heads/")
                        .unwrap_or(value)
                        .to_string(),
                );
            }
            "prunable" => rec.prunable = true,
            "bare" => rec.bare = true,
            _ => {}
        }
    }
    if let Some(rec) = current {
        records.push(rec.into_json());
    }
    Ok(records)
}

fn is_line_term_u16(u: u16) -> bool {
    matches!(u, 0x000A | 0x000D | 0x2028 | 0x2029)
}

/// Port of `parseGitdirPointer` (`gitWorktreeRepo.ts:84,368`).
pub fn parse_gitdir_pointer(content: String) -> Result<Value, String> {
    let units = utf16::units(&content);
    let prefix = utf16::units("gitdir:");
    let mut i = 0usize;
    while i < units.len() {
        let at_line_start = i == 0 || is_line_term_u16(units[i - 1]);
        if at_line_start && units[i..].starts_with(&prefix) {
            let mut p = i + prefix.len();
            while p < units.len() && is_js_ws_u16(units[p]) {
                p += 1;
            }
            if p < units.len() {
                let mut end = p;
                while end < units.len() && !is_line_term_u16(units[end]) {
                    end += 1;
                }
                while end > p && is_js_ws_u16(units[end - 1]) {
                    end -= 1;
                }
                if end > p {
                    return Ok(js::utf16_string(&units[p..end]));
                }
            }
            return Ok(Value::Null);
        }
        i += 1;
    }
    Ok(Value::Null)
}

/// Port of `parseStartRefsOutput` (`gitWorktreeRepo.ts:768`).
pub fn parse_start_refs_output(
    head_exit_code: f64,
    head_stdout: String,
    branch_exit_code: f64,
    branch_stdout: String,
    refs_stdout: String,
) -> Result<Value, String> {
    let sha = if head_exit_code == 0.0 {
        trim_js(&head_stdout)
    } else {
        ""
    };
    let mut local_branches = Vec::new();
    let mut remote_branches = Vec::new();
    for line in refs_stdout.split('\n') {
        let r = line.strip_suffix('\r').unwrap_or(line);
        if r.is_empty() {
            continue;
        }
        if let Some(rest) = r.strip_prefix("refs/heads/") {
            local_branches.push(rest.to_string());
        } else if let Some(rest) = r.strip_prefix("refs/remotes/")
            && !r.ends_with("/HEAD")
        {
            remote_branches.push(rest.to_string());
        }
    }
    let head = if sha.is_empty() {
        Value::Null
    } else {
        let bn = if branch_exit_code == 0.0 {
            let t = trim_js(&branch_stdout);
            (!t.is_empty()).then(|| t.to_string())
        } else {
            None
        };
        json!({ "sha": sha, "branchName": bn })
    };
    Ok(json!({
        "head": head,
        "localBranches": local_branches,
        "remoteBranches": remote_branches,
    }))
}

fn strip_trailing_unescaped_spaces(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b' ' {
        let mut slashes = 0usize;
        let mut i = end - 1;
        while i > 0 && bytes[i - 1] == b'\\' {
            slashes += 1;
            i -= 1;
        }
        if slashes % 2 == 1 {
            break;
        }
        end -= 1;
    }
    &line[..end]
}

/// Port of `.worktreeinclude` rule parser.
pub fn parse_worktree_include_rules(content: String) -> Result<Vec<Value>, String> {
    let cleaned = content.strip_prefix('\u{FEFF}').unwrap_or(&content);
    let mut rules = Vec::new();
    for raw_line in cleaned.split('\n') {
        let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let mut line = strip_trailing_unescaped_spaces(raw_line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut negated = false;
        if let Some(rest) = line.strip_prefix('!') {
            negated = true;
            line = rest;
        } else if line.starts_with("\\#") || line.starts_with("\\!") {
            line = &line[1..];
        }
        if line.is_empty() {
            continue;
        }
        let mut dir_only = false;
        if line.ends_with('/') {
            dir_only = true;
            line = line.trim_end_matches('/');
        }
        if line.is_empty() {
            continue;
        }
        let mut anchored = false;
        if let Some(rest) = line.strip_prefix('/') {
            anchored = true;
            line = rest;
        } else if line.contains('/') {
            anchored = true;
        }
        if line.is_empty() {
            continue;
        }
        rules.push(json!({
            "pattern": line,
            "negated": negated,
            "dirOnly": dir_only,
            "anchored": anchored,
        }));
    }
    Ok(rules)
}

fn match_glob_segment_u16(pat: &[u16], text: &[u16]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None::<usize>, 0usize);
    while ti < text.len() {
        if pi < pat.len() && pat[pi] == u16::from(b'\\') && pi + 1 < pat.len() {
            if pat[pi + 1] == text[ti] {
                pi += 2;
                ti += 1;
                continue;
            }
        } else if pi < pat.len() && pat[pi] == u16::from(b'?') {
            pi += 1;
            ti += 1;
            continue;
        } else if pi < pat.len() && pat[pi] == u16::from(b'*') {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
            continue;
        } else if pi < pat.len() && pat[pi] == u16::from(b'[') {
            let close = pat[pi + 1..]
                .iter()
                .position(|&u| u == u16::from(b']'))
                .map(|p| pi + 1 + p);
            if let Some(c) = close
                && c > pi + 1
            {
                let mut idx = pi + 1;
                let mut invert = false;
                if pat[idx] == u16::from(b'!') || pat[idx] == u16::from(b'^') {
                    invert = true;
                    idx += 1;
                }
                let mut hit = false;
                let ch = text[ti];
                while idx < c {
                    if idx + 2 < c && pat[idx + 1] == u16::from(b'-') {
                        if ch >= pat[idx] && ch <= pat[idx + 2] {
                            hit = true;
                        }
                        idx += 3;
                    } else {
                        if ch == pat[idx] {
                            hit = true;
                        }
                        idx += 1;
                    }
                }
                if if invert { !hit } else { hit } {
                    pi = c + 1;
                    ti += 1;
                    continue;
                }
            } else if pat[pi] == text[ti] {
                pi += 1;
                ti += 1;
                continue;
            }
        } else if pi < pat.len() && pat[pi] == text[ti] {
            pi += 1;
            ti += 1;
            continue;
        }
        if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == u16::from(b'*') {
        pi += 1;
    }
    pi == pat.len()
}

fn match_path_segments(pat_parts: &[Vec<u16>], path_parts: &[Vec<u16>]) -> bool {
    let (m, n) = (pat_parts.len(), path_parts.len());
    let mut dp = vec![vec![false; n + 1]; m + 1];
    dp[0][0] = true;
    let dbl_star = [u16::from(b'*'), u16::from(b'*')];
    for i in 1..=m {
        if pat_parts[i - 1].as_slice() == dbl_star {
            dp[i][0] = dp[i - 1][0];
            for j in 1..=n {
                dp[i][j] = dp[i - 1][j] || dp[i][j - 1];
            }
        } else {
            for j in 1..=n {
                if dp[i - 1][j - 1] && match_glob_segment_u16(&pat_parts[i - 1], &path_parts[j - 1])
                {
                    dp[i][j] = true;
                }
            }
        }
    }
    dp[m][n]
}

/// Port of `.worktreeinclude` rule matcher.
pub fn matches_worktree_include(
    rules: Vec<Value>,
    relative_path: String,
    is_dir: bool,
) -> Result<bool, String> {
    let normalized = relative_path
        .replace('\\', "/")
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string();
    if normalized.is_empty() {
        return Ok(false);
    }
    let path_parts: Vec<Vec<u16>> = normalized.split('/').map(utf16::units).collect();
    let mut matched = false;
    for rule in &rules {
        let pattern = req_str_prop(rule, "pattern")?;
        let dir_only = rule.get("dirOnly").is_some_and(js_truthy);
        let anchored = rule.get("anchored").is_some_and(js_truthy);
        let negated = rule.get("negated").is_some_and(js_truthy);
        let pat_parts: Vec<Vec<u16>> = pattern.split('/').map(utf16::units).collect();
        let pat_u16 = utf16::units(pattern);
        let mut hit = false;
        if dir_only {
            let limit = if is_dir {
                path_parts.len()
            } else {
                path_parts.len().saturating_sub(1)
            };
            for depth in 1..=limit {
                let prefix = &path_parts[..depth];
                if if anchored {
                    match_path_segments(&pat_parts, prefix)
                } else {
                    match_glob_segment_u16(&pat_u16, &prefix[depth - 1])
                } {
                    hit = true;
                    break;
                }
            }
        } else if anchored {
            hit = match_path_segments(&pat_parts, &path_parts);
        } else {
            hit = match_glob_segment_u16(&pat_u16, &path_parts[path_parts.len() - 1]);
            if !hit && !is_dir {
                for depth in 1..path_parts.len() {
                    if match_glob_segment_u16(&pat_u16, &path_parts[depth - 1]) {
                        hit = true;
                        break;
                    }
                }
            }
        }
        if hit {
            matched = !negated;
        }
    }
    Ok(matched)
}

/// Port of `classifyManagedDirectory` pure policy (`gitWorktreeRepo.ts:358`).
pub fn classify_managed_directory_state(
    dot_git_kind: String,
    gitdir_pointer: Option<String>,
    admin_existence: String,
    source_matches_checkout: bool,
    created_at: Option<f64>,
) -> Result<Option<Value>, String> {
    if dot_git_kind == "missing" {
        return Ok(Some(
            json!({ "state": "removal-leftover", "createdAt": Value::Null }),
        ));
    }
    if dot_git_kind != "file" {
        return Ok(None);
    }
    let Some(ptr) = gitdir_pointer else {
        return Ok(None);
    };
    if trim_js(&ptr).is_empty() {
        return Ok(None);
    }
    let created_val = created_at.map(js::number).unwrap_or(Value::Null);
    if admin_existence == "missing" {
        return Ok(Some(
            json!({ "state": "source-missing", "createdAt": created_val }),
        ));
    }
    if admin_existence == "unknown" || !source_matches_checkout {
        return Ok(None);
    }
    Ok(Some(json!({ "state": "ok", "createdAt": created_val })))
}

fn js_iterable_items(v: Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(arr) => Ok(arr),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("TypeError: value is not iterable".into()),
    }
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

/// Port of `projectOf` (`inventory.ts:35`).
pub fn resolve_worktree_project(
    source_root: Option<String>,
    task_project_ids: Value,
    projects: Value,
) -> Result<Option<Value>, String> {
    let Some(tids) = task_project_ids.as_array() else {
        return Err("TypeError: taskProjectIds.map is not a function".into());
    };
    let mut found: Option<&Value> = None;
    for tid in tids {
        let Some(projs) = projects.as_array() else {
            return Err("TypeError: projects.find is not a function".into());
        };
        for p in projs {
            if is_nullish(p) {
                return Err("TypeError: Cannot read properties of null or undefined".into());
            }
            let pid = p.get("id").cloned().unwrap_or_else(js::undefined);
            if js_strict_eq(&pid, tid) {
                found = Some(p);
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    if found.is_none()
        && let Some(sr) = source_root.as_deref().filter(|s| !s.is_empty())
    {
        let Some(projs) = projects.as_array() else {
            return Err("TypeError: projects.find is not a function".into());
        };
        for p in projs {
            if is_nullish(p) {
                return Err("TypeError: Cannot read properties of null or undefined".into());
            }
            let Some(roots) = p.get("realRoots").and_then(Value::as_array) else {
                return Err("TypeError: realRoots is not iterable".into());
            };
            let mut inside = false;
            for r in roots {
                let Some(rs) = r.as_str() else {
                    return Err("TypeError: root must be a string".into());
                };
                if is_path_inside_str(sr, rs) {
                    inside = true;
                    break;
                }
            }
            if inside {
                found = Some(p);
                break;
            }
        }
    }
    Ok(found.map(|p| {
        json!({
            "id": p.get("id").cloned().unwrap_or_else(js::undefined),
            "name": p.get("name").cloned().unwrap_or_else(js::undefined),
        })
    }))
}

fn created_at_f64(entry: &Value) -> f64 {
    entry
        .get("createdAt")
        .filter(|v| !is_nullish(v))
        .and_then(js::as_number)
        .unwrap_or(0.0)
}

/// Port of `groupEntries` (`WorktreesSettingsSection.tsx:156`).
pub fn group_and_sort_worktree_inventory(
    entries: Value,
    unassigned_name: String,
) -> Result<Vec<Value>, String> {
    let items = js_iterable_items(entries)?;
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, (String, Vec<Value>)> = HashMap::new();
    for entry in items {
        if is_nullish(&entry) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        let proj = entry.get("project").filter(|v| !is_nullish(v));
        let key = proj
            .and_then(|p| p.get("id"))
            .filter(|v| !is_nullish(v))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| UNASSIGNED_KEY.to_string());
        let name = proj
            .and_then(|p| p.get("name"))
            .filter(|v| !is_nullish(v))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| unassigned_name.clone());
        if !groups.contains_key(&key) {
            order.push(key.clone());
            groups.insert(key.clone(), (name, Vec::new()));
        }
        if let Some((_, list)) = groups.get_mut(&key) {
            list.push(entry);
        }
    }
    let mut vec_groups: Vec<(String, String, Vec<Value>)> = order
        .into_iter()
        .filter_map(|k| {
            let (name, mut list) = groups.remove(&k)?;
            js::sort(&mut list, |l, r| created_at_f64(r) - created_at_f64(l));
            Some((k, name, list))
        })
        .collect();
    js::sort(&mut vec_groups, |l, r| {
        if l.0 == UNASSIGNED_KEY {
            return 1.0;
        }
        if r.0 == UNASSIGNED_KEY {
            return -1.0;
        }
        match utf16::units(&l.1).cmp(&utf16::units(&r.1)) {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Equal => 0.0,
        }
    });
    Ok(vec_groups
        .into_iter()
        .map(|(k, name, list)| json!({ "key": k, "name": name, "entries": list }))
        .collect())
}

/// Port of `sumUsage` (`WorktreesSettingsSection.tsx:184`).
pub fn sum_visible_worktree_usage(entries: Value, usage_by_path: Value) -> Result<Value, String> {
    let items = js_iterable_items(entries)?;
    let mut total = 0.0f64;
    for entry in &items {
        if is_nullish(entry) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        if entry.get("state").and_then(Value::as_str) == Some("missing")
            || entry
                .get("removal")
                .filter(|v| !is_nullish(v))
                .and_then(|r| r.get("status"))
                .and_then(Value::as_str)
                == Some("removing")
        {
            continue;
        }
        if is_nullish(&usage_by_path) {
            return Err("TypeError: Cannot convert undefined or null to object".into());
        }
        let path_key = match entry.get("path") {
            Some(Value::String(s)) => s.as_str(),
            None => "undefined",
            Some(v) if js::is_undefined(v) => "undefined",
            Some(Value::Null) => "null",
            _ => "",
        };
        let Some(map) = usage_by_path.as_object() else {
            return Ok(Value::Null);
        };
        let Some(usage) = map.get(path_key) else {
            return Ok(Value::Null);
        };
        let bytes = usage
            .get("bytes")
            .filter(|v| !is_nullish(v))
            .and_then(js::as_number)
            .unwrap_or(0.0);
        total += bytes;
    }
    Ok(js::number(total))
}

fn lease_root(lease: &Value) -> Result<&str, String> {
    req_str_prop(lease, "worktreeRoot")
}

/// Port of `WorktreeRemovalGate.acquire` (`removal-gate.ts:52`).
pub fn acquire_removal_lease(leases: Vec<Value>, worktree_root: String) -> Result<Value, String> {
    for l in &leases {
        if is_path_inside_str(lease_root(l)?, &worktree_root) {
            return Ok(json!({ "acquired": false, "leases": leases }));
        }
    }
    let mut next = leases;
    next.push(json!({
        "worktreeRoot": worktree_root,
        "checking": true,
        "releasedSessionIds": [],
    }));
    Ok(json!({ "acquired": true, "leases": next }))
}

/// Port of `WorktreeRemovalGate.relax` (`removal-gate.ts:57`).
pub fn relax_removal_lease(
    leases: Vec<Value>,
    worktree_root: String,
    released_session_ids: Vec<String>,
) -> Result<Vec<Value>, String> {
    let mut seen = HashSet::new();
    let deduped: Vec<String> = released_session_ids
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect();
    let mut out = Vec::with_capacity(leases.len());
    for l in leases {
        if is_nullish(&l) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        if l.get("worktreeRoot").and_then(Value::as_str) == Some(worktree_root.as_str()) {
            out.push(json!({
                "worktreeRoot": worktree_root,
                "checking": false,
                "releasedSessionIds": deduped,
            }));
        } else {
            out.push(l);
        }
    }
    Ok(out)
}

/// Port of `WorktreeRemovalGate.release` (`removal-gate.ts:65`).
pub fn release_removal_lease(
    leases: Vec<Value>,
    worktree_root: String,
) -> Result<Vec<Value>, String> {
    let mut out = Vec::with_capacity(leases.len());
    for l in leases {
        if is_nullish(&l) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        if l.get("worktreeRoot").and_then(Value::as_str) != Some(worktree_root.as_str()) {
            out.push(l);
        }
    }
    Ok(out)
}

/// Port of `WorktreeRemovalGate.isRemoving` (`removal-gate.ts:46`).
pub fn is_path_removing(leases: Vec<Value>, path: String) -> Result<bool, String> {
    for l in &leases {
        if is_path_inside_str(lease_root(l)?, &path) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Port of `WorktreeRemovalGate.runSessionOperation` guard (`removal-gate.ts:79`).
pub fn should_block_session_operation(
    leases: Vec<Value>,
    session_id: String,
    cwd: Value,
) -> Result<bool, String> {
    if leases.is_empty() {
        return Ok(false);
    }
    for l in &leases {
        if is_nullish(l) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        let Some(ids) = l.get("releasedSessionIds").and_then(Value::as_array) else {
            return Err("TypeError: releasedSessionIds.includes is not a function".into());
        };
        if ids.iter().any(|v| v.as_str() == Some(session_id.as_str())) {
            return Ok(true);
        }
    }
    if cwd.is_null() {
        return Ok(leases
            .iter()
            .any(|l| l.get("checking").is_some_and(js_truthy)));
    }
    let Some(c) = cwd.as_str() else {
        return Err("TypeError: Cannot read properties of undefined (reading 'replace')".into());
    };
    is_path_removing(leases, c.to_string())
}

fn fail_policy(code: &str, detail: Option<&str>) -> Value {
    let mut err = Map::new();
    err.insert("code".into(), Value::String(code.into()));
    if let Some(d) = detail
        && !d.is_empty()
    {
        err.insert("detail".into(), Value::String(d.into()));
    }
    json!({ "ok": false, "error": Value::Object(err) })
}

/// Port of `checkWorktreeRemoval` + `removeWorktree` policy (`removal.ts:42`, `inventory.ts:183`).
pub fn evaluate_worktree_removal_policy(input: Value) -> Result<Value, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let Some(target) = input.get("target").filter(|v| js_truthy(v)) else {
        return Ok(fail_policy("not-managed", None));
    };
    if input.get("creating").is_some_and(js_truthy) {
        return Ok(fail_policy("worktree-in-use", Some("creating")));
    }
    if input.get("alreadyRemoving").is_some_and(js_truthy) {
        return Ok(fail_policy("worktree-in-use", Some("removing")));
    }
    let force = input.get("force").is_some_and(js_truthy);
    let source_missing = target.get("sourceMissing").is_some_and(js_truthy);
    let leftover = target.get("leftover").is_some_and(js_truthy);
    let discards = force || source_missing;
    let confirmed: HashSet<&str> = if source_missing {
        HashSet::new()
    } else {
        input
            .get("confirmedTaskIds")
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: confirmedTaskIds is not iterable".to_string())?
            .iter()
            .filter_map(Value::as_str)
            .collect()
    };
    let guards_tasks = discards && !leftover;
    let task_ids = input.get("taskIds").and_then(Value::as_array);
    if guards_tasks {
        let arr =
            task_ids.ok_or_else(|| "TypeError: taskIds.some is not a function".to_string())?;
        if arr
            .iter()
            .any(|v| v.as_str().is_none_or(|id| !confirmed.contains(id)))
        {
            return Ok(fail_policy("worktree-in-use", Some("tasks")));
        }
    }
    if input.get("hasTerminals").is_some_and(js_truthy) {
        return Ok(fail_policy("worktree-in-use", Some("terminal")));
    }
    if !source_missing {
        let dirty = input.get("dirty");
        if dirty.is_some_and(Value::is_null) {
            return Ok(fail_policy("git-failed", None));
        }
        if dirty.is_some_and(js_truthy) && !force {
            return Ok(fail_policy("worktree-dirty", None));
        }
    }
    if let Some(err_val) = input.get("sessionCloseError")
        && !err_val.is_null()
    {
        let detail = err_val.as_str();
        return Ok(fail_policy("session-close-failed", detail));
    }
    let busy = input
        .get("busySessionIds")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: busySessionIds must be an array".to_string())?;
    if !busy.is_empty() {
        return Ok(fail_policy("worktree-in-use", Some("running")));
    }
    let released = input
        .get("releasedSessionIds")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: releasedSessionIds is not iterable".to_string())?;
    if guards_tasks
        && released
            .iter()
            .any(|v| v.as_str().is_none_or(|id| !confirmed.contains(id)))
    {
        return Ok(fail_policy("worktree-in-use", Some("tasks")));
    }
    Ok(json!({ "ok": true, "releasedSessionIds": released }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_worktree_paths_porcelain_and_include_rules() {
        let Ok(Some(parts)) = parse_managed_worktree_path(
            "/home/.zcode/worktrees".into(),
            "/home/.zcode/worktrees/ab12/my-repo/src/main.rs".into(),
        ) else {
            panic!("parse_managed_worktree_path failed");
        };
        assert_eq!(parts["bucket"], "ab12");
        assert_eq!(parts["name"], "my-repo");
        assert_eq!(parts["relativePath"], "src/main.rs");

        let Ok(rules) = parse_worktree_include_rules(".env*\n!.env.example\ndist/\n".into()) else {
            panic!("parse_worktree_include_rules failed");
        };
        assert_eq!(matches_worktree_include(rules.clone(), ".env.local".into(), false), Ok(true));
        assert_eq!(matches_worktree_include(rules.clone(), "web/.env.example".into(), false), Ok(false));
        assert_eq!(matches_worktree_include(rules, "dist/app.js".into(), false), Ok(true));
    }

    #[test]
    fn enforces_removal_lease_and_policy_gates() {
        let Ok(acq) = acquire_removal_lease(vec![], "/wt/ab12/repo".into()) else {
            panic!("acquire_removal_lease failed");
        };
        assert_eq!(acq["acquired"], true);
        let Some(leases) = acq["leases"].as_array().cloned() else {
            panic!("leases array missing");
        };
        assert_eq!(
            should_block_session_operation(leases.clone(), "s1".into(), Value::Null),
            Ok(true)
        );
        let Ok(relaxed) = relax_removal_lease(leases, "/wt/ab12/repo".into(), vec!["s1".into()]) else {
            panic!("relax_removal_lease failed");
        };
        assert_eq!(
            should_block_session_operation(relaxed.clone(), "s1".into(), Value::Null),
            Ok(true)
        );
        assert_eq!(
            should_block_session_operation(relaxed, "s2".into(), Value::Null),
            Ok(false)
        );
        let Ok(verdict) = evaluate_worktree_removal_policy(json!({
            "target": { "worktreeRoot": "/wt/ab12/repo", "queueKey": "/repo", "sourceMissing": false, "leftover": false },
            "creating": false,
            "alreadyRemoving": false,
            "force": false,
            "confirmedTaskIds": [],
            "taskIds": [],
            "hasTerminals": false,
            "dirty": true,
            "sessionCloseError": null,
            "busySessionIds": [],
            "releasedSessionIds": []
        })) else {
            panic!("evaluate_worktree_removal_policy failed");
        };
        assert_eq!(verdict["ok"], false);
        assert_eq!(verdict["error"]["code"], "worktree-dirty");
    }
}