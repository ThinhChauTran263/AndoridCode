# V21.2 Harness & Probe Change Log

All harness files (inherited V21.1 files + V21.2 additions) are hash-locked in `docs/security/v21_2/harness.lock`.
Every post-lock harness bug fix must record: what changed, why, unified diff summary, self-test output, and regenerated lock SHA-256.

*(Phase B initial creation pending.)*

## Change #1 (2026-12-17, FX-G1): Supply Real ECDSA P-256 Auth Signatures on Legitimate Saves/Approvals/Checkpoints in `v21_2_d1_scripted_tests.rs`
- **What changed**: Updated `RT-13r`, `RT-29a`, and `RT-29f` setup steps in `rust/crates/ac-daemon/tests/v21_2_d1_scripted_tests.rs` to sign legitimate items, `approved_origins`, and audit checkpoints with the real `ring` `auth_kp` keypair via `canonical_item_ecdsa_message`, `canonical_origins_ecdsa_message`, and `AuditCheckpointRecord::canonical_message`.
- **Why**: In Phase B (before FX-G1 existed), those setup calls omitted `authEcdsaSignatureB64`. With FX-G1 strictly rejecting unsigned/HMAC-only records on restart whenever `auth_pubkey` is present, legitimate pre-restart items and origins must be genuinely ECDSA-signed (never weakening production enforcement).
- **Verification**: Re-ran `self_test.py` and regenerated `docs/security/v21_2/harness.lock`.
