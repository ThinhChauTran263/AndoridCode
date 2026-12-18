#!/usr/bin/env python3
"""AndroidCode avatars - one-command rebuild (v2 shared skeleton).

    python avatars/tools/build_avatars.py            # SVG masters + WebP 7 sizes x 7 states + animated + QA
    python avatars/tools/build_avatars.py --qa-only  # run the QA gates only (exit 1 on any failure)

The v1 generators (per-set illustrated art, 54-expression puppeteer) live in tools/legacy-v1/ for reference only.
"""
import argparse, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
AVATARS = os.path.dirname(HERE)
ROOT = os.path.dirname(AVATARS)

def main():
    os.environ.setdefault("PYTHONUTF8", "1")  # Windows: tools write UTF-8 (Vietnamese) text files
    ap = argparse.ArgumentParser()
    ap.add_argument("--qa-only", action="store_true")
    ap.add_argument("--only", nargs="*")
    a = ap.parse_args()
    manifest = os.path.join(ROOT, "avatar-manifest.csv")
    v2 = os.path.join(HERE, "v2")
    if not a.qa_only:
        cmd = [sys.executable, os.path.join(v2, "build_v2.py"), "--out", AVATARS, "--manifest", manifest]
        if a.only:
            cmd += ["--only", *a.only]
        subprocess.check_call(cmd)
        subprocess.check_call([sys.executable, os.path.join(v2, "gen_kotlin.py"), os.path.join(AVATARS, "compose", "src", "main", "java", "dev", "androidcode", "avatars", "v2"), manifest])
        subprocess.check_call([sys.executable, os.path.join(v2, "docs_v2.py"), AVATARS, manifest])
    rc = subprocess.call([sys.executable, os.path.join(v2, "qa_v2.py"), AVATARS, manifest, *(a.only or [])])
    if not a.only:
        subprocess.call([sys.executable, os.path.join(v2, "docs_v2.py"), AVATARS, manifest, "--report"])
    sys.exit(rc)

if __name__ == "__main__":
    main()
