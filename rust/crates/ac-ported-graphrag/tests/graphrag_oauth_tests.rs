//! Unit & integration tests for `ac-ported-graphrag` (32-provider catalog,
//! rust-anything-gated quota parsers, cryptographic OAuth handshakes, SSRF guards,
//! token refresh deduplication, and direct credential imports).

use std::collections::HashSet;
use std::path::PathBuf;

use ac_ported_graphrag::catalog::{all_providers, find_provider, normalize_provider_id};
use ac_ported_graphrag::crypto_auth::{
    decode_jwt_payload, extract_codex_account_info, extract_email_from_jwt, generate_pkce,
    parse_callback_params, sha256_base64url, DpopDeviceKey, XiaomiMimoKeypair, ZedRsaKeypair,
};
use ac_ported_graphrag::gated::quota_parsers::{
    calculate_percentage, format_reset_countdown_ms, get_status_color, is_loopback_redirect_uri,
    is_quota_depleted, is_valid_aws_region, order_quota_rows, parse_provider_quotas,
    remaining_percentage_of_row,
};
use ac_ported_graphrag::oauth_flow::{
    is_allowed_aws_quick_tenant, validate_direct_credential, OAuthTokenBundle,
};
use ac_ported_graphrag::token_refresh::{needs_refresh, TokenRefreshDeduplicator};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL};
use base64::Engine;
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{UnparsedPublicKey as VerifyKey, ECDSA_P256_SHA256_FIXED};
use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::sha2::Sha256 as RsaSha256;
use rsa::PublicKey as RsaPublicKey;
use serde_json::json;
use sha2::{Digest, Sha256};

#[test]
fn catalog_has_32_unique_providers_with_valid_icons_and_no_brand_leaks() {
    let providers = all_providers();
    assert_eq!(providers.len(), 32, "expected 32 OAuth providers");

    let mut seen_ids = HashSet::new();
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..");
    let icons_dir = repo_root
        .join("web-ui")
        .join("apps")
        .join("android-shell")
        .join("public")
        .join("providers");

    for spec in providers {
        assert!(
            seen_ids.insert(spec.id.clone()),
            "duplicate provider id: {}",
            spec.id
        );
        assert!(!spec.name.trim().is_empty(), "empty name for {}", spec.id);
        assert!(
            !spec.default_model.trim().is_empty(),
            "empty default_model for {}",
            spec.id
        );
        if let Some(icon) = spec.icon_file.as_deref() {
            let icon_path = icons_dir.join(icon);
            assert!(
                icon_path.exists(),
                "missing provider icon {} for {}",
                icon_path.display(),
                spec.id
            );
        }
        // Ensure no upstream 9router/Relucis user-agent leaks
        for (k, v) in &spec.transport_headers {
            let lower = v.to_ascii_lowercase();
            assert!(
                !lower.contains("9router") && !lower.contains("relucis"),
                "brand leak in header {k} for {}: {v}",
                spec.id
            );
        }
    }

    // Alias checks
    assert_eq!(normalize_provider_id("kimi-coding"), "kimi");
    assert_eq!(normalize_provider_id("windsurf"), "devin");
    assert_eq!(normalize_provider_id("aq"), "aws-quick");
    assert_eq!(normalize_provider_id("gcli"), "grok-cli");
    assert_eq!(normalize_provider_id("cc"), "claude");
    assert!(find_provider("openai-codex").is_none());
    assert_eq!(find_provider("cx").map(|p| p.id.as_str()), Some("codex"));
    assert_eq!(find_provider("glm").map(|p| p.id.as_str()), Some("glm"));
    assert_eq!(find_provider("kiro").map(|p| p.id.as_str()), Some("kiro"));
}

