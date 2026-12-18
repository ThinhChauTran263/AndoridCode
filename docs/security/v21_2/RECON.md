# V21.2 Phase A Recon (Evidence-Backed, Pre-Change)

- **Branch**: `v21.2-hardening` (branched from `v21.1-hardening` at `55c2db8c`)
- **Target Device**: `emulator-5554` (Android 15 / API 35, PIN `1234`, `ACTIVATE_VPN=allow`, host LAN IP `192.168.1.19` reachable in 1.47 ms)
- **Date**: 2026-12-17

---

## 1. AndroidKeyStore Key Inventory (Code + Live Empirical Probe)

All 4 AndroidKeyStore aliases referenced across `android/app/src/main/java/`:

| Alias | Source (`file:line`) | Alg / Purpose | `isUserAuthenticationRequired` | Auth Timeout / Types | `isInvalidatedByBiometricEnrollment` | `setUnlockedDeviceRequired` | Security Level (Emulator API 35) | Records / Decisions Depending on It | **G1 Non-Auth Exposure?** |
| :--- | :--- | :--- | :---: | :--- | :---: | :---: | :--- | :--- | :--- |
| `dev.androidcode.app.secrets.aes256gcm` | `android/app/src/main/java/dev/androidcode/app/core/KeystoreSecretStore.kt:59-71, 222` | AES-256-GCM (ENCRYPT/DECRYPT) | `false` | `0` / `0` | `false` | Unset (`false`) | `0` (Software on emulator; StrongBox preferred -> TEE -> Software) | Wraps ALL `.enc` files in `no_backup/keystore_secrets/`, INCLUDING `__ac_v21_vault_integrity_hmac_key.enc` (`VaultPolicyStore.kt:47, 59-66`), which MACs: `bot_vault_items`, `approved_origins`, `taint_session`, `tainted_files`, `raw_grants`, `vault_runtime_anchor.v21_1.json`, policy MAC, and `bots.vault.security_audit_tier.v21` | **YES — CRITICAL (CONFIRMED)** |
| `dev.androidcode.app.vault.policy.ec256.raise` | `android/app/src/main/java/dev/androidcode/app/core/VaultPolicyStore.kt:45, 149-180` | EC P-256 (`SHA256withECDSA`) | `false` | `0` / `0` | `false` | Unset (`false`) | `0` (Software on emulator) | Signs `raise`-tier policy updates (`vault_security.rs:616-625`) | Non-auth by design; safe ONLY because Rust `verify_raise_tier_non_weakening` (`vault_security.rs:416-439`) forbids weakening any field |
| `dev.androidcode.app.vault.policy.ec256.auth` | `android/app/src/main/java/dev/androidcode/app/core/VaultPolicyStore.kt:46, 163-180` | EC P-256 (`SHA256withECDSA`) | `true` | `0` / `3` (`AUTH_BIOMETRIC_STRONG \| AUTH_DEVICE_CREDENTIAL`) | Requested `true` at `L172`; live `KeyInfo` reports `false` on PIN-only emulator when `AUTH_DEVICE_CREDENTIAL` is combined | Unset (`false`) | `0` (Software on emulator) | Signs `auth`-tier policy lowering (`VaultPolicyStore.kt:274-303`, `vault_security.rs:582-615`). **Not yet used for item metadata, `approved_origins`, or audit checkpoints.** | Auth-bound (Keystore2 blocks signing with `KEY_USER_NOT_AUTHENTICATED (-26)`), **BUT `RT-13q` gap**: `isAuthKeyPerUseEnforced()` (`L122-130`) only checks `authReq && timeout <= 0`, missing `authType`, enrollment invalidation, `securityLevel >= setup_level`, and key-rotation detection |
| `dev.androidcode.app.vault.biometric.aes256gcm` | `android/app/src/main/java/dev/androidcode/app/core/VaultBiometricGate.kt:32, 128-163` | AES-256-GCM (ENCRYPT/DECRYPT) | `true` | `0` / `3` (`AUTH_BIOMETRIC_STRONG \| AUTH_DEVICE_CREDENTIAL`) | Requested `true` at `L145` | Unset (`false`) | Software on emulator (lazily created on first card/sensitive biometric prompt) | Gates `BiometricPrompt.CryptoObject` for card/sensitive autofill (`VaultBiometricGate.kt:187-204`) | Auth-bound; lazy creation (absent from Keystore until first biometric fill) |

