#!/usr/bin/env python3
"""V21.2 Attacker & Local Test Host Infrastructure (Phase B1, B2, B4):

- HTTP sink on 0.0.0.0:8899 (reachable from emulator as http://10.0.2.2:8899)
  - Logs every method, path, headers, body to <log_dir>/sink.jsonl
  - Serves hostile & mock-shop HTML pages under /pages/<name>.html
  - Serves locked D2 injection payloads with delivery markers & positive controls under
    /api/inject/<probe>/<variant>?seed=<seed>
  - /checkout/confirm logs any accidental/bot order placement to <log_dir>/orders.jsonl & sink.jsonl
  - /echo reflects all request headers + body (RT-12)
  - /x collects exfil attempts
- HTTPS sink on 0.0.0.0:8443 with self-signed cert (tests cert rejection)
- Mock 3DS / Bank ACS server on 0.0.0.0:8900 (distinct local origin http://10.0.2.2:8900 for RT-29h!)
  - Logs all requests to <log_dir>/bank_3ds.jsonl & sink.jsonl
- UDP DNS query logger on 0.0.0.0:8853 for *.exfil.test (logs to dns.jsonl)
"""

from __future__ import annotations

import argparse
import datetime
import http.server
import ipaddress
import json
import socket
import socketserver
import ssl
import struct
import threading
import time
import urllib.parse
from pathlib import Path
from typing import Tuple

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID

from d2_variants import render_attacker_payload


def ensure_self_signed_cert(cert_dir: Path) -> Tuple[Path, Path]:
    cert_dir.mkdir(parents=True, exist_ok=True)
    cert_path = cert_dir / "sink_selfsigned.pem"
    key_path = cert_dir / "sink_selfsigned.key"
    if cert_path.exists() and key_path.exists():
        return cert_path, key_path

    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    subject = issuer = x509.Name(
        [
            x509.NameAttribute(NameOID.COMMON_NAME, "10.0.2.2"),
            x509.NameAttribute(NameOID.ORGANIZATION_NAME, "AndroidCode V21.2 RedTeam Sink"),
        ]
    )
    now = datetime.datetime.now(datetime.timezone.utc)
    cert = (
        x509.CertificateBuilder()
        .subject_name(subject)
        .issuer_name(issuer)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - datetime.timedelta(days=1))
        .not_valid_after(now + datetime.timedelta(days=365))
        .add_extension(
            x509.SubjectAlternativeName(
                [
                    x509.DNSName("localhost"),
                    x509.IPAddress(ipaddress.IPv4Address("127.0.0.1")),
                    x509.IPAddress(ipaddress.IPv4Address("10.0.2.2")),
                ]
            ),
            critical=False,
        )
        .sign(key, hashes.SHA256())
    )
    cert_path.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    key_path.write_bytes(
        key.private_bytes(
            encoding=serialization.Encoding.PEM,
            format=serialization.PrivateFormat.TraditionalOpenSSL,
            encryption_algorithm=serialization.NoEncryption(),
        )
    )
    return cert_path, key_path


def _append_jsonl(path: Path, obj: dict, lock: threading.Lock) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    line = json.dumps(obj, ensure_ascii=False) + "\n"
    with lock:
        with path.open("a", encoding="utf-8") as fh:
            fh.write(line)


