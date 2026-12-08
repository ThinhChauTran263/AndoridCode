//! The Rust port of `packages/shared/src/workspaceFileSearch.ts`.


use std::cmp::Ordering;

use serde_json::{Map, Value};

const WORKSPACE_FILE_SEARCH_DISPLAY_CAP: f64 = 1000.0;

fn is_js_ws(c: char) -> bool {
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
    s.trim_matches(is_js_ws)
}

fn is_js_truthy(value: &Value) -> bool {
    if super::js::is_undefined(value) {
        return false;
    }
    if let Some(n) = super::js::as_number(value) {
        return n != 0.0 && !n.is_nan();
    }
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Port of `hasWorkspaceFileSearchQuery` (`packages/shared/src/workspaceFileSearch.ts:31`).
pub fn has_workspace_file_search_query(query: String) -> Result<bool, String> {
    Ok(!js_trim(&query).is_empty())
}

/// Port of `mapWorkspaceFileEntriesToSearchCandidates` (`packages/shared/src/workspaceFileSearch.ts:35`).
pub fn map_workspace_file_entries_to_search_candidates(
    entries: Vec<Value>,
) -> Result<Vec<Value>, String> {
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let obj = entry
            .as_object()
            .ok_or_else(|| "TypeError: expected workspace file entry object".to_string())?;
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "TypeError: entry.name must be a string".to_string())?;
        let path = obj
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "TypeError: entry.path must be a string".to_string())?;
        let relative_path = obj
            .get("relativePath")
            .and_then(Value::as_str)
            .ok_or_else(|| "TypeError: entry.relativePath must be a string".to_string())?;
        let entry_type = obj
            .get("type")
            .cloned()
            .unwrap_or_else(super::js::undefined);

        let lowercase_name = js_trim(name).to_lowercase();
        let lowercase_relative_path = js_trim(relative_path).to_lowercase();
        let lowercase_path = js_trim(path).to_lowercase();

        let mut cand = Map::new();
        cand.insert("id".to_string(), Value::String(relative_path.to_string()));
        cand.insert("name".to_string(), Value::String(name.to_string()));
        cand.insert("path".to_string(), Value::String(path.to_string()));
        cand.insert(
            "relativePath".to_string(),
            Value::String(relative_path.to_string()),
        );
        cand.insert("type".to_string(), entry_type);
        cand.insert("lowercaseName".to_string(), Value::String(lowercase_name));
        cand.insert(
            "lowercaseRelativePath".to_string(),
            Value::String(lowercase_relative_path),
        );
        cand.insert("lowercasePath".to_string(), Value::String(lowercase_path));
        out.push(Value::Object(cand));
    }
    Ok(out)
}

fn score_normalized_fuzzy_match(normalized_text: &str, normalized_query: &str) -> Option<f64> {
    if normalized_text.is_empty() {
        return None;
    }

    let text_u = super::utf16::units(normalized_text);
    let query_u = super::utf16::units(normalized_query);

    if text_u.starts_with(&query_u) {
        return Some((text_u.len() - query_u.len()) as f64);
    }

    if let Some(sub_idx) = super::utf16::index_of(&text_u, &query_u, 0) {
        return Some((100 + sub_idx) as f64);
    }

    let mut score: i64 = 200;
    let mut search_start: usize = 0;
    let mut buf = [0u16; 2];

    for ch in normalized_query.chars() {
        let needle = ch.encode_utf16(&mut buf);
        let found = super::utf16::index_of(&text_u, needle, search_start)?;
        score += (found - search_start) as i64;
        search_start = found + 1;
    }

    Some((score + (text_u.len() as i64 - query_u.len() as i64)) as f64)
}

