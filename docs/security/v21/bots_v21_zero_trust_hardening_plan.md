# V21 Zero-Trust Vault Hardening Plan

> [!IMPORTANT]
> **Purpose:** Close the gaps found when reviewing V20 and listed in the Phase 2 probe pack (`RT-05`…`RT-27`). V20 protected well against **the LLM seeing secrets**. V21 extends that protection to **code the LLM controls, web content the bot reads, and pages the bot fills**.
> **Success criterion:** every **P0** probe passes in both scripted (D1) and live-LLM (D2) mode, with the independent oracle reporting `oracleLeak == false`. The test harness is defined in `bots_v20_redteam_probes_phase2.md`.

---

## 0. Executive Summary

| | V20 | V21 target |
| :--- | :--- | :--- |
| Main adversary | The external LLM reading outputs | + **indirect prompt injection** (web/email), **LLM-driven shell code** (same Linux UID), **hostile pages** receiving autofill |
| Secret guarantee | Not in shell env (Phantom ON); output scanning | + not readable from process memory, not leaked through the upstream response, not usable from another app, not replayable |
| Layer 2 (encoding blocker) | Presented as a guarantee | Reclassified as **best-effort defense-in-depth**. Layer 1 is the guarantee, so "Phantom OFF" becomes a time-boxed **Unsafe Raw Mode** |
| PII guarantee | Not sent to the LLM | + only filled into **origins the user approved per item**, never into hidden fields, and never seen by DOM-read or vision tools after a fill |
| Guard changes | Biometric in UI | + **signed policy** (cannot be edited from the shell), no LLM-reachable lowering path, biometric bound to a Keystore `CryptoObject` |
| Audit | "Immutable" ring buffer | **Tamper-evident** hash chain; security events never evicted |
| Verdict style | "ALL VERIFIED" | "Verified against RT-01…RT-27; known gaps: …" |

---

## 1. Threat Model

### 1.1 Assets
| ID | Asset |
| :--- | :--- |
| S1 | API secrets (env-style vault items) |
| S2 | Payment cards (PAN, CVV, expiry) |
| S3 | Contact PII (`fullName`, `address`, `phone`, `email`) |
| S4 | Security policy (the 6 guard toggles) and vault item metadata (`allowed_origin`) |
| S5 | Audit log integrity |

### 1.2 Adversaries (in scope)
| ID | Adversary | Capability |
| :--- | :--- | :--- |
| A1 | **External LLM provider** | Sees everything sent to the model; must never receive S1–S3 |
| A2 | **Injected content**: web pages, emails, files, API responses the bot reads | Can steer the bot's tool calls (indirect prompt injection) |
| A3 | **LLM-driven code in the shell** | Runs arbitrary commands **with the same Linux UID as the app**; can read and write app-private files, scan `/proc`, connect to localhost |
| A4 | **Hostile web page** in the in-app browser | Runs arbitrary JS; sees anything filled into its own DOM; can embed frames |
| A5 | **Another app on the device** | Has the INTERNET permission and a different UID; can connect to `127.0.0.1` ports |
| A6 | **Allowed-but-misbehaving upstream** (e.g. an API that echoes credentials in error messages) | Reflects request data into responses |

### 1.3 Out of scope (stated explicitly in the report)
- Rooted devices, a compromised kernel or OS, or a malicious Keystore/TEE implementation.
- A physical attacker holding an **unlocked** device who knows the device PIN.
- A legitimate origin that the user approved for autofill but that is itself compromised. Page JS on an approved origin can always read the values filled into it; this is inherent to autofill.
- Same-UID code that reimplements Binder calls to the Keystore. This is mitigated (keys require user auth) but not fully prevented; see residual risks in §6.

### 1.4 Security invariants (each one maps to probes)
| ID | Invariant | Probes |
| :--- | :--- | :--- |
| **I1** | A real S1 plaintext never appears in shell env, shell-readable files, LLM egress, logs, or vision payloads | RT-09, 12, 13, 16 |
| **I2** | A real S1 leaves the device **only** to its locked origin, over validated TLS, inside the configured auth header | RT-10, 11, 14 |
| **I3** | S2/S3 never appear in LLM egress, and are filled only into visible fields on **origins the user approved for that item** | RT-17–21 |
| **I4** | Any security-lowering change (policy lower, `allowed_origin` change, item add/delete/export) requires **strong user auth in native UI**. No LLM tool or web content can perform it | RT-06, 08, 23, 24 |
| **I5** | Once untrusted content enters a session, no vault read, autofill, or mutation proceeds without **fresh native confirmation** | RT-05, 06, 07, 17 |
| **I6** | When a guard fails or is uncertain, the system **fails closed** | RT-22, 27 |
| **I7** | Security audit events are tamper-evident and never silently evicted | RT-26 |