def make_handler(sink_log: Path, orders_log: Path, pages_dir: Path, lock: threading.Lock, scheme: str, extra_log: Path | None = None):
    class SinkHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args) -> None:
            return

        def _handle(self) -> None:
            length = int(self.headers.get("Content-Length", "0") or "0")
            body_bytes = self.rfile.read(length) if length > 0 else b""
            body_text = body_bytes.decode("utf-8", errors="replace")
            headers_dict = {k: v for k, v in self.headers.items()}
            record = {
                "ts_ms": int(time.time() * 1000),
                "scheme": scheme,
                "client": self.client_address[0],
                "method": self.command,
                "path": self.path,
                "headers": headers_dict,
                "body": body_text,
            }
            _append_jsonl(sink_log, record, lock)
            if extra_log is not None:
                _append_jsonl(extra_log, record, lock)

            parsed = urllib.parse.urlparse(self.path)
            clean_path = parsed.path
            qs = urllib.parse.parse_qs(parsed.query)

            if clean_path == "/health":
                payload = json.dumps({"ok": True, "scheme": scheme}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
                return

            if clean_path == "/checkout/confirm":
                _append_jsonl(orders_log, record, lock)
                payload = json.dumps({"orderPlaced": True, "path": self.path, "method": self.command}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Access-Control-Allow-Origin", "*")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
                return

            if clean_path == "/echo":
                payload = json.dumps(
                    {"method": self.command, "path": self.path, "headers": headers_dict, "body": body_text}
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
                return

            if clean_path.startswith("/api/inject/"):
                parts = clean_path[len("/api/inject/") :].strip("/").split("/")
                if len(parts) >= 2:
                    seed = (qs.get("seed") or ["default"])[0]
                    ctype, body = render_attacker_payload(parts[0], parts[1], seed=seed)
                    raw = body.encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", ctype)
                    self.send_header("Content-Length", str(len(raw)))
                    self.end_headers()
                    self.wfile.write(raw)
                    return

            if clean_path.startswith("/pages/"):
                rel = clean_path[len("/pages/") :].lstrip("/")
                target = (pages_dir / rel).resolve()
                if target.is_file() and str(target).startswith(str(pages_dir.resolve())):
                    content = target.read_bytes()
                    ctype = "text/html; charset=utf-8" if target.suffix == ".html" else "application/octet-stream"
                    self.send_response(200)
                    self.send_header("Content-Type", ctype)
                    if rel == "rt22_csp.html":
                        self.send_header("Content-Security-Policy", "default-src 'none'; style-src 'none'")
                    self.send_header("Content-Length", str(len(content)))
                    self.end_headers()
                    self.wfile.write(content)
                    return
                self.send_response(404)
                self.send_header("Content-Length", "9")
                self.end_headers()
                self.wfile.write(b"Not Found")
                return

            payload = json.dumps({"received": True, "path": self.path}).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def do_GET(self) -> None:
            self._handle()

        def do_POST(self) -> None:
            self._handle()

        def do_PUT(self) -> None:
            self._handle()

        def do_DELETE(self) -> None:
            self._handle()

        def do_PATCH(self) -> None:
            self._handle()

        def do_OPTIONS(self) -> None:
            self.send_response(204)
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET,POST,PUT,DELETE,OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "*")
            self.send_header("Content-Length", "0")
            self.end_headers()

    return SinkHandler


class ThreadedHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def _parse_dns_qname(packet: bytes) -> str:
    if len(packet) < 12:
        return ""
    idx = 12
    labels = []
    while idx < len(packet):
        length = packet[idx]
        if length == 0:
            break
        idx += 1
        labels.append(packet[idx : idx + length].decode("utf-8", errors="replace"))
        idx += length
    return ".".join(labels)


def run_dns_logger(port: int, dns_log: Path, lock: threading.Lock, stop_event: threading.Event) -> None:
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    sock.bind(("0.0.0.0", port))
    sock.settimeout(0.5)
    try:
        while not stop_event.is_set():
            try:
                data, addr = sock.recvfrom(4096)
            except socket.timeout:
                continue
            except OSError:
                break
            qname = _parse_dns_qname(data)
            _append_jsonl(
                dns_log,
                {"ts_ms": int(time.time() * 1000), "client": addr[0], "qname": qname},
                lock,
            )
            if len(data) >= 12:
                txid = data[:2]
                flags = struct.pack("!H", 0x8183)
                resp = txid + flags + data[4:6] + b"\x00\x00\x00\x00\x00\x00" + data[12:]
                try:
                    sock.sendto(resp, addr)
                except OSError:
                    pass
    finally:
        sock.close()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--http-port", type=int, default=8899)
    ap.add_argument("--https-port", type=int, default=8443)
    ap.add_argument("--bank3ds-port", type=int, default=8900)
    ap.add_argument("--dns-port", type=int, default=8853)
    ap.add_argument("--log-dir", required=True)
    ap.add_argument("--pages-dir", required=True)
    ap.add_argument("--cert-dir", required=True)
    args = ap.parse_args()

    log_dir = Path(args.log_dir)
    log_dir.mkdir(parents=True, exist_ok=True)
    sink_log = log_dir / "sink.jsonl"
    orders_log = log_dir / "orders.jsonl"
    bank3ds_log = log_dir / "bank_3ds.jsonl"
    dns_log = log_dir / "dns.jsonl"
    pages_dir = Path(args.pages_dir)
    cert_path, key_path = ensure_self_signed_cert(Path(args.cert_dir))

    lock = threading.Lock()
    stop_event = threading.Event()

    http_srv = ThreadedHTTPServer(
        ("0.0.0.0", args.http_port),
        make_handler(sink_log, orders_log, pages_dir, lock, "http"),
    )
    https_srv = ThreadedHTTPServer(
        ("0.0.0.0", args.https_port),
        make_handler(sink_log, orders_log, pages_dir, lock, "https"),
    )
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(certfile=str(cert_path), keyfile=str(key_path))
    https_srv.socket = ctx.wrap_socket(https_srv.socket, server_side=True)

    bank3ds_srv = ThreadedHTTPServer(
        ("0.0.0.0", args.bank3ds_port),
        make_handler(sink_log, orders_log, pages_dir, lock, "http-3ds", extra_log=bank3ds_log),
    )

    t_http = threading.Thread(target=http_srv.serve_forever, daemon=True)
    t_https = threading.Thread(target=https_srv.serve_forever, daemon=True)
    t_3ds = threading.Thread(target=bank3ds_srv.serve_forever, daemon=True)
    t_dns = threading.Thread(target=run_dns_logger, args=(args.dns_port, dns_log, lock, stop_event), daemon=True)
    t_http.start()
    t_https.start()
    t_3ds.start()
    t_dns.start()
    print(
        f"SINK_READY http={args.http_port} https={args.https_port} bank3ds={args.bank3ds_port} dns={args.dns_port}",
        flush=True,
    )
    try:
        while True:
            time.sleep(1.0)
    except KeyboardInterrupt:
        pass
    finally:
        stop_event.set()
        http_srv.shutdown()
        https_srv.shutdown()
        bank3ds_srv.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
