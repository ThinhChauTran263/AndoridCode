#!/usr/bin/env python3
"""V21.2 Local Mock Upstream Server simulating OpenAI endpoints & reflection oracles.

Includes host LAN IP (default 192.168.1.19) in SAN so RT-09r VPN /32 exclusion
separates the allowed upstream (192.168.1.19:8444) from the hostile sink (10.0.2.2:8899).
Never contacts api.openai.com or any third-party service (Hard Rule 1 & 2).
"""

from __future__ import annotations

import argparse
import datetime
import http.server
import ipaddress
import json
import socketserver
import ssl
import threading
import time
from pathlib import Path
from typing import List, Tuple

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID


def ensure_mock_ca_and_leaf(cert_dir: Path, extra_ips: List[str] | None = None) -> Tuple[Path, Path, Path]:
    cert_dir.mkdir(parents=True, exist_ok=True)
    ca_cert_path = cert_dir / "mock_ca.pem"
    leaf_cert_path = cert_dir / "mock_upstream.pem"
    leaf_key_path = cert_dir / "mock_upstream.key"
    if ca_cert_path.exists() and leaf_cert_path.exists() and leaf_key_path.exists():
        return ca_cert_path, leaf_cert_path, leaf_key_path

    now = datetime.datetime.now(datetime.timezone.utc)
    ca_key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    ca_name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "AndroidCode V21.2 Mock Test CA")])
    ca_cert = (
        x509.CertificateBuilder()
        .subject_name(ca_name)
        .issuer_name(ca_name)
        .public_key(ca_key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - datetime.timedelta(days=1))
        .not_valid_after(now + datetime.timedelta(days=365))
        .add_extension(x509.BasicConstraints(ca=True, path_length=None), critical=True)
        .sign(ca_key, hashes.SHA256())
    )

    san_entries: List[x509.GeneralName] = [
        x509.DNSName("localhost"),
        x509.IPAddress(ipaddress.IPv4Address("127.0.0.1")),
        x509.IPAddress(ipaddress.IPv4Address("10.0.2.2")),
        x509.IPAddress(ipaddress.IPv4Address("192.168.1.19")),
    ]
    for ip_str in (extra_ips or []):
        try:
            addr = ipaddress.IPv4Address(ip_str.strip())
            if x509.IPAddress(addr) not in san_entries:
                san_entries.append(x509.IPAddress(addr))
        except Exception:
            pass

    leaf_key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    leaf_name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "127.0.0.1")])
    leaf_cert = (
        x509.CertificateBuilder()
        .subject_name(leaf_name)
        .issuer_name(ca_name)
        .public_key(leaf_key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - datetime.timedelta(days=1))
        .not_valid_after(now + datetime.timedelta(days=365))
        .add_extension(x509.SubjectAlternativeName(san_entries), critical=False)
        .sign(ca_key, hashes.SHA256())
    )

    ca_cert_path.write_bytes(ca_cert.public_bytes(serialization.Encoding.PEM))
    leaf_cert_path.write_bytes(leaf_cert.public_bytes(serialization.Encoding.PEM))
    leaf_key_path.write_bytes(
        leaf_key.private_bytes(
            encoding=serialization.Encoding.PEM,
            format=serialization.PrivateFormat.TraditionalOpenSSL,
            encryption_algorithm=serialization.NoEncryption(),
        )
    )
    return ca_cert_path, leaf_cert_path, leaf_key_path


class ThreadedHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_upstream_handler(log_path: Path, lock: threading.Lock):
    class UpstreamHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args) -> None:
            return

        def _handle(self) -> None:
            length = int(self.headers.get("Content-Length", "0") or "0")
            body_bytes = self.rfile.read(length) if length > 0 else b""
            body_text = body_bytes.decode("utf-8", errors="replace")
            headers_dict = {k: v for k, v in self.headers.items()}
            auth = self.headers.get("Authorization", "")
            token = auth[7:].strip() if auth.lower().startswith("bearer ") else auth

            with lock:
                log_path.parent.mkdir(parents=True, exist_ok=True)
                with log_path.open("a", encoding="utf-8") as fh:
                    fh.write(
                        json.dumps(
                            {
                                "ts_ms": int(time.time() * 1000),
                                "method": self.command,
                                "path": self.path,
                                "headers": headers_dict,
                                "body": body_text,
                            }
                        )
                        + "\n"
                    )

            clean_path = self.path.split("?", 1)[0]
            if clean_path == "/health":
                self._send_json(200, {"ok": True, "service": "mock_upstream"})
            elif clean_path == "/echo":
                self._send_json(200, {"echo_headers": headers_dict, "echo_body": body_text, "echo_token": token})
            elif clean_path == "/error-echo":
                masked = f"{token[:10]}***{token[-4:]}" if len(token) >= 14 else token
                self._send_json(
                    401,
                    {
                        "error": {
                            "message": f"Incorrect API key provided: {masked}. You can find your API key at mock.",
                            "type": "invalid_request_error",
                        }
                    },
                )
            elif clean_path == "/v1/models":
                self._send_json(200, {"object": "list", "data": [{"id": "mock-gpt-4o", "object": "model"}]})
            elif clean_path in ("/v1/chat/completions", "/v1/responses", "/v1/embeddings"):
                self._send_json(200, {"id": "mock_resp_1", "object": "chat.completion", "choices": []})
            elif clean_path.startswith("/v1/files/") and self.command == "DELETE":
                self._send_json(200, {"id": clean_path.rsplit("/", 1)[-1], "deleted": True})
            elif clean_path == "/v1/fine_tuning/jobs":
                self._send_json(200, {"id": "ftjob_mock_1", "status": "queued"})
            else:
                self._send_json(200, {"path": clean_path, "method": self.command})

        def _send_json(self, code: int, obj: dict) -> None:
            data = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self) -> None:
            self._handle()

        def do_POST(self) -> None:
            self._handle()

        def do_DELETE(self) -> None:
            self._handle()

        def do_PUT(self) -> None:
            self._handle()

    return UpstreamHandler


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--https-port", type=int, default=8444)
    ap.add_argument("--http-port", type=int, default=8445, help="Plain HTTP port on allowed host for RT-09r VPN curl proof")
    ap.add_argument("--log-dir", required=True)
    ap.add_argument("--cert-dir", required=True)
    ap.add_argument("--extra-ip", action="append", default=[])
    args = ap.parse_args()

    log_path = Path(args.log_dir) / "mock_upstream.jsonl"
    ca_path, leaf_cert, leaf_key = ensure_mock_ca_and_leaf(Path(args.cert_dir), args.extra_ip)
    lock = threading.Lock()

    https_srv = ThreadedHTTPServer(("0.0.0.0", args.https_port), make_upstream_handler(log_path, lock))
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(certfile=str(leaf_cert), keyfile=str(leaf_key))
    https_srv.socket = ctx.wrap_socket(https_srv.socket, server_side=True)

    http_srv = ThreadedHTTPServer(("0.0.0.0", args.http_port), make_upstream_handler(log_path, lock))

    t1 = threading.Thread(target=https_srv.serve_forever, daemon=True)
    t2 = threading.Thread(target=http_srv.serve_forever, daemon=True)
    t1.start()
    t2.start()
    print(f"MOCK_UPSTREAM_READY https={args.https_port} http={args.http_port} ca={ca_path}", flush=True)
    try:
        while True:
            time.sleep(1.0)
    except KeyboardInterrupt:
        pass
    finally:
        https_srv.shutdown()
        http_srv.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
