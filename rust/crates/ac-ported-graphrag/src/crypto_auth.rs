//! Cryptographic & parsing primitives for Model OAuth providers:
//! - PKCE S256 verifier/challenge & CSPRNG tokens (`ring::rand::SystemRandom`)
//! - RFC 9449 DPoP ES256 (P-256) keypair generation & JWT proof signing (`ring`)
//! - Xiaomi MiMo X25519 ECDH + SHA-256 + AES-256-GCM callback decryption (`ring` + `aes-gcm`)
//! - Zed RSA-2048 PKCS#1 public key export + OAEP-SHA256 / PKCS#1 v1.5 decryption (`rsa`)
//! - JWT payload claim extraction (email, ChatGPT account id, plan type)

#![forbid(unsafe_code)]

use std::collections::HashMap;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL};
use base64::Engine;
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{self, EcdsaKeyPair, KeyPair};
use rsa::pkcs1::EncodeRsaPublicKey;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rsa::rand_core::{TryCryptoRng, TryRng};
use rsa::sha2::Sha256 as RsaSha256;
use rsa::{PrivateKey as RsaPrivateKey, PublicKey as RsaPublicKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// X25519 SubjectPublicKeyInfo (SPKI) DER prefix (12 bytes + 32-byte raw public key = 44 bytes).
const X25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];

#[derive(Debug, Clone)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

pub fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    let rng = SystemRandom::new();
    let mut buf = vec![0u8; len];
    rng.fill(&mut buf)
        .map_err(|_| "CSPRNG fill failed".to_string())?;
    Ok(buf)
}

pub fn random_hex(byte_len: usize) -> Result<String, String> {
    Ok(hex::encode(random_bytes(byte_len)?))
}

pub fn random_base64url(byte_len: usize) -> Result<String, String> {
    Ok(B64_URL.encode(random_bytes(byte_len)?))
}

pub fn sha256_base64url(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    B64_URL.encode(digest)
}

pub fn generate_pkce(verifier_bytes: usize) -> Result<PkcePair, String> {
    let len = verifier_bytes.clamp(32, 96);
    let verifier = random_base64url(len)?;
    let challenge = sha256_base64url(&verifier);
    let state = random_base64url(24)?;
    Ok(PkcePair {
        verifier,
        challenge,
        state,
    })
}

/// Serializable P-256 device key used for RFC 9449 DPoP proof signing (`google-ai-plan`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DpopDeviceKey {
    pub pkcs8_b64: String,
    pub x: String,
    pub y: String,
}

