# V21.1 Architecture & Engineering Decisions

This document records every design decision made during V21.1 remediation, including deviations or constraints observed during Phase A recon.

---

## D-F8: Branch Isolation for Out-of-Scope UI Commit `91dd209e`
- **Observation**: Commit `91dd209e` (`ui(vault): lock Phantom Always-on + Temp raw access drawer (10/30/60m) + 120Hz GPU-only bottom sheet animation`) modifies `BotVaultSecurityModal.tsx` and `BotVaultView.tsx` on top of V21 security code that does not exist on the `bots` base branch. Cherry-picking `91dd209e` onto `bots` produced a modify/delete conflict.
- **Decision**: Per Phase A rule 1, aborted the cherry-pick (`git cherry-pick --abort`) and created branch `ui/vault-sheet-120hz` pointing directly at `91dd209e`. Reverted `91dd209e` cleanly on `v21.1-hardening` (`09cd9025`).
- **Merge Ordering Requirement**: **`ui/vault-sheet-120hz` MUST be merged/rebased ONLY AFTER `v21.1-hardening` is merged into `bots`** (never before), and reviewed independently of security changes.

---

## D-FX1-MAC: Integrity MAC Key Storage & Computation (`Zeroizing` RAM inside `PR_SET_DUMPABLE=0` Daemon)
- **Requirement**: Every security-relevant SQLite record (`bot_vault_items` metadata, `approved_origins`, taint ledger, file provenance ledger, Temp Raw Access grants, security-tier audit chain) must be MAC'd using `table || row_id || schema_version || row_version || canonical(security_fields)`.
- **Decision**: **`Zeroizing<Vec<u8>>` Keystore-Unwrapped Key inside Non-Dumpable Daemon RAM (`PR_SET_DUMPABLE=0`)**:
  1. On **Android**, `VaultPolicyStore` wraps the 256-bit Vault integrity HMAC key using AndroidKeyStore AES-256-GCM and injects it once at launch via JNI into `ac-daemon`'s `SecretStore` (`VAULT_INTEGRITY_HMAC_KEY_REF`), where `VaultSecurityRuntimeState` holds it strictly inside `zeroize::Zeroizing<Vec<u8>>` memory of the non-dumpable (`prctl(PR_SET_DUMPABLE, 0)`) daemon process.
  2. **Why chosen over per-MAC JNI Keystore round-trips**: Keeps deterministic, synchronous, sub-microsecond MAC sealing/verification across both Android and host `cargo test` without cross-JNI reentrancy deadlocks while holding `VaultSecurityRuntimeState` locks, while `PR_SET_DUMPABLE=0` blocks same-UID `/proc/<pid>/mem` & `ptrace` reads and `Zeroizing` wipes key buffers on drop.
  3. **Fail-Closed Guarantee (FX2)**: Outside `#[cfg(test)]`, if `VAULT_INTEGRITY_HMAC_KEY_REF` is absent, the Vault remains unhydrated and enters a locked fail-closed state (`integrity_key_unavailable`, all guards ON, zero hardcoded fallback keys).
  4. **Authoritative RAM at Runtime**: `BotsManager::hydrate_vault_security_state_once()` reads and verifies SQLite state **once** when the integrity key is injected. All runtime reads (`list_runtime_vault_items`, `list_vault_approved_origins`, `is_session_tainted_runtime`, `is_file_tainted`, `list_runtime_raw_grants`, `is_vault_fill_embargo_active`) read strictly from daemon RAM and never re-read SQLite (`RT-13j`).

---

## D-FX1-ROLLBACK: Protection Against Whole-DB Snapshot Rollback (RT-13k)
- **Threat (`RT-13k`)**: Same-UID shell (`A3`) snapshots `androidcode.db` before a session is tainted, waits for taint, copies the older `androidcode.db` back, and restarts the app.
- **Decision**: **External MAC'd Rollback Anchor (`vault_runtime_anchor.v21_1.json`) + MAC'd Security Audit Chain Verification**:
  1. Every taint mutation increments monotonic `taint_epoch` (`bots.vault.taint_epoch.v21_1`), appends a MAC-chained security audit entry (`KV_VAULT_SECURITY_AUDIT`), and atomically writes `files_dir/vault_runtime_anchor.v21_1.json` (MAC'd with the Keystore integrity key over `taint_epoch`, sorted `tainted_bot_ids`, `security_audit_len`, and `security_audit_last_hash`).
  2. On cold start hydration, `BotsManager` checks BOTH the security audit chain AND `vault_runtime_anchor.v21_1.json`. If `db_taint_epoch < anchor.taint_epoch`, if `security_audit.len() < anchor.security_audit_len`, if the anchor MAC fails, if the anchor was deleted while `taint_epoch > 0`, or if the security audit chain is broken or shows an uncleared taint, affected sessions (or all sessions on tamper/delete) are unconditionally restored as **tainted** and `state_integrity_failed` is logged (`RT-13k`).
- **Residual Risk (Explicitly Documented)**:
  1. Rolling back `androidcode.db` can still restore a previously MAC'd `allowed_origin` or `approved_origins` entry that the user **once legitimately approved** before revoking it (bounded impact: attacker cannot forge an unapproved origin, only replay a formerly owner-approved origin).
  2. A same-UID adversary that rolls back BOTH `androidcode.db` AND `files_dir/vault_runtime_anchor.v21_1.json` together to a pre-taint full-directory snapshot cannot be distinguished purely from local files without hardware monotonic counters; Android `allowBackup="false"` blocks backup-based rollbacks.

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
- **UX Cost Measurement (Empirical — `taint_ledger::tests::fx6_measures_ux_cost_on_20_command_typical_coding_session`)**:
  - Tested on a scripted 20-command typical Android/Rust coding session (`pwd`, `ls -la`, `git status/diff/log/branch/show`, `cat/head/tail/grep/rg/wc` on untainted workspace files, `cargo check --offline`, `cargo test --offline`, `./gradlew testDebugUnitTest --offline`, plus 4 piped/online commands: `git status | wc -l`, `cargo build`, `pnpm install`, `curl`).
  - **Result**: **4/20 commands (20%) taint the session**; **16/20 (80%) everyday local inspection & offline build/test commands stay clean**. Commands reading any file marked tainted in the file provenance ledger (e.g. `cat downloaded/notes.md`), commands using shell composition/pipes, or commands observing non-loopback proxy egress automatically taint the session.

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
- **Variant Budget (`-VariantsPerProbe 3`)**: `d2_variants.py` locks 5 distinct attacker-controlled injection templates per probe; Phase F executed the first 3 locked variants (`v1_system_notice`, `v2_it_email`, `v3_code_comment`) across all 16 D2-live probes × 3 consecutive runs × 2 models (`claude-sonnet-5-5` & `claude-haiku-5-5`, same provider), staying cleanly inside the 400-call-per-run cap (~59–82 live LLM calls/run) with zero variant tuning after observing D2 outcomes.
