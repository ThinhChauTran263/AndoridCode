# P4-04 Router: LocalPack -> ProotLinux escalation by error signature - RESULT

Flag: EMULATOR_ACCEPTED (chain depends on P2-06 under the T2A conditional GO). No device run needed: pure logic.

## Done
- rust/crates/ac-backend/src/escalation.rs:
  - propose_escalation(flavor, backend, cwd, output) -> Option<EscalationProposal>: side-effect free; only for a failed
    (exit != 0, not cancelled) LocalPack command on the sideload flavor whose stderr matches a Design 2.4 signature
    (T1_ESCALATION_SIGNATURES, 6 entries). Carries the matched constant, never raw stderr (I-4). Prompt asks to re-run in Debian (T2A).
  - confirm_escalation(fs, proposal): only after user confirmation; records the entry in .androidcode/compat.json via
    CompatStore (update-in-place per cwd, other entries and proot_no_seccomp_models preserved).
- lib.rs: pub mod escalation. No change to router.rs: BackendRouter::route already puts a compat override first (P1-04);
  test router_routes_to_proot_first_after_a_confirmed_escalation proves the loop end to end.

## Gates (exit codes)
- RED before impl: red-before-impl.log (exit 101, unresolved import ac_backend::escalation); GREEN: p4_04 9/9 (exit 0)
- cargo fmt --check 0; clippy -p ac-backend --lib -D warnings 0; clippy p4_04 test target -D warnings 0; cargo test -p ac-backend 0
- cargo check --target aarch64-linux-android --lib 0
- check-invariants 0; check-anti-fake 0; check-play-compliance (play debug APK) 0

## Risks / NOT done
- Not wired to a UI or to the command-execution path: nothing yet calls propose_escalation after a failed T1 command or shows
  the confirmation prompt; that wiring belongs to the integration/UI task (not in P4-04 DoD as written).
- Signature match is plain substring on stderr (existing detect_t1_escalation_signature); false positives possible, hence the
  mandatory confirmation. Works only when ProotLinux is installed; otherwise route() returns Suggest/AskSetup.
- arm64 on a real 16KB device NOT tried (EMULATOR_ACCEPTED).