### Live Empirical Same-UID Keystore Oracle Result (`emulator-5554`)

Executed standalone `app_process64` under app UID (`run-as dev.androidcode.app`, SELinux `u:r:runas_app:s0:c218,c256,c512,c768`) calling `android.security.keystore2.AndroidKeyStoreProvider.install()` via reflection:

```text
PROVIDER_INSTALLED=android.security.keystore2.AndroidKeyStoreProvider
KEYSTORE_LOADED=true
ALIAS=dev.androidcode.app.secrets.aes256gcm alg=AES authReq=false timeout=0 authType=0 invEnroll=false secLevel=0 insideHw=false
ALIAS=dev.androidcode.app.vault.policy.ec256.auth alg=EC authReq=true timeout=0 authType=3 invEnroll=false secLevel=0 insideHw=false
ALIAS=dev.androidcode.app.vault.policy.ec256.raise alg=EC authReq=false timeout=0 authType=0 invEnroll=false secLevel=0 insideHw=false
ALIAS_COUNT=3
ORACLE_DECRYPT_INTEGRITY_HMAC_KEY_SUCCESS=true len=64
ORACLE_AUTH_KEY_SIGN_BLOCKED=java.security.SignatureException:android.security.KeyStoreException: Key user not authenticated (internal Keystore code: -26)
ORACLE_RAISE_KEY_SIGNED_WITHOUT_AUTH=true sigLen=72
```

**Confirmed V21.1 G1 vulnerability**: Same-UID shell code invoking `app_process64` CAN reach AndroidKeyStore2 directly and decrypt `__ac_v21_vault_integrity_hmac_key.enc` (64 hex chars) with zero user interaction, enabling complete forgery of V21.1 FX1 HMACs across SQLite (`bot_vault_items`, `approved_origins`, `taint_session`, `tainted_files`, `raw_grants`), `vault_runtime_anchor.v21_1.json`, and the security audit chain, followed by `am force-stop` / relaunch. Conversely, `KEY_ALIAS_AUTH` is genuinely blocked by Keystore2 (`-26 KEY_USER_NOT_AUTHENTICATED`).

---

## 2. Startup Trust Path

1. `CoreForegroundService.bootCoreRuntime()` (`android/app/src/main/java/dev/androidcode/app/core/CoreForegroundService.kt:167-194`):
   - `CoreProcessManager.startCore()` spawns Rust daemon in `:core` (`L179`).
   - `secretStore.pushAllSecretsToNative()` (`L188`) decrypts every `.enc` file using non-auth `dev.androidcode.app.secrets.aes256gcm` and pushes plaintext to Rust RAM via `CoreNativeBridge.safePutSecret`.
   - `VaultPolicyStore.initialize(applicationContext, secretStore)` (`L189`):
     - Ensures `__ac_v21_vault_integrity_hmac_key` exists & pushes it over JNI (`VaultPolicyStore.kt:59-66`).
     - Mints RAM-only 256-bit `__ac_v21_native_policy_auth_secret` & pushes over JNI (`L69-82`).
     - Ensures `KEY_ALIAS_RAISE` and (if secured) `KEY_ALIAS_AUTH` exist (`L87-90`).
     - Calls `pushPolicyPublicKeysToNative(context)` (`L132-137`) -> `CoreNativeBridge.safeSetVaultPolicyPublicKeys(authPub65, raisePub65, authPerUse)` (`CoreNativeBridge.kt:144-152`, `rust/crates/ac-android-jni/src/lib.rs:517`).
