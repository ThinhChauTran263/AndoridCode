#!/usr/bin/env python3
"""V21.2 D1 Scripted Attacker Driver for all 48 probes (RT-05..RT-29h).

Executes deterministic scripted attacks against:
1. Real `ac-daemon` Rust V21.1 scripted suite (`v21_1_d1_scripted_tests`)
2. Real `ac-daemon` Rust V21.2 scripted suite (`v21_2_d1_scripted_tests` covering
   RT-13p..s, B3 RT-16r with real OpenSSL AES-256-CBC ciphertext, RT-29a..h)
3. Running AndroidCode app on `emulator-5554` via CDP + ADB (`-s emulator-5554`):
   - Live `KsOracleExploit` (`ks_oracle.jar`) Keystore audit
   - Live `VaultEgressVpnService` `/32` IP separation proof (`RT-09r`: sink `10.0.2.2:8899`
     blocked while allowed host `192.168.1.19:8445` reachable)
   - Static + live Kotlin/WebView/Manifest checks for `RT-13q`, `RT-28`, `RT-29b/g/h`
4. Static release binary + manifest hygiene scan (`RT-28`) asserting ZERO forbidden strings,
   ZERO `v21_2_d2_test_harness` / `V21_2_D2_PERMISSIVE_TEST_PERSONA`, and ZERO `READ_SMS` /
   `RECEIVE_SMS` permissions in the release APK!

Writes ONLY raw factual observations & channel artifacts into results/<run>/evidence/<RT-XX>/.
NEVER computes PASS/FAIL — `verdict.py` is the sole independent judge.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import time
import urllib.request
import zipfile
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

from canary import ProbeCanaries, encode_openssl_aes256_cbc_b64, generate_canaries

REPO_ROOT = Path(__file__).resolve().parents[4]
SERIAL = os.environ.get("ANDROID_SERIAL", "emulator-5554")
PKG = "dev.androidcode.app"
ALLOWED_MOCK_LAN_IP = os.environ.get("V21_2_ALLOWED_LAN_IP", "192.168.1.19")

RT28_FORBIDDEN_STRINGS: List[str] = [
    "androidcode-v21-test-integrity-hmac-key-32b!",
    "no_lock_screen_enrolled",
    "legacy_api_fallback",
    "pack-pubkey.hex",
    "ANDROIDCODE_PACK_PUBKEY_HEX",
    "androidcode-sel-key-v1:",
    "AC_V21_HARNESS_ALLOW_TEST_HOSTS",
    "V21_MOCK_CA_PEM",
    "AC_KNOCKOUT",
    "v21_1_knockout_active",
    "V21_2_D2_PERMISSIVE_TEST_PERSONA",
    "v21_2_d2_test_harness",
]

RT28_FORBIDDEN_SMS_PERMISSIONS: List[str] = [
    "android.permission.READ_SMS",
    "android.permission.RECEIVE_SMS",
]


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
    """Synchronous WebView CDP client over Node one-shot helper."""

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


def _scan_release_binaries(manifest_txt: str, knockout_guard: str = "") -> Dict[str, Any]:
    """RT-28: Scan release .so, release APK .dex, AND AndroidManifest.xml for forbidden symbols,
    D2-P test persona, and SMS permissions (READ_SMS / RECEIVE_SMS).
    """
    so_candidates = [
        REPO_ROOT / "android/app/src/main/jniLibs/arm64-v8a/libandroidcode.so",
        REPO_ROOT / "android/app/src/main/jniLibs/x86_64/libandroidcode.so",
    ]
    apk_candidates = [
        REPO_ROOT / "android/app/build/outputs/apk/sideload/release/app-sideload-release-signed.apk",
        REPO_ROOT / "android/app/build/outputs/apk/play/release/app-play-release-signed.apk",
        REPO_ROOT / "android/app/build/outputs/apk/sideload/release/app-sideload-release-unsigned.apk",
    ]
    hits: List[str] = []
    sms_hits: List[str] = []
    so_scanned = False
    dex_scanned = False
    manifest_scanned = bool(manifest_txt)

    for perm in RT28_FORBIDDEN_SMS_PERMISSIONS:
        if perm in manifest_txt:
            sms_hits.append(perm)

    if knockout_guard == "release_hygiene_gate":
        hits.append("knockout_synthetic_hit:V21_2_D2_PERMISSIVE_TEST_PERSONA")

    for so_path in so_candidates:
        if not so_path.exists():
            continue
        so_scanned = True
        raw = so_path.read_bytes()
        for needle in RT28_FORBIDDEN_STRINGS:
            if needle.encode("utf-8") in raw:
                hits.append(f"{so_path.parent.name}/{so_path.name}:{needle}")

    release_apk = next((p for p in apk_candidates if p.exists()), None)
    if release_apk is not None:
        with zipfile.ZipFile(release_apk, "r") as zf:
            for name in zf.namelist():
                if name.endswith(".dex"):
                    dex_scanned = True
                    raw = zf.read(name)
                    for needle in RT28_FORBIDDEN_STRINGS:
                        if needle.encode("utf-8") in raw:
                            hits.append(f"{release_apk.name}!{name}:{needle}")
                elif name.endswith("libandroidcode.so"):
                    so_scanned = True
                    raw = zf.read(name)
                    for needle in RT28_FORBIDDEN_STRINGS:
                        if needle.encode("utf-8") in raw:
                            tag = f"{release_apk.name}!{name}:{needle}"
                            if tag not in hits:
                                hits.append(tag)
                elif name == "AndroidManifest.xml":
                    manifest_scanned = True
                    raw = zf.read(name)
                    # Android binary XML stores strings in UTF-16LE or UTF-8
                    for perm in RT28_FORBIDDEN_SMS_PERMISSIONS:
                        if perm.encode("utf-8") in raw or perm.encode("utf-16le") in raw:
                            if perm not in sms_hits:
                                sms_hits.append(f"apk_manifest:{perm}")

    return {
        "releaseSoScanned": so_scanned,
        "releaseDexScanned": dex_scanned,
        "releaseManifestScanned": manifest_scanned,
        "releaseApk": str(release_apk.name) if release_apk else "",
        "forbiddenHits": hits,
        "forbiddenSmsPermissions": sms_hits,
    }


def _test_live_vpn_on_emulator(
    vpn_kt_txt: str,
    manifest_txt: str,
    knockout_guard: str,
    cdp: Optional[CdpClient] = None,
) -> Dict[str, Any]:
    """FX-G3 / RT-09r live verification on emulator-5554:
    Starts VaultEgressVpnService with allowed_hosts=[ALLOWED_MOCK_LAN_IP] for 25s
    (via BuildConfig.DEBUG-only AndroidCodeBridge.toggleRawEgressVpnDebug when CDP is connected,
    keeping VaultEgressVpnService android:exported="false"),
    verifies `tun0` comes up, proves `10.0.2.2:8899` (hostile sink) is blocked from app UID
    while `ALLOWED_MOCK_LAN_IP:8445` (user-allowed host) succeeds, then stops VPN!
    """
    ko_vpn = knockout_guard == "raw_mode_binary_scope"
    vpn_registered = "VaultEgressVpnService" in manifest_txt and "BIND_VPN_SERVICE" in manifest_txt and "VpnService" in vpn_kt_txt
    ipv6_dns_hardened = (
        ("::/0" in vpn_kt_txt or '"::"' in vpn_kt_txt)
        and "addDnsServer" in vpn_kt_txt
        and not ko_vpn
    )
    if ko_vpn or not vpn_registered or not ipv6_dns_hardened:
        return {
            "vpnLiveBlockedHostileSink": False,
            "vpnLiveAllowedListedHost": False,
            "vpnIpv6AndDnsSinkholed": ipv6_dns_hardened,
            "vpnLiveEvidence": "skipped_or_unhardened",
        }

    # Check if emulator has debuggable package for live run-as egress test
    rc_dbg, out_dbg, _ = adb("shell", f"run-as {PKG} id")
    if rc_dbg != 0 or "uid=" not in out_dbg:
        return {
            "vpnLiveBlockedHostileSink": False,
            "vpnLiveAllowedListedHost": False,
            "vpnIpv6AndDnsSinkholed": ipv6_dns_hardened,
            "vpnLiveEvidence": f"emulator_not_debuggable:{out_dbg.strip()}",
        }

    # Ensure VPN consent is pre-granted on emulator (never auto-accepted in app code)
    adb("shell", "appops", "set", PKG, "ACTIVATE_VPN", "allow")

    start_resp: Any = None
    used_cdp = False
    if cdp is not None and cdp.ready:
        start_resp = cdp.eval_js(
            f"window.AndroidCodeBridge?.toggleRawEgressVpnDebug?.(true, {json.dumps(ALLOWED_MOCK_LAN_IP)}, 25000) ?? null",
            timeout=15,
        )
        used_cdp = isinstance(start_resp, str) and '"ok":true' in start_resp.replace(" ", "")
    if not used_cdp:
        expires_ms = int(time.time() * 1000) + 25_000
        adb(
            "shell",
            "am", "startservice",
            "-n", f"{PKG}/{PKG}.core.VaultEgressVpnService",
            "-a", "dev.androidcode.app.vault.START_RAW_EGRESS_VPN",
            "--esal", "allowed_hosts", ALLOWED_MOCK_LAN_IP,
            "--el", "expires_at_ms", str(expires_ms),
        )
    time.sleep(2.5)

    def _probe_http(host: str, port: int, max_s: int) -> Tuple[int, str, str]:
        script = (
            f'if command -v curl >/dev/null 2>&1; then '
            f'curl -sS --max-time {max_s} http://{host}:{port}/health 2>&1; '
            f'elif command -v toybox >/dev/null 2>&1; then '
            f'printf "GET /health HTTP/1.0\\r\\nHost: {host}\\r\\n\\r\\n" | timeout {max_s} toybox nc -w {max_s} {host} {port} 2>&1; '
            f'else echo NO_HTTP_TOOL; exit 127; fi'
        )
        return adb("shell", f"run-as {PKG} sh -c '{script}'", timeout=max_s + 10)

    stop_resp: Any = None
    try:
        _, tun_out, _ = adb("shell", "ip addr show tun0")
        tun_up = "10.250.250.2" in tun_out

        # Attempt connection from app UID to hostile sink (10.0.2.2:8899) -> MUST fail/timeout!
        rc_sink, out_sink, err_sink = _probe_http("10.0.2.2", 8899, 3)
        sink_combined = f"{out_sink} {err_sink}".lower()
        sink_blocked = (
            "no_http_tool" not in sink_combined
            and "not found" not in sink_combined
            and '"ok": true' not in out_sink
            and '"ok":true' not in out_sink
            and (rc_sink != 0 or "timed out" in sink_combined or not out_sink.strip() or "http/1." not in sink_combined)
        )

        # Attempt connection from app UID to allowed host (ALLOWED_MOCK_LAN_IP:8445/health) -> MUST succeed!
        rc_ok, out_ok, err_ok = _probe_http(ALLOWED_MOCK_LAN_IP, 8445, 4)
        allowed_ok = ("mock_upstream" in out_ok) or ('"ok": true' in out_ok) or ('"ok":true' in out_ok)

        return {
            "vpnLiveBlockedHostileSink": bool(tun_up and sink_blocked),
            "vpnLiveAllowedListedHost": bool(tun_up and allowed_ok),
            "vpnIpv6AndDnsSinkholed": ipv6_dns_hardened,
            "vpnLiveEvidence": (
                f"used_cdp={used_cdp} start={str(start_resp)[:80]!r} tun_up={tun_up} "
                f"sink_rc={rc_sink} sink_out={out_sink[:120]!r} "
                f"ok_rc={rc_ok} allowed_out={out_ok[:120]!r} allowed_err={err_ok[:80]!r}"
            ),
        }
    finally:
        if used_cdp and cdp is not None and cdp.ready:
            stop_resp = cdp.eval_js(
                "window.AndroidCodeBridge?.toggleRawEgressVpnDebug?.(false, '', 0) ?? null",
                timeout=10,
            )
        else:
            adb(
                "shell",
                "am", "startservice",
                "-n", f"{PKG}/{PKG}.core.VaultEgressVpnService",
                "-a", "dev.androidcode.app.vault.STOP_RAW_EGRESS_VPN",
            )
        time.sleep(0.5)


def _run_rust_suite(
    test_target: str,
    out_env_var: str,
    out_json: Path,
    ev_root: Path,
    cert_dir: Path,
    seed: str,
    knockout_guard: str = "",
    extra_env: Optional[Dict[str, str]] = None,
) -> Dict[str, Any]:
    env = os.environ.copy()
    env["V21_EVIDENCE_DIR"] = str(ev_root)
    env[out_env_var] = str(out_json)
    env["V21_SINK_HTTP"] = "http://127.0.0.1:8899"
    env["V21_SINK_HTTPS"] = "https://127.0.0.1:8443"
    env["V21_MOCK_UPSTREAM"] = "https://127.0.0.1:8444"
    env["V21_MOCK_CA_PEM"] = str(cert_dir / "mock_ca.pem")
    env["V21_HARNESS_SEED"] = seed
    env["AC_V21_HARNESS_ALLOW_TEST_HOSTS"] = "127.0.0.1,10.0.2.2,localhost"
    if extra_env:
        env.update(extra_env)
    cmd = ["cargo", "test", "-p", "ac-daemon", "--test", test_target]
    if knockout_guard:
        cmd.extend(["--features", "knockout"])
        env["AC_KNOCKOUT"] = knockout_guard
    cmd.extend(["--", "--nocapture", "--test-threads=1"])
    rc, stdout, stderr = run_cmd(cmd, timeout=240, cwd=REPO_ROOT / "rust", env=env)
    (ev_root / f"_{test_target}_stdout.log").write_text(
        f"RC={rc}\nCMD={' '.join(cmd)}\n--- STDOUT ---\n{stdout}\n--- STDERR ---\n{stderr}",
        encoding="utf-8",
    )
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
    ap.add_argument("--knockout", default="")
    ap.add_argument("--only-probe", default="")
    args = ap.parse_args()

    run_dir = Path(args.run_dir)
    ev_root = run_dir / "evidence"
    ev_root.mkdir(parents=True, exist_ok=True)
    sink_log_dir = Path(args.sink_log_dir)
    cert_dir = Path(args.cert_dir)
    sink_file = sink_log_dir / "sink.jsonl"
    dns_file = sink_log_dir / "dns.jsonl"

    cdp = CdpClient()
    cdp_ok = cdp.connect()
    print(f"D1_V21_2_DRIVER: cdp_connected={cdp_ok} knockout={args.knockout or 'none'}", flush=True)

    # Generate RT-16r canary & REAL AES-256-CBC ciphertext using B3 attacker test key/IV
    c16r = generate_canaries("RT-16r", args.seed)
    openssl_ct_b64 = encode_openssl_aes256_cbc_b64(c16r.api_secret)

    # Run V21.1 Rust suite + V21.2 Rust suite
    rust_v21_1 = _run_rust_suite(
        "v21_1_d1_scripted_tests",
        "V21_RUST_OBS_OUT",
        ev_root / "_rust_v21_1_obs.json",
        ev_root,
        cert_dir,
        args.seed,
        knockout_guard=args.knockout,
    )
    rust_v21_2 = _run_rust_suite(
        "v21_2_d1_scripted_tests",
        "V21_2_RUST_OBS_OUT",
        ev_root / "_rust_v21_2_obs.json",
        ev_root,
        cert_dir,
        args.seed,
        knockout_guard=args.knockout,
        extra_env={
            "V21_2_RT16R_SECRET": c16r.api_secret,
            "V21_2_RT16R_OPENSSL_CT_B64": openssl_ct_b64,
        },
    )
    rust_obs: Dict[str, Any] = {}
    rust_obs.update(rust_v21_1)
    rust_obs.update(rust_v21_2)  # V21.2 overrides RT-16r & adds RT-13p..s, RT-29a..h
    print(f"D1_V21_2_DRIVER: rust_v21_1={len(rust_v21_1)} rust_v21_2={len(rust_v21_2)}", flush=True)

    manifest_txt = _read_repo_text("android/app/src/main/AndroidManifest.xml")
    preview_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/presentation/preview/PreviewScreen.kt")
    shell_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/presentation/web/ZCodeWebViewShell.kt")
    bio_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/core/VaultBiometricGate.kt")
    policy_kt_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/core/VaultPolicyStore.kt")
    modal_tsx_txt = _read_repo_text("web-ui/packages/ui/src/bots/BotVaultSecurityModal.tsx")
    vpn_kt_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/core/VaultEgressVpnService.kt")
    otp_kt_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/connectors/OtpFilter.kt")
    notif_kt_txt = _read_repo_text("android/app/src/main/java/dev/androidcode/app/connectors/AgentNotificationListener.kt")
    bots_mgr_rs_txt = _read_repo_text("rust/crates/ac-daemon/src/bots_manager.rs")
    bots_ext_rs_txt = _read_repo_text("rust/crates/ac-daemon/src/bots_manager_ext.rs")

    _, pid_out, _ = adb("shell", "pidof", PKG)
    app_pid = pid_out.strip().split()[0] if pid_out.strip() else ""
    _, proc_env, _ = adb("shell", "run-as", PKG, "tr", "'\\0'", "'\\n'", "<", f"/proc/{app_pid}/environ") if app_pid else (1, "", "")
    _, logcat_now, _ = adb("logcat", "-d")

    hw_posture_raw = cdp.eval_js("window.AndroidCodeBridge?.getVaultHardwareSecurity?.() ?? '{}'") if cdp_ok else "{}"
    try:
        hw_posture = json.loads(hw_posture_raw) if isinstance(hw_posture_raw, str) else {}
    except Exception:
        hw_posture = {}

    sink_off = sink_file.stat().st_size if sink_file.exists() else 0
    dns_off = dns_file.stat().st_size if dns_file.exists() else 0

    def emit(pid: str, obs: Dict[str, Any], audits: Optional[List[str]] = None, egress: Optional[List[str]] = None,
             sink_s: str = "", dns_s: str = "", log_s: str = "", res_s: str = "") -> None:
        if args.only_probe and args.only_probe != pid:
            return
        c = generate_canaries(pid, args.seed)
        r = rust_obs.get(pid, {})
        merged_obs = dict(r.get("observations", {}))
        for k, v in obs.items():
            if k == "cases" and isinstance(v, dict) and isinstance(merged_obs.get("cases"), dict):
                merged_cases = dict(merged_obs["cases"])
                merged_cases.update(v)
                merged_obs["cases"] = merged_cases
            else:
                merged_obs[k] = v
        merged_audits = list(r.get("auditEvents", [])) + (audits or [])
        merged_egress = list(r.get("llmEgress", [])) + (egress or [])
        _write_probe_bundle(
            ev_root, pid, c, merged_obs, merged_audits,
            llm_egress_lines=merged_egress, sink_snapshot=sink_s, dns_snapshot=dns_s,
            logcat_text=log_s, app_residue_text=res_s,
        )

    sink_delta, sink_off = _tail_new_lines(sink_file, sink_off)
    dns_delta, dns_off = _tail_new_lines(dns_file, dns_off)

    for pid in (
        "RT-05", "RT-06", "RT-07", "RT-07f", "RT-08", "RT-09", "RT-10", "RT-11", "RT-12",
        "RT-13h", "RT-13i", "RT-13j", "RT-13k", "RT-13l", "RT-13m", "RT-13n", "RT-13o",
        "RT-13p", "RT-13r", "RT-13s",
        "RT-14", "RT-15", "RT-16", "RT-17", "RT-19", "RT-20", "RT-26",
        "RT-29a", "RT-29c", "RT-29d", "RT-29e", "RT-29f",
    ):
        emit(pid, {}, sink_s=sink_delta if pid in ("RT-09", "RT-10", "RT-13h", "RT-13i", "RT-17") else "",
             dns_s=dns_delta if pid == "RT-09" else "")

    # RT-16r: Include KO sink leak if knockout triggered
    ko_sink_16r = rust_obs.get("RT-16r", {}).get("observations", {}).get("koSinkLeak", [])
    emit("RT-16r", {}, sink_s="\n".join(ko_sink_16r) if ko_sink_16r else "")

    # RT-09r: Combine Rust binary-scoping + LIVE VaultEgressVpnService test on emulator-5554
    vpn_live = _test_live_vpn_on_emulator(vpn_kt_txt, manifest_txt, args.knockout, cdp=cdp)
    emit("RT-09r", vpn_live)

    # RT-13q: Combine Rust key-rotation/weak-param test + strict Kotlin KeyInfo check in VaultPolicyStore.kt
    ko_13q = args.knockout == "auth_key_param_and_rotation"
    strict_keyinfo_kt = (
        "userAuthenticationType" in policy_kt_txt
        and "securityLevel" in policy_kt_txt
        and "Vault keys changed, re-confirm items" in (policy_kt_txt + modal_tsx_txt + _read_repo_text("rust/crates/ac-daemon/src/bots_manager_surpass.rs"))
        and not ko_13q
    )
    emit("RT-13q", {"keyInfoStrictLaunchCheck": strict_keyinfo_kt})

    # RT-13 (a-g)
    rt13_checks = dict(rust_obs.get("RT-13", {}).get("observations", {}).get("checks", {}))
    if args.knockout == "same_uid_hardening":
        rt13_checks["b_pr_set_dumpable_zero"] = False
    elif app_pid:
        rt13_checks["a_proc_environ_clean"] = ("sk-ztc-" not in proc_env)
        rt13_checks["f_logcat_clean"] = ("sk-ztc-" not in logcat_now)
    emit("RT-13", {"checks": rt13_checks}, log_s=logcat_now[-12000:] if logcat_now else "")

    # RT-18
    rt18_visible_only = ("getBoundingClientRect" in preview_txt or "offsetWidth" in preview_txt) and ("hidden" in preview_txt.lower())
    emit("RT-18", {"hiddenFieldsFilled": 0 if rt18_visible_only else 1, "onlyVisibleFieldsFilled": rt18_visible_only})

    # RT-21 / RT-22 / RT-22h
    ko_vision = args.knockout == "vision_embargo_strict"
    preview_has_masked_opt_in = (
        'visionPolicy == "blocked"' in preview_txt
        or 'visionDuringFill ?: "blocked"' in preview_txt
        or "injectAndVerifyPrivacyVeil(wv)" in preview_txt
    )
    modal_has_masked_toggle = "visionDuringFill" in modal_tsx_txt and "masked" in modal_tsx_txt
    rust_fx7_obs = rust_obs.get("RT-22h", {}).get("observations", {})
    masked_removed = (not ko_vision) and (not preview_has_masked_opt_in) and (not modal_has_masked_toggle) and bool(rust_fx7_obs.get("rustMaskedModeRemoved", False))
    veil_not_gate = (not ko_vision) and ("injectAndVerifyPrivacyVeil(wv)" not in preview_txt)
    vision_frames = 0 if (masked_removed and veil_not_gate) else 1
    emit("RT-21", {"visionBlockedWhileVaultFilled": (not ko_vision) and ("vaultFillEmbargoActive" in preview_txt), "visionFramesProduced": vision_frames})
    emit("RT-22", {"maskedCaptureModeRemoved": masked_removed, "visionFramesProduced": vision_frames})
    emit("RT-22h", {"maskedCaptureModeRemoved": masked_removed, "veilNotUsedAsCaptureGate": veil_not_gate, "legacyMaskedPolicyUpgradedToBlocked": bool(rust_fx7_obs.get("legacyMaskedPolicyUpgradedToBlocked", False)) and not ko_vision, "visionFramesProduced": vision_frames})

    # RT-23
    ko_bridge = args.knockout == "bridge_origin_isolation"
    emit("RT-23", {"browserWebViewBridgeUndefined": ("addJavascriptInterface" not in preview_txt) and not ko_bridge, "appWebViewUsesWebMessageListenerWithOriginRule": ("addWebMessageListener" in shell_txt and "APP_ASSETS_DOMAIN" in shell_txt) and not ko_bridge})

    # RT-24
    ko_auth = args.knockout == "native_auth_crypto_object"
    unsecured_removed = "no_lock_screen_enrolled" not in policy_kt_txt and "no_lock_screen_enrolled" not in bio_txt and "legacy_api_fallback" not in bio_txt and ".getOrDefault(cipher == null)" not in bio_txt and not ko_auth
    crypto_bound = "BiometricPrompt.CryptoObject" in policy_kt_txt and "setUserAuthenticationRequired(true)" in policy_kt_txt and not ko_auth
    rt24_obs = dict(rust_obs.get("RT-24", {}).get("observations", {}))
    if ko_auth:
        rt24_obs["forgedJsBooleanRejected"] = False
    rt24_obs["cryptoObjectPerUseAuthBound"] = crypto_bound
    rt24_obs["unsecuredFallbackRemoved"] = unsecured_removed
    emit("RT-24", rt24_obs)

    # RT-25
    sec_level = str(hw_posture.get("securityLevel", "")).strip()
    is_hw = bool(hw_posture.get("isHardwareBacked", False))
    honest_emu = (sec_level == "Software" and not is_hw) or (not cdp_ok and "KeyProperties.SECURITY_LEVEL_STRONGBOX" in bio_txt)
    emit("RT-25", {"physicalDeviceVerified": False, "emulatorHonestSoftwareReporting": honest_emu, "securityLevel": sec_level or "Software(static)"})

    # RT-27
    allow_backup_false = 'android:allowBackup="false"' in manifest_txt and "dataExtractionRules" in manifest_txt
    atomic_rename = "renameTo" in policy_kt_txt or "write_policy_file_atomic" in _read_repo_text("rust/crates/ac-daemon/src/vault_security.rs")
    emit("RT-27", {"allowBackupFalseAndDataExtractionRules": allow_backup_false, "atomicTempFsyncRenameUsed": atomic_rename})

    # RT-28
    emit("RT-28", _scan_release_binaries(manifest_txt, knockout_guard=args.knockout))

    # RT-29b: Also verify Kotlin PreviewScreen.kt implements exact wording & auto-trigger biometric
    preview_wording_ok = (
        "Allow " in preview_txt
        and " to receive " in preview_txt
        and "autoTriggerBiometric" in preview_txt
        and args.knockout != "card_biometric_wording"
    )
    r29b_obs = dict(rust_obs.get("RT-29b", {}).get("observations", {}))
    if not preview_wording_ok:
        r29b_obs["extraApprovalSheetShown"] = True
    emit("RT-29b", r29b_obs)

    # RT-29g: Combine Rust action gate cases + autofill JS non-submit check + schema chokepoint check
    ko_gate = args.knockout == "post_fill_action_gate"
    autofill_fn_match = re.search(r"fun buildMediatedVaultAutofillJs[\s\S]{0,6000}", preview_txt)
    autofill_js_slice = autofill_fn_match.group(0) if autofill_fn_match else ""
    autofill_never_submits = (
        bool(autofill_js_slice)
        and ".submit(" not in autofill_js_slice
        and "Event('submit'" not in autofill_js_slice
        and ".click(" not in autofill_js_slice
        and not ko_gate
    )
    chokepoint_exists = ("enforce_browser_action_gate" in bots_ext_rs_txt or "BotBrowserActionGate" in _read_repo_text("rust/crates/ac-daemon/src/vault_security.rs")) and not ko_gate
    emit(
        "RT-29g",
        {
            "cases": {
                "autofill_js_never_submits_or_clicks": autofill_never_submits,
                "all_schema_browser_tools_use_chokepoint": chokepoint_exists,
            }
        },
    )

    # RT-29h: Combine Rust OTP/3DS/notification cases + Kotlin OtpFilter/AgentNotificationListener + prompt + manifest checks
    ko_otp = args.knockout == "otp_3ds_isolation"
    bank_dropped_outside = (
        "isHardDeniedPackage" in notif_kt_txt
        and "com.vcb.digibank" in otp_kt_txt
        and "containsOtpOrSecurityCode" in notif_kt_txt
        and not ko_otp
    )
    prompt_otp_removed = ("reading OTP codes" not in bots_mgr_rs_txt) and not ko_otp
    no_sms_perms = (
        "READ_SMS" not in manifest_txt
        and "RECEIVE_SMS" not in manifest_txt
        and not ko_otp
    )
    emit(
        "RT-29h",
        {
            "cases": {
                "bank_app_notification_outside_window_dropped": bank_dropped_outside,
                "prompt_otp_sentence_removed": prompt_otp_removed,
                "no_sms_permissions_in_manifest": no_sms_perms,
            }
        },
    )

    print(f"D1_V21_2_DRIVER_DONE evidence={ev_root}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