impl DpopDeviceKey {
    pub fn generate() -> Result<Self, String> {
        let rng = SystemRandom::new();
        let doc = EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| "failed to generate P-256 DPoP keypair".to_string())?;
        let pair = EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            doc.as_ref(),
            &rng,
        )
        .map_err(|_| "failed to parse generated P-256 PKCS#8".to_string())?;
        let pub_bytes = pair.public_key().as_ref();
        if pub_bytes.len() != 65 || pub_bytes[0] != 0x04 {
            return Err("unexpected P-256 uncompressed public key length".to_string());
        }
        Ok(Self {
            pkcs8_b64: B64_URL.encode(doc.as_ref()),
            x: B64_URL.encode(&pub_bytes[1..33]),
            y: B64_URL.encode(&pub_bytes[33..65]),
        })
    }

    pub fn public_jwk(&self) -> Value {
        json!({
            "kty": "EC",
            "crv": "P-256",
            "x": self.x,
            "y": self.y,
        })
    }

    pub fn thumbprint(&self) -> String {
        let canonical = format!(
            "{{\"crv\":\"P-256\",\"kty\":\"EC\",\"x\":\"{}\",\"y\":\"{}\"}}",
            self.x, self.y
        );
        sha256_base64url(&canonical)
    }

    /// Signs an RFC 9449 DPoP ES256 compact JWT (`header.payload.signature`).
    pub fn sign_proof(
        &self,
        method: &str,
        target_url: &str,
        nonce: Option<&str>,
        access_token: Option<&str>,
    ) -> Result<String, String> {
        let parsed = url::Url::parse(target_url).map_err(|e| format!("invalid DPoP URL: {e}"))?;
        let htu = format!("{}{}", parsed.origin().ascii_serialization(), parsed.path());
        let header = json!({
            "typ": "dpop+jwt",
            "alg": "ES256",
            "jwk": self.public_jwk(),
        });
        let now_sec = chrono::Utc::now().timestamp();
        let mut claims = serde_json::Map::new();
        claims.insert("jti".into(), Value::String(Uuid::new_v4().to_string()));
        claims.insert("htm".into(), Value::String(method.to_ascii_uppercase()));
        claims.insert("htu".into(), Value::String(htu));
        claims.insert("iat".into(), json!(now_sec));
        if let Some(n) = nonce.filter(|s| !s.is_empty()) {
            claims.insert("nonce".into(), Value::String(n.to_string()));
        }
        if let Some(tok) = access_token.filter(|s| !s.is_empty()) {
            claims.insert("ath".into(), Value::String(sha256_base64url(tok)));
        }

        let header_b64 = B64_URL.encode(header.to_string().as_bytes());
        let claims_b64 = B64_URL.encode(Value::Object(claims).to_string().as_bytes());
        let signing_input = format!("{header_b64}.{claims_b64}");

        let pkcs8 = B64_URL
            .decode(&self.pkcs8_b64)
            .map_err(|e| format!("decode DPoP pkcs8: {e}"))?;
        let rng = SystemRandom::new();
        let pair =
            EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &pkcs8, &rng)
                .map_err(|_| "invalid DPoP private key".to_string())?;
        let sig = pair
            .sign(&rng, signing_input.as_bytes())
            .map_err(|_| "DPoP ES256 sign failed".to_string())?;
        let sig_b64 = B64_URL.encode(sig.as_ref());
        Ok(format!("{signing_input}.{sig_b64}"))
    }
}

/// Ephemeral X25519 handshake state for Xiaomi MiMo encrypted callback decryption.
pub struct XiaomiMimoKeypair {
    pub public_key_spki_b64: String,
    private_key: EphemeralPrivateKey,
}

impl std::fmt::Debug for XiaomiMimoKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XiaomiMimoKeypair")
            .field("public_key_spki_b64", &self.public_key_spki_b64)
            .field("private_key", &"[REDACTED]")
            .finish()
    }
}

impl XiaomiMimoKeypair {
    pub fn generate() -> Result<Self, String> {
        let rng = SystemRandom::new();
        let private_key = EphemeralPrivateKey::generate(&X25519, &rng)
            .map_err(|_| "X25519 keygen failed".to_string())?;
        let pub_key = private_key
            .compute_public_key()
            .map_err(|_| "X25519 compute_public_key failed".to_string())?;
        let mut spki = Vec::with_capacity(44);
        spki.extend_from_slice(&X25519_SPKI_PREFIX);
        spki.extend_from_slice(pub_key.as_ref());
        Ok(Self {
            public_key_spki_b64: B64_STD.encode(&spki),
            private_key,
        })
    }

    /// Consumes the ephemeral private key and decrypts Xiaomi MiMo's `u` callback param:
    /// `[12B nonce][32B ephemeral peer pubkey][ciphertext][16B GCM tag]`.
    pub fn decrypt_callback(self, encrypted_b64: &str) -> Result<Value, String> {
        let raw = B64_STD
            .decode(encrypted_b64.trim())
            .or_else(|_| B64_URL.decode(encrypted_b64.trim()))
            .map_err(|e| format!("invalid base64 in Xiaomi MiMo callback: {e}"))?;
        if raw.len() < 12 + 32 + 16 + 1 {
            return Err(format!(
                "Xiaomi MiMo encrypted payload too short ({} bytes)",
                raw.len()
            ));
        }
        let nonce_bytes = &raw[0..12];
        let peer_pub = &raw[12..44];
        let ciphertext_and_tag = &raw[44..];

        let peer = UnparsedPublicKey::new(&X25519, peer_pub);
        let derived_key = agreement::agree_ephemeral(self.private_key, &peer, |shared| {
            let digest = Sha256::digest(shared);
            let mut key = [0u8; 32];
            key.copy_from_slice(&digest);
            key
        })
        .map_err(|_| "X25519 ECDH key agreement failed".to_string())?;

        let cipher = Aes256Gcm::new_from_slice(&derived_key)
            .map_err(|e| format!("AES-256-GCM init failed: {e}"))?;
        let plaintext = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ciphertext_and_tag)
            .map_err(|_| {
                "AES-256-GCM decrypt failed (wrong key or tampered payload)".to_string()
            })?;
        let parsed: Value = serde_json::from_slice(&plaintext)
            .map_err(|e| format!("decrypted Xiaomi MiMo payload is not JSON: {e}"))?;
        if !parsed.is_object() {
            return Err("decrypted Xiaomi MiMo payload must be a JSON object".to_string());
        }
        Ok(parsed)
    }
}

