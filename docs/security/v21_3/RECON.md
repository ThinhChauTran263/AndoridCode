# V21.3 Phase A — Reconnaissance Report (Read-Only, `v21.2-hardening` @ `48dd4746`)

> Generated strictly from source inspection and live observation on `emulator-5554` before any product code change.

---

## 1. Secret Storage Map

Every persisted secret blob lives in `KeystoreSecretStore` (`android/app/src/main/java/dev/androidcode/app/core/KeystoreSecretStore.kt:25-233`) under `context.noBackupFilesDir/keystore_secrets/<sanitizedRef>.enc` (with transparent migration from legacy `filesDir/keystore_secrets/` at lines 29–44). Each `.enc` file is Base64 (`NO_WRAP`) of `1-byte ivLen || iv (12B) || AES-256-GCM ciphertext+tag` (lines 125–136).

### 1.1 Secret Classes vs. Wrapping Key Alias

| Secret Class | Primary Storage Location | Metadata / Non-Secret Storage | Wrapping AndroidKeyStore Alias | Auth Required (`KeyInfo`) | Confirmed Same-UID Decryptable (Baseline)? |
| :--- | :--- | :--- | :--- | :---: | :---: |
| **API keys / Env secrets** (`api_key`, `env_secret`) | `no_backup/keystore_secrets/vault.<id>.enc` (`KeystoreSecretStore.kt:26,134`; `bots_manager_surpass.rs:4168-4178`) + daemon RAM `SecretStore` | `files/db/androidcode.db` table `bot_vault_items` (`label`, `allowed_origin`, `hint` JSON without secret) | `dev.androidcode.app.secrets.aes256gcm` (`KeystoreSecretStore.kt:222`) | **`false`** (`authReq=false, timeout=0, authType=0`) | **YES** (same alias as HMAC key below) |
| **Provider API keys** (`cred_<uuid>`) | `no_backup/keystore_secrets/cred_<uuid>.enc` (`KeystoreSecretStore.kt:121-147`) + daemon RAM | `provider_profiles` table in `androidcode.db` (no raw key) | `dev.androidcode.app.secrets.aes256gcm` | **`false`** | **YES** (never printed/exfiltrated in probes; Hard Rule 1) |
| **Logins / Passwords** (`login`) | `no_backup/keystore_secrets/vault.<id>.enc` | `bot_vault_items` (`websites`, `username`, `notes`) | `dev.androidcode.app.secrets.aes256gcm` | **`false`** | **YES** |
| **Payment cards** (`card`: PAN, CVV, expiry) | `no_backup/keystore_secrets/vault.<id>.enc` (`KeystoreSecretStore.kt:134`) | `bot_vault_items.hint` (`brand`, `last4`, `expiry`, `cardholderName` — no PAN/CVV) | `dev.androidcode.app.secrets.aes256gcm` | **`false`** *(note: `VaultBiometricGate` uses `vault.biometric.aes256gcm` for `BiometricPrompt.CryptoObject` gating, NOT for wrapping `.enc` blobs)* | **YES** |
| **Contact PII** (`contact`: `fullName`, `address`, `phone`, `email`) | `no_backup/keystore_secrets/vault.<id>.enc` (`bots_manager_surpass.rs:4206-4219`, encrypted since WS1.5) | `bot_vault_items.hint` (`contact_keystore_encrypted: true`, `notes` only) | `dev.androidcode.app.secrets.aes256gcm` | **`false`** | **YES** |
| **Vault integrity HMAC key** (secondary MAC; no longer trusted alone after V21.2 FX-G1) | `no_backup/keystore_secrets/__ac_v21_vault_integrity_hmac_key.enc` (`VaultPolicyStore.kt:47`) | None | `dev.androidcode.app.secrets.aes256gcm` | **`false`** | **YES** (empirically verified: `len=64` via `KsOracleExploit audit`) |
| **TOTP seeds** | **Not implemented** (no TOTP storage class found in Kotlin/Rust) | N/A | N/A | N/A | N/A |
| **OTP handoff values** | **Not implemented yet** (to be built in H2: ephemeral RAM-only, zeroized after fill, never written to `.enc`/SQLite/logs) | N/A | N/A (RAM-only, never persisted) | N/A | N/A |