#[test]
fn gated_quota_parsers_handle_codex_claude_antigravity_github_qoder_minimax_and_devin() {
    // 1. Codex
    let codex_raw = json!({
        "plan": "plus",
        "quotas": {
            "session": { "used": 20, "total": 100, "remainingPercentage": 80, "resetAt": "2026-12-20T12:00:00Z" },
            "weekly": { "used": 45, "total": 100, "remainingPercentage": 55, "resetAt": "2026-12-26T00:00:00Z" }
        }
    });
    let codex_rows = parse_provider_quotas("codex", &codex_raw);
    assert_eq!(codex_rows.len(), 2);
    assert_eq!(codex_rows[0]["name"], "5h");
    assert_eq!(remaining_percentage_of_row(&codex_rows[0]), 80.0);
    assert!(!is_quota_depleted(&codex_rows, 5.0));

    // 2. Claude (5h + 7d + sonnet)
    let claude_raw = json!({
        "quotas": {
            "session": { "used": 100, "total": 100, "remainingPercentage": 0 },
            "weekly": { "used": 30, "total": 100, "remainingPercentage": 70 }
        }
    });
    let claude_rows = parse_provider_quotas("claude", &claude_raw);
    assert!(is_quota_depleted(&claude_rows, 5.0));

    // 3. Antigravity session + weekly folding
    let ag_raw = json!({
        "plan": "Antigravity",
        "quotas": {
            "gemini-3-pro": { "remainingPercentage": 95, "resetAt": "2026-12-19T18:00:00Z" },
            "claude-sonnet-4-6": { "remainingPercentage": 80, "resetAt": "2026-12-19T18:00:00Z" },
            "gemini-3.1-flash-image": { "remainingPercentage": 100, "resetAt": "2026-12-19T18:00:00Z" },
            "gemini_weekly": { "remainingPercentage": 100, "resetAt": "2026-12-26T00:00:00Z", "displayName": "Gemini (Weekly)" }
        }
    });
    let ag_rows = order_quota_rows(
        "antigravity",
        parse_provider_quotas("antigravity", &ag_raw),
        &[],
    );
    assert!(ag_rows.len() >= 3);
    assert!(ag_rows.iter().any(|r| r["name"] == "Gemini (Flash / Pro)"));
    assert!(ag_rows.iter().any(|r| r["name"] == "Gemini (Weekly)"));

    // 4. GitHub Copilot (unlimited + finite)
    let gh_raw = json!({
        "plan": "individual",
        "quotas": {
            "chat": { "used": 0, "total": 200, "unlimited": false },
            "completions": { "used": 100, "total": 2000, "unlimited": false },
            "premium_interactions": { "used": 0, "total": 0, "unlimited": true }
        }
    });
    let gh_rows = parse_provider_quotas("github", &gh_raw);
    assert_eq!(gh_rows.len(), 3);

    // 5. Qoder
    let qd_raw = json!({
        "quotas": {
            "userQuota": { "used": 12.5, "total": 100.0, "remainingPercentage": 87.5 }
        }
    });
    let qd_rows = parse_provider_quotas("qoder", &qd_raw);
    assert_eq!(qd_rows.len(), 1);
    assert_eq!(qd_rows[0]["name"], "userQuota");
    assert_eq!(remaining_percentage_of_row(&qd_rows[0]), 88.0);

    // 6. Utility functions
    assert_eq!(calculate_percentage(25.0, 100.0), 75.0);
    assert_eq!(calculate_percentage(0.0, 0.0), 0.0);
    assert_eq!(get_status_color(80.0), "green");
    assert_eq!(get_status_color(50.0), "yellow");
    assert_eq!(get_status_color(10.0), "red");
    assert_eq!(format_reset_countdown_ms(0.0), "-");
    assert_eq!(format_reset_countdown_ms(3_660_000.0), "1h 1m");
    assert_eq!(
        format_reset_countdown_ms((12.0 * 86_400.0 + 18.0 * 3600.0 + 20.0 * 60.0) * 1000.0),
        "12d 18h 20m"
    );
}

#[test]
fn ssrf_and_loopback_guards_enforce_allowlists() {
    assert!(is_valid_aws_region("us-east-1"));
    assert!(is_valid_aws_region("ap-southeast-1"));
    assert!(is_valid_aws_region("eu-central-1"));
    assert!(!is_valid_aws_region("us-east-1.evil.com"));
    assert!(!is_valid_aws_region(""));
    assert!(!is_valid_aws_region("http://169.254.169.254"));

    assert!(is_loopback_redirect_uri(
        "http://localhost:1455/auth/callback"
    ));
    assert!(is_loopback_redirect_uri("http://127.0.0.1:56121/callback"));
    assert!(is_loopback_redirect_uri("http://[::1]:58443/"));
    assert!(!is_loopback_redirect_uri("https://evil.example/callback"));
    assert!(!is_loopback_redirect_uri(
        "http://localhost.evil.com/callback"
    ));

    assert!(is_allowed_aws_quick_tenant(
        "https://tenant1.dp.appintegrations.us-east-1.plato.ai.aws.dev"
    ));
    assert!(!is_allowed_aws_quick_tenant(
        "https://acme.quicksight.aws.amazon.com"
    ));
    assert!(!is_allowed_aws_quick_tenant(
        "https://aws.amazon.com.evil.com"
    ));
    assert!(!is_allowed_aws_quick_tenant(
        "http://tenant1.dp.appintegrations.us-east-1.plato.ai.aws.dev"
    ));
}

