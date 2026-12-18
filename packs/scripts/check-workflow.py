#!/usr/bin/env python3
"""Static gate for the Runtime Pack CI workflow (P4-02).

Exit 0 only when .github/workflows/packs.yml satisfies the design doc 2.3 / C.7 requirements.
"""
import pathlib
import re
import sys

import yaml

root = pathlib.Path(__file__).resolve().parents[2]
wf = root / ".github" / "workflows" / "packs.yml"
errs = []


def need(cond, msg):
    if not cond:
        errs.append(msg)


need(not (root / ".github" / "workflows" / "build-runtime-packs.yml").exists(),
     "old build-runtime-packs.yml must be renamed to packs.yml")

if not wf.exists():
    errs.append("missing .github/workflows/packs.yml")
else:
    text = wf.read_text(encoding="utf-8")
    try:
        doc = yaml.safe_load(text)
        need(isinstance(doc, dict) and "jobs" in doc, "packs.yml is not a valid workflow mapping")
    except yaml.YAMLError as exc:
        errs.append("packs.yml YAML parse error: %s" % exc)

    need(re.search(r"termux_packages_ref:[\s\S]*?default:\s*'[0-9a-f]{40}'", text),
         "termux_packages_ref must default to a pinned 40-hex commit SHA")
    need("'master'" not in text and '"master"' not in text,
         "no floating 'master' ref allowed")
    need("dev.androidcode.app.sideload" in text or "termux_prefix.conf" in text,
         "sideload applicationId prefix must be used")
    need(not re.search(r"dev\.androidcode\.app/files", text),
         "stale prefix /data/data/dev.androidcode.app/files (missing .sideload)")
    need("llvm-readelf" in text, "16 KB readelf verification step missing")
    need("android-emulator-runner" in text, "emulator smoke job missing")
    need(re.search(r"api-level:\s*28\b", text) is not None, "smoke test API 28 missing")
    need(re.search(r"api-level:\s*35\b", text) is not None, "smoke test API 35 missing")
    need("PACK_SIGNING_KEY_B64" in text, "signing secret wiring missing")
    need("pack-current.pub.pem" in text, "embedded public key release gate missing")

bp = (root / "packs" / "scripts" / "build-packs.sh").read_text(encoding="utf-8")
need("--sort=name" in bp and "--mtime=" in bp, "deterministic tar flags missing")
need(re.search(r'ZSTD_LEVEL="\$\{ZSTD_LEVEL:-19\}"', bp) is not None, "zstd -19 default missing")

for rel in ("README.md", "packs/README.md", "THIRD-PARTY-NOTICES"):
    p = root / rel
    if p.exists():
        need("build-runtime-packs.yml" not in p.read_text(encoding="utf-8"),
             "%s still references build-runtime-packs.yml" % rel)

if errs:
    for e in errs:
        print("FAIL:", e)
    sys.exit(1)
print("PASS: packs.yml static checks")
