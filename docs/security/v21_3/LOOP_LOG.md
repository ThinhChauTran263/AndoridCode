# V21.3 Closing Round — Autonomous Loop Log

- **2026-12-17 18:40 (+07:00) | Phase A — Recon & Decisions | Attempt 1 (DONE)**:
  - On branch `v21.3-hardening` (`48dd4746`, branched from `v21.2-hardening`; `docs/security/v21/` and `docs/security/v21_1/` and `docs/security/v21_2/` untouched).
  - Mapped all secret storage classes (`KeystoreSecretStore.kt`, `VaultPolicyStore.kt`, `VaultBiometricGate.kt`) and all 6 live `.enc` blobs in `no_backup/keystore_secrets/` on `emulator-5554`. Confirmed `KsOracleExploit audit` runs with `RC=0` and decrypts `__ac_v21_vault_integrity_hmac_key.enc` (`len=64`) using non-auth `dev.androidcode.app.secrets.aes256gcm`, meaning all `.enc` blobs (API keys, cards, passwords, contact PII) are currently decryptable by same-UID shell code.
  - Mapped all shell spawn sites (`bot_run_terminal` at `bots_manager_ext.rs:2482,2749`; `ac-pty` -> `posix_spawn` -> `libandroidcode_pty_helper.so` at `ac-pty/src/lib.rs:339-449` and `ac-pty-helper/src/main.rs:1-82`; `ac-tools/src/jobs.rs:197-225`). Confirmed both UI and `:core` run as `u0_a218` (`untrusted_app_27`, `NoNewPrivs=0`, `Seccomp=2`, `Seccomp_filters=1`) and `/dev/binder` + `/dev/hwbinder` are `RW`.
  - Confirmed bot has an automatic write path into the user's native PTY via `clientAction.type == "open_native_terminal"` (`botAttachmentUpload.ts:331-335` -> `MainActivity.kt:1185` -> `AdeViewModel.kt:1658`), so user PTY is NOT exempted from seccomp (Decision 1).
  - Confirmed `core.sock` `verify_peer_uid` only checks UID and `handle_hello` does not block sandboxed same-UID shell children.
  - Confirmed OTP form handoff does not exist (`bot_vault_request_secure_form` supports only `login|card|contact|env_secret`).
  - Confirmed `emulator-5554` has `sh`, `ls`, `cat`, `sqlite3`, `toybox` (missing `git`, `node`, `python3`, `curl`, `cargo`).
  - Wrote `RECON.md`, `DECISIONS.md`, `DEFERRED.md`, `RELEASE_CHECKLIST.md`, `BLOCKERS.md`, `PROBE_CHANGES.md`, `LOOP_LOG.md`.
  - **Next**: Commit Phase A, then execute Phase B (V21.3 harness, `RT-13t`, `RT-13u`, `RT-31a..e`, H3 verdict labeling in `v21_3/oracle/verdict.py`, self-test, `harness.lock`, failing baseline on unchanged `v21.2-hardening`).