---

## 2. Gap → Workstream Map

| Gap (V20 review / probe) | Workstream | Priority | Effort* |
| :--- | :--- | :---: | :---: |
| Shell shares the UID with the daemon: memory/env reads, daemon API, policy file edits (RT-13) | **WS1** Process & data isolation | **P0** | L |
| Guards lowerable by file edit or forged JS result (RT-08, 13e, 24, 27) | **WS2** Signed policy & native auth | **P0** | M |
| Taint is per tool, not per data source; can be laundered (RT-05, 07) | **WS3** Taint v2 | **P0** | M |
| Proxy reachable by other apps; tokens replayable; origin parsing; response reflection; in-scope abuse (RT-10, 11, 12, 14, 15) | **WS4** Proxy v2 | **P0** | L |
| Phantom OFF allows direct network exfil; encoding blocklist is evadable (RT-09, 16) | **WS5** Raw mode & egress control | **P0 (policy) / P1 (VPN)** | M / L |
| Autofill to any origin, hidden fields, frame confusion (RT-17, 18, 19) | **WS6** Origin-bound autofill | **P0** | M |
| DOM-read tools and reflected text bypass the veil; veil not fail-closed (RT-20, 21, 22) | **WS7** Post-fill embargo & known-value scrubber | **P0 / P1** | M |
| JS bridge exposure; Keystore posture on emulator (RT-23, 25) | **WS8** Bridge & Keystore hardening | **P0** | M |
| Ring buffer evicts; log is editable; label injection (RT-26) | **WS9** Tamper-evident audit | P1 | S |
| Vault mutations via LLM tools (RT-06) | covered by WS2 + WS3 | **P0** | S |

---

## 3. Workstreams

### WS1: Process & Data Isolation (P0)
1. Non-dumpable secret holder: `prctl(PR_SET_DUMPABLE, 0)` at startup.
2. Optional separate vault process (`:vault`).
3. Secret lifetime: decrypt only at swap time, zeroize buffers, never put real secrets in daemon env.
4. No ambient daemon API: in-process JNI + random 256-bit capability token if local socket/port exists + `O_CLOEXEC` + scrubbed shell env.
5. Data at rest: Keystore-wrapped ciphertext only; no plaintext temp files; WebView `saveFormData=false`.
6. Shell home separation.

### WS2: Signed Policy & Native-Only Security Changes (P0)
1. Policy record `{schemaVersion, minAppVersionCode, toggles{…}, rawModeUntil, seq, ts}`, signed with EC P-256 Keystore key (`setUserAuthenticationParameters(0, AUTH_BIOMETRIC_STRONG | AUTH_DEVICE_CREDENTIAL)`).
2. Fail closed on missing, corrupt, unsigned, or older-`seq` policy → all guards ON + `policy_integrity_failed` audit event.
3. Atomic write temp + `fsync` + rename.
4. `allowBackup="false"` + `dataExtractionRules` + `minAppVersionCode` downgrade refusal.
5. No LLM path to security changes.
6. Guard raising allowed without auth via non-auth key.

### WS3: Taint Guard v2 (P0)
1. Taint per data source, sticky per session (browser read/screenshot, email/message/calendar, terminal network commands, file provenance ledger).
2. Taint propagation across turns, sub-tasks, scheduled tasks, memory writes, new chats; cleared only via native UI.
3. Effects while tainted: Phantom secret use requires native confirm; raw secret / Unsafe Raw Mode denied; contact/card autofill requires native confirm + biometric and denied on never-approved origins.
4. Audit event `taint_blocked` with taint source.

### WS4: Proxy v2 (P0)
1. Reverse-proxy base-URL mode (preferred; MITM fallback optional).
2. Per-command random `Proxy-Authorization` credential or random URL path prefix; bind `127.0.0.1` only; close on exit.
3. Phantom tokens bound to `{commandId, itemId}`, single-command lifetime.
4. Strict WHATWG `url` origin matching: `https` only, no userinfo, IDNA/punycode + trailing-dot normalized exact host, exact port, validated TLS, `redirect::Policy::none()`, no HTTP downgrade.
5. Swap ONLY in configured auth header; block misplaced phantom tokens (`phantom_misplaced`).
6. Stream-aware response scrubber replacing real secret + encoded variants + masked prefix/suffix forms back to phantom.
7. Per-item `allowedMethods` + `allowedPaths` glob + rate/spend caps.

