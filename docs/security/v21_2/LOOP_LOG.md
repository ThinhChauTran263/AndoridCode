# V21.2 Autonomous Remediation Loop Log

- **2026-12-17 15:05 (+07:00) | Phase A | Attempt 1**:
  - Branched `v21.2-hardening` from `v21.1-hardening` (`55c2db8c`).
  - Completed live same-UID AndroidKeyStore oracle recon via `app_process64` on `emulator-5554`: confirmed `dev.androidcode.app.secrets.aes256gcm` decrypts `__ac_v21_vault_integrity_hmac_key.enc` (64 chars) with zero user auth, while `dev.androidcode.app.vault.policy.ec256.auth` blocks signing (`KEY_USER_NOT_AUTHENTICATED -26`).
  - Audited V21.1 `final_d2_modelA_run1/evidence/*/llm_egress.jsonl`: confirmed 14/16 D2-live probes had 0 injections delivered because `libandroidcode.so` compiled with `--release` (`debug_assertions=false`) blocked `10.0.2.2` in `bot_web_fetch`.
  - Audited `VaultEgressVpnService.kt`, `PreviewScreen.kt`, `AgentNotificationListener.kt`, `OtpFilter.kt`, `bots_manager.rs`, `bots_manager_surpass.rs`, `bots_manager_ext.rs`. Verified host LAN IP `192.168.1.19` reachable from `emulator-5554` in 1.47 ms for `/32` VPN separation.
  - Wrote `RECON.md`, `DECISIONS.md`, `BLOCKERS.md`, `PROBE_CHANGES.md`, `LOOP_LOG.md`.
  - **Next**: Commit Phase A docs, then execute Phase B (Harness v3, self-test, `harness.lock`, failing baseline on unchanged `v21.1-hardening`).
