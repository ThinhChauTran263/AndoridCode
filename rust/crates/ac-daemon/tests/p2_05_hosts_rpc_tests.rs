//! P2-05: `hosts.*` RPC methods of the `androidcode-extensions` channel against the real Docker
//! sshd (`ac-test-sshd`). Settings -> Hosts flow: save -> check key (TOFU) -> trust -> test
//! connection (capability probe) -> copy public key; and the hard block on a changed key (I-8).

use std::error::Error;
use std::path::PathBuf;

use ac_backend::{AndroidRuntimePaths, EncryptedSshKeyStore, KnownHostsStore};
use ac_daemon::hosts_rpc::SSH_MASTER_SECRET_REF;
use ac_daemon::CoreDaemon;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use serde_json::{json, Value};
use tempfile::TempDir;

type TestResult = Result<(), Box<dyn Error>>;

const CHANNEL: &str = "androidcode-extensions";
const MASTER: &str = "p2-05-test-master-secret";

struct Live {
    host: String,
    port: u16,
    user: String,
    key_pem: String,
}

fn live_env() -> Result<Option<Live>, Box<dyn Error>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
            return Err(
                "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let key_path = PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY")?);
    Ok(Some(Live {
        host: std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        port: port_str.parse()?,
        user: std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into()),
        key_pem: std::fs::read_to_string(key_path)?,
    }))
}

fn new_daemon(dir: &TempDir) -> Result<std::sync::Arc<CoreDaemon>, Box<dyn Error>> {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".to_string(),
        files_dir: dir.path().join("files"),
        cache_dir: dir.path().join("cache"),
        native_lib_dir: dir.path().join("lib"),
    };
    Ok(CoreDaemon::new(paths)?)
}

async fn rpc(
    router: &ChannelRouter,
    method: &str,
    param: Value,
) -> Result<Value, (String, String)> {
    match router
        .call(CHANNEL, method, vec![RpcValue::from_json(param)])
        .await
    {
        Ok(v) => Ok(v.into_json()),
        Err(e) => {
            let code = e
                .payload
                .code
                .as_ref()
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Err((code, e.payload.message.clone()))
        }
    }
}

fn host_json(live: &Live, id: &str) -> Value {
    json!({
        "id": id,
        "label": "Docker sshd",
        "address": live.host,
        "port": live.port,
        "user": live.user,
        "key_ref": "keystore:ssh/p2-05",
    })
}