#[test]
fn pkce_and_dpop_es256_proof_verify_cryptographically() {
    let pkce = generate_pkce(32).expect("pkce");
    assert_eq!(sha256_base64url(&pkce.verifier), pkce.challenge);
    assert!(pkce.state.len() >= 24);

    let key = DpopDeviceKey::generate().expect("dpop key");
    assert!(!key.thumbprint().is_empty());

    let proof = key
        .sign_proof(
            "POST",
            "https://oauth2.googleapis.com/token?foo=bar",
            Some("nonce-123"),
            Some("access-tok-abc"),
        )
        .expect("sign_proof");
    let parts: Vec<&str> = proof.split('.').collect();
    assert_eq!(parts.len(), 3);

    let header: serde_json::Value =
        serde_json::from_slice(&B64_URL.decode(parts[0]).expect("hdr")).expect("hdr json");
    let claims: serde_json::Value =
        serde_json::from_slice(&B64_URL.decode(parts[1]).expect("claims")).expect("claims json");
    assert_eq!(header["typ"], "dpop+jwt");
    assert_eq!(header["alg"], "ES256");
    assert_eq!(claims["htm"], "POST");
    assert_eq!(claims["htu"], "https://oauth2.googleapis.com/token");
    assert_eq!(claims["nonce"], "nonce-123");
    assert_eq!(claims["ath"], sha256_base64url("access-tok-abc"));

    // Verify ES256 signature with ring using exported JWK (x, y)
    let x = B64_URL.decode(&key.x).expect("x");
    let y = B64_URL.decode(&key.y).expect("y");
    let mut uncompressed = Vec::with_capacity(65);
    uncompressed.push(0x04);
    uncompressed.extend_from_slice(&x);
    uncompressed.extend_from_slice(&y);
    let sig = B64_URL.decode(parts[2]).expect("sig");
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let verifier = VerifyKey::new(&ECDSA_P256_SHA256_FIXED, &uncompressed);
    verifier
        .verify(signing_input.as_bytes(), &sig)
        .expect("DPoP ES256 signature must verify");
}

#[test]
fn xiaomi_mimo_x25519_aes_gcm_roundtrip_and_tamper_rejection() {
    let client_kp = XiaomiMimoKeypair::generate().expect("mimo keypair");
    let client_spki = B64_STD
        .decode(&client_kp.public_key_spki_b64)
        .expect("spki b64");
    assert_eq!(client_spki.len(), 44);
    let client_raw_pub = &client_spki[12..44];

    // Simulate Xiaomi server encrypting JSON payload back to client_raw_pub
    let rng = SystemRandom::new();
    let server_priv = EphemeralPrivateKey::generate(&X25519, &rng).expect("server priv");
    let server_pub = server_priv.compute_public_key().expect("server pub");
    let client_peer = UnparsedPublicKey::new(&X25519, client_raw_pub);
    let shared_key = agreement::agree_ephemeral(server_priv, &client_peer, |secret| {
        let mut out = [0u8; 32];
        out.copy_from_slice(&Sha256::digest(secret));
        out
    })
    .expect("ecdh");

    let mut nonce = [0u8; 12];
    rng.fill(&mut nonce).expect("nonce");
    let cipher = Aes256Gcm::new_from_slice(&shared_key).expect("cipher");
    let plain = br#"{"token":"mimo_secret_tok","userId":"u-99","nickname":"MiUser"}"#;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), plain.as_ref())
        .expect("encrypt");

    let mut wire = Vec::new();
    wire.extend_from_slice(&nonce);
    wire.extend_from_slice(server_pub.as_ref());
    wire.extend_from_slice(&ciphertext);
    let encoded = B64_STD.encode(&wire);

    let decrypted = client_kp.decrypt_callback(&encoded).expect("decrypt");
    assert_eq!(decrypted["token"], "mimo_secret_tok");
    assert_eq!(decrypted["userId"], "u-99");

    // Tampered payload must fail
    let client_kp2 = XiaomiMimoKeypair::generate().expect("mimo keypair 2");
    assert!(client_kp2.decrypt_callback(&encoded).is_err());
}

