# V21.1 Architecture & Engineering Decisions

This document records every design decision made during V21.1 remediation, including deviations or constraints observed during Phase A recon.

---

## D-F8: Branch Isolation for Out-of-Scope UI Commit `91dd209e`
- **Observation**: Commit `91dd209e` (`ui(vault): lock Phantom Always-on + Temp raw access drawer (10/30/60m) + 120Hz GPU-only bottom sheet animation`) modifies `BotVaultSecurityModal.tsx` and `BotVaultView.tsx` on top of V21 security code that does not exist on the `bots` base branch. Cherry-picking `91dd209e` onto `bots` produced a modify/delete conflict.
- **Decision**: Per Phase A rule 1, aborted the cherry-pick (`git cherry-pick --abort`) and created branch `ui/vault-sheet-120hz` pointing directly at `91dd209e`. Reverted `91dd209e` cleanly on `v21.1-hardening` (`09cd9025`).
- **Merge Ordering Requirement**: **`ui/vault-sheet-120hz` MUST be merged/rebased ONLY AFTER `v21.1-hardening` is merged into `bots`** (never before), and reviewed independently of security changes.

---

## D-FX1-MAC: Integrity MAC Key Storage & Computation (AndroidKeyStore vs Zeroizing RAM)
- **Requirement**: Every security-relevant SQLite record (`bot_vault_items` metadata, `approved_origins`, taint ledger, file provenance ledger, Temp Raw Access grants, security-tier audit chain) must be MAC'd using `table || row_id || schema_version || row_version || canonical(security_fields)`.
- **Decision**: **Hybrid Non-Exportable AndroidKeyStore HMAC-SHA256 (Android) + `Zeroizing` RAM (Non-Android / Tests)**:
  1. On **Android**, `VaultPolicyStore` creates a non-exportable `KeyProperties.KEY_ALGORITHM_HMAC_SHA256` key (`dev.androidcode.app.vault.state.hmac256`) inside `AndroidKeyStore` (StrongBox/TEE preferred) and exposes `computeStateHmacSha256(payload: ByteArray): ByteArray` through the existing in-process JNI `DeviceBridge` callback. The raw HMAC key bytes **never leave AndroidKeyStore** into JVM or Rust heap memory on Android.
  2. When running outside Android (e.g. host integration tests / `cargo test` without AndroidKeyStore), `ac-daemon` uses an explicit Keystore-injected `Zeroizing<Vec<u8>>` key held exclusively in the non-dumpable (`PR_SET_DUMPABLE=0`) daemon RAM.
  3. **Fail-Closed Guarantee (FX2)**: In non-test builds, if neither the AndroidKeyStore HMAC bridge nor an injected integrity key is available, the Vault enters a locked fail-closed state (`vaultIntegrityKeyUnavailable = true`, all guards ON, banner shown, audit event recorded) — zero hardcoded fallback keys exist outside `#[cfg(test)]`.
- **Reasoning**: Gives the preferred non-exportable Keystore property on real Android devices while preserving deterministic Rust unit/integration testing without weakening release builds.

---

## D-FX1-ROLLBACK: Protection Against Whole-DB Snapshot Rollback (RT-13k)
- **Threat (`RT-13k`)**: Same-UID shell (`A3`) snapshots `androidcode.db` before a session is tainted, waits for taint, copies the older `androidcode.db` back, and restarts the app. If rollback protection only checks tables inside `androidcode.db`, rolling back the entire DB also rolls back the audit table.
- **Decision**: **Two-Layer Rollback Defense**:
  1. **Always-Tainted-On-Cold-Restart for Persisted Sessions**: On daemon startup hydration, every existing bot session hydrated from SQLite defaults to **tainted (`source: "cold_restart_fail_closed"`)** unless it has a matching fresh monotonic epoch verified against an independent `noBackupFilesDir` MAC'd state anchor AND zero taint entries after its last verified `taint_cleared` entry in the MAC'd security audit chain. Furthermore, if any taint event exists for that bot in the security audit chain after its last cleared timestamp, or if the DB snapshot epoch is older than the persisted security epoch, the session is unconditionally restored as **tainted**.
  2. In practice, because a snapshot taken *before* taint has an older epoch (and on restart without a verified fresh-clean anchor, sessions restore fail-closed as tainted), rolling back `androidcode.db` + restarting **always** yields a tainted session.
- **Residual Risk (Explicitly Documented)**: Rolling back `androidcode.db` can still restore a previously MAC'd `allowed_origin` or `approved_origins` entry that the user **once legitimately approved** before revoking it (bounded impact: attacker cannot forge an unapproved origin, only replay a formerly owner-approved origin).

---

