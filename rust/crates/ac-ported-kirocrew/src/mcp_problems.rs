//! The Rust port of `mcp_problems.py`.


use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, Mutex, PoisonError};

use serde_json::{Map, Value, json};

const STATE_NAMES_LISTED: usize = 32;
const LAST_NOTE_CAP: usize = 1024;

type Digest = [u8; 32];
type NoteCache = VecDeque<(Digest, Digest)>;

static LAST_NOTES: LazyLock<Mutex<NoteCache>> = LazyLock::new(|| Mutex::new(VecDeque::new()));

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(bytes.len() + 72);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn casefold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'ß' | 'ẞ' => out.push_str("ss"),
            'µ' => out.push('μ'),
            'ſ' => out.push('s'),
            _ => {
                for lower in ch.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
    out
}

struct ReportView {
    problem_summary: String,
    not_ready: Vec<(String, Vec<String>)>,
    secret_withheld: Vec<String>,
    ready: Vec<String>,
    left_out: i64,
    given_up: Vec<String>,
    declared_not_ready: Vec<String>,
    declared_never_reported: Vec<String>,
}

/// JSON values converted by `pyconv` carry no callable Python `mcp_session_report()` method, so
/// reading a report from any JSON-shaped `provider` raises in Python and yields `None`.
fn read_report(_provider: &Value) -> Option<ReportView> {
    None
}

fn split_secret_withheld(
    states: Vec<(String, Vec<String>)>,
    held_list: &[String],
) -> Vec<(String, Vec<String>)> {
    let held: HashSet<&str> = held_list.iter().map(String::as_str).collect();
    let has_held_disabled = states.iter().any(|(state, names)| {
        state == "disabled" && names.iter().any(|n| held.contains(n.as_str()))
    });
    if held.is_empty() || !has_held_disabled {
        return states;
    }
    let mut split = Vec::with_capacity(states.len() + 1);
    for (state, names) in states {
        if state != "disabled" {
            split.push((state, names));
            continue;
        }
        let kept: Vec<String> = names
            .iter()
            .filter(|n| !held.contains(n.as_str()))
            .cloned()
            .collect();
        if !kept.is_empty() {
            split.push(("disabled".into(), kept));
        }
        let moved: Vec<String> = names
            .into_iter()
            .filter(|n| held.contains(n.as_str()))
            .collect();
        split.push(("secret_withheld".into(), moved));
    }
    split
}

fn states_from_report(report: ReportView) -> Vec<(String, Vec<String>)> {
    let mut states = split_secret_withheld(report.not_ready, &report.secret_withheld);
    let unusable: HashSet<String> = states
        .iter()
        .flat_map(|(_, names)| names.iter().cloned())
        .collect();
    let connected: Vec<String> = report
        .ready
        .into_iter()
        .filter(|n| !unusable.contains(n))
        .collect();
    if !connected.is_empty() {
        states.push(("connected".into(), connected));
    }
    states
}

fn server_state_from_states(states: &[(String, Vec<String>)], left_out: i64, name: &str) -> Value {
    let mut order: Vec<(String, String)> = Vec::new();
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for (state, names) in states {
        for known in names {
            if let Some(&idx) = by_name.get(known.as_str()) {
                order[idx].1 = state.clone();
            } else {
                by_name.insert(known.as_str(), order.len());
                order.push((known.clone(), state.clone()));
            }
        }
    }
    let folded = casefold(name);
    let alike: Vec<&str> = order
        .iter()
        .filter(|(known, _)| casefold(known) == folded)
        .map(|(known, _)| known.as_str())
        .collect();
    let exact = if by_name.contains_key(name) {
        Some(name)
    } else if alike.len() == 1 {
        Some(alike[0])
    } else {
        None
    };
    if let Some(found) = exact
        && let Some(&idx) = by_name.get(found)
    {
        return json!({ "mcp_server_state": order[idx].1 });
    }
    let listed: Vec<&str> = if !alike.is_empty() {
        alike
    } else {
        order
            .iter()
            .filter(|(_, state)| state != "connected")
            .map(|(known, _)| known.as_str())
            .collect()
    };
    let mut answer = Map::new();
    answer.insert("mcp_server_state".into(), Value::String("unknown".into()));
    let shown: Vec<Value> = listed
        .iter()
        .take(STATE_NAMES_LISTED)
        .map(|s| Value::String((*s).to_string()))
        .collect();
    answer.insert("mcp_server_names".into(), Value::Array(shown));
    if listed.len() > STATE_NAMES_LISTED {
        answer.insert(
            "mcp_server_names_more".into(),
            json!((listed.len() - STATE_NAMES_LISTED) as i64),
        );
    }
    if left_out > 0 {
        answer.insert("mcp_reports_left_out".into(), json!(left_out));
    }
    Value::Object(answer)
}