#[tokio::test]
async fn hosts_rpc_full_flow_against_real_sshd() -> TestResult {
    let Some(live) = live_env()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let daemon = new_daemon(&dir)?;
    let router = ChannelRouter::new(daemon.clone());

    // Keystore secret not pushed yet -> actionable SETUP_REQUIRED, not a crash.
    let early = rpc(&router, "hosts.publicKey", json!({ "id": "docker" })).await;
    assert!(early.is_err());

    daemon.put_secret(SSH_MASTER_SECRET_REF, MASTER.to_string());
    let store = EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("files").join("secrets").join("ssh"),
        MASTER.as_bytes(),
    );
    store.import_and_store("p2-05", &live.key_pem, None)?;

    let listed = rpc(
        &router,
        "hosts.save",
        json!({ "host": host_json(&live, "docker") }),
    )
    .await
    .map_err(|e| format!("hosts.save: {e:?}"))?;
    assert_eq!(listed["hosts"].as_array().map(Vec::len), Some(1));
    assert!(listed["hosts"][0]["pinnedFingerprint"].is_null());

    // hosts.toml on disk holds only the key reference (I-4).
    let toml_path = dir.path().join("files").join("config").join("hosts.toml");
    let toml = std::fs::read_to_string(&toml_path)?;
    assert!(toml.contains("keystore:ssh/p2-05"));
    assert!(!toml.contains("PRIVATE KEY"));
    assert!(!toml.contains(MASTER));

    // Unknown host key: the connection is refused until the user trusts the fingerprint.
    let blocked = rpc(&router, "hosts.test", json!({ "id": "docker" })).await;
    assert!(blocked.is_err());

    let check = rpc(&router, "hosts.checkHostKey", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("hosts.checkHostKey: {e:?}"))?;
    assert_eq!(check["state"], "unknown");
    let fp = check["fingerprint_sha256"]
        .as_str()
        .ok_or("missing fingerprint")?
        .to_string();
    assert!(fp.starts_with("SHA256:"));

    // Trusting a fingerprint other than the one shown is refused.
    let wrong = rpc(
        &router,
        "hosts.trustHostKey",
        json!({ "id": "docker", "fingerprint": "SHA256:not-the-shown-one" }),
    )
    .await;
    assert!(wrong.is_err());
    let still_unknown = rpc(&router, "hosts.checkHostKey", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("recheck: {e:?}"))?;
    assert_eq!(still_unknown["state"], "unknown");

    let trusted = rpc(
        &router,
        "hosts.trustHostKey",
        json!({ "id": "docker", "fingerprint": fp }),
    )
    .await
    .map_err(|e| format!("hosts.trustHostKey: {e:?}"))?;
    assert_eq!(trusted["pinned"], true);
    let matched = rpc(&router, "hosts.checkHostKey", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("matched: {e:?}"))?;
    assert_eq!(matched["state"], "matched");

    // Test connection = ONE probe command -> Capabilities.
    let report = rpc(&router, "hosts.test", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("hosts.test: {e:?}"))?;
    assert_eq!(report["probe"]["complete"], true);
    let caps = report["capabilities"]
        .as_array()
        .ok_or("capabilities not an array")?;
    assert!(caps.iter().any(|c| c == "NATIVE_SPEED"));

    // Copy public key: matches the key actually loaded from the keystore.
    let pk = rpc(&router, "hosts.publicKey", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("hosts.publicKey: {e:?}"))?;
    let openssh = pk["publicKeyOpenssh"]
        .as_str()
        .ok_or("missing public key")?;
    assert!(openssh.starts_with("ssh-"));
    assert_eq!(openssh, store.read_public_key("p2-05")?.trim());
    assert!(!openssh.contains("PRIVATE"));

    // Generate a fresh key for a second host entry; it is stored encrypted, only the public half
    // crosses the RPC boundary.
    let mut second = host_json(&live, "second");
    second["key_ref"] = json!("keystore:ssh/p2-05-gen");
    rpc(&router, "hosts.save", json!({ "host": second }))
        .await
        .map_err(|e| format!("save second: {e:?}"))?;
    let generated = rpc(&router, "hosts.generateKey", json!({ "id": "second" }))
        .await
        .map_err(|e| format!("hosts.generateKey: {e:?}"))?;
    assert!(generated["publicKeyOpenssh"]
        .as_str()
        .is_some_and(|k| k.starts_with("ssh-ed25519")));
    assert!(generated.to_string().find("PRIVATE").is_none());

    let removed = rpc(&router, "hosts.remove", json!({ "id": "second" }))
        .await
        .map_err(|e| format!("hosts.remove: {e:?}"))?;
    assert_eq!(removed["hosts"].as_array().map(Vec::len), Some(1));

    let unknown = rpc(&router, "hosts.nope", json!({})).await;
    assert!(unknown.is_err());
    Ok(())
}

#[tokio::test]
async fn hosts_rpc_changed_host_key_is_hard_blocked() -> TestResult {
    let Some(live) = live_env()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let daemon = new_daemon(&dir)?;
    let router = ChannelRouter::new(daemon.clone());
    daemon.put_secret(SSH_MASTER_SECRET_REF, MASTER.to_string());
    let store = EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("files").join("secrets").join("ssh"),
        MASTER.as_bytes(),
    );
    store.import_and_store("p2-05", &live.key_pem, None)?;
    rpc(
        &router,
        "hosts.save",
        json!({ "host": host_json(&live, "docker") }),
    )
    .await
    .map_err(|e| format!("hosts.save: {e:?}"))?;

    // Pin a different fingerprint than the one the server presents.
    let known = KnownHostsStore::open(dir.path().join("files").join("config").join("known_hosts"))?;
    known.pin_host_key(
        &live.host,
        live.port,
        "ssh-ed25519",
        "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
    )?;

    let check = rpc(&router, "hosts.checkHostKey", json!({ "id": "docker" }))
        .await
        .map_err(|e| format!("hosts.checkHostKey: {e:?}"))?;
    assert_eq!(check["state"], "mismatch");
    let presented = check["fingerprint_sha256"]
        .as_str()
        .ok_or("missing fingerprint")?
        .to_string();

    // No RPC path overrides the pin: trust and test both fail with HOST_KEY_MISMATCH.
    let trust = rpc(
        &router,
        "hosts.trustHostKey",
        json!({ "id": "docker", "fingerprint": presented }),
    )
    .await;
    let (code, _) = trust.err().ok_or("trustHostKey must fail on mismatch")?;
    assert_eq!(code, "HOST_KEY_MISMATCH");

    let test = rpc(&router, "hosts.test", json!({ "id": "docker" })).await;
    let (code, _) = test.err().ok_or("hosts.test must fail on mismatch")?;
    assert_eq!(code, "HOST_KEY_MISMATCH");

    let after = KnownHostsStore::open(dir.path().join("files").join("config").join("known_hosts"))?;
    let entry = after
        .get(&live.host, live.port)
        .ok_or("pinned entry vanished")?;
    assert!(entry.fingerprint_sha256.starts_with("SHA256:AAAA"));
    Ok(())
}