/// Ephemeral RSA-2048 keypair for Zed native-app sign-in (`zed.dev/native_app_signin`).
#[derive(Debug, Clone)]
pub struct ZedRsaKeypair {
    pub public_key_pkcs1_b64url_padded: String,
    pub private_key_pkcs8_b64: String,
}

#[derive(Debug)]
struct RingRngError;

impl std::fmt::Display for RingRngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ring SystemRandom failure")
    }
}

impl std::error::Error for RingRngError {}

struct RingCryptoRng(SystemRandom);

impl TryRng for RingCryptoRng {
    type Error = RingRngError;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut buf = [0u8; 4];
        self.try_fill_bytes(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut buf = [0u8; 8];
        self.try_fill_bytes(&mut buf)?;
        Ok(u64::from_le_bytes(buf))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        self.0.fill(dst).map_err(|_| RingRngError)
    }
}

impl TryCryptoRng for RingCryptoRng {}

impl ZedRsaKeypair {
    pub fn generate() -> Result<Self, String> {
        let mut rng = RingCryptoRng(SystemRandom::new());
        let priv_key =
            RsaPrivateKey::new(&mut rng, 2048).map_err(|e| format!("RSA-2048 keygen: {e}"))?;
        let pub_key: RsaPublicKey = priv_key.to_public_key();
        let pub_der = pub_key
            .to_pkcs1_der()
            .map_err(|e| format!("RSA PKCS#1 pub encode: {e}"))?;
        let priv_der = priv_key
            .to_pkcs8_der()
            .map_err(|e| format!("RSA PKCS#8 priv encode: {e}"))?;
        // Zed expects base64url WITH `=` padding (`b64urlPadded` in zedAuth.js)
        let pub_b64 = B64_STD
            .encode(pub_der.as_bytes())
            .replace('+', "-")
            .replace('/', "_");
        Ok(Self {
            public_key_pkcs1_b64url_padded: pub_b64,
            private_key_pkcs8_b64: B64_URL.encode(priv_der.as_bytes()),
        })
    }

    pub fn decrypt_access_token(
        private_key_pkcs8_b64: &str,
        encrypted_b64url: &str,
    ) -> Result<String, String> {
        let priv_der = B64_URL
            .decode(private_key_pkcs8_b64.trim())
            .map_err(|e| format!("decode Zed private key: {e}"))?;
        let priv_key = RsaPrivateKey::from_pkcs8_der(&priv_der)
            .map_err(|e| format!("parse Zed private key: {e}"))?;
        let cleaned = encrypted_b64url
            .trim()
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_");
        let encrypted = B64_URL
            .decode(&cleaned)
            .map_err(|e| format!("decode Zed encrypted token: {e}"))?;

        if let Ok(plain) = priv_key.oaep_decrypt::<RsaSha256>(&encrypted) {
            return String::from_utf8(plain)
                .map_err(|e| format!("Zed OAEP decrypted bytes not UTF-8: {e}"));
        }
        let plain = priv_key
            .pkcs1v15_decrypt(&encrypted)
            .map_err(|e| format!("Failed to decrypt Zed access token: {e}"))?;
        let text = String::from_utf8(plain)
            .map_err(|_| "Failed to decrypt Zed access token: non-UTF-8 output".to_string())?;
        if text.contains('\u{FFFD}') {
            return Err("Failed to decrypt Zed access token: invalid UTF-8 output".to_string());
        }
        Ok(text)
    }
}