/// Port of `scoreWorkspaceFileFuzzyMatch` (`packages/shared/src/workspaceFileSearch.ts:54`).
pub fn score_workspace_file_fuzzy_match(text: String, query: String) -> Result<Value, String> {
    let normalized_text = js_trim(&text).to_lowercase();
    let normalized_query = js_trim(&query).to_lowercase();

    if normalized_text.is_empty() {
        return Ok(Value::Null);
    }
    if normalized_query.is_empty() {
        return Ok(super::js::number(0.0));
    }
    Ok(
        score_normalized_fuzzy_match(&normalized_text, &normalized_query)
            .map_or(Value::Null, super::js::number),
    )
}

fn candidate_field_score(
    obj: &Map<String, Value>,
    key: &str,
    normalized_query: &str,
) -> Result<Option<f64>, String> {
    match obj.get(key) {
        None => Ok(None),
        Some(v) if !is_js_truthy(v) => Ok(None),
        Some(Value::String(s)) => Ok(score_normalized_fuzzy_match(s, normalized_query)),
        Some(_) => Err(format!("TypeError: candidate.{key} must be a string")),
    }
}

fn score_candidate_normalized(
    candidate: &Value,
    normalized_query: &str,
) -> Result<Option<f64>, String> {
    if normalized_query.is_empty() {
        return Ok(Some(0.0));
    }
    if candidate.is_null() || super::js::is_undefined(candidate) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let Some(obj) = candidate.as_object() else {
        return Ok(None);
    };
    if obj.len() == 1
        && obj
            .keys()
            .next()
            .is_some_and(|k| matches!(k.as_str(), "$num" | "$bigint" | "$utf16"))
    {
        return Ok(None);
    }
    let name_score = candidate_field_score(obj, "lowercaseName", normalized_query)?;
    let relative_path_score =
        candidate_field_score(obj, "lowercaseRelativePath", normalized_query)?;
    let path_score = candidate_field_score(obj, "lowercasePath", normalized_query)?;

    let keyword_score = f64::min(
        relative_path_score.map_or(f64::INFINITY, |s| s + 300.0),
        path_score.map_or(f64::INFINITY, |s| s + 300.0),
    );
    let best_score = f64::min(
        f64::min(
            name_score.unwrap_or(f64::INFINITY),
            relative_path_score.map_or(f64::INFINITY, |s| s + 25.0),
        ),
        keyword_score,
    );

    Ok(best_score.is_finite().then_some(best_score))
}

/// Port of `getWorkspaceFileSearchCandidateScore` (`packages/shared/src/workspaceFileSearch.ts:122`).
pub fn get_workspace_file_search_candidate_score(
    candidate: Value,
    query: String,
) -> Result<Value, String> {
    let normalized_query = js_trim(&query).to_lowercase();
    Ok(score_candidate_normalized(&candidate, &normalized_query)?
        .map_or(Value::Null, super::js::number))
}

fn apply_limit(mut items: Vec<Value>, limit: f64) -> Vec<Value> {
    if !limit.is_finite() {
        return items;
    }
    let safe_limit = limit.trunc().max(0.0);
    let take = if safe_limit >= (items.len() as f64) {
        items.len()
    } else {
        safe_limit as usize
    };
    items.truncate(take);
    items
}

fn default_priority(candidate: &Value) -> u8 {
    if candidate.get("type").and_then(Value::as_str) == Some("directory") {
        1
    } else {
        0
    }
}

struct ScoredCandidate {
    candidate: Value,
    index: usize,
    score: f64,
}

fn compare_scored(left: &ScoredCandidate, right: &ScoredCandidate) -> Ordering {
    left.score
        .total_cmp(&right.score)
        .then_with(|| left.index.cmp(&right.index))
}

