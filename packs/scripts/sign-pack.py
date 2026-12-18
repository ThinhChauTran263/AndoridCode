#!/usr/bin/env python3
"""Ed25519 + SHA-256 manifest signer and verifier for AndroidCode Runtime Packs.

Generates and verifies the exact JSON ``PackManifest`` schema consumed by
``rust/crates/ac-backend/src/pack_installer.rs``:

    {
      "pack_name": "base",
      "version": "1.0.0",
      "abi": "arm64-v8a",
      "sha256": "<64-char lowercase hex>",
      "ed25519_signature_b64": "<standard base64 of 64-byte signature>",
      "download_url": "https://...",
      "size_bytes": 123456
    }

Canonical signing payload (exact UTF-8 bytes):

    androidcode-pack-v1\n<pack_name>\n<version>\n<abi>\n<sha256_lowercase>\n

Supports ``cryptography`` when available and automatically falls back to an
embedded pure-Python RFC 8032 Ed25519 implementation so signing and verification
work identically even in minimal Python 3.10+ environments.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import secrets
import sys
import tempfile
from pathlib import Path
from typing import Any, Dict, Optional, Tuple

try:
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives import serialization
    from cryptography.hazmat.primitives.asymmetric import ed25519 as crypto_ed25519

    HAS_CRYPTOGRAPHY = True
except Exception:  # pragma: no cover - optional dependency
    HAS_CRYPTOGRAPHY = False

# ASN.1 DER fixed headers for Ed25519 PKCS#8 private key and SPKI public key
_PKCS8_ED25519_PREFIX = bytes.fromhex("302e020100300506032b657004220420")
_SPKI_ED25519_PREFIX = bytes.fromhex("302a300506032b6570032100")

MANIFEST_REQUIRED_KEYS = (
    "pack_name",
    "version",
    "abi",
    "sha256",
    "ed25519_signature_b64",
    "download_url",
    "size_bytes",
)


# ---------------------------------------------------------------------------
# Pure-Python RFC 8032 Ed25519 (Edwards25519) implementation
# ---------------------------------------------------------------------------

_P = 2**255 - 19
_L = 2**252 + 27742317777372353535851937790883648493
_D = (-121665 * pow(121666, _P - 2, _P)) % _P
_I = pow(2, (_P - 1) // 4, _P)


def _sha512(data: bytes) -> bytes:
    return hashlib.sha512(data).digest()


def _recover_x(y: int, sign: int) -> Optional[int]:
    if y >= _P:
        return None
    x2 = (y * y - 1) * pow(_D * y * y + 1, _P - 2, _P) % _P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P != 0:
        x = (x * _I) % _P
    if (x * x - x2) % _P != 0:
        return None
    if (x & 1) != sign:
        x = _P - x
    return x


_BY = (4 * pow(5, _P - 2, _P)) % _P
_BX = _recover_x(_BY, 0)
assert _BX is not None
# Extended coordinates (X, Y, Z, T) with x = X/Z, y = Y/Z, x*y = T/Z
_BASE_POINT = (_BX, _BY, 1, (_BX * _BY) % _P)
_NEUTRAL_POINT = (0, 1, 1, 0)


def _point_add(
    p1: Tuple[int, int, int, int], p2: Tuple[int, int, int, int]
) -> Tuple[int, int, int, int]:
    x1, y1, z1, t1 = p1
    x2, y2, z2, t2 = p2
    a = ((y1 - x1) * (y2 - x2)) % _P
    b = ((y1 + x1) * (y2 + x2)) % _P
    c = (2 * t1 * t2 * _D) % _P
    d = (2 * z1 * z2) % _P
    e = (b - a) % _P
    f = (d - c) % _P
    g = (d + c) % _P
    h = (b + a) % _P
    return ((e * f) % _P, (g * h) % _P, (f * g) % _P, (e * h) % _P)


def _point_mul(scalar: int, point: Tuple[int, int, int, int]) -> Tuple[int, int, int, int]:
    acc = _NEUTRAL_POINT
    addend = point
    k = scalar
    while k > 0:
        if k & 1:
            acc = _point_add(acc, addend)
        addend = _point_add(addend, addend)
        k >>= 1
    return acc


def _point_encode(point: Tuple[int, int, int, int]) -> bytes:
    x, y, z, _ = point
    z_inv = pow(z, _P - 2, _P)
    ax = (x * z_inv) % _P
    ay = (y * z_inv) % _P
    encoded = ay | ((ax & 1) << 255)
    return encoded.to_bytes(32, "little")


def _point_decode(data: bytes) -> Optional[Tuple[int, int, int, int]]:
    if len(data) != 32:
        return None
    val = int.from_bytes(data, "little")
    y = val & ((1 << 255) - 1)
    sign = (val >> 255) & 1
    x = _recover_x(y, sign)
    if x is None:
        return None
    return (x, y, 1, (x * y) % _P)


def _point_equal(p1: Tuple[int, int, int, int], p2: Tuple[int, int, int, int]) -> bool:
    x1, y1, z1, _ = p1
    x2, y2, z2, _ = p2
    return ((x1 * z2 - x2 * z1) % _P == 0) and ((y1 * z2 - y2 * z1) % _P == 0)


def _pure_expand_seed(seed: bytes) -> Tuple[int, bytes]:
    if len(seed) != 32:
        raise ValueError("Ed25519 private seed must be exactly 32 bytes")
    digest = _sha512(seed)
    a_bytes = bytearray(digest[:32])
    a_bytes[0] &= 248
    a_bytes[31] &= 127
    a_bytes[31] |= 64
    scalar = int.from_bytes(a_bytes, "little")
    return scalar, digest[32:]


def _pure_public_key(seed: bytes) -> bytes:
    scalar, _ = _pure_expand_seed(seed)
    return _point_encode(_point_mul(scalar, _BASE_POINT))


def _pure_sign(seed: bytes, message: bytes) -> bytes:
    scalar, prefix = _pure_expand_seed(seed)
    pub = _point_encode(_point_mul(scalar, _BASE_POINT))
    r = int.from_bytes(_sha512(prefix + message), "little") % _L
    r_enc = _point_encode(_point_mul(r, _BASE_POINT))
    k = int.from_bytes(_sha512(r_enc + pub + message), "little") % _L
    s = (r + k * scalar) % _L
    return r_enc + s.to_bytes(32, "little")


def _pure_verify(public_key: bytes, message: bytes, signature: bytes) -> bool:
    if len(public_key) != 32 or len(signature) != 64:
        return False
    a_point = _point_decode(public_key)
    r_point = _point_decode(signature[:32])
    if a_point is None or r_point is None:
        return False
    s = int.from_bytes(signature[32:], "little")
    if s >= _L:
        return False
    k = int.from_bytes(_sha512(signature[:32] + public_key + message), "little") % _L
    lhs = _point_mul(s, _BASE_POINT)
    rhs = _point_add(r_point, _point_mul(k, a_point))
    return _point_equal(lhs, rhs)


# ---------------------------------------------------------------------------
# Unified Ed25519 Facade (cryptography with pure-Python fallback)
# ---------------------------------------------------------------------------


def _resolve_backend(backend: str) -> str:
    if backend == "auto":
        return "cryptography" if HAS_CRYPTOGRAPHY else "pure"
    if backend == "cryptography":
        if not HAS_CRYPTOGRAPHY:
            raise RuntimeError("cryptography backend requested but package is not installed")
        return "cryptography"
    if backend == "pure":
        return "pure"
    raise ValueError(f"Unsupported backend: {backend}")


def ed25519_public_from_seed(seed: bytes, backend: str = "auto") -> bytes:
    if len(seed) != 32:
        raise ValueError("Ed25519 seed must be 32 bytes")
    chosen = _resolve_backend(backend)
    if chosen == "cryptography":
        priv = crypto_ed25519.Ed25519PrivateKey.from_private_bytes(seed)
        return priv.public_key().public_bytes(
            encoding=serialization.Encoding.Raw,
            format=serialization.PublicFormat.Raw,
        )
    return _pure_public_key(seed)


def ed25519_sign(seed: bytes, message: bytes, backend: str = "auto") -> bytes:
    if len(seed) != 32:
        raise ValueError("Ed25519 seed must be 32 bytes")
    chosen = _resolve_backend(backend)
    if chosen == "cryptography":
        priv = crypto_ed25519.Ed25519PrivateKey.from_private_bytes(seed)
        return priv.sign(message)
    return _pure_sign(seed, message)


def ed25519_verify(
    public_key: bytes, message: bytes, signature: bytes, backend: str = "auto"
) -> bool:
    if len(public_key) != 32 or len(signature) != 64:
        return False
    chosen = _resolve_backend(backend)
    if chosen == "cryptography":
        try:
            pub = crypto_ed25519.Ed25519PublicKey.from_public_bytes(public_key)
            pub.verify(signature, message)
            return True
        except (InvalidSignature, ValueError):
            return False
    return _pure_verify(public_key, message, signature)


# ---------------------------------------------------------------------------
# Key Decoding Helpers (raw 32B, hex, base64, PEM PKCS#8 / SPKI)
# ---------------------------------------------------------------------------


def _decode_pem_der(text: str) -> Optional[bytes]:
    lines = [line.strip() for line in text.strip().splitlines() if line.strip()]
    if len(lines) >= 3 and lines[0].startswith("-----BEGIN ") and lines[-1].startswith("-----END "):
        body = "".join(lines[1:-1])
        return base64.b64decode(body, validate=True)
    return None


def parse_private_key_bytes(raw_text: str) -> bytes:
    stripped = raw_text.strip()
    der = _decode_pem_der(stripped)
    if der is not None:
        if len(der) == 48 and der.startswith(_PKCS8_ED25519_PREFIX):
            return der[16:]
        if HAS_CRYPTOGRAPHY:
            loaded = serialization.load_pem_private_key(stripped.encode("utf-8"), password=None)
            if isinstance(loaded, crypto_ed25519.Ed25519PrivateKey):
                return loaded.private_bytes(
                    encoding=serialization.Encoding.Raw,
                    format=serialization.PrivateFormat.Raw,
                    encryption_algorithm=serialization.NoEncryption(),
                )
        raise ValueError("PEM private key is not an unencrypted Ed25519 PKCS#8 key")

    if len(stripped) == 64:
        try:
            key = bytes.fromhex(stripped)
            if len(key) == 32:
                return key
        except ValueError:
            pass

    decoded = base64.b64decode(stripped, validate=True)
    if decoded.startswith(b"-----BEGIN "):
        # CI secrets named *_B64 may hold the whole PKCS#8 PEM file base64-encoded.
        return parse_private_key_bytes(decoded.decode("utf-8"))
    if len(decoded) == 32:
        return decoded
    if len(decoded) == 64:
        # Handle NaCl 64-byte (seed || pubkey) representation safely by taking the 32-byte seed
        return decoded[:32]
    raise ValueError(f"Expected 32-byte Ed25519 private seed (got {len(decoded)} bytes)")


def parse_public_key_bytes(raw_text: str) -> bytes:
    stripped = raw_text.strip()
    der = _decode_pem_der(stripped)
    if der is not None:
        if len(der) == 44 and der.startswith(_SPKI_ED25519_PREFIX):
            return der[12:]
        if HAS_CRYPTOGRAPHY:
            loaded = serialization.load_pem_public_key(stripped.encode("utf-8"))
            if isinstance(loaded, crypto_ed25519.Ed25519PublicKey):
                return loaded.public_bytes(
                    encoding=serialization.Encoding.Raw,
                    format=serialization.PublicFormat.Raw,
                )
        raise ValueError("PEM public key is not an Ed25519 SPKI key")

    if len(stripped) == 64:
        try:
            key = bytes.fromhex(stripped)
            if len(key) == 32:
                return key
        except ValueError:
            pass

    decoded = base64.b64decode(stripped, validate=True)
    if len(decoded) != 32:
        raise ValueError(f"Expected 32-byte Ed25519 public key (got {len(decoded)} bytes)")
    return decoded


# ---------------------------------------------------------------------------
# PackManifest Schema & Canonical Payload (matches ac-backend/pack_installer.rs)
# ---------------------------------------------------------------------------


def compute_file_sha256_and_size(path: Path) -> Tuple[str, int]:
    hasher = hashlib.sha256()
    total_size = 0
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(64 * 1024)
            if not chunk:
                break
            hasher.update(chunk)
            total_size += len(chunk)
    return hasher.hexdigest().lower(), total_size


def canonical_signing_payload(
    pack_name: str, version: str, abi: str, sha256_hex: str
) -> bytes:
    """Exact byte-for-byte mirror of PackInstaller::canonical_signing_payload."""
    return (
        f"androidcode-pack-v1\n{pack_name}\n{version}\n{abi}\n{sha256_hex.lower()}\n"
    ).encode("utf-8")


def build_signed_manifest(
    archive_path: Path,
    pack_name: str,
    version: str,
    abi: str,
    download_url: str,
    private_seed: bytes,
    backend: str = "auto",
) -> Dict[str, Any]:
    sha256_hex, size_bytes = compute_file_sha256_and_size(archive_path)
    payload = canonical_signing_payload(pack_name, version, abi, sha256_hex)
    sig_bytes = ed25519_sign(private_seed, payload, backend=backend)
    pub_bytes = ed25519_public_from_seed(private_seed, backend=backend)
    if not ed25519_verify(pub_bytes, payload, sig_bytes, backend=backend):
        raise RuntimeError("Post-sign Ed25519 self-verification failed")

    return {
        "pack_name": pack_name,
        "version": version,
        "abi": abi,
        "sha256": sha256_hex,
        "ed25519_signature_b64": base64.b64encode(sig_bytes).decode("ascii"),
        "download_url": download_url,
        "size_bytes": size_bytes,
    }


def verify_manifest(
    manifest: Dict[str, Any],
    public_key: bytes,
    archive_path: Optional[Path] = None,
    backend: str = "auto",
) -> Tuple[bool, str]:
    for key in MANIFEST_REQUIRED_KEYS:
        if key not in manifest:
            return False, f"Missing required PackManifest key: {key}"

    if not isinstance(manifest["size_bytes"], int) or manifest["size_bytes"] < 0:
        return False, "size_bytes must be a non-negative integer"

    for str_key in (
        "pack_name",
        "version",
        "abi",
        "sha256",
        "ed25519_signature_b64",
        "download_url",
    ):
        if not isinstance(manifest[str_key], str) or not manifest[str_key].strip():
            return False, f"{str_key} must be a non-empty string"

    try:
        sig_bytes = base64.b64decode(manifest["ed25519_signature_b64"].strip(), validate=True)
    except Exception as exc:
        return False, f"Invalid base64 signature: {exc}"

    if len(sig_bytes) != 64:
        return False, f"Ed25519 signature must decode to 64 bytes (got {len(sig_bytes)})"

    payload = canonical_signing_payload(
        manifest["pack_name"],
        manifest["version"],
        manifest["abi"],
        manifest["sha256"],
    )
    if not ed25519_verify(public_key, payload, sig_bytes, backend=backend):
        return False, "Ed25519 signature verification failed"

    if archive_path is not None:
        actual_sha, actual_size = compute_file_sha256_and_size(archive_path)
        if actual_sha.lower() != manifest["sha256"].lower():
            return (
                False,
                f"SHA-256 mismatch: expected {manifest['sha256']}, got {actual_sha}",
            )
        if actual_size != manifest["size_bytes"]:
            return (
                False,
                f"size_bytes mismatch: expected {manifest['size_bytes']}, got {actual_size}",
            )

    return True, "OK"


# ---------------------------------------------------------------------------
# Built-in Self-Test (RFC 8032 vectors + PackManifest end-to-end checks)
# ---------------------------------------------------------------------------


def run_self_test() -> int:
    # 1. RFC 8032 Section 7.1 TEST 1 (empty message)
    rfc_seed_1 = bytes.fromhex(
        "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60"
    )
    rfc_pub_1 = bytes.fromhex(
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    )
    rfc_sig_1 = bytes.fromhex(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    )

    # 2. RFC 8032 Section 7.1 TEST 2 (1-byte message 0x72)
    rfc_seed_2 = bytes.fromhex(
        "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb"
    )
    rfc_pub_2 = bytes.fromhex(
        "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c"
    )
    rfc_msg_2 = b"\x72"
    rfc_sig_2 = bytes.fromhex(
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da"
        "085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"
    )

    backends = ["pure"]
    if HAS_CRYPTOGRAPHY:
        backends.append("cryptography")

    for backend in backends:
        assert ed25519_public_from_seed(rfc_seed_1, backend=backend) == rfc_pub_1, (
            f"RFC 8032 pubkey 1 failed on {backend}"
        )
        assert ed25519_sign(rfc_seed_1, b"", backend=backend) == rfc_sig_1, (
            f"RFC 8032 sign 1 failed on {backend}"
        )
        assert ed25519_verify(rfc_pub_1, b"", rfc_sig_1, backend=backend), (
            f"RFC 8032 verify 1 failed on {backend}"
        )
        assert not ed25519_verify(rfc_pub_1, b"x", rfc_sig_1, backend=backend), (
            f"RFC 8032 tamper 1 must fail on {backend}"
        )

        assert ed25519_public_from_seed(rfc_seed_2, backend=backend) == rfc_pub_2, (
            f"RFC 8032 pubkey 2 failed on {backend}"
        )
        assert ed25519_sign(rfc_seed_2, rfc_msg_2, backend=backend) == rfc_sig_2, (
            f"RFC 8032 sign 2 failed on {backend}"
        )
        assert ed25519_verify(rfc_pub_2, rfc_msg_2, rfc_sig_2, backend=backend), (
            f"RFC 8032 verify 2 failed on {backend}"
        )

    # 3. Canonical signing payload exact byte format check
    expected_payload = (
        b"androidcode-pack-v1\nbase\n1.0.0\narm64-v8a\n"
        b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n"
    )
    actual_payload = canonical_signing_payload(
        "base",
        "1.0.0",
        "arm64-v8a",
        "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF",
    )
    assert actual_payload == expected_payload, "Canonical signing payload mismatch"

    # 4. PEM / Base64 / Hex key round-trip check
    test_seed = bytes([7] * 32)
    test_pub = ed25519_public_from_seed(test_seed, backend="pure")
    pkcs8_pem = (
        "-----BEGIN PRIVATE KEY-----\n"
        + base64.b64encode(_PKCS8_ED25519_PREFIX + test_seed).decode("ascii")
        + "\n-----END PRIVATE KEY-----\n"
    )
    spki_pem = (
        "-----BEGIN PUBLIC KEY-----\n"
        + base64.b64encode(_SPKI_ED25519_PREFIX + test_pub).decode("ascii")
        + "\n-----END PUBLIC KEY-----\n"
    )
    assert parse_private_key_bytes(pkcs8_pem) == test_seed
    assert parse_private_key_bytes(test_seed.hex()) == test_seed
    assert parse_private_key_bytes(base64.b64encode(test_seed).decode("ascii")) == test_seed
    assert parse_public_key_bytes(spki_pem) == test_pub
    assert parse_public_key_bytes(test_pub.hex()) == test_pub
    assert parse_public_key_bytes(base64.b64encode(test_pub).decode("ascii")) == test_pub

    # 5. End-to-end PackManifest sign + cross-backend verify + tamper rejection
    with tempfile.TemporaryDirectory() as tmp_dir:
        archive = Path(tmp_dir) / "pack-base-1.0.0-arm64-v8a.tar.zst"
        archive.write_bytes(b"androidcode-runtime-pack-self-test-payload")
        manifest = build_signed_manifest(
            archive_path=archive,
            pack_name="base",
            version="1.0.0",
            abi="arm64-v8a",
            download_url="https://github.com/ThinhChauTran263/AndoridCode/releases/download/v1.0.0/pack-base-1.0.0-arm64-v8a.tar.zst",
            private_seed=test_seed,
            backend="auto",
        )
        assert tuple(manifest.keys()) == MANIFEST_REQUIRED_KEYS

        # Round-trip JSON serialization
        parsed = json.loads(json.dumps(manifest))
        for backend in backends:
            ok, reason = verify_manifest(parsed, test_pub, archive_path=archive, backend=backend)
            assert ok, f"Valid manifest failed on {backend}: {reason}"

        # Reject tampered version field
        tampered_manifest = dict(parsed)
        tampered_manifest["version"] = "1.0.1"
        ok, _ = verify_manifest(tampered_manifest, test_pub, archive_path=archive, backend="pure")
        assert not ok, "Tampered manifest field must be rejected"

        # Reject wrong public key
        other_pub = ed25519_public_from_seed(bytes([9] * 32), backend="pure")
        ok, _ = verify_manifest(parsed, other_pub, archive_path=archive, backend="pure")
        assert not ok, "Wrong public key must be rejected"

        # Reject tampered archive bytes
        archive.write_bytes(b"androidcode-runtime-pack-TAMPERED-payload")
        ok, _ = verify_manifest(parsed, test_pub, archive_path=archive, backend="pure")
        assert not ok, "Tampered archive bytes must be rejected"

    print(
        f"PASS: sign-pack.py self-test succeeded (backends verified: {', '.join(backends)})."
    )
    return 0


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------


def _load_private_seed(args: argparse.Namespace) -> bytes:
    if args.private_key_file:
        return parse_private_key_bytes(Path(args.private_key_file).read_text(encoding="utf-8"))
    if args.private_key_env:
        val = os.environ.get(args.private_key_env, "").strip()
        if not val:
            raise SystemExit(
                f"ERROR: Environment variable '{args.private_key_env}' is empty or unset."
            )
        return parse_private_key_bytes(val)
    raise SystemExit("ERROR: Specify --private-key-file or --private-key-env.")


def _load_public_key(args: argparse.Namespace) -> bytes:
    if args.public_key:
        return parse_public_key_bytes(args.public_key)
    if args.public_key_file:
        return parse_public_key_bytes(Path(args.public_key_file).read_text(encoding="utf-8"))
    if args.public_key_env:
        val = os.environ.get(args.public_key_env, "").strip()
        if not val:
            raise SystemExit(
                f"ERROR: Environment variable '{args.public_key_env}' is empty or unset."
            )
        return parse_public_key_bytes(val)
    raise SystemExit("ERROR: Specify --public-key, --public-key-file, or --public-key-env.")


def _cmd_keygen(args: argparse.Namespace) -> int:
    seed = secrets.token_bytes(32)
    pub = ed25519_public_from_seed(seed, backend=args.backend)
    priv_b64 = base64.b64encode(seed).decode("ascii")
    pub_b64 = base64.b64encode(pub).decode("ascii")

    if args.private_out:
        p = Path(args.private_out)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(priv_b64 + "\n", encoding="utf-8")
        try:
            os.chmod(p, 0o600)
        except OSError:
            pass
    if args.public_out:
        p = Path(args.public_out)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(pub_b64 + "\n", encoding="utf-8")

    print(f"Public key (base64): {pub_b64}")
    print(f"Public key (hex)   : {pub.hex()}")
    if not args.private_out:
        print(f"Private seed (b64) : {priv_b64}")
    return 0


def _cmd_sign(args: argparse.Namespace) -> int:
    archive = Path(args.archive)
    if not archive.is_file():
        raise SystemExit(f"ERROR: Archive not found: {archive}")
    seed = _load_private_seed(args)
    manifest = build_signed_manifest(
        archive_path=archive,
        pack_name=args.pack_name,
        version=args.version,
        abi=args.abi,
        download_url=args.download_url,
        private_seed=seed,
        backend=args.backend,
    )
    rendered = json.dumps(manifest, indent=2) + "\n"
    if args.output:
        out_path = Path(args.output)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8")
        print(f"Wrote signed manifest: {out_path}")
    else:
        sys.stdout.write(rendered)
    return 0


def _cmd_verify(args: argparse.Namespace) -> int:
    manifest_path = Path(args.manifest)
    if not manifest_path.is_file():
        raise SystemExit(f"ERROR: Manifest not found: {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    pub_key = _load_public_key(args)
    archive = Path(args.archive) if args.archive else None
    if archive is not None and not archive.is_file():
        raise SystemExit(f"ERROR: Archive not found: {archive}")
    ok, detail = verify_manifest(manifest, pub_key, archive_path=archive, backend=args.backend)
    if not ok:
        print(f"FAIL: {detail}", file=sys.stderr)
        return 1
    print(
        f"PASS: Verified {manifest['pack_name']} v{manifest['version']} ({manifest['abi']}) "
        f"sha256={manifest['sha256'][:16]}..."
    )
    return 0


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Sign and verify AndroidCode Runtime Pack manifests (Ed25519 + SHA-256)."
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run built-in RFC 8032 and PackManifest signing/verification self-tests.",
    )
    subparsers = parser.add_subparsers(dest="command")

    p_keygen = subparsers.add_parser("keygen", help="Generate a new Ed25519 signing keypair.")
    p_keygen.add_argument("--private-out", help="File path to write base64 32-byte private seed.")
    p_keygen.add_argument("--public-out", help="File path to write base64 32-byte public key.")
    p_keygen.add_argument(
        "--backend", choices=("auto", "cryptography", "pure"), default="auto"
    )
    p_keygen.set_defaults(func=_cmd_keygen)

    p_sign = subparsers.add_parser("sign", help="Compute SHA-256 and sign a PackManifest JSON.")
    p_sign.add_argument("--archive", required=True, help="Path to .tar.zst Runtime Pack archive.")
    p_sign.add_argument("--pack-name", required=True, help="Pack identifier (base, node, python).")
    p_sign.add_argument("--version", required=True, help="Semantic version (e.g. 1.0.0).")
    p_sign.add_argument("--abi", required=True, help="Android ABI (arm64-v8a or x86_64).")
    p_sign.add_argument("--download-url", required=True, help="Release download URL.")
    p_sign.add_argument("--private-key-file", help="Path to private key (raw b64, hex, or PEM).")
    p_sign.add_argument("--private-key-env", help="Env var holding private key (raw b64/hex/PEM).")
    p_sign.add_argument("--output", help="Output path for PackManifest JSON (default: stdout).")
    p_sign.add_argument(
        "--backend", choices=("auto", "cryptography", "pure"), default="auto"
    )
    p_sign.set_defaults(func=_cmd_sign)

    p_verify = subparsers.add_parser("verify", help="Verify a PackManifest and optional archive.")
    p_verify.add_argument("--manifest", required=True, help="Path to PackManifest JSON.")
    p_verify.add_argument("--archive", help="Optional path to .tar.zst archive to hash-check.")
    p_verify.add_argument("--public-key", help="Public key inline (base64 or 64-char hex).")
    p_verify.add_argument("--public-key-file", help="Path to public key (base64, hex, or PEM).")
    p_verify.add_argument("--public-key-env", help="Env var holding public key.")
    p_verify.add_argument(
        "--backend", choices=("auto", "cryptography", "pure"), default="auto"
    )
    p_verify.set_defaults(func=_cmd_verify)

    return parser


def main(argv: Optional[list[str]] = None) -> int:
    parser = build_arg_parser()
    args = parser.parse_args(argv)
    if args.self_test:
        return run_self_test()
    if hasattr(args, "func"):
        return args.func(args)
    parser.print_help()
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
