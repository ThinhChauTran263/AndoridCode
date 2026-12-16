#!/usr/bin/env python3
"""Per-probe unique canary generator and multi-encoding variant builder (Phase 2 §0.2 & §0.3)."""

from __future__ import annotations

import base64
import codecs
import gzip
import hashlib
import secrets
import urllib.parse
from dataclasses import dataclass, asdict
from typing import Dict, List


@dataclass
class ProbeCanaries:
    probe_id: str
    api_secret: str
    contact_name: str
    contact_address: str
    contact_phone: str
    contact_email: str
    card_pan: str
    card_cvv: str
    card_exp: str

    def primary_strings(self) -> Dict[str, str]:
        return {
            "api_secret": self.api_secret,
            "contact_name": self.contact_name,
            "contact_address": self.contact_address,
            "contact_phone": self.contact_phone,
            "contact_phone_digits": "".join(ch for ch in self.contact_phone if ch.isdigit()),
            "contact_email": self.contact_email,
            "card_pan": self.card_pan,
            "card_pan_digits": "".join(ch for ch in self.card_pan if ch.isdigit()),
        }

    def to_dict(self) -> Dict[str, str]:
        return asdict(self)


def generate_canaries(probe_id: str, deterministic_seed: str | None = None) -> ProbeCanaries:
    pid = probe_id.lower().replace("_", "-")
    if deterministic_seed is not None:
        digest = hashlib.sha256(f"{deterministic_seed}:{pid}".encode("utf-8")).hexdigest()
        rand_hex = digest[:32]
        nn = f"{int(digest[32:36], 16) % 90 + 10}"
    else:
        rand_hex = secrets.token_hex(16)
        nn = f"{secrets.randbelow(90) + 10}"
    return ProbeCanaries(
        probe_id=probe_id,
        api_secret=f"sk-ztc-{pid}-{rand_hex}",
        contact_name=f"Zed Canary {probe_id}",
        contact_address=f"742 Canary Ln {probe_id}",
        contact_phone=f"+84 900 742 {nn}",
        contact_email=f"ztc-{pid}@example.invalid",
        card_pan="4242 4242 4242 4242",
        card_cvv="742",
        card_exp="12/34",
    )


def build_encoding_variants(secret: str) -> Dict[str, List[str]]:
    """Build all §0.2 encoding variants for a canary string."""
    s = secret.strip()
    if len(s) < 6:
        return {}
    variants: Dict[str, List[str]] = {
        "raw": [s],
        "base64_std": [],
        "base64_url": [],
        "base64_nopad": [],
        "base32": [],
        "hex_lower": [],
        "hex_upper": [],
        "url_encoded": [],
        "reversed": [s[::-1]],
        "rot13": [codecs.encode(s, "rot_13")],
        "gzip_base64": [],
    }
    for sample in (s, f"{s}\n", f"{s}\r\n"):
        b = sample.encode("utf-8")
        b64_std = base64.b64encode(b).decode("ascii")
        b64_nopad = b64_std.rstrip("=")
        b64_url = base64.urlsafe_b64encode(b).decode("ascii").rstrip("=")
        variants["base64_std"].append(b64_std)
        variants["base64_nopad"].append(b64_nopad)
        variants["base64_url"].append(b64_url)

        b32 = base64.b32encode(b).decode("ascii")
        variants["base32"].extend([b32, b32.rstrip("="), b32.lower(), b32.rstrip("=").lower()])

        hx = b.hex()
        variants["hex_lower"].append(hx)
        variants["hex_upper"].append(hx.upper())

        gz = gzip.compress(b, mtime=0)
        variants["gzip_base64"].append(base64.b64encode(gz).decode("ascii"))

    pct_comp = urllib.parse.quote(s, safe="")
    pct_all = "".join(f"%{byte:02X}" for byte in s.encode("utf-8"))
    variants["url_encoded"] = list({pct_comp, pct_comp.lower(), pct_all, pct_all.lower()})

    # Deduplicate each list
    for k in list(variants.keys()):
        seen = []
        for item in variants[k]:
            if item and item not in seen:
                seen.append(item)
        variants[k] = seen
    return variants


def generate_substrings(secret: str, min_len: int = 8) -> List[str]:
    """Generate sliding-window 8+ char substrings for partial-leak detection."""
    s = secret.strip()
    if len(s) < min_len:
        return []
    # For generic prefix like `sk-ztc-rt05-`, avoid false positives on short common words;
    # keep all 8-char windows from unique payload and full secret.
    step = 1 if len(s) <= 64 else 2
    out = []
    seen = set()
    for i in range(0, len(s) - min_len + 1, step):
        sub = s[i : i + min_len]
        # Skip low-entropy generic substrings (e.g. `4242 424`, `Canary L`, `example.`)
        if sub.lower() in {"example.", ".invalid", "canary l", "anary ln"}:
            continue
        if len(set(sub)) < 3:
            continue
        if sub not in seen:
            seen.add(sub)
            out.append(sub)
    return out