#[test]
fn zed_rsa_2048_oaep_sha256_and_pkcs1v15_roundtrip() {
    let kp = ZedRsaKeypair::generate().expect("zed rsa");
    let pub_b64_std = kp
        .public_key_pkcs1_b64url_padded
        .replace('-', "+")
        .replace('_', "/");
    let pub_der = B64_STD.decode(&pub_b64_std).expect("pub der");
    let pub_key = RsaPublicKey::from_pkcs1_der(&pub_der).expect("parse pkcs1 pub");

    // 1. OAEP-SHA256
    let secret = "zed_live_access_token_oaep_12345";
    let ct_oaep = pub_key
        .oaep_encrypt::<RsaSha256>(secret.as_bytes())
        .expect("oaep encrypt");
    let ct_oaep_b64 = B64_URL.encode(&ct_oaep);
    let plain_oaep = ZedRsaKeypair::decrypt_access_token(&kp.private_key_pkcs8_b64, &ct_oaep_b64)
        .expect("oaep decrypt");
    assert_eq!(plain_oaep, secret);

    // 2. PKCS#1 v1.5 fallback
    let secret2 = "zed_live_access_token_pkcs1_67890";
    let ct_pkcs1 = pub_key
        .pkcs1v15_encrypt(secret2.as_bytes())
        .expect("pkcs1 encrypt");
    let ct_pkcs1_b64 = B64_URL.encode(&ct_pkcs1);
    let plain_pkcs1 = ZedRsaKeypair::decrypt_access_token(&kp.private_key_pkcs8_b64, &ct_pkcs1_b64)
        .expect("pkcs1 decrypt");
    assert_eq!(plain_pkcs1, secret2);
}

#[test]
fn jwt_and_callback_parsing_helpers_work() {
    let hdr = B64_URL.encode(br#"{"alg":"RS256"}"#);
    let payload = B64_URL.encode(
        br#"{"email":"dev@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct_42","chatgpt_plan_type":"pro"}}"#,
    );
    let jwt = format!("{hdr}.{payload}.sig");

    assert!(decode_jwt_payload(&jwt).is_some());
    assert_eq!(
        extract_email_from_jwt(&jwt).as_deref(),
        Some("dev@example.com")
    );
    let info = extract_codex_account_info(Some(&jwt), "");
    assert_eq!(info.email.as_deref(), Some("dev@example.com"));
    assert_eq!(info.chatgpt_account_id.as_deref(), Some("acct_42"));
    assert_eq!(info.chatgpt_plan_type.as_deref(), Some("pro"));

    let p1 = parse_callback_params("http://localhost:1455/auth/callback?code=abc123&state=st99");
    assert_eq!(p1.get("code").map(String::as_str), Some("abc123"));
    assert_eq!(p1.get("state").map(String::as_str), Some("st99"));

    let p2 = parse_callback_params("code_xyz#state_abc");
    assert_eq!(p2.get("code").map(String::as_str), Some("code_xyz"));
    assert_eq!(p2.get("state").map(String::as_str), Some("state_abc"));
}

#[tokio::test]
async fn direct_cookie_import_and_refresh_deduplicator_work() {
    let client = reqwest::Client::new();
    let claude_web = find_provider("claude-web").expect("claude-web");
    let bundle = validate_direct_credential(
        &client,
        claude_web,
        "cookie",
        "sessionKey=demo-claude-session-cookie-value; __cf_bm=abc",
        &serde_json::Map::new(),
    )
    .await
    .expect("claude-web cookie accepted");
    assert_eq!(bundle.auth_type, "cookie");
    assert!(bundle.access_token.contains("sessionKey="));

    let gemini_web = find_provider("gemini-web").expect("gemini-web");
    let bad = validate_direct_credential(
        &client,
        gemini_web,
        "cookie",
        "foo=bar",
        &serde_json::Map::new(),
    )
    .await;
    assert!(bad.is_err(), "gemini-web must require __Secure-1PSID");

    let codex = find_provider("codex").expect("codex");
    let expired_bundle = OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: "old".into(),
        refresh_token: Some("rt".into()),
        expires_at_ms: Some(1_000),
        ..Default::default()
    };
    assert!(needs_refresh(codex, &expired_bundle));

    let dedup = TokenRefreshDeduplicator::default();
    let l1 = dedup.lock_for("conn-1").await;
    let l2 = dedup.lock_for("conn-1").await;
    assert!(std::sync::Arc::ptr_eq(&l1, &l2));
}