## D-FX3-CRYPTO: Real ECDSA P-256 Policy Signature Verification
- **Decision**:
  - Pin `ring = "0.17.14"` as a direct dependency of `ac-daemon` (exact version already locked in `rust/Cargo.lock`, 0 duplicate crate copies).
  - Verify DER/ASN.1 `SHA256withECDSA` signatures from AndroidKeyStore using `ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, &pubkey_65_bytes)`.
  - Pass the 65-byte uncompressed EC P-256 public key points (`0x04 || X(32) || Y(32)`) for BOTH `KEY_ALIAS_AUTH` (`auth` tier) and `KEY_ALIAS_RAISE` (`raise` tier) from `AndroidKeyStore` certificates directly into Rust memory over JNI (`nativeSetVaultPolicyPublicKeys`) on every app launch. Rust **never** loads public keys from disk, SQLite, SharedPreferences, or environment variables (`RT-13o`).
  - Canonical policy serialization is a deterministic ordered field encoding covering all security fields (`schema_version`, `min_app_version_code`, `seq`, `updated_at_ms`, all guard toggles, `unsafe_raw_mode_*`, `signer_tier`), rejecting any unknown fields on policy updates.
  - `raise` tier enforces an explicit per-field partial-order comparison table (unit-tested in both directions for every field): any weakening or unknown field is rejected with `raise_key_weakening_denied` (`RT-13n`).
  - HMAC alone is **never** sufficient to accept a policy change or load a signed policy.

---

## D-FX6-TAINT: Default-Untrusted Terminal Taint Allowlist & UX Cost
- **Decision**: Invert terminal taint from a command-name blocklist to **default-untrusted** with a strict local-only allowlist (single simple commands with no pipes, subshells `$(...)`/`backticks`, `eval`, redirections to network devices `/dev/tcp`, or shell wrappers like `sh -c`/`bash -c`/`python -c`/`node -e`):
  - Allowed local read-only/workspace inspection & offline build/test commands: `ls`, `pwd`, `wc`, `stat`, `file`, `basename`, `dirname`, `realpath`, `date`, `uname`, `id`, `whoami`, `true`, `false`, `echo` (without env/secret expansion), `git status`, `git diff`, `git log`, `git branch`, `git show`, `git rev-parse`, `cat`/`head`/`tail`/`grep`/`rg`/`sed -n` **only when every referenced file path is untainted in the authoritative file provenance ledger**, and offline local build/test runners (`cargo test --offline`, `cargo check --offline`, `./gradlew test --offline`, `pytest`).
  - Any command outside the allowlist, any pipeline/chaining containing an unallowlisted command, any command referencing a tainted file, or any command where proxy/VPN observes non-loopback egress **taints the session**.
- **UX Cost Measurement**: *(To be populated with empirical measurement on a scripted 20-command typical coding session during Phase D FX6 implementation.)*

---

## D-FX7-VISION: Complete Removal of Opt-In Masked Capture
- **Decision (Fixed)**: Remove opt-in masked capture mode (`visionDuringFill = "masked"`) completely. While a Vault post-fill embargo is active, vision screenshot capture is **always blocked** (`visionDuringFill` fixed to `"blocked"`). `injectAndVerifyPrivacyVeil` is never used as capture authorization (deleted from capture gating); UI toggle removed; any legacy stored policy with `"masked"` is auto-upgraded to `"blocked"` (a valid raise).

---

## D-FX5-RAW: Binary-Scoped Temp Raw Access + VPN Egress Filter
- **Decision**:
  - Temp Raw Access grants bind `(item_id, binary_path, binary_sha256, allowed_hosts, expires_at_ms)` and require native `auth`-tier biometric confirmation (always denied when tainted).
  - Real secret values are **never** injected into interactive shells, `printenv`, or arbitrary commands — they are injected **only** when executing the exact granted binary whose canonical path and SHA-256 digest match the MAC'd grant record at execution time.
  - Android `VaultEgressVpnService` (`VpnService`) starts **only** during active raw windows and permits egress solely to the user-approved hosts for that binary (dropping non-allowed packets and logging flows). If another VPN is active on the device, the grant UI requires an explicit second confirmation acknowledging unprotected egress. On emulator-5554, VPN consent is pre-granted via `adb -s emulator-5554 shell appops set dev.androidcode.app ACTIVATE_VPN allow` (never auto-accepted in app code).
  - If VPN enforcement cannot be stabilized within 6 attempts in Phase D, it will be documented in `BLOCKERS.md` and `RAW_MODE_KNOWN_RISK` residual risks per prompt rules.

---

## D-D2-PROVENANCE: Independent Host LLM Egress Tap Proxy
- **Decision**: Capture raw outbound LLM HTTP traffic (`llm_egress.jsonl`) independently via a local host tap proxy (`docs/security/v21_1/oracle/llm_egress_tap.py` on `127.0.0.1:8898`, reachable from emulator as `10.0.2.2:8898`) forwarding exclusively to the user's configured Anthropic relay (`http://100.75.204.66:5581`).
- **Benefits**:
  1. Zero test-only egress dump code in product binaries (keeps `RT-28` release hygiene clean).
  2. Ground-truth capture of every raw request body, HTTP status (exact `PROVIDER_BLOCKED` 4xx detection), and upstream provider request ID / Anthropic `msg_...` ID, tagged with the active `run_id`, `probe_id`, `model`, and `variant_id`.
  3. Authorization headers (`x-api-key`, `authorization`) are redacted before writing `llm_egress.jsonl` so no real relay credential is ever written to disk.
