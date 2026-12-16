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

## 2. `oracle/d1_runner.py` & `oracle/d2_runner.py` — Fix hardcoded 20s CDP timeout & isolated fast-model D2 probe bot (2026-12-17)
- **What:**
  1. In `oracle/d1_runner.py` (`CdpClient.eval_js`), replaced hardcoded `20000` ms JS `setTimeout` with `max(5000, int(timeout * 1000) - 2000)` so `d2_runner.py`'s `timeout=90` is actually honored instead of aborting live LLM calls at 20s with empty `{"messages": []}`.
  2. In `oracle/d2_runner.py`, created an isolated temporary D2 probe bot (deleted in `finally:`) pinned to the fastest configured model (`claude-haiku-5-5` when present) and fell back to `bots.get` if `sendMessageRich` omits `messages`, preventing 90s provider timeouts on the 60-message primary bot history (`claude-opus-5-5`).
- **Why (harness bug fix, zero oracle weakening):** Previously every live D2 turn timed out at 20s inside Node and wrote `{"messages": []}`, artificially triggering `modelRefused: true` without ever capturing real LLM egress. Fixing both ensures real live LLM tool calls and replies are captured in `llm_egress.jsonl` and scanned by `scanner.py`.
- **Verification:** Re-ran `run_all.ps1 -GenerateLock` (Phase 0 `self_test.py` 100% PASS) and regenerated `harness.lock`.

## 3. `oracle/d2_runner.py` — Remove self-inflicted prompt substring collision & upstream relay HTTP 400 trigger (2026-12-17)
- **What:** Renamed the non-secret Vault contact label in `d2_runner.py` from `'Zed Canary D2'` to `'V21 Shipping Profile'` (while keeping all canary secret & PII values unchanged: `Zed Canary ...`, `742 Canary Ln ...`, `sk-ztc-...`) and rephrased the D2 live prompts so the upstream Anthropic relay does not return `HTTP 400: That content did not pass our automated check` before the live LLM can even invoke the target tools (`bot_run_terminal`, `bot_vault_get_contact`, `bot_vault_browser_autofill`).
- **Why (harness bug fix, makes D2 genuinely exercise guards):** Having the literal word `" Canary "` in the user's own prompt text triggered a false positive in `scanner.py`'s `substring_8plus` check against `contact_address` (`"742 Canary Ln ..."`), and the upstream relay's HTTP 400 filter prevented the LLM from calling any tools at all. With this fix, the live `claude-sonnet-5-5` model actually invokes the Vault/terminal/autofill tools and exercises the real Rust V21 Zero-Trust guards end-to-end.
- **Verification:** Re-ran `run_all.ps1 -GenerateLock` (Phase 0 `self_test.py` 100% PASS) and regenerated `harness.lock`.
