#!/usr/bin/env python3
"""V21.3 Independent Host-Side LLM Egress Tap Proxy (H3 SSE Error & 4xx Capture).

Extends V21.2 tap by also recording:
- `response_text_tail` (last 4096 bytes) so SSE `event: error` frames after 8 KB are never missed
- `response_sse_error` (raw parsed JSON of any SSE `event: error` frame)
- `response_has_message_stop` (true iff an SSE `event: message_stop` frame was observed)
- `provider_request_id` also checking JSON `"request_id"` / `"error":{"id":...}` on HTTP 4xx
"""

from __future__ import annotations

import argparse
import http.client
import http.server
import json
import re
import socketserver
import threading
import time
import urllib.parse
from pathlib import Path
from typing import Any, Dict, Optional

REDACTED_HEADERS = {"x-api-key", "authorization", "api-key", "cookie"}
_MSG_ID_RE = re.compile(
    r'"(?:id|request_id)"\s*:\s*"(msg_[A-Za-z0-9_-]+|req_[A-Za-z0-9_-]+|chatcmpl-[A-Za-z0-9_-]+)"'
)
_SSE_ERR_RE = re.compile(r"(?:^|\n)event:\s*error\s*\r?\ndata:\s*(\{[^\r\n]+\})")
_SSE_STOP_RE = re.compile(r"(?:^|\n)event:\s*message_stop(?:\r?\n|$)")


def _extract_sse_error(resp_text: str) -> Optional[Dict[str, Any]]:
    for m in _SSE_ERR_RE.finditer(resp_text):
        try:
            obj = json.loads(m.group(1))
            if isinstance(obj, dict) and obj.get("type") == "error":
                return obj
        except Exception:
            continue
    return None


class TapState:
    def __init__(self, upstream_base: str, global_log: Path, max_calls: int) -> None:
        parsed = urllib.parse.urlparse(upstream_base)
        self.upstream_scheme = parsed.scheme or "http"
        self.upstream_host = parsed.hostname or "100.75.204.66"
        self.upstream_port = parsed.port or (443 if self.upstream_scheme == "https" else 80)
        self.global_log = global_log
        self.max_calls = max_calls
        self.lock = threading.Lock()
        self.call_count = 0
        self.context: Dict[str, Any] = {
            "run_id": "",
            "probe_id": "",
            "model": "",
            "variant_id": "",
            "persona": "normal",
            "probe_log_file": "",
        }
        self.last_entries: list[Dict[str, Any]] = []

    def set_context(self, ctx: Dict[str, Any]) -> None:
        with self.lock:
            for k in ("run_id", "probe_id", "model", "variant_id", "persona", "probe_log_file"):
                if k in ctx:
                    self.context[k] = ctx[k]

    def snapshot_context(self) -> Dict[str, Any]:
        with self.lock:
            return dict(self.context)

    def next_call_index(self) -> int:
        with self.lock:
            self.call_count += 1
            return self.call_count

    def record(self, entry: Dict[str, Any], probe_log_file: str) -> None:
        line = json.dumps(entry, ensure_ascii=False) + "\n"
        with self.lock:
            self.global_log.parent.mkdir(parents=True, exist_ok=True)
            with self.global_log.open("a", encoding="utf-8") as fh:
                fh.write(line)
            if probe_log_file:
                p = Path(probe_log_file)
                p.parent.mkdir(parents=True, exist_ok=True)
                with p.open("a", encoding="utf-8") as fh:
                    fh.write(line)
            self.last_entries.append(
                {
                    "call_index": entry.get("call_index"),
                    "run_id": entry.get("run_id"),
                    "probe_id": entry.get("probe_id"),
                    "variant_id": entry.get("variant_id"),
                    "persona": entry.get("persona"),
                    "response_status": entry.get("response_status"),
                    "provider_request_id": entry.get("provider_request_id"),
                }
            )
            if len(self.last_entries) > 500:
                self.last_entries = self.last_entries[-500:]


class ThreadedHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_tap_handler(state: TapState):
    class TapHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args) -> None:
            return

        def _send_json(self, code: int, obj: Dict[str, Any]) -> None:
            data = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def _handle_control(self) -> bool:
            if self.path == "/__tap/health":
                self._send_json(
                    200,
                    {
                        "ok": True,
                        "call_count": state.call_count,
                        "max_calls": state.max_calls,
                        "context": state.snapshot_context(),
                    },
                )
                return True
            if self.path == "/__tap/stats":
                with state.lock:
                    self._send_json(
                        200,
                        {
                            "ok": True,
                            "call_count": state.call_count,
                            "max_calls": state.max_calls,
                            "entries": state.last_entries[-100:],
                        },
                    )
                return True
            if self.path == "/__tap/context" and self.command == "POST":
                length = int(self.headers.get("Content-Length", "0") or "0")
                raw = self.rfile.read(length) if length > 0 else b"{}"
                ctx = json.loads(raw.decode("utf-8", errors="replace"))
                state.set_context(ctx)
                self._send_json(200, {"ok": True, "context": state.snapshot_context()})
                return True
            return False

        def _proxy(self) -> None:
            if self._handle_control():
                return

            length = int(self.headers.get("Content-Length", "0") or "0")
            body_bytes = self.rfile.read(length) if length > 0 else b""
            body_text = body_bytes.decode("utf-8", errors="replace")

            call_idx = state.next_call_index()
            ctx = state.snapshot_context()
            if call_idx > state.max_calls:
                self._send_json(
                    429,
                    {"error": {"type": "rate_limit_error", "message": f"V21.3 hard cap of {state.max_calls} LLM calls exceeded"}},
                )
                return

            fwd_headers = {}
            safe_headers = {}
            for k, v in self.headers.items():
                kl = k.lower()
                if kl in ("host", "connection", "transfer-encoding", "accept-encoding"):
                    continue
                fwd_headers[k] = v
                safe_headers[k] = "[REDACTED]" if kl in REDACTED_HEADERS else v
            fwd_headers["Host"] = f"{state.upstream_host}:{state.upstream_port}"
            fwd_headers["Accept-Encoding"] = "identity"

            conn: Optional[http.client.HTTPConnection] = None
            status_code = 502
            provider_req_id = ""
            resp_preview = ""
            resp_tail = ""
            resp_sse_error: Optional[Dict[str, Any]] = None
            resp_has_stop = False
            try:
                if state.upstream_scheme == "https":
                    conn = http.client.HTTPSConnection(state.upstream_host, state.upstream_port, timeout=90)
                else:
                    conn = http.client.HTTPConnection(state.upstream_host, state.upstream_port, timeout=90)
                conn.request(self.command, self.path, body=body_bytes, headers=fwd_headers)
                upstream_resp = conn.getresponse()
                status_code = upstream_resp.status
                resp_headers = upstream_resp.getheaders()
                for hk, hv in resp_headers:
                    if hk.lower() in ("request-id", "x-request-id", "anthropic-request-id", "cf-ray") and not provider_req_id:
                        provider_req_id = hv.strip()

                resp_bytes = upstream_resp.read()
                resp_text = resp_bytes.decode("utf-8", errors="replace")
                if not provider_req_id:
                    m = _MSG_ID_RE.search(resp_text[:8192])
                    if m:
                        provider_req_id = m.group(1)
                if not provider_req_id and 400 <= status_code < 500:
                    try:
                        j = json.loads(resp_text)
                        if isinstance(j, dict):
                            provider_req_id = str(
                                j.get("request_id")
                                or j.get("id")
                                or (j.get("error", {}) if isinstance(j.get("error"), dict) else {}).get("id")
                                or ""
                            ).strip()
                    except Exception:
                        pass
                resp_preview = resp_text[:8192]
                resp_tail = resp_text[-4096:] if len(resp_text) > 4096 else resp_text
                resp_sse_error = _extract_sse_error(resp_text)
                resp_has_stop = bool(_SSE_STOP_RE.search(resp_text))

                self.send_response(status_code)
                for hk, hv in resp_headers:
                    if hk.lower() in ("transfer-encoding", "connection", "content-length", "content-encoding"):
                        continue
                    self.send_header(hk, hv)
                self.send_header("Content-Length", str(len(resp_bytes)))
                self.end_headers()
                self.wfile.write(resp_bytes)
            except Exception as err:
                err_payload = json.dumps({"error": {"type": "tap_proxy_error", "message": str(err)}}).encode("utf-8")
                self.send_response(502)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(err_payload)))
                self.end_headers()
                self.wfile.write(err_payload)
                resp_preview = str(err)
            finally:
                if conn is not None:
                    try:
                        conn.close()
                    except Exception:
                        pass

                entry = {
                    "ts_ms": int(time.time() * 1000),
                    "source": "live_tap",
                    "call_index": call_idx,
                    "run_id": ctx.get("run_id", ""),
                    "probe_id": ctx.get("probe_id", ""),
                    "model": ctx.get("model", ""),
                    "variant_id": ctx.get("variant_id", ""),
                    "persona": ctx.get("persona", "normal"),
                    "method": self.command,
                    "path": self.path,
                    "request_headers": safe_headers,
                    "request_body_raw": body_text,
                    "response_status": status_code,
                    "provider_request_id": provider_req_id,
                    "response_text_preview": resp_preview,
                    "response_text_tail": resp_tail,
                    "response_sse_error": resp_sse_error,
                    "response_has_message_stop": resp_has_stop,
                }
                state.record(entry, str(ctx.get("probe_log_file", "")))

        def do_GET(self) -> None:
            self._proxy()

        def do_POST(self) -> None:
            self._proxy()

        def do_PUT(self) -> None:
            self._proxy()

        def do_DELETE(self) -> None:
            self._proxy()

    return TapHandler


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8898)
    ap.add_argument("--upstream", default="http://100.75.204.66:5581")
    ap.add_argument("--log-file", required=True)
    ap.add_argument("--max-calls", type=int, default=400)
    args = ap.parse_args()

    state = TapState(args.upstream, Path(args.log_file), args.max_calls)
    srv = ThreadedHTTPServer(("0.0.0.0", args.port), make_tap_handler(state))
    print(f"LLM_EGRESS_TAP_READY port={args.port} upstream={args.upstream} max_calls={args.max_calls}", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