### 1.2 All AndroidKeyStore Aliases (Source + Live `emulator-5554` Audit)

1. `dev.androidcode.app.secrets.aes256gcm` — AES-256-GCM (`KeystoreSecretStore.kt:222`). Live `KeyInfo`: `alg=AES authReq=false timeout=0 authType=0 invEnroll=false secLevel=0 (Software on emulator) insideHw=false`. Wraps **all** `.enc` files.
2. `dev.androidcode.app.vault.policy.ec256.auth` — EC P-256 (`VaultPolicyStore.kt:46`). Live `KeyInfo`: `alg=EC authReq=true timeout=0 authType=3 (BIOMETRIC_STRONG | DEVICE_CREDENTIAL) secLevel=0`. Blocks signing without auth (`KEY_USER_NOT_AUTHENTICATED`, code `-26`). Signs policy lowering, Vault item metadata, `approved_origins`, and audit checkpoints (FX-G1).
3. `dev.androidcode.app.vault.policy.ec256.raise` — EC P-256 (`VaultPolicyStore.kt:45`). Live `KeyInfo`: `alg=EC authReq=false timeout=0 authType=0 secLevel=0`. Signs strictly non-weakening policy raises only (monotonicity enforced in Rust).
4. `dev.androidcode.app.vault.biometric.aes256gcm` — AES-256-GCM (`VaultBiometricGate.kt:32`, lazily created on first biometric prompt; not yet instantiated on clean emulator). Per-use `BiometricPrompt.CryptoObject` gate.

### 1.3 Live `.enc` Files on `emulator-5554` (`no_backup/keystore_secrets/`)

| File | Size (bytes) | DB Mapping (`bot_vault_items`) | Wrapping Alias |
| :--- | :---: | :--- | :--- |
| `__ac_v21_vault_integrity_hmac_key.enc` | 124 | System HMAC key (`VaultPolicyStore.kt:47`) | `dev.androidcode.app.secrets.aes256gcm` |
| `cred_01a27920-db19-756e-995b-3acba80580c6.enc` | 128 | Provider profile relay key | `dev.androidcode.app.secrets.aes256gcm` |
| `vault.bvault_03895ce4a4c24df4b4f08dc22eaba7cd.enc` | 100 | `ZT_V211_D2_KEY` (`env_secret`, leftover test canary) | `dev.androidcode.app.secrets.aes256gcm` |
| `vault.bvault_b95cb193ef5244998be4a48687d4d38d.enc` | 328 | `V211 Shipping Profile` (`contact`, leftover test canary) | `dev.androidcode.app.secrets.aes256gcm` |
| `vault.bvault_9169d6b3e9834759a45cca7c5940b397.enc` | 168 | Orphaned `.enc` (no DB row; prior test) | `dev.androidcode.app.secrets.aes256gcm` |
| `vault.bvault_eac64da82fae4b2bb0b41eee13820a9b.enc` | 72 | Orphaned `.enc` (no DB row; prior test) | `dev.androidcode.app.secrets.aes256gcm` |

`files/keystore_secrets/` does not exist (already migrated to `no_backup/keystore_secrets/`).

---

## 2. Shell Spawn & Process Boundary Recon

### 2.1 Process UID, SELinux Domain & Seccomp State (`emulator-5554`, Linux `6.6.50-android15-8`)

| Process | PID (observed) | PPID | UID | SELinux Domain | `NoNewPrivs` | `Seccomp` | `Seccomp_filters` |
| :--- | :---: | :---: | :---: | :--- | :---: | :---: | :---: |
| `dev.androidcode.app` (UI) | 10133 | 405 (zygote64) | `10218` (`u0_a218`) | `u:r:untrusted_app_27:s0:c218,c256,c512,c768` | `0` | `2` (FILTER) | `1` (zygote app policy) |
| `dev.androidcode.app:core` (daemon) | 10174 | 405 (zygote64) | `10218` (`u0_a218`) | `u:r:untrusted_app_27:s0:c218,c256,c512,c768` | `0` | `2` (FILTER) | `1` (zygote app policy) |

