//! The Rust port of `packages/core/src/pty/protocol.ts`.


use serde_json::Value;

pub const REPLAY_CHUNK: usize = 64 * 1024;

/// Port of `metaFrame` (`packages/core/src/pty/protocol.ts:15`).
pub fn meta_frame(cursor: f64) -> Result<Value, String> {
    let num = if cursor.is_finite() {
        crate::js::number_to_string(cursor)
    } else {
        "null".to_string()
    };
    let mut out = Vec::with_capacity(12 + num.len());
    out.push(0);
    out.extend_from_slice(b"{\"cursor\":");
    out.extend_from_slice(num.as_bytes());
    out.push(b'}');
    Ok(serde_json::json!({ "$bytes": out }))
}

/// Port of `chunks` (`packages/core/src/pty/protocol.ts:23`).
pub fn chunks(data: String) -> Result<Value, String> {
    if data.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    if data.len() <= REPLAY_CHUNK {
        return Ok(Value::Array(vec![Value::String(data)]));
    }
    let units = crate::utf16::units(&data);
    Ok(Value::Array(
        units
            .chunks(REPLAY_CHUNK)
            .map(crate::js::utf16_string)
            .collect(),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_meta_frame() {
        assert_eq!(
            meta_frame(42.0).expect("ok"),
            json!({ "$bytes": b"\x00{\"cursor\":42}".to_vec() })
        );
        assert_eq!(
            meta_frame(-0.0).expect("ok"),
            json!({ "$bytes": b"\x00{\"cursor\":0}".to_vec() })
        );
        assert_eq!(
            meta_frame(f64::NAN).expect("ok"),
            json!({ "$bytes": b"\x00{\"cursor\":null}".to_vec() })
        );
        assert_eq!(
            meta_frame(f64::INFINITY).expect("ok"),
            json!({ "$bytes": b"\x00{\"cursor\":null}".to_vec() })
        );
    }

    #[test]
    fn splits_chunks_by_utf16_units() {
        assert_eq!(chunks(String::new()).expect("ok"), json!([]));
        assert_eq!(chunks("abc".into()).expect("ok"), json!(["abc"]));
        let big = "x".repeat(REPLAY_CHUNK + 1);
        let got = chunks(big).expect("ok");
        let arr = got.as_array().expect("array");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0].as_str().expect("str").len(), REPLAY_CHUNK);
        assert_eq!(arr[1].as_str().expect("str"), "x");
    }

    #[test]
    fn preserves_split_surrogate_pair() {
        let mut s = "a".repeat(REPLAY_CHUNK - 1);
        s.push('😀');
        let got = chunks(s).expect("ok");
        let arr = got.as_array().expect("array");
        assert_eq!(arr.len(), 2);
        assert!(arr[0].get("$utf16").is_some());
        assert_eq!(arr[1], json!({ "$utf16": [0xDE00] }));
    }
}
