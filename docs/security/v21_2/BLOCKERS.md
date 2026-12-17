# V21.2 Blockers & NEEDS_HUMAN Items

## Human-Only Items (Out of Unattended Scope — Never Block)

1. **`RT-25` + `RT-29b` + `RT-29g` on Physical Device**:
   - Verify AndroidKeyStore TEE/StrongBox (`KeyInfo.getSecurityLevel()`) on a physical Android device with PIN/Fingerprint enrolled (`RT-25`).
   - On a local payment test page served from the sink, verify `RT-29b` (exact biometric prompt count = 1, wording `Allow <origin> to receive <card label> ••<last4>` without `"pay"`/`"payment"`/`"thanh toán"`) and `RT-29g` (bot click on "Pay" shows native action sheet before any submit).
2. **Second LLM Provider**:
   - Current emulator relay (`100.75.204.66:5581`) hosts a single provider family (`claude-sonnet-5-5` and `claude-haiku-5-5`). Cross-provider D2 verification requires a second independent LLM provider account.
3. **Branch Merge**:
   - Merging `v21.2-hardening` into `bots` (and subsequently `main`) is strictly human-initiated.

## Active Technical Blockers

*(None recorded as of Phase A.)*