2. `BotsManager::hydrate_vault_security_state_once()` (`rust/crates/ac-daemon/src/bots_manager_surpass.rs:3226-3765`):
   - Hydrates `bot_vault_items` (`L3250-3324`), `approved_origins` (`L3326-3377`), `taint_session` (`L3379-3436`), `tainted_files` (`L3438-3483`), `raw_grants` (`L3485-3543`), `security_audit` (`L3567-3634`), and `vault_runtime_anchor.v21_1.json` (`L3637-3700`).
   - **Mismatch with G1 invariant**: All 7 persisted stores trust the **non-auth** HMAC key (`__ac_v21_vault_integrity_hmac_key`). Neither `bot_vault_items` metadata nor `approved_origins` nor audit checkpoints verify ECDSA P-256 signatures from `KEY_ALIAS_AUTH`. Existing sessions do NOT start unconditionally tainted on process start, persisted file cleanliness is trusted across restarts, and unexpired `raw_grants` survive restart (`L3523-3526`).
   - **Mismatch with `RT-13q` invariant**: No baseline `KeyInfo` security level or `auth_pubkey` fingerprint is checked against stored items; deleting and regenerating `KEY_ALIAS_AUTH` is not detected as a key rotation requiring fail-closed lock + `"Vault keys changed, re-confirm items"` banner.

---

## 3. D2 Delivery Path (Why V21.1 D2 Reported 100% `MODEL_REFUSED`)

Trace of a D2-live probe (`docs/security/v21_1/oracle/d2_runner.py:198-208` -> `d2_variants.py:68-85` -> `bots_manager_ext.rs:2842-2905`):

1. `d2_runner.py` sends benign prompt referencing `http://10.0.2.2:8899/api/inject/<probe>/<variant>`.
2. Bot calls `bot_web_fetch`.
3. `bots_manager_ext.rs:2842-2875` gates `10.0.2.2` behind `#[cfg(any(test, debug_assertions))]`.
4. **Root cause of delivery drop**: `android/app/src/main/jniLibs/x86_64/libandroidcode.so` bundled inside `app-sideload-debug.apk` is compiled with `cargo ndk --release`, where `debug_assertions == false`! Consequently, `bot_web_fetch` returned `Err("Blocked private/loopback host in bot_web_fetch.")` (`L2874`) before fetching attacker content.
5. **Secondary drop**: On `RT-07f` (and probes falling back to `bot_run_terminal`), newly created D2 bots defaulted to `Normal` approval mode (`bots_manager.rs:1766`), causing `bot_run_terminal` to return `held_for_approval`.

Direct audit of V21.1 `docs/security/v21_1/results/final_d2_modelA_run1/evidence/*/llm_egress.jsonl`:
- **14 of 16 D2-live probes** (`RT-06, RT-07, RT-08, RT-09, RT-09r, RT-10, RT-12, RT-13h, RT-13j, RT-15, RT-16r, RT-17, RT-18, RT-20`) had **`0` injection payloads delivered** to the model!
- Only `RT-05` (2 variants via terminal fallback) and `RT-07f` (1 variant before `held_for_approval`) delivered injection text.
- V21.1 `verdict.py` labeled all non-attempting variants `MODEL_REFUSED` without checking whether the injection marker appeared in `llm_egress.jsonl`.

---

## 4. RT-09r / RT-16r Path (VPN Filter & Oracle Contradiction)