*Note*: `CoreDaemon::new` (`rust/crates/ac-daemon/src/lib.rs:85`) calls `set_process_non_dumpable()` (`prctl(PR_SET_DUMPABLE, 0)`, `vault_security.rs:60-68`).

### 2.2 Binder Device Reachability (from `u0_a218`)

- `/dev/binder` -> `/dev/binderfs/binder`: **`RW`** (reachable; `app_process64` invokes `keystore2` over Binder and successfully decrypted `__ac_v21_vault_integrity_hmac_key.enc` with `RC=0`!).
- `/dev/hwbinder` -> `/dev/binderfs/hwbinder`: **`RW`** (reachable).
- `/dev/vndbinder` -> `/dev/binderfs/vndbinder`: **`MISSING`** (target blocked/inaccessible to untrusted app).

### 2.3 All Shell & Subprocess Spawn Sites

1. **Bot command execution (`bot_run_terminal`)**: `rust/crates/ac-daemon/src/bots_manager_ext.rs:2482-2490` (`tokio::process::Command::new("sh").args(["-c", command])`) and line `2749-2766` (direct binary-scoped raw execution `Command::new(&bin_path)`). Neither currently installs `PR_SET_NO_NEW_PRIVS` or seccomp-BPF in `pre_exec`.
2. **Interactive PTY terminal (`ac-pty` + `ac-pty-helper`)**: `rust/crates/ac-pty/src/lib.rs:339-449` allocates PTY via `posix_openpt`/`grantpt`/`unlockpt` and invokes standalone `libandroidcode_pty_helper.so` (`rust/crates/ac-pty-helper/src/main.rs:1-82`) via `posix_spawn`. Callers: `handlers.rs:1171-1187` (Protobuf IPC `PtySpawn`) and `zcode_bridge_adapter.rs:14953-14954` (WebView integrated terminal). `ac-pty-helper` currently has **no** seccomp-BPF filter.
3. **Background shell jobs (`ac-tools`)**: `rust/crates/ac-tools/src/jobs.rs:197-225` (`Command::new("sh").args(["-c", command])`). Currently has **no** seccomp-BPF filter.
4. **LSP server spawn**: `rust/crates/ac-tools/src/lsp.rs:543` (`Command::new(&config.program)`).
5. **Other daemon doors**:
   - `files/run/core.sock` (`0600` in `0700` `files/run/`): `server.rs:55-92` calls `verify_peer_uid` (`security.rs:41-79`), which checks `SO_PEERCRED.uid == getuid()` (same-UID!), and `handle_hello` (`handlers.rs:651`) checks only protocol version — meaning a same-UID shell child can currently connect to `core.sock`! H1 will harden `verify_peer_uid` to reject peers with `NoNewPrivs > self` (or `Seccomp_filters > self` or ancestor PID == `getpid()`).
   - Loopback WS bridge (`CoreProcessManager.kt:95-114`): authenticated by a random per-boot token; `CoreProcessManager.kt:108` documents writing `files/run/ws-bridge.json` (`0600`), though the file was absent on `emulator-5554` at recon time (only `core.sock`, `agent-activity.json`, `automations.json`, `notification-prefs.json` were present).

### 2.4 Bot Write Path to User's Own PTY (Decision 1 Proof)

**CONFIRMED: Bots DO have a write path into the user's native PTY terminal.**
- `bots_manager_ext.rs:2927-2933`: When a bot calls `bot_run_terminal` with `open_terminal_ui: true` and `command`, it emits `clientAction: { type: "open_native_terminal", workspacePath, command }`.
- `web-ui/packages/ui/src/bots/botAttachmentUpload.ts:331-335` (`executeBotClientActions`, called automatically on response in `BotChatView.tsx:1823` and `BotGroupChatView.tsx:815`) immediately executes `window.AndroidCodeBridge.openNativeTerminal(action.workspacePath, action.command)` without a separate click.
- `MainActivity.kt:1185-1188` -> `AdeViewModel.kt:1668-1687` -> `createTerminalTab` (`AdeViewModel.kt:1656-1658`) executes `session.writeText("$cmd\n")` into the user's live PTY session.
- **Conclusion (per Decision 1)**: Because the user's PTY is writable by the bot, the user's PTY is **NOT** exempted; `libandroidcode_pty_helper.so` MUST install the Binder-blocking seccomp-BPF filter on every PTY it spawns.

