//! The Rust port of `packages/util/src/encode.ts`.


use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::{Engine, alphabet};
use serde_json::Value;

const ATOB: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone),
);

/// Port of `base64Encode` (`packages/util/src/encode.ts:1`).
pub fn base64_encode(value: String) -> Result<Value, String> {
    Ok(Value::String(URL_SAFE_NO_PAD.encode(value)))
}

/// Port of `base64Decode` (`packages/util/src/encode.ts:7`).
pub fn base64_decode(value: String) -> Result<Value, String> {
    let clean: Vec<u8> = value
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\n' | 0x0C | b'\r'))
        .map(|b| match b {
            b'-' => b'+',
            b'_' => b'/',
            _ => b,
        })
        .collect();
    let mut body = clean.as_slice();
    if body.len().is_multiple_of(4) {
        body = body
            .strip_suffix(b"==")
            .or_else(|| body.strip_suffix(b"="))
            .unwrap_or(body);
    }
    let bytes = ATOB.decode(body).map_err(|e| e.to_string())?;
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(Value::String(String::from_utf8_lossy(slice).into_owned()))
}

fn checksum_units(units: &[u16]) -> Option<String> {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if units.is_empty() {
        return None;
    }
    let mut n = units.iter().fold(0x811c_9dc5u32, |h, &u| {
        (h ^ u32::from(u)).wrapping_mul(0x0100_0193)
    });
    let (mut buf, mut i) = ([0u8; 7], 7);
    loop {
        i -= 1;
        buf[i] = DIGITS[(n % 36) as usize];
        n /= 36;
        if n == 0 {
            return Some(std::str::from_utf8(&buf[i..]).unwrap_or("0").to_string());
        }
    }
}

/// Port of `checksum` (`packages/util/src/encode.ts:12`).
pub fn checksum(content: String) -> Result<Option<String>, String> {
    Ok(checksum_units(&crate::utf16::units(&content)))
}

/// Port of `sampledChecksum` (`packages/util/src/encode.ts:22`).
pub fn sampled_checksum(content: String, limit: Option<f64>) -> Result<Option<String>, String> {
    let units = crate::utf16::units(&content);
    if units.is_empty() {
        return Ok(None);
    }
    if (units.len() as f64) <= limit.unwrap_or(500_000.0) {
        return Ok(checksum_units(&units));
    }
    let len = units.len();
    let mut out = len.to_string();
    for frac in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let point = ((len as f64) * frac).floor() as i64;
        let start = ((len as i64) - 4096).min(point - 2048).max(0) as usize;
        let slice = &units[start..start.saturating_add(4096).min(len)];
        out.push(':');
        out.push_str(&checksum_units(slice).unwrap_or_default());
    }
    Ok(Some(out))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_checksum_roundtrip() {
        let s = |v: &str| Ok(Value::String(v.into()));
        let o = |v: &str| Ok(Some(v.into()));
        assert_eq!(base64_encode("😀".into()), s("8J-YgA"));
        assert_eq!(base64_decode("8J-YgA".into()), s("😀"));
        assert_eq!(base64_decode("77u_Ym9t".into()), s("bom"));
        assert_eq!(base64_decode("ab = =".into()), s("i"));
        assert!(base64_decode("a".into()).is_err());
        assert!(base64_decode("ab=".into()).is_err());
        assert_eq!(checksum("".into()), Ok(None));
        assert_eq!(checksum("😀".into()), o("1kdnhdk"));
        let nan = sampled_checksum("abc".into(), Some(f64::NAN));
        assert_eq!(nan, o("3:7aigaz:7aigaz:7aigaz:7aigaz:7aigaz"));
        let inf = sampled_checksum("abc".into(), Some(f64::INFINITY));
        assert_eq!(inf, o("7aigaz"));
    }
}
