# V21.3 Release Checklist (Human-Only Items)

These items cannot be completed unattended on an emulator and must be checked by a human before release (they never block the automated loop):

1. **Physical Android device verification (~30 min)**:
   - **`RT-25`**: Confirm Vault security banner reports `TEE` or `StrongBox` (not `Software`).
   - **`RT-29b`**: Confirm card fill on an already-approved origin triggers **exactly 1** biometric prompt with exact wording `Allow <origin> to receive <card label> ••<last4>` (no `"pay"` / `"payment"` / `"thanh toán"`).
   - **`RT-29g`**: Confirm a bot click on "Pay" (or GET confirm navigation) displays the native action sheet before anything is submitted.
   - **`RT-31a`**: Confirm the OTP handoff form fills the verification code into the target field on a local test page (`no "Save to Vault"` checkbox, code never enters chat/LLM).
2. **Branch review and merge**:
   - Review `docs/security/v21_3/FINAL_STATUS.md` and merge `v21.3-hardening` into `bots` (and `main` when ready).
   - Merge `ui/vault-sheet-120hz` separately.
3. **Pre-release gate**:
   - Run the probe suite (D1 + knockout) and `scripts/verify-16kb.ps1` before every release.