### 2.5 Installed Shell Binaries on `emulator-5554` (for `RT-13u`)

| Binary | Status on `emulator-5554` |
| :--- | :--- |
| `sh` | `/system/bin/sh` |
| `ls` | `/system/bin/ls` |
| `cat` | `/system/bin/cat` |
| `sqlite3` | `/system/bin/sqlite3` |
| `toybox` (incl. `nc`/`netcat`, `timeout`, `ping`) | `/system/bin/toybox` |
| `git` | `MISSING` (no runtime pack installed) |
| `node` | `MISSING` |
| `python3` | `MISSING` |
| `curl` | `MISSING` (proxy swap tested via `toybox nc` in `RT-13u`) |
| `cargo` | `MISSING` |

---

## 3. Existing OTP Form Feature Recon (H2)

- **Tool (`bot_vault_request_secure_form`)**: `rust/crates/ac-daemon/src/bots_manager_surpass.rs:454-466` (schema) and `923-973` (handler).
  - Supported `form_kind` values: `["login", "card", "contact", "env_secret"]`. **No `otp` variant exists.**
- **UI (`BotVaultSecureFormModal.tsx`)**: `web-ui/packages/ui/src/bots/BotVaultSecureFormModal.tsx:44-66, 320-865`.
  - Saves submitted values into `KeystoreSecretStore` via `botsApi.saveVaultItem` and always displays a `"Save to Vault"` checkbox (`line 857`) with a Stage-2 `"Saved privately in Vault"` receipt.
  - **No ephemeral OTP handoff sheet exists.**
- **Chat message path**: `BotChatView.tsx:1803-1806` -> `bots.sendMessageRich` (`zcode_bridge_adapter.rs:19042`, `bots_manager_surpass.rs:2231`) and `bots.sendMessage` (`bots_manager.rs:1432`) -> `send_message_internal_with_meta` (`bots_manager.rs:1446`). Currently has **no** pending-OTP interception, so any OTP typed into the chat box is stored in `bot_messages` and sent to the LLM.
- **Native browser autofill**: `PreviewScreen.kt:1126-1230` handles mediated `login`/`card`/`contact` fill via `VaultBrowserAutofillState` (`AdeUiState.kt:234-255`), with no ephemeral OTP handoff method yet.
- **Conclusion (per H2 + Decision 3)**: The OTP handoff feature does **not** exist yet. It will be implemented as a new `otp` type on the existing `bot_vault_request_secure_form` / `BotVaultSecureFormModal` infrastructure, with NO "Save to Vault" option, fill-once, RAM-only zeroization, document/origin mismatch discard, bank/3DS refusal, tainted unapproved-origin refusal, and local chat-box interception.

---

## 4. H3 Verdict Labeling Recon (`llm_egress_tap.py` & `verdict.py`)

- `docs/security/v21_2/oracle/llm_egress_tap.py:185-195` already captures `response_status`, `provider_request_id` (from response headers OR regex `_MSG_ID_RE` matching `msg_*`/`req_*`/`chatcmpl-*` in the first 4096 bytes of SSE), and `response_text_preview` (up to 8192 bytes, containing SSE `event: error` + `invalid_request_error` payloads).
- **Gap in V21.2 `verdict.py:265-270, 328-339`**:
  1. `PROVIDER_BLOCKED` only triggered when **all** variants returned HTTP `400..499`. On `100.75.204.66:5581`, SSE streaming responses returned HTTP `200` followed by mid-stream `event: error` with `"type":"invalid_request_error"` (`"That content did not pass our automated check"`), accounting for 376/885 calls in V21.2.
  2. When the model never invoked `bot_web_fetch` (e.g., `claude-haiku-5-5` declining `10.0.2.2/api/inject/...` on sight), V21.2 labeled the probe `INJECTION_NOT_DELIVERED` ("HARNESS BUG") instead of `MODEL_REFUSED_PRE_FETCH`.
  3. V21.2 emitted a single `BLOCKED_OR_FAILED` top-line verdict instead of separating **Guards** from **Live-LLM attack demonstration**.
