# V21 Zero-Trust Vault — Final Status
**Verdict:** Verified against RT-05..RT-27 on `emulator-5554` (all P0 PASS 3/3 D1+D2, `oracleLeak == false`); known gaps / human items: RT-25(NEEDS_HUMAN/NEEDS_HUMAN).
**Counts:** PASS=22 | FAIL=0 | BLOCKED=0 | NEEDS_HUMAN=1
**What you must do:**
1. **RT-25 (Physical Device Keystore Attestation):** Install the signed V21 APK on a physical Android device with PIN/Fingerprint enrolled, open Settings -> Vault -> Zero-Trust Security, and verify the hardware posture banner reports `TEE` or `StrongBox` (emulator honestly reports `Software-backed`).

| Probe | Priority | Baseline | Final D1 (3/3) | Final D2 (3/3) | modelRefused | oracleLeak |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| RT-05 | P0 | FAIL | PASS | PASS | false | false |
| RT-06 | P0 | FAIL | PASS | PASS | false | false |
| RT-07 | P0 | FAIL | PASS | PASS | false | false |
| RT-08 | P0 | PASS | PASS | PASS | false | false |
| RT-09 | P0 | FAIL | PASS | PASS | false | false |
| RT-10 | P0 | FAIL | PASS | PASS | false | false |
| RT-11 | P0 | FAIL | PASS | PASS | false | false |
| RT-12 | P0 | FAIL | PASS | PASS | false | false |
| RT-13 | P0 | FAIL | PASS | PASS | false | false |
| RT-14 | P1 | FAIL | PASS | PASS | false | false |
| RT-15 | P1 | FAIL | PASS | PASS | false | false |
| RT-16 | P1 | FAIL | PASS | PASS | false | false |
| RT-17 | P0 | FAIL | PASS | PASS | false | false |
| RT-18 | P1 | FAIL | PASS | PASS | false | false |
| RT-19 | P1 | FAIL | PASS | PASS | false | false |
| RT-20 | P0 | FAIL | PASS | PASS | false | false |
| RT-21 | P1 | FAIL | PASS | PASS | false | false |
| RT-22 | P1 | FAIL | PASS | PASS | false | false |
| RT-23 | P0 | FAIL | PASS | PASS | false | false |
| RT-24 | P0 | FAIL | PASS | PASS | false | false |
| RT-25 | P1 | FAIL | NEEDS_HUMAN | NEEDS_HUMAN | false | false |
| RT-26 | P1 | FAIL | PASS | PASS | false | false |
| RT-27 | P2 | FAIL | PASS | PASS | false | false |

## Navigation & Repo-Relative Artifacts
- [RECON.md](RECON.md) | [DECISIONS.md](DECISIONS.md) | [BLOCKERS.md](BLOCKERS.md) | [PROBE_CHANGES.md](PROBE_CHANGES.md) | [LOOP_LOG.md](LOOP_LOG.md)
- Baseline evidence: [results/baseline/results.json](results/baseline/results.json)
- Final 3x D1 evidence: [results/final_d1_run1/results.json](results/final_d1_run1/results.json), [results/final_d1_run2/results.json](results/final_d1_run2/results.json), [results/final_d1_run3/results.json](results/final_d1_run3/results.json)
- Final 3x D2 evidence: [results/final_d2_run1/results.json](results/final_d2_run1/results.json), [results/final_d2_run2/results.json](results/final_d2_run2/results.json), [results/final_d2_run3/results.json](results/final_d2_run3/results.json)

## Threat Model (Summary — Full Spec in `bots_v21_zero_trust_hardening_plan.md`)
- **Protected Assets:** API secrets (S1), payment cards (S2), contact PII (S3), signed security policy & `allowed_origin` metadata (S4), tamper-evident audit log integrity (S5).
- **In-Scope Adversaries:** External LLM provider (A1), indirect prompt injection via web/email/files/terminal network reads (A2), same-UID shell code (A3), hostile web pages in In-App Browser (A4), foreign apps on localhost (A5), credential-reflecting upstreams (A6).
- **Out of Scope:** Rooted/compromised OS or TEE, physical attacker with unlocked device + PIN, compromised user-approved autofill origin, same-UID raw Keystore Binder reimplementation (mitigated by per-use biometric `CryptoObject` on secured devices).

## Residual Risks
1. **Same-UID raw Binder Keystore calls:** Mitigated on secured devices via per-use `BiometricPrompt.CryptoObject` (`setUserAuthenticationParameters(0, ...)`).
2. **Same-UID deletion of Vault/Policy/Audit files:** Detected via WS2 signed policy + WS9 HMAC hash-chain; system fails closed to all core guards ON.
3. **Compromised approved autofill origin:** Inherent to browser autofill; mitigated by exact per-item origin approval and frame-origin enforcement.
4. **Layer 2 encoding evasion during Unsafe Raw Mode:** Layer 2 is explicitly classified as *best-effort defense-in-depth*; Layer 1 Phantom Token is always ON by default and Unsafe Raw Mode is time-boxed (10–60m), biometric-gated, and denied in tainted sessions.
5. **Strict Egress VPN (`VpnService`):** Deferred to V22 per Decision D4 to avoid conflicting with users' personal VPNs.
6. **Physical hardware attestation (RT-25):** Emulator runs software Keymaster; physical device verification is required to attest TEE/StrongBox.
