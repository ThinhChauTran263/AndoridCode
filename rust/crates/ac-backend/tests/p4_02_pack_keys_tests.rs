//! P4-02 / HG-3: production pack verifying keys (`pack-current` + `pack-next`) are embedded and
//! are the ONLY keys trusted by default. Test keys are generated at runtime and only ever reach a
//! `PackKeys` through the explicit injection API (`PackKeys::new`).

mod p4_01_common;

use ac_backend::pack_installer::{KeySlot, PackInstallError, PackKeys, PackManifestV2};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use p4_01_common::{keypair, must};

const CURRENT_PEM: &str = include_str!("../keys/pack-current.pub.pem");
const NEXT_PEM: &str = include_str!("../keys/pack-next.pub.pem");

/// Raw Ed25519 public keys, pinned independently of the PEM files so that swapping a file in the
/// repo is caught by a test failure.
const CURRENT_RAW_HEX: &str = "e9c280473b654562f07c480aad51aeac01d87efb63a93f15baa2c557c861f4cc";
const NEXT_RAW_HEX: &str = "22d0303c2b559ef87c7bd77f86fdbf65656ca4e1f99a5cd735e14ec66c7e37d7";

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn raw(hex_str: &str) -> [u8; 32] {
    let bytes = must(hex::decode(hex_str), "hex");
    must(<[u8; 32]>::try_from(bytes.as_slice()), "32 bytes")
}

fn manifest() -> PackManifestV2 {
    PackManifestV2 {
        pack_name: "base".into(),
        version: "1.0.0".into(),
        abi: "arm64-v8a".into(),
        prefix: "/data/data/dev.androidcode.app.sideload/files/usr".into(),
        sha256: SHA.into(),
        signature_b64: String::new(),
    }
}

fn sign(key: &SigningKey, payload: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(key.sign(payload).to_bytes())
}

fn spki_pem(raw_key: &[u8; 32]) -> String {
    let mut der = vec![
        0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
    ];
    der.extend_from_slice(raw_key);
    format!(
        "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n",
        base64::engine::general_purpose::STANDARD.encode(der)
    )
}

// ------------------------------------------------------------------ production keys

#[test]
fn production_keys_are_the_pinned_current_and_next_keys() {
    let keys = must(PackKeys::production(), "production keys");
    assert_eq!(keys.current_key_bytes(), raw(CURRENT_RAW_HEX));
    assert_eq!(keys.next_key_bytes(), Some(raw(NEXT_RAW_HEX)));
    assert_ne!(CURRENT_RAW_HEX, NEXT_RAW_HEX);
}

#[test]
fn production_keys_equal_the_embedded_pem_files() {
    let from_pem = must(PackKeys::from_spki_pem(CURRENT_PEM, Some(NEXT_PEM)), "pem");
    let production = must(PackKeys::production(), "production keys");
    assert_eq!(from_pem.current_key_bytes(), production.current_key_bytes());
    assert_eq!(from_pem.next_key_bytes(), production.next_key_bytes());
}

#[test]
fn test_key_signature_is_not_accepted_by_production_keys() {
    let production = must(PackKeys::production(), "production keys");
    let test_key = keypair("p4-02-not-production");
    let m = manifest();
    let sig = sign(&test_key, &m.signing_payload());
    assert!(matches!(
        production.verify(&m.signing_payload(), &sig),
        Err(PackInstallError::Signature)
    ));
    // The same key, injected explicitly, does verify -- proving the payload/signature are well
    // formed and only the trust anchor differs.
    let injected = must(
        PackKeys::new(test_key.verifying_key().to_bytes(), None),
        "inject",
    );
    assert_eq!(
        must(
            injected.verify(&m.signing_payload(), &sig),
            "injected verify"
        ),
        KeySlot::Current
    );
}

#[test]
fn production_keys_reject_malformed_signatures() {
    let production = must(PackKeys::production(), "production keys");
    let payload = manifest().signing_payload();
    let b64 = base64::engine::general_purpose::STANDARD;
    let cases = [
        String::new(),
        "not base64 !!".to_string(),
        b64.encode([0u8; 63]),
        b64.encode([0u8; 64]),
        b64.encode([0xffu8; 64]),
        b64.encode([0u8; 65]),
    ];
    for sig in cases {
        assert!(
            matches!(
                production.verify(&payload, &sig),
                Err(PackInstallError::Signature)
            ),
            "signature {sig:?} must be rejected"
        );
    }
}

// ------------------------------------------------------------------ injection API