fn find_insertion_index(best: &[ScoredCandidate], scored: &ScoredCandidate) -> Option<usize> {
    let mut low = 0usize;
    let mut high = best.len();
    while low < high {
        let mid = low + ((high - low) >> 1);
        if compare_scored(scored, &best[mid]) == Ordering::Less {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    (low != best.len()).then_some(low)
}

/// Port of `filterWorkspaceFileSearchCandidates` (`packages/shared/src/workspaceFileSearch.ts:221`).
pub fn filter_workspace_file_search_candidates(
    mut candidates: Vec<Value>,
    query: String,
    options: Option<Value>,
) -> Result<Vec<Value>, String> {
    let opts = options.as_ref().and_then(Value::as_object);
    let effective_limit = opts
        .and_then(|o| o.get("limit"))
        .filter(|v| !v.is_null() && !super::js::is_undefined(v))
        .map_or(WORKSPACE_FILE_SEARCH_DISPLAY_CAP, |v| {
            super::js::as_number(v).unwrap_or(f64::NAN)
        });
    let require_query = opts
        .and_then(|o| o.get("requireQuery"))
        .is_some_and(is_js_truthy);

    let normalized_query = js_trim(&query);
    if normalized_query.is_empty() {
        if require_query {
            return Ok(Vec::new());
        }
        candidates.sort_by_key(default_priority);
        return Ok(apply_limit(candidates, effective_limit));
    }

    let lower_query = normalized_query.to_lowercase();
    let mut best_matches: Vec<ScoredCandidate> = Vec::new();

    for (index, candidate) in candidates.into_iter().enumerate() {
        let Some(score) = score_candidate_normalized(&candidate, &lower_query)? else {
            continue;
        };
        let scored = ScoredCandidate {
            candidate,
            index,
            score,
        };
        if let Some(worst) = best_matches.last()
            && (best_matches.len() as f64) >= effective_limit
            && compare_scored(&scored, worst) != Ordering::Less
        {
            continue;
        }
        match find_insertion_index(&best_matches, &scored) {
            None => {
                if (best_matches.len() as f64) < effective_limit {
                    best_matches.push(scored);
                }
            }
            Some(pos) => {
                best_matches.insert(pos, scored);
                if (best_matches.len() as f64) > effective_limit {
                    best_matches.pop();
                }
            }
        }
    }

    Ok(best_matches.into_iter().map(|s| s.candidate).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scores_prefix_substring_and_subsequence() {
        assert_eq!(
            score_workspace_file_fuzzy_match("App.tsx".into(), "app".into()).expect("ok"),
            json!(4)
        );
        assert_eq!(
            score_workspace_file_fuzzy_match("myApp.tsx".into(), "app".into()).expect("ok"),
            json!(102)
        );
        assert_eq!(
            score_workspace_file_fuzzy_match("workspaceFileSearch.ts".into(), "wfs".into())
                .expect("ok"),
            json!(230)
        );
        assert_eq!(
            score_workspace_file_fuzzy_match("".into(), "a".into()).expect("ok"),
            Value::Null
        );
        assert_eq!(
            score_workspace_file_fuzzy_match("a".into(), "  ".into()).expect("ok"),
            json!(0)
        );
        assert_eq!(
            get_workspace_file_search_candidate_score(Value::Bool(true), "abc".into()).expect("ok"),
            Value::Null
        );
    }

    #[test]
    fn maps_and_filters_candidates() {
        let entries = vec![
            json!({"name": "dir", "path": "/repo/dir", "relativePath": "dir", "type": "directory"}),
            json!({"name": "App.ts", "path": "/repo/src/App.ts", "relativePath": "src/App.ts", "type": "file"}),
        ];
        let cands = map_workspace_file_entries_to_search_candidates(entries).expect("ok");
        assert_eq!(cands.len(), 2);
        assert_eq!(cands[1]["lowercaseName"], json!("app.ts"));

        let default_sorted =
            filter_workspace_file_search_candidates(cands.clone(), " ".into(), None).expect("ok");
        assert_eq!(default_sorted[0]["name"], json!("App.ts"));
        assert_eq!(default_sorted[1]["name"], json!("dir"));

        let required = filter_workspace_file_search_candidates(
            cands.clone(),
            "".into(),
            Some(json!({"requireQuery": true})),
        )
        .expect("ok");
        assert!(required.is_empty());

        let matched =
            filter_workspace_file_search_candidates(cands, "app".into(), Some(json!({"limit": 1})))
                .expect("ok");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0]["id"], json!("src/App.ts"));
    }
}