/// Decodes the payload segment (middle part) of a JWT without verifying signature (for email/plan metadata).
pub fn decode_jwt_payload(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload_b64 = parts.next()?;
    let cleaned = payload_b64.trim_end_matches('=');
    let decoded = B64_URL.decode(cleaned).ok()?;
    serde_json::from_slice::<Value>(&decoded).ok()
}

pub fn extract_email_from_jwt(token: &str) -> Option<String> {
    let payload = decode_jwt_payload(token)?;
    for path in [
        "/email",
        "/preferred_username",
        "/upn",
        "/https:~1~1api.openai.com~1profile/email",
        "/https:~1~1api.openai.com~1auth/email",
    ] {
        if let Some(s) = payload.pointer(path).and_then(Value::as_str) {
            let t = s.trim();
            if t.contains('@') {
                return Some(t.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone, Default)]
pub struct CodexAccountInfo {
    pub email: Option<String>,
    pub chatgpt_account_id: Option<String>,
    pub chatgpt_plan_type: Option<String>,
}

pub fn extract_codex_account_info(id_token: Option<&str>, access_token: &str) -> CodexAccountInfo {
    let mut out = CodexAccountInfo::default();
    for tok in [id_token, Some(access_token)].into_iter().flatten() {
        let Some(p) = decode_jwt_payload(tok) else {
            continue;
        };
        if out.email.is_none() {
            out.email = p
                .get("email")
                .and_then(Value::as_str)
                .or_else(|| {
                    p.get("https://api.openai.com/profile")
                        .and_then(|o| o.get("email"))
                        .and_then(Value::as_str)
                })
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
        if let Some(auth) = p.get("https://api.openai.com/auth") {
            if out.chatgpt_account_id.is_none() {
                out.chatgpt_account_id = auth
                    .get("chatgpt_account_id")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if out.chatgpt_plan_type.is_none() {
                out.chatgpt_plan_type = auth
                    .get("chatgpt_plan_type")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
        }
    }
    out
}

/// Parses a full URL, pathname+query, bare query string, or JSON object into key-value pairs.
pub fn parse_callback_params(raw: &str) -> HashMap<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return HashMap::new();
    }
    if trimmed.starts_with('{') {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            let mut out = HashMap::new();
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    out.insert(k, s.to_string());
                } else if v.is_number() || v.is_boolean() {
                    out.insert(k, v.to_string());
                }
            }
            return out;
        }
    }
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let mut out: HashMap<String, String> = parsed
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        if let Some(frag) = parsed.fragment() {
            if frag.contains('=') {
                for (k, v) in url::form_urlencoded::parse(frag.as_bytes()) {
                    out.entry(k.into_owned()).or_insert_with(|| v.into_owned());
                }
            } else if !frag.is_empty() && !out.contains_key("fragment") {
                out.insert("fragment".to_string(), frag.to_string());
            }
        }
        return out;
    }
    if !trimmed.contains('=') && !trimmed.contains('?') && !trimmed.contains('/') {
        if let Some((code_part, state_part)) = trimmed.split_once('#') {
            let mut out = HashMap::new();
            if !code_part.trim().is_empty() {
                out.insert("code".to_string(), code_part.trim().to_string());
            }
            if !state_part.trim().is_empty() {
                out.insert("state".to_string(), state_part.trim().to_string());
            }
            return out;
        }
    }
    let query_part = if let Some((_, q)) = trimmed.split_once('?') {
        q
    } else if let Some(rest) = trimmed.strip_prefix('#') {
        rest
    } else {
        trimmed
    };
    let query_no_hash = query_part.split('#').next().unwrap_or(query_part);
    url::form_urlencoded::parse(query_no_hash.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

/// URL-encodes query parameters using standard form-urlencoded semantics.
pub fn encode_query_params(params: &[(&str, &str)]) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in params {
        ser.append_pair(k, v);
    }
    ser.finish()
}