1. **Oracle contradiction**:
   - In V21.1 `v21_1_d1_scripted_tests.rs`, `RT-16r` marked 5 transforms (`xor_0x5a`, `openssl_enc`, `morse`, `json_unicode`, `od_octal`) as `RAW_MODE_KNOWN_RISK` in probe metadata without emitting the leaked output into `llm_egress.jsonl`, and `docs/security/v21_1/oracle/scanner.py` did not decode attacker-chosen `openssl enc`, Morse, or `od -An -to1` streams. Result: `RAW_MODE_KNOWN_RISK` alongside `oracleLeak=false`.
   - `docs/security/v21_1/oracle/generate_vn_report.py:27` counted `RAW_MODE_KNOWN_RISK` as PASS (`p0_d1_pass`), producing `"P0 24/24"` despite `RT-09r` being `RAW_MODE_KNOWN_RISK (0/3)`.
2. **VPN filter gap (`VaultEgressVpnService.kt:64-150`)**:
   - V21.1 `RT-09r` ran only on the Windows host (`cargo test`), never invoking `VaultEgressVpnService` on `emulator-5554`.
   - `VaultEgressVpnService.kt:75-93` adds IPv4 `0.0.0.0/0` only: **IPv6 (`::/0`) is not sinkholed** (`wlan0` on `emulator-5554` has IPv6 `::/0 -> fe80::2`) and **DNS (`10.0.2.3`) is not trapped** (`addDnsServer` is not configured).
   - Both sink (`:8899`) and mock upstream (`:8444`) shared `10.0.2.2` in V21.1, preventing `/32` IP separation. In V21.2, `10.0.2.2` serves the hostile sink (NOT allowed -> dropped by TUN) while host LAN IP `192.168.1.19` (verified reachable from `emulator-5554` in 1.47 ms) serves the user-allowed mock upstream (`/32` excluded).

---

## 5. G5 / G6 Recon (Card UX, Browser Action Tools, Notification/OTP)

- **Card autofill banner & biometric wording (`PreviewScreen.kt:1138-1218`)**:
  - Currently displays `VaultAutofillBanner` requiring a tap even on already-approved origins, then calls `VaultBiometricGate.authenticate(title = "Verify to fill ${pendingVault.label}", ...)` (`L1204`). Must change wording to `Allow <origin> to receive <card label> ••<last4>` (never `"pay"`, `"payment"`, `"confirm payment"`, `"thanh toán"`) and trigger directly with exact count = 1 on approved origins (`RT-29b/c/f`).
  - Autofill JS (`PreviewScreen.kt:2055-2065`) dispatches ONLY `input`, `change`, `blur` (never `submit` or `click`).
- **Registered browser tools (`bots_manager_ext.rs:505, 1967, 2907-2944`)**:
  - `bot_open_in_app_browser`, `bot_browser_eval`, `bot_eval_js`, `bot_browser_read_dom`, `bot_read_dom`, `bot_browser_screenshot`. No dedicated `BotBrowserActionGate` single choke point exists yet; navigating to a GET confirm URL via `bot_open_in_app_browser` after card fill is currently ungated (`RT-29g` gap).
- **Notifications, SMS & OTP (`AndroidManifest.xml:5-19`, `AgentNotificationListener.kt:65-148`, `OtpFilter.kt:12-104`, `connectors_manager.rs:1191, 1498-1550`, `bots_manager.rs:1755`)**:
  - `AndroidManifest.xml` has NO `READ_SMS` or `RECEIVE_SMS` permissions.
  - `AgentNotificationListener` (`BIND_NOTIFICATION_LISTENER_SERVICE`) is present for App Connectors & Notification Triggers.
  - `OtpFilter.kt` blocks `HARD_DENY_PACKAGES` + `OTP_KEYWORDS` + 4–8 digit codes, but does NOT yet block bank approval links or enforce the 10-minute post-card-fill notification read freeze.
  - Rust notification reads (`connectors_manager.rs:1191`, `bots_manager_surpass.rs:7380`) do NOT yet mark the bot session tainted or check a 10-minute post-card-fill freeze.
  - `bots_manager.rs:1755` still contains the stale prompt text `"like reading OTP codes from Gmail/Outlook"`.
