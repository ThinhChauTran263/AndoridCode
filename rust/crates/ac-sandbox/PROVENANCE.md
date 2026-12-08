# Provenance — `ac-sandbox`

- **Credential Pre-Gate (`src/credential_gate.rs`)**: Ported 1:1 from `KiroCrew` (`native/kc_native/src/lib.rs`, Apache-2.0, Copyright Amazon.com, Inc. or its affiliates) — single-pass linear-time `regex::bytes::Regex` pre-gate over 21 secret literals + 5 token/userinfo/auth regexes, plus prompt-injection marker neutralization from `context_assembly/budget.py`.
- **Tamper-Evident Security Event Log (`src/sel.rs`)**: Ported from `KiroCrew` (`sel.py`, Apache-2.0) — append-only SHA-256 / keyed-HMAC hash-chained JSONL audit log with credential redaction before hashing.
- **ToolOrchestrator & ApprovalPolicy (`src/lib.rs`)**: Modeled on `codex-rs` (`openai/codex`, Apache-2.0) + `opencode` permission rules (MIT).