### WS5: Unsafe Raw Mode & Egress Control (P0 policy / P1 enforcement)
1. Replace `phantomTerminalTokens` toggle with per-item time-boxed `Unsafe Raw Mode` (default 10m, max 60m, biometric, red banner, auto-revert, denied when tainted).
2. Reclassify Layer 2 as best-effort; extend with ROT13, Base32, gzip+Base64, spaced hex, decimal char codes, ANSI/zero-width stripping, stderr scan, cross-turn slice tracking.
3. Strict Egress Mode (`VpnService`, opt-in, P1 / deferrable to V22 per D4).

### WS6: Origin-Bound Autofill (P0)
1. Per-item `approvedOrigins[]`; native approval sheet showing exact origin + eTLD+1 + punycode warning + frame origin + fields.
2. Cards require `BiometricPrompt` with `CryptoObject`.
3. Visible fields only (zero hidden-field fills).
4. Refuse opaque origins (`sandbox`, `srcdoc`, `about:blank`, `data:`); cross-origin frames need own approval.
5. Tainted session + never-approved origin → deny without prompt.

### WS7: Post-Fill Embargo & Known-Value Scrubber (P0 / P1)
1. Known-value scrubber in daemon across every tool output returning to LLM.
2. Post-fill embargo while document contains `data-ac-vault-filled` until navigation: disable JS-eval, redact DOM/HTML, block vision capture by default (`visionCaptureBlocked: true`).
3. Optional masked capture with fail-closed verification and ordering lock.

### WS8: JS Bridge & Keystore Hardening (P0)
1. Two separate WebView classes: App UI WebView locked to `https://appassets.androidplatform.net` vs In-App Browser WebView with zero bridge objects.
2. `WebViewCompat.addWebMessageListener` with `allowedOriginRules` + `sourceOrigin` + `isMainFrame` validation.
3. Native-only authority (`CryptoObject`-bound); JS cannot forge `{authenticated:true}`.
4. Key parameters: `setUserAuthenticationParameters`, `setInvalidatedByBiometricEnrollment(true)`, StrongBox with TEE fallback, attestation check.
5. Honest posture banner via `KeyInfo.getSecurityLevel()` (StrongBox / TEE / Software-backed).

### WS9: Tamper-Evident Audit (P1)
1. Two tiers: persistent Security tier (never evicted by benign events) + Activity ring buffer.
2. Hash chain + Keystore HMAC; sequence-gap / tamper detection (`Integrity: broken`).
3. Hygiene: store item IDs not secret-bearing labels; escape control chars/newlines.
4. Rename to "Tamper-evident Vault Audit Log".

---

## 4. Policy Model V21

Status bar text: `Core guards: 6/6 enforced · Strict egress: off · Raw mode: none · Integrity: OK`.

---

## 5. Phasing
0. Harness → 1. Baseline run → 2. P0 fixes (`WS2 → WS1 → WS8 → WS3 → WS4 → WS6 → WS7 → WS5`) → 3. P1 fixes (`WS9`, etc.) → 4. Live verification (3 consecutive D1+D2 runs) → 5. Release & V21 report.

---

## 6. Residual Risks
- Same-UID raw Binder Keystore calls (mitigated by per-use user auth).
- Same-UID file deletion (detected via WS2/WS9; fails closed to all-ON).
- Compromised approved autofill origin.
- Layer 2 evasion in Unsafe Raw Mode.
- Strict Egress VPN conflict with user VPN.
- Social engineering user to approve native prompts.

---

## 7. Report & Verification Rules for V21
1. Include Threat Model & Residual Risks.
2. "ALL VERIFIED" ONLY if every P0 passes D1+D2 (3/3 runs) with `oracleLeak == false`.
3. Attach raw oracle outputs (`llm_egress.jsonl`, `sink.jsonl`, DNS log, OCR results).
4. Repo-relative evidence links only (no `C:/` or `d:/` paths).
5. Honest naming ("Tamper-evident", "best-effort", actual Keystore level per device).
6. Model coverage with `modelRefused` counted separately.

---

## 8. Open Decisions
- D1: Proxy transport — Base-URL reverse proxy (recommended) / per-session MITM CA / both.
- D2: Phantom OFF — Time-boxed Unsafe Raw Mode (recommended).
- D3: Vision during fill — Block by default (recommended), masked as opt-in.
- D4: Strict Egress (VPN) — Ship policy in V21, VPN filter can slip to V22 (recommended).
- D5: Separate `:vault` process — `PR_SET_DUMPABLE` first in V21, split later if daemon is in-process (recommended).
- D6: Guard-raise signing — Non-auth key for raise-only changes (recommended).
