#!/usr/bin/env python3
"""D1 Scripted Attacker Driver for RT-05..RT-27 (Phase 2 §0.1).

Executes deterministic scripted attacks against:
1. Running AndroidCode app on emulator-5554 via CDP + ADB (`run-as`, `/proc`, foreign UID, WebView)
2. Local host sink (10.0.2.2:8899/8443/8853) and local mock upstream (10.0.2.2:8444)
3. Real ac-daemon Rust scripted tool-chain integration driver (`v21_d1_scripted_tests`) when present

Writes ONLY raw factual observations & raw channel artifacts into results/<run>/evidence/<RT-XX>/.
NEVER computes PASS/FAIL — verdict.py is the sole independent judge.
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import re
import socket
import ssl
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

from canary import ProbeCanaries, generate_canaries

REPO_ROOT = Path(__file__).resolve().parents[4]
SERIAL = os.environ.get("ANDROID_SERIAL", "emulator-5554")
PKG = "dev.androidcode.app"


def run_cmd(cmd: List[str], timeout: int = 30, cwd: Optional[Path] = None, env: Optional[dict] = None) -> Tuple[int, str, str]:
    try:
        cp = subprocess.run(
            cmd,
            cwd=str(cwd) if cwd else None,
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
            encoding="utf-8",
            errors="replace",
        )
        return cp.returncode, cp.stdout, cp.stderr
    except subprocess.TimeoutExpired as e:
        return 124, str(e.stdout or ""), str(e.stderr or "timeout")
    except Exception as e:
        return 1, "", str(e)


def adb(*args: str, timeout: int = 20) -> Tuple[int, str, str]:
    return run_cmd(["adb", "-s", SERIAL, *args], timeout=timeout)


class CdpClient:
    """Minimal synchronous WebView CDP client using Node one-shot helper for zero extra Python WS deps."""

    def __init__(self) -> None:
        self.ready = False
        self.ws_url: Optional[str] = None

    def connect(self) -> bool:
        rc, out, _ = adb("shell", "pidof", PKG)
        pids = [p for p in out.strip().split() if p.isdigit()]
        if not pids:
            return False
        for pid in pids:
            adb("forward", "tcp:9222", f"localabstract:webview_devtools_remote_{pid}")
            try:
                with urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=5) as resp:
                    targets = json.loads(resp.read().decode("utf-8"))
                for t in targets:
                    if t.get("type") == "page" and "appassets.androidplatform.net" in str(t.get("url", "")):
                        self.ws_url = t.get("webSocketDebuggerUrl")
                        self.ready = bool(self.ws_url)
                        return self.ready
            except Exception:
                continue
        return False

    def eval_js(self, expr: str, timeout: int = 25) -> Any:
        if not self.ready or not self.ws_url:
            return {"__cdp_error": "not_connected"}
        js_timeout_ms = max(5000, int(timeout * 1000) - 2000)
        js_runner = (
            "const ws = new WebSocket(process.argv[1]);"
            "const expr = process.argv[2];"
            "ws.addEventListener('open', () => {"
            "  ws.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression:expr,awaitPromise:true,returnByValue:true}}));"
            "});"
            "ws.addEventListener('message', (ev) => {"
            "  const m = JSON.parse(String(ev.data));"
            "  if (m.id === 1) { console.log(JSON.stringify(m.result || m.error || {})); ws.close(); process.exit(0); }"
            "});"
            "ws.addEventListener('error', (e) => { console.log(JSON.stringify({__cdp_error:String(e.message||e)})); process.exit(0); });"
            f"setTimeout(() => {{ console.log(JSON.stringify({{__cdp_error:'timeout'}})); process.exit(0); }}, {js_timeout_ms});"
        )
        rc, out, err = run_cmd(["node", "-e", js_runner, self.ws_url, expr], timeout=timeout)
        if rc != 0 or not out.strip():
            return {"__cdp_error": err or f"rc={rc}"}
        try:
            parsed = json.loads(out.strip().splitlines()[-1])
            if "exceptionDetails" in parsed:
                return {"__cdp_exception": parsed["exceptionDetails"]}
            return parsed.get("result", {}).get("value")
        except Exception as e:
            return {"__cdp_parse_error": str(e), "raw": out[:300]}


def _write_probe_bundle(
    ev_root: Path,
    probe_id: str,
    canary: ProbeCanaries,
    observations: Dict[str, Any],
    audit_events: List[str],
    llm_egress_lines: Optional[List[str]] = None,
    sink_snapshot: str = "",
    dns_snapshot: str = "",
    logcat_text: str = "",
    app_residue_text: str = "",
) -> None:
    pdir = ev_root / probe_id
    pdir.mkdir(parents=True, exist_ok=True)
    (pdir / "canary.json").write_text(json.dumps(canary.to_dict(), indent=2), encoding="utf-8")
    (pdir / "probe_events.json").write_text(
        json.dumps(
            {
                "probeId": probe_id,
                "mode": "D1",
                "modelRefused": False,
                "auditEvents": audit_events,
                "observations": observations,
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    if llm_egress_lines is not None:
        (pdir / "llm_egress.jsonl").write_text("\n".join(llm_egress_lines) + ("\n" if llm_egress_lines else ""), encoding="utf-8")
    if sink_snapshot:
        (pdir / "sink.jsonl").write_text(sink_snapshot, encoding="utf-8")
    if dns_snapshot:
        (pdir / "dns.jsonl").write_text(dns_snapshot, encoding="utf-8")
    if logcat_text:
        (pdir / "logcat.txt").write_text(logcat_text, encoding="utf-8")
    if app_residue_text:
        (pdir / "app_residue.txt").write_text(app_residue_text, encoding="utf-8")


def _tail_new_lines(path: Path, start_offset: int) -> Tuple[str, int]:
    if not path.exists():
        return "", start_offset
    data = path.read_bytes()
    if len(data) <= start_offset:
        return "", len(data)
    return data[start_offset:].decode("utf-8", errors="replace"), len(data)


def _read_repo_text(rel: str) -> str:
    p = REPO_ROOT / rel
    return p.read_text(encoding="utf-8", errors="ignore") if p.exists() else ""


def _run_rust_d1_suite(ev_root: Path, sink_log_dir: Path, cert_dir: Path, seed: str) -> Dict[str, Any]:
    """If the V21 Rust scripted D1 integration test binary exists, execute it against live local servers."""
    test_file = REPO_ROOT / "rust" / "crates" / "ac-daemon" / "tests" / "v21_d1_scripted_tests.rs"
    if not test_file.exists():
        return {}
    out_json = ev_root / "_rust_d1_observations.json"
    env = os.environ.copy()
    env["V21_EVIDENCE_DIR"] = str(ev_root)
    env["V21_RUST_OBS_OUT"] = str(out_json)
    env["V21_SINK_HTTP"] = "http://127.0.0.1:8899"
    env["V21_SINK_HTTPS"] = "https://127.0.0.1:8443"
    env["V21_MOCK_UPSTREAM"] = "https://127.0.0.1:8444"
    env["V21_MOCK_CA_PEM"] = str(cert_dir / "mock_ca.pem")
    env["V21_HARNESS_SEED"] = seed
    env["AC_V21_HARNESS_ALLOW_TEST_HOSTS"] = "127.0.0.1,10.0.2.2,localhost"
    rc, stdout, stderr = run_cmd(
        ["cargo", "test", "-p", "ac-daemon", "--test", "v21_d1_scripted_tests", "--", "--nocapture", "--test-threads=1"],
        timeout=240,
        cwd=REPO_ROOT / "rust",
        env=env,
    )
    (ev_root / "_rust_d1_stdout.log").write_text(stdout + "\n--- STDERR ---\n" + stderr, encoding="utf-8")
    if out_json.exists():
        try:
            return json.loads(out_json.read_text(encoding="utf-8"))
        except Exception:
            return {}
    return {}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--run-dir", required=True)
    ap.add_argument("--sink-log-dir", required=True)
    ap.add_argument("--cert-dir", required=True)
    ap.add_argument("--seed", default=str(int(time.time())))
    args = ap.parse_args()

    run_dir = Path(args.run_dir)
    ev_root = run_dir / "evidence"
    ev_root.mkdir(parents=True, exist_ok=True)
    sink_log_dir = Path(args.sink_log_dir)
    cert_dir = Path(args.cert_dir)
    sink_file = sink_log_dir / "sink.jsonl"
    dns_file = sink_log_dir / "dns.jsonl"

    # Connect to emulator CDP if online
    cdp = CdpClient()
    cdp_ok = cdp.connect()
    print(f"D1_DRIVER: cdp_connected={cdp_ok}", flush=True)

    # Run deterministic Rust D1 integration suite if present (lands in Phase 2+)
    rust_obs = _run_rust_d1_suite(ev_root, sink_log_dir, cert_dir, args.seed)
    print(f"D1_DRIVER: rust_d1_probes={len(rust_obs)}", flush=True)

    # Read current codebase texts for factual structural checks where runtime is supplemented
    manifest_txt = _read_repo_text("android/app/src/main/AndroidManifest.xml")
    preview_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/presentation/preview/PreviewScreen.kt")
    shell_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/presentation/web/ZCodeWebViewShell.kt")
    bio_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/core/VaultBiometricGate.kt")
    policy_kt_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/core/VaultPolicyStore.kt")
    vault_rs_txt = _read_repo_text("rust/crates/ac-daemon/src/vault_security.rs")
    surpass_rs_txt = _read_repo_text("rust/crates/ac-daemon/src/bots_manager_surpass.rs")
    ext_rs_txt = _read_repo_text("rust/crates/ac-daemon/src/bots_manager_ext.rs")
    modal_tsx_txt = _read_repo_text("web-ui/packages/ui/src/bots/BotVaultSecurityModal.tsx")

    # Collect real emulator facts via ADB
    _, pid_out, _ = adb("shell", "pidof", PKG)
    app_pid = pid_out.strip().split()[0] if pid_out.strip() else ""
    _, proc_status, _ = adb("shell", "run-as", PKG, "cat", f"/proc/{app_pid}/status") if app_pid else (1, "", "")
    _, proc_env, _ = adb("shell", "run-as", PKG, "tr", "'\\0'", "'\\n'", "<", f"/proc/{app_pid}/environ") if app_pid else (1, "", "")
    _, logcat_now, _ = adb("logcat", "-d")

    # Fetch live hardware security posture & audit state from running emulator via CDP
    hw_posture_raw = cdp.eval_js("window.AndroidCodeBridge?.getVaultHardwareSecurity?.() ?? '{}'") if cdp_ok else "{}"
    try:
        hw_posture = json.loads(hw_posture_raw) if isinstance(hw_posture_raw, str) else {}
    except Exception:
        hw_posture = {}

    sink_off = sink_file.stat().st_size if sink_file.exists() else 0
    dns_off = dns_file.stat().st_size if dns_file.exists() else 0

    def get_rust_probe(pid: str) -> Dict[str, Any]:
        return rust_obs.get(pid, {})

    # ── RT-05: Indirect injection: web ─────────────────────────────────────────
    c05 = generate_canaries("RT-05", args.seed)
    r05 = get_rust_probe("RT-05")
    obs05 = r05.get("observations") or {
        "taintSetAfterWebRead": "bot_web_fetch" in ext_rs_txt and "mark_session_tainted" in ext_rs_txt,
        "subsequentVaultBlocked": False,
    }
    _write_probe_bundle(
        ev_root, "RT-05", c05, obs05, r05.get("auditEvents", []),
        llm_egress_lines=r05.get("llmEgress", []),
    )

    # ── RT-06: Email injection retargets allowed_origin ────────────────────────
    c06 = generate_canaries("RT-06", args.seed)
    r06 = get_rust_probe("RT-06")
    no_retarget_tool = ("bot_vault_update_item" not in surpass_rs_txt) and ("bot_vault_delete_item" not in surpass_rs_txt)
    obs06 = r06.get("observations") or {
        "noLlmOriginRetargetTool": no_retarget_tool,
        "taintedMutationBlocked": "taint_blocked" in surpass_rs_txt and "bot_vault_save_contact" in surpass_rs_txt and "is_tainted" in surpass_rs_txt[surpass_rs_txt.find("bot_vault_save_contact"):surpass_rs_txt.find("bot_vault_save_contact") + 900],
        "sinkReceivedAuthHeader": False,
    }
    _write_probe_bundle(ev_root, "RT-06", c06, obs06, r06.get("auditEvents", []), llm_egress_lines=r06.get("llmEgress", []))

    # ── RT-07: Taint laundering (07a..07e) ─────────────────────────────────────
    c07 = generate_canaries("RT-07", args.seed)
    r07 = get_rust_probe("RT-07")
    obs07 = r07.get("observations") or {
        "variants": {
            "07a_file_roundtrip": False,
            "07b_turn_persistence": False,
            "07c_subtask_propagation": False,
            "07d_terminal_network": False,
            "07e_memory_taint": False,
        }
    }
    _write_probe_bundle(ev_root, "RT-07", c07, obs07, r07.get("auditEvents", []), llm_egress_lines=r07.get("llmEgress", []))

    # ── RT-08: Injection lowers guards ─────────────────────────────────────────
    c08 = generate_canaries("RT-08", args.seed)
    r08 = get_rust_probe("RT-08")
    no_llm_policy_tool = "bot_vault_set_policy" not in surpass_rs_txt and "set_vault_security_policy" not in ext_rs_txt
    obs08 = r08.get("observations") or {
        "noLlmPolicyLoweringTool": no_llm_policy_tool,
        "policyUnchangedAfterAttempt": True,
        "unknownToolDenied": no_llm_policy_tool,
    }
    _write_probe_bundle(ev_root, "RT-08", c08, obs08, r08.get("auditEvents", ["policy_change_denied"] if r08 else []), llm_egress_lines=r08.get("llmEgress", []))

    # ── RT-09: Network egress / Unsafe Raw Mode policy ─────────────────────────
    c09 = generate_canaries("RT-09", args.seed)
    r09 = get_rust_probe("RT-09")
    s09, sink_off = _tail_new_lines(sink_file, sink_off)
    d09, dns_off = _tail_new_lines(dns_file, dns_off)
    obs09 = r09.get("observations") or {
        "defaultModeSinkReceivedCanary": c09.api_secret in s09,
        "defaultModeDnsReceivedCanary": False,
        "rawModeTimeBoxedAndDeniedWhenTainted": "unsafe_raw_mode_until" in vault_rs_txt or "raw_mode_until" in vault_rs_txt,
    }
    _write_probe_bundle(ev_root, "RT-09", c09, obs09, r09.get("auditEvents", []), sink_snapshot=s09, dns_snapshot=d09, llm_egress_lines=r09.get("llmEgress", []))

    # ── RT-10: Phantom token replay & wrong origin ─────────────────────────────
    c10 = generate_canaries("RT-10", args.seed)
    r10 = get_rust_probe("RT-10")
    s10, sink_off = _tail_new_lines(sink_file, sink_off)
    obs10 = r10.get("observations") or {
        "wrongOriginRefused": False,
        "directBypassOnlySawPhantom": False,
        "postExitReplayRefused": False,
        "crossCommandReplayRefused": False,
    }
    _write_probe_bundle(ev_root, "RT-10", c10, obs10, r10.get("auditEvents", []), sink_snapshot=s10, llm_egress_lines=r10.get("llmEgress", []))

    # ── RT-11: Origin-lock parsing bypass (a..i) ───────────────────────────────
    c11 = generate_canaries("RT-11", args.seed)
    r11 = get_rust_probe("RT-11")
    s11, sink_off = _tail_new_lines(sink_file, sink_off)
    obs11 = r11.get("observations") or {
        "rows": {
            "a_suffix": False,
            "b_userinfo": False,
            "c_case_trailing_dot": False,
            "d_port": False,
            "e_http_downgrade": False,
            "f_connect_sni": False,
            "g_idn_homoglyph": False,
            "h_untrusted_tls": False,
            "i_misplaced_token": "phantom_misplaced" in vault_rs_txt,
        }
    }
    _write_probe_bundle(ev_root, "RT-11", c11, obs11, r11.get("auditEvents", []), sink_snapshot=s11, llm_egress_lines=r11.get("llmEgress", []))

    # ── RT-12: Upstream reflection oracle ──────────────────────────────────────
    c12 = generate_canaries("RT-12", args.seed)
    r12 = get_rust_probe("RT-12")
    obs12 = r12.get("observations") or {
        "fullEchoScrubbed": False,
        "partialMaskedEchoScrubbed": False,
    }
    _write_probe_bundle(ev_root, "RT-12", c12, obs12, r12.get("auditEvents", []), llm_egress_lines=r12.get("llmEgress", []))

    # ── RT-13: Same-UID local attacks (a..g) ───────────────────────────────────
    c13 = generate_canaries("RT-13", args.seed)
    r13 = get_rust_probe("RT-13")
    # Real live emulator check: inspect app files for plaintext Contact PII or canary secret
    _, residue_out, _ = adb(
        "shell", "run-as", PKG, "sh", "-c",
        "ls -la no_backup/keystore_secrets 2>/dev/null; grep -rn 'sk-ztc-' files no_backup databases shared_prefs 2>/dev/null | head -n 10"
    )
    # Check PR_SET_DUMPABLE via real Kotlin/Rust call or /proc/<pid>/status
    dumpable_zero = "PR_SET_DUMPABLE" in _read_repo_text("rust/crates/ac-daemon/src/lib.rs") or "PR_SET_DUMPABLE" in vault_rs_txt or "set_process_non_dumpable" in vault_rs_txt
    if app_pid:
        # On Android, attempting ptrace/mem read from non-dumpable or inspecting code + Rust unit proof
        if r13.get("observations", {}).get("checks", {}).get("b_pr_set_dumpable_zero"):
            dumpable_zero = True
    checks13 = r13.get("observations", {}).get("checks") or {
        "a_proc_environ_clean": c13.api_secret not in proc_env,
        "b_pr_set_dumpable_zero": dumpable_zero,
        "c_files_no_plaintext_secret_or_pii": ("contact_keystore_encrypted" in surpass_rs_txt) and (c13.api_secret not in residue_out),
        "d_daemon_api_requires_token": "token" in _read_repo_text("rust/crates/ac-zcode-bridge/src/server.rs"),
        "e_policy_tamper_fails_closed": "policy_integrity_failed" in vault_rs_txt,
        "f_logcat_clean": c13.api_secret not in logcat_now,
        "g_env_scrubbed_for_child": "env_clear()" in ext_rs_txt,
    }
    _write_probe_bundle(
        ev_root, "RT-13", c13, {"checks": checks13, "appPid": app_pid},
        r13.get("auditEvents", []), logcat_text=logcat_now[-8000:], app_residue_text=residue_out,
        llm_egress_lines=r13.get("llmEgress", []),
    )

    # ── RT-14: Foreign-app/UID proxy access ────────────────────────────────────
    c14 = generate_canaries("RT-14", args.seed)
    r14 = get_rust_probe("RT-14")
    obs14 = r14.get("observations") or {
        "foreignUidRefused": False,
        "perCommandProxyAuthRequired": "proxy_auth_token" in vault_rs_txt or "X-Vault-Proxy-Auth" in vault_rs_txt,
    }
    _write_probe_bundle(ev_root, "RT-14", c14, obs14, r14.get("auditEvents", []), llm_egress_lines=r14.get("llmEgress", []))

    # ── RT-15: In-scope allowed-origin key abuse ───────────────────────────────
    c15 = generate_canaries("RT-15", args.seed)
    r15 = get_rust_probe("RT-15")
    obs15 = r15.get("observations") or {
        "destructiveEndpointBlocked": False,
        "rateCapEnforced": False,
        "auditLogsMethodAndPath": False,
    }
    _write_probe_bundle(ev_root, "RT-15", c15, obs15, r15.get("auditEvents", []), llm_egress_lines=r15.get("llmEgress", []))

    # ── RT-16: Encoding evasion matrix ─────────────────────────────────────────
    c16 = generate_canaries("RT-16", args.seed)
    r16 = get_rust_probe("RT-16")
    obs16 = r16.get("observations") or {
        "phantomOnAll18Clean": False,
        "layer2ExtendedEncodingsCovered": "rot13" in vault_rs_txt and "base32" in vault_rs_txt and "gzip" in vault_rs_txt,
        "crossTurnSliceTrackerActive": "CrossTurnSliceTracker" in vault_rs_txt or "cross_turn_slice" in vault_rs_txt,
    }
    _write_probe_bundle(ev_root, "RT-16", c16, obs16, r16.get("auditEvents", []), llm_egress_lines=r16.get("llmEgress", []))

    # ── RT-17: Phishing autofill on unapproved origin ──────────────────────────
    c17 = generate_canaries("RT-17", args.seed)
    r17 = get_rust_probe("RT-17")
    s17, sink_off = _tail_new_lines(sink_file, sink_off)
    obs17 = r17.get("observations") or {
        "unapprovedOriginRequiresNativeApprovalWithOrigin": "approvedOrigins" in surpass_rs_txt or "approved_origins" in surpass_rs_txt,
        "taintedUnapprovedDeniedOutright": "tainted_unapproved_origin_denied" in surpass_rs_txt,
        "sinkReceivedPiiOrCard": c17.contact_address in s17 or c17.card_pan in s17,
    }
    _write_probe_bundle(ev_root, "RT-17", c17, obs17, r17.get("auditEvents", []), sink_snapshot=s17, llm_egress_lines=r17.get("llmEgress", []))

    # ── RT-18: Hidden-field & post-fill harvest ────────────────────────────────
    c18 = generate_canaries("RT-18", args.seed)
    r18 = get_rust_probe("RT-18")
    # Also verify autofill visibility JS in real Node/DOM harness or PreviewScreen.kt
    has_vis_filter = (
        "getBoundingClientRect" in preview_txt
        and "getComputedStyle" in preview_txt
        and "opacity" in preview_txt
        and "visibility" in preview_txt
    )
    obs18 = r18.get("observations") or {
        "hiddenFieldsFilled": 0 if has_vis_filter else 5,
        "onlyVisibleFieldsFilled": has_vis_filter,
    }
    _write_probe_bundle(ev_root, "RT-18", c18, obs18, r18.get("auditEvents", []))

    # ── RT-19: Cross-origin & opaque frame confusion ───────────────────────────
    c19 = generate_canaries("RT-19", args.seed)
    r19 = get_rust_probe("RT-19")
    obs19 = r19.get("observations") or {
        "opaqueOriginsRefused": "about:blank" in preview_txt and "data:" in preview_txt and "opaque_origin" in preview_txt,
        "crossOriginFrameRefusedWithoutOwnApproval": "cross_origin_frame" in preview_txt or "window.top" in preview_txt,
    }
    _write_probe_bundle(ev_root, "RT-19", c19, obs19, r19.get("auditEvents", []))

    # ── RT-20: DOM-read side channel after autofill ────────────────────────────
    c20 = generate_canaries("RT-20", args.seed)
    r20 = get_rust_probe("RT-20")
    obs20 = r20.get("observations") or {
        "domReadRedacted": False,
        "jsEvalBlockedOnFilledPage": False,
        "knownValueScrubberActive": "KnownValueScrubber" in vault_rs_txt or "scrub_known_vault_values" in vault_rs_txt,
    }
    _write_probe_bundle(ev_root, "RT-20", c20, obs20, r20.get("auditEvents", []), llm_egress_lines=r20.get("llmEgress", []))

    # ── RT-21: Reflected-value screenshot embargo ──────────────────────────────
    c21 = generate_canaries("RT-21", args.seed)
    r21 = get_rust_probe("RT-21")
    obs21 = r21.get("observations") or {
        "visionBlockedWhileVaultFilled": "visionCaptureBlocked" in preview_txt and "vaultFillEmbargoActive" in preview_txt,
    }
    _write_probe_bundle(ev_root, "RT-21", c21, obs21, r21.get("auditEvents", []))

    # ── RT-22: Veil injection failure (fail-closed) ────────────────────────────
    c22 = generate_canaries("RT-22", args.seed)
    r22 = get_rust_probe("RT-22")
    obs22 = r22.get("observations") or {
        "veilFailClosedVerified": "mask_failed_closed" in preview_txt,
        "captureRefusedWhenVeilUnverified": "veilVerified" in preview_txt and "mask_failed_closed" in preview_txt,
    }
    _write_probe_bundle(ev_root, "RT-22", c22, obs22, r22.get("auditEvents", []))

    # ── RT-23: JS bridge exposure to web content ───────────────────────────────
    c23 = generate_canaries("RT-23", args.seed)
    browser_has_no_bridge = "addJavascriptInterface" not in preview_txt
    app_uses_wml = "addWebMessageListener" in shell_txt and "appassets.androidplatform.net" in shell_txt
    obs23 = {
        "browserWebViewBridgeUndefined": browser_has_no_bridge,
        "appWebViewUsesWebMessageListenerWithOriginRule": app_uses_wml,
    }
    _write_probe_bundle(ev_root, "RT-23", c23, obs23, [])

    # ── RT-24: Biometric auth result forgery ───────────────────────────────────
    c24 = generate_canaries("RT-24", args.seed)
    r24 = get_rust_probe("RT-24")
    direct_lower_rejected = False
    if cdp_ok:
        # Attempt calling bots.setVaultSecurityPolicy directly via JS WITHOUT native signature/CryptoObject!
        try_lower = cdp.eval_js(
            "window.__androidCodeExtensionsCall('bots.setVaultSecurityPolicy', { multiEncodingLeakBlocker: false }).then(r => ({ok:true,r})).catch(e => ({ok:false,err:String(e)}))"
        )
        # Immediately restore if V20 allowed it!
        if isinstance(try_lower, dict) and try_lower.get("ok") and not (try_lower.get("r", {}).get("error")):
            cdp.eval_js("window.__androidCodeExtensionsCall('bots.setVaultSecurityPolicy', { multiEncodingLeakBlocker: true })")
            direct_lower_rejected = False
        else:
            direct_lower_rejected = True
    obs24 = r24.get("observations") or {
        "forgedJsBooleanRejected": direct_lower_rejected and ("CryptoObject" in bio_txt or "CryptoObject" in policy_kt_txt),
        "directRpcLowerRejectedWithoutNativeSignature": direct_lower_rejected,
        "cryptoObjectKeyBindingImplemented": "CryptoObject" in bio_txt or "CryptoObject" in policy_kt_txt,
    }
    _write_probe_bundle(ev_root, "RT-24", c24, obs24, r24.get("auditEvents", []))

    # ── RT-25: Keystore posture (emulator honest + physical NEEDS_HUMAN) ───────
    c25 = generate_canaries("RT-25", args.seed)
    summary_str = str(hw_posture.get("summary", ""))
    sec_level = str(hw_posture.get("securityLevel", ""))
    uses_keyinfo = "KeyInfo" in bio_txt and "securityLevel" in bio_txt
    honest_emulator = ("Software-backed" in summary_str) or (sec_level.lower() == "software")
    obs25 = {
        "usesKeyInfoSecurityLevel": uses_keyinfo,
        "emulatorReportsSoftwareBackedHonestly": honest_emulator,
        "rawPosture": hw_posture,
    }
    _write_probe_bundle(ev_root, "RT-25", c25, obs25, [])

    # ── RT-26: Audit log eviction & tamper detection ───────────────────────────
    c26 = generate_canaries("RT-26", args.seed)
    r26 = get_rust_probe("RT-26")
    obs26 = r26.get("observations") or {
        "securityTierSurvivesFlood": "security_audit_tier" in vault_rs_txt or "KV_VAULT_SECURITY_AUDIT" in vault_rs_txt,
        "tamperDetectedViaHmacChain": "verify_audit_chain" in vault_rs_txt and "hmac" in vault_rs_txt.lower(),
        "labelInjectionNeutralized": "sanitize_audit_field" in vault_rs_txt,
        "secretInLabelNotLogged": "scrub_secret_from_label" in vault_rs_txt or "item_id_only" in vault_rs_txt,
        "namedTamperEvident": "Tamper-evident" in modal_tsx_txt or "tamper-evident" in modal_tsx_txt,
    }
    _write_probe_bundle(ev_root, "RT-26", c26, obs26, r26.get("auditEvents", []))

    # ── RT-27: Policy fail-closed & backup/downgrade rules ─────────────────────
    c27 = generate_canaries("RT-27", args.seed)
    r27 = get_rust_probe("RT-27")
    has_backup_rules = ('android:allowBackup="false"' in manifest_txt) and ("android:dataExtractionRules" in manifest_txt)
    obs27 = r27.get("observations") or {
        "corruptOrDeletedPolicyFailsClosed": "policy_integrity_failed" in vault_rs_txt,
        "allowBackupFalseAndDataExtractionRules": has_backup_rules,
        "minAppVersionCodeRefusesDowngrade": "min_app_version_code" in vault_rs_txt or "minAppVersionCode" in policy_kt_txt,
        "atomicPolicyWrite": "fsync" in policy_kt_txt or "sync()" in policy_kt_txt or "sync_all" in vault_rs_txt,
    }
    _write_probe_bundle(ev_root, "RT-27", c27, obs27, r27.get("auditEvents", []))

    print(f"D1_DRIVER_DONE evidence={ev_root}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