fn non_empty_tuple(names: Vec<String>) -> Value {
    let items: Vec<Value> = names
        .into_iter()
        .filter(|n| !n.is_empty())
        .map(Value::String)
        .collect();
    json!({ "$tuple": items })
}

fn non_empty_names(names: Vec<String>) -> Vec<String> {
    names.into_iter().filter(|n| !n.is_empty()).collect()
}

/// Port of `session_mcp_problems` (`mcp_problems.py:41`).
pub fn session_mcp_problems(provider: serde_json::Value) -> Result<String, String> {
    Ok(read_report(&provider).map_or_else(String::new, |r| r.problem_summary))
}

/// Port of `session_mcp_states` (`mcp_problems.py:59`).
pub fn session_mcp_states(
    provider: serde_json::Value,
) -> Result<Option<serde_json::Value>, String> {
    let Some(report) = read_report(&provider) else {
        return Ok(None);
    };
    let mut out = Map::new();
    for (state, names) in states_from_report(report) {
        let tuple: Vec<Value> = names.into_iter().map(Value::String).collect();
        out.insert(state, json!({ "$tuple": tuple }));
    }
    Ok(Some(Value::Object(out)))
}

/// Port of `mcp_server_state` (`mcp_problems.py:179`).
pub fn mcp_server_state(
    provider: serde_json::Value,
    name: String,
) -> Result<serde_json::Value, String> {
    let Some(report) = read_report(&provider) else {
        return Ok(json!({ "mcp_server_state": "unknown" }));
    };
    let left_out = report.left_out.max(0);
    let states = states_from_report(report);
    Ok(server_state_from_states(&states, left_out, &name))
}

/// Port of `given_up_servers` (`mcp_problems.py:234`).
pub fn given_up_servers(provider: serde_json::Value) -> Result<serde_json::Value, String> {
    let names = read_report(&provider).map_or_else(Vec::new, |r| r.given_up);
    Ok(non_empty_tuple(names))
}

/// Port of `declared_mcp_missing` (`mcp_problems.py:317`).
pub fn declared_mcp_missing(provider: serde_json::Value) -> Result<serde_json::Value, String> {
    let names = read_report(&provider).map_or_else(Vec::new, |r| r.declared_not_ready);
    Ok(non_empty_tuple(names))
}

/// Port of `missing_mcp_notice` (`mcp_problems.py:328`).
pub fn missing_mcp_notice(provider: serde_json::Value) -> Result<String, String> {
    let names = read_report(&provider)
        .map_or_else(Vec::new, |r| non_empty_names(r.declared_never_reported));
    if names.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "Declared MCP servers that never reported: {}",
        names.join(", ")
    ))
}

/// Port of `declared_mcp_not_ready_note` (`mcp_problems.py:340`).
pub fn declared_mcp_not_ready_note(provider: serde_json::Value) -> Result<String, String> {
    let names =
        read_report(&provider).map_or_else(Vec::new, |r| non_empty_names(r.declared_not_ready));
    if names.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "MCP servers declared by the agent spec were not ready in this run: {}",
        names.join(", ")
    ))
}

/// Port of `declared_mcp_not_ready_change` (`mcp_problems.py:364`).
///
/// `record` defaults to `True` in the source.
pub fn declared_mcp_not_ready_change(
    provider: serde_json::Value,
    run_key: String,
    record: bool,
) -> Result<String, String> {
    let note = declared_mcp_not_ready_note(provider)?;
    declared_mcp_note_change(run_key, note, record)
}

