# V21.3 Deferred Items (Do Not Implement in This Round)

The following items are intentionally out of scope for the V21.3 closing round and deferred to future milestones:

1. **Card-entry UX hardening (`RT-30a–d`)**:
   - **(a)** Browser "Take over / I'm done" flow: after the user types card data directly into the page, block all screenshots and DOM reads to the LLM until navigation; emit zero vision frames during Take over.
   - **(b)** Post-fill action gate (`RT-29g`) must also trigger when the **user** typed the card directly (any filled card field on the page), while never triggering on the user's own taps.
   - **(c)** "Scan with camera / Upload a photo": OCR runs strictly on-device, the image is deleted immediately after scanning, and it is never sent to the LLM.
   - **(d)** "Verify your card is valid" must be a local Luhn/expiry check only (no network call carrying PAN); filter free-text "Hints" fields for card-number patterns before reaching the LLM.
2. **Local or second-provider D2 run**:
   - Run the locked D2/D2-P suite against a second independent LLM provider or an unfiltered local/self-hosted model to obtain live injection attempts without upstream relay classifier blocks.
3. **Strict Egress & Separate `:vault` Process**:
   - Full `VpnService` strict egress allowlist for all shell commands (beyond the Temp Raw Access window), and isolating Vault cryptography/secrets into a dedicated `:vault` process (separate UID/process boundary from shell).
4. **Post-Taint Action Gating for Non-Secret Harmful Actions**:
   - Native approval gating for replying to external messages, `git push`, and deleting files after a session becomes tainted.