#[test]
fn injected_keys_reject_a_manifest_modified_by_one_byte() {
    let key = keypair("p4-02-signer");
    let keys = must(PackKeys::new(key.verifying_key().to_bytes(), None), "keys");
    let m = manifest();
    let sig = sign(&key, &m.signing_payload());
    assert!(keys.verify(&m.signing_payload(), &sig).is_ok());

    let mut payload = m.signing_payload();
    for i in 0..payload.len() {
        let original = payload[i];
        payload[i] = original ^ 0x01;
        assert!(
            keys.verify(&payload, &sig).is_err(),
            "payload modified at byte {i} must be rejected"
        );
        payload[i] = original;
    }
}

#[test]
fn injected_keys_reject_a_signature_modified_by_one_byte_or_a_stranger() {
    let key = keypair("p4-02-signer");
    let keys = must(PackKeys::new(key.verifying_key().to_bytes(), None), "keys");
    let payload = manifest().signing_payload();
    let sig_bytes = key.sign(&payload).to_bytes();
    let b64 = base64::engine::general_purpose::STANDARD;
    for i in 0..sig_bytes.len() {
        let mut bad = sig_bytes;
        bad[i] ^= 0x01;
        assert!(
            keys.verify(&payload, &b64.encode(bad)).is_err(),
            "signature modified at byte {i} must be rejected"
        );
    }
    let stranger = keypair("p4-02-stranger");
    assert!(keys.verify(&payload, &sign(&stranger, &payload)).is_err());
}

// ------------------------------------------------------------------ rotation (design 2.2)

#[test]
fn rotation_next_key_is_accepted_and_reported_as_next() {
    let current = keypair("p4-02-current");
    let next = keypair("p4-02-next");
    let stranger = keypair("p4-02-stranger");
    let keys = must(
        PackKeys::new(
            current.verifying_key().to_bytes(),
            Some(next.verifying_key().to_bytes()),
        ),
        "keys",
    );
    let payload = manifest().signing_payload();
    assert_eq!(
        must(keys.verify(&payload, &sign(&current, &payload)), "current"),
        KeySlot::Current
    );
    assert_eq!(
        must(keys.verify(&payload, &sign(&next, &payload)), "next"),
        KeySlot::Next
    );
    assert!(keys.verify(&payload, &sign(&stranger, &payload)).is_err());
}

#[test]
fn rotation_after_promotion_retired_key_is_rejected() {
    let old = keypair("p4-02-old");
    let new = keypair("p4-02-new");
    let promoted = must(PackKeys::new(new.verifying_key().to_bytes(), None), "keys");
    let payload = manifest().signing_payload();
    assert!(promoted.verify(&payload, &sign(&new, &payload)).is_ok());
    assert!(promoted.verify(&payload, &sign(&old, &payload)).is_err());
}

// ------------------------------------------------------------------ PEM parsing

#[test]
fn from_spki_pem_roundtrips_a_generated_key() {
    let key = keypair("p4-02-pem");
    let bytes = key.verifying_key().to_bytes();
    let keys = must(PackKeys::from_spki_pem(&spki_pem(&bytes), None), "pem");
    assert_eq!(keys.current_key_bytes(), bytes);
    assert_eq!(keys.next_key_bytes(), None);
}

#[test]
fn from_spki_pem_rejects_malformed_or_foreign_keys() {
    let good = spki_pem(&keypair("p4-02-pem").verifying_key().to_bytes());
    let no_armor = good
        .replace("-----BEGIN PUBLIC KEY-----\n", "")
        .replace("-----END PUBLIC KEY-----\n", "");
    let b64 = base64::engine::general_purpose::STANDARD;
    let wrong_oid = format!(
        "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n",
        b64.encode([0x30u8; 44])
    );
    let short = format!(
        "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n",
        b64.encode([0u8; 20])
    );
    let private_label = good.replace("PUBLIC KEY", "PRIVATE KEY");
    for bad in [
        String::new(),
        no_armor,
        wrong_oid,
        short,
        private_label,
        "-----BEGIN PUBLIC KEY-----\n!!!\n-----END PUBLIC KEY-----\n".to_string(),
    ] {
        assert!(
            matches!(
                PackKeys::from_spki_pem(&bad, None),
                Err(PackInstallError::InvalidKey)
            ),
            "must reject {bad:?}"
        );
    }
    // A bad `next` key must also fail the whole configuration.
    assert!(matches!(
        PackKeys::from_spki_pem(&good, Some("garbage")),
        Err(PackInstallError::InvalidKey)
    ));
}