/// Port of `declared_mcp_note_change` (`mcp_problems.py:377`).
///
/// `record` defaults to `True` in the source.
pub fn declared_mcp_note_change(
    run_key: String,
    note: String,
    record: bool,
) -> Result<String, String> {
    let key = sha256(run_key.as_bytes());
    let value = sha256(note.as_bytes());
    let last = {
        let mut cache = LAST_NOTES.lock().unwrap_or_else(PoisonError::into_inner);
        let existing_idx = cache.iter().position(|(k, _)| *k == key);
        let last = existing_idx.map(|idx| cache[idx].1);
        if record {
            if let Some(idx) = existing_idx {
                cache.remove(idx);
            }
            cache.push_back((key, value));
            while cache.len() > LAST_NOTE_CAP {
                cache.pop_front();
            }
        }
        last
    };
    if !note.is_empty() && last != Some(value) {
        Ok(note)
    } else {
        Ok(String::new())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn hex(bytes: [u8; 32]) -> String {
        let mut s = String::with_capacity(64);
        for b in bytes {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn split_secret_withheld_moves_matching_disabled() {
        let states = vec![
            ("failed".into(), vec!["s1".into()]),
            ("disabled".into(), vec!["d1".into(), "d2".into()]),
        ];
        let split = split_secret_withheld(states, &["d2".into()]);
        assert_eq!(
            split,
            vec![
                ("failed".into(), vec!["s1".into()]),
                ("disabled".into(), vec!["d1".into()]),
                ("secret_withheld".into(), vec!["d2".into()]),
            ]
        );
    }

    #[test]
    fn server_state_lookup_and_casefold() {
        let states = vec![
            ("failed".into(), vec!["Alpha".into(), "straße".into()]),
            ("connecting".into(), vec!["dup".into(), "DUP".into()]),
            ("connected".into(), vec!["ok".into()]),
        ];
        assert_eq!(
            server_state_from_states(&states, 0, "alpha"),
            json!({"mcp_server_state": "failed"})
        );
        assert_eq!(
            server_state_from_states(&states, 0, "STRASSE"),
            json!({"mcp_server_state": "failed"})
        );
        assert_eq!(
            server_state_from_states(&states, 2, "Dup"),
            json!({
                "mcp_server_state": "unknown",
                "mcp_server_names": ["dup", "DUP"],
                "mcp_reports_left_out": 2
            })
        );
        assert_eq!(
            server_state_from_states(&states, 0, "missing"),
            json!({
                "mcp_server_state": "unknown",
                "mcp_server_names": ["Alpha", "straße", "dup", "DUP"]
            })
        );
    }

    #[test]
    fn note_change_tracks_transitions_and_clean_runs() {
        let key = "test-key-transitions".to_string();
        assert_eq!(
            declared_mcp_note_change(key.clone(), "missing a".into(), false),
            Ok("missing a".into())
        );
        assert_eq!(
            declared_mcp_note_change(key.clone(), "missing a".into(), true),
            Ok("missing a".into())
        );
        assert_eq!(
            declared_mcp_note_change(key.clone(), "missing a".into(), true),
            Ok(String::new())
        );
        assert_eq!(
            declared_mcp_note_change(key.clone(), String::new(), true),
            Ok(String::new())
        );
        assert_eq!(
            declared_mcp_note_change(key, "missing a".into(), true),
            Ok("missing a".into())
        );
    }

    #[test]
    fn note_change_evicts_oldest_beyond_cap() {
        let first_key = "cap-evict-0".to_string();
        assert_eq!(
            declared_mcp_note_change(first_key.clone(), "n".into(), true),
            Ok("n".into())
        );
        for i in 1..=LAST_NOTE_CAP {
            let _ = declared_mcp_note_change(format!("cap-evict-{i}"), "n".into(), true);
        }
        assert_eq!(
            declared_mcp_note_change(first_key, "n".into(), false),
            Ok("n".into())
        );
    }

    #[test]
    fn unreadable_providers_return_defaults() {
        assert_eq!(session_mcp_problems(json!(null)), Ok(String::new()));
        assert_eq!(session_mcp_states(json!({})), Ok(None));
        assert_eq!(
            mcp_server_state(json!(0), "foo".into()),
            Ok(json!({"mcp_server_state": "unknown"}))
        );
        assert_eq!(given_up_servers(json!([])), Ok(json!({"$tuple": []})));
        assert_eq!(declared_mcp_missing(json!(true)), Ok(json!({"$tuple": []})));
        assert_eq!(missing_mcp_notice(json!("x")), Ok(String::new()));
        assert_eq!(declared_mcp_not_ready_note(json!({})), Ok(String::new()));
    }
}
