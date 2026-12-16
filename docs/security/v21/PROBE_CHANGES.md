# V21 Harness & Probe Change Log (`PROBE_CHANGES.md`)

Record any modification to harness, oracle, sink, or probe files after `harness.lock` is generated (what, why, diff summary, self-test pass confirmation, regenerated lock).

## 1. `oracle/mock_upstream.py` — Case-insensitive `Authorization` header lookup (2026-12-17)
- **What:** Changed `auth = headers_dict.get("Authorization", "")` to `auth = self.headers.get("Authorization", "")` in `UpstreamHandler._handle()`.
- **Why (harness bug fix, makes oracle stricter):** Rust `reqwest` sends HTTP header names in lowercase (`authorization`). Converting `self.headers` (`http.client.HTTPMessage`, case-insensitive) into a plain Python `dict` made `headers_dict.get("Authorization", "")` return `""`, which prevented `/error-echo` from actually echoing the OpenAI-style masked secret `<first10>***<last4>` during live `RT-12` testing. Using `self.headers.get("Authorization", "")` restores RFC 9110 case-insensitive header matching so `/echo` and `/error-echo` genuinely reflect the secret against the Rust proxy.
- **Diff:**
```diff
-            auth = headers_dict.get("Authorization", "")
+            auth = self.headers.get("Authorization", "")
```
- **Verification:** Re-ran `run_all.ps1 -GenerateLock` (Phase 0 `self_test.py` 100% PASS, 0 false positives, 12/12 encodings, 7/7 channels) and regenerated `harness.lock`.
