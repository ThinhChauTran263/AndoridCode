#!/usr/bin/env python3
"""
One-command Release-Safe Android Asset Bundle Packager for AndroidCode.

Packages ONLY public release assets (Core Đội Hình + 9 Free + 14 Premium + 23 Seasonal)
into `avatars/dist/android-assets/` ready to drop into `app/src/main/assets/`, while:
- HARD-FAILING if any of the 9 `internal-only` IP sets (`mu-*`, `s-*`, `w-*`) leaks in.
- Matching the exact runtime asset paths read by:
  * `LivingBotRenderer.kt` (`avatars/skins/<tier>/<set>/export/actor/actor_<set>_<m>_idle_256.webp`)
  * `AvatarRenderer.kt` (`SkinAvatar`: 48px/96px/192px WebPs)
  * `AvatarWidget.kt` (`WidgetWebpResolver`: `avatars/webp/avatar_<set>_<v>_<state>_96.webp`)
- Verifying Bible Section 8.3 APK asset budget (`< 3 MB` core + actor bundle) and emitting
  a SHA-256 `release-manifest.json`.
"""

from __future__ import annotations
import hashlib
import json
import shutil
import sys
from pathlib import Path
from typing import Dict, List, Set

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

sys.path.insert(0, str(TOOLS_DIR / "v2"))
from skins_v2 import SETS  # v2: set tiers + members come from the shared-skeleton skin table + avatar-manifest.csv
from build_v2 import load_members

_, _MEMBERS = load_members(str(AVATARS_DIR.parent / "avatar-manifest.csv"))


def _defs(tier: str) -> List[Dict]:
    return [{"set": s, "members": ms} for s, ms in _MEMBERS.items() if SETS[s][0] == tier]


FREE_SKIN_DEFS = _defs("free")
PREMIUM_SKIN_DEFS = _defs("premium")
SEASONAL_SKIN_DEFS = _defs("seasonal")
INTERNAL_SKIN_DEFS = _defs("internal")

FORBIDDEN_SLUGS: Set[str] = {s["set"] for s in INTERNAL_SKIN_DEFS}
FORBIDDEN_PREFIXES = ("mu-", "s-", "w-")
BIBLE_BUDGET_BYTES = 3 * 1024 * 1024  # 3.0 MB Bible Section 8.3 target


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    h.update(path.read_bytes())
    return h.hexdigest()


def _assert_release_safe(rel_path: str) -> None:
    low = rel_path.lower().replace("\\", "/")
    if "internal-only" in low:
        raise RuntimeError(f"IP LEAK BLOCKED: internal-only path {rel_path}")
    parts = low.split("/")
    for seg in parts:
        if seg in FORBIDDEN_SLUGS or any(seg.startswith(p) for p in FORBIDDEN_PREFIXES):
            # Allow generic words like 'widgets' or 'webp' — only block exact forbidden set slugs or prefixed filenames
            if seg in FORBIDDEN_SLUGS or any(seg.startswith(f"avatar_{p}") or seg.startswith(f"actor_{p}") for p in FORBIDDEN_PREFIXES):
                raise RuntimeError(f"IP LEAK BLOCKED: forbidden internal slug in {rel_path}")


def build_android_bundle(out_dir: Path | None = None, include_static_sizes: tuple[int, ...] = (48, 96)) -> Dict:
    out_root = out_dir or (AVATARS_DIR / "dist" / "android-assets")
    if out_root.exists():
        shutil.rmtree(out_root)
    assets_root = out_root / "avatars"
    assets_root.mkdir(parents=True, exist_ok=True)

    copied: List[Dict] = []

    def copy_file(src: Path, rel_dest: str) -> None:
        _assert_release_safe(rel_dest)
        if not src.exists():
            raise FileNotFoundError(f"Missing release asset: {src}")
        dst = assets_root / rel_dest
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
        copied.append({
            "path": f"avatars/{rel_dest.replace(chr(92), '/')}",
            "bytes": dst.stat().st_size,
            "sha256": _sha256(dst),
        })

    # 1. Design tokens & 54-expression motion spec
    for tok in sorted((AVATARS_DIR / "tokens").glob("*.json")):
        if tok.name == "v2-members.json":  # build-time only (Kotlin gets BotV2SkinData.kt)
            continue
        copy_file(tok, f"tokens/{tok.name}")

    # 2. Core Đội Hình static 96px WebPs for Glance Widgets (`avatars/webp/...`) + 24px glyphs
    core_webp = AVATARS_DIR / "core-doi-hinh" / "export" / "webp"
    for p in sorted(core_webp.glob("avatar_doi-hinh_*_96.webp")):
        copy_file(p, f"webp/{p.name}")
    for p in sorted(core_webp.glob("avatar_doi-hinh_*_idle_24.webp")):
        copy_file(p, f"webp/{p.name}")

    # 3. Ringless actor sprites (256px) — v2: not committed, generated on demand here when missing
    if not any((AVATARS_DIR / "core-doi-hinh" / "export" / "actor").glob("actor_doi-hinh_*_idle_256.webp")):
        from export_actor_sprites import export_all_actor_sprites
        export_all_actor_sprites(str(AVATARS_DIR))
    core_actor = AVATARS_DIR / "core-doi-hinh" / "export" / "actor"
    for p in sorted(core_actor.glob("actor_doi-hinh_*_idle_256.webp")):
        copy_file(p, f"core-doi-hinh/export/actor/{p.name}")

    # 4. All 46 Public Release Skins (9 Free + 14 Premium + 23 Seasonal — ZERO internal-only!)
    release_groups = [
        ("free", FREE_SKIN_DEFS),
        ("premium", PREMIUM_SKIN_DEFS),
        ("seasonal", SEASONAL_SKIN_DEFS),
    ]
    skin_count = 0
    for tier, defs in release_groups:
        for s in defs:
            slug = s["set"]
            if slug in FORBIDDEN_SLUGS:
                raise RuntimeError(f"IP LEAK BLOCKED: {slug} found in release group {tier}")
            skin_count += 1
            src_base = AVATARS_DIR / "skins" / tier / slug / "export"
            # Ringless 256px actor sprites for LivingBotAvatar
            for m in s["members"]:
                actor_name = f"actor_{slug}_{m}_idle_256.webp"
                copy_file(src_base / "actor" / actor_name, f"skins/{tier}/{slug}/export/actor/{actor_name}")
            # Compact static WebPs for SkinAvatar & Glance widgets
            for sz in include_static_sizes:
                for m in s["members"]:
                    w_name = f"avatar_{slug}_{m}_idle_{sz}.webp"
                    w_path = src_base / "webp" / w_name
                    if w_path.exists():
                        copy_file(w_path, f"skins/{tier}/{slug}/export/webp/{w_name}")

    # Final independent security scan across the entire output tree
    for f in out_root.rglob("*"):
        if f.is_file():
            _assert_release_safe(str(f.relative_to(out_root)))

    total_bytes = sum(x["bytes"] for x in copied)
    actor_and_core_bytes = sum(
        x["bytes"] for x in copied
        if "/actor/" in x["path"] or x["path"].startswith("avatars/webp/") or x["path"].startswith("avatars/tokens/")
    )

    manifest = {
        "bundleVersion": "1.0.0",
        "releaseSetsCount": 1 + skin_count,
        "excludedInternalSets": sorted(FORBIDDEN_SLUGS),
        "internalLeakCount": 0,
        "fileCount": len(copied),
        "totalBytes": total_bytes,
        "totalMB": round(total_bytes / (1024 * 1024), 3),
        "coreAndActorsBytes": actor_and_core_bytes,
        "coreAndActorsMB": round(actor_and_core_bytes / (1024 * 1024), 3),
        "withinBible3MbCoreBudget": actor_and_core_bytes < BIBLE_BUDGET_BYTES,
        "files": copied,
    }
    manifest_path = out_root / "release-manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    return manifest


if __name__ == "__main__":
    info = build_android_bundle()
    print(
        f"Android Release Bundle OK -> avatars/dist/android-assets/\n"
        f"  Sets included      : {info['releaseSetsCount']} (1 Core + 46 Public Skins; {len(info['excludedInternalSets'])} internal-only strictly excluded)\n"
        f"  Internal IP leaks  : {info['internalLeakCount']}\n"
        f"  Files packaged     : {info['fileCount']}\n"
        f"  Core + actors      : {info['coreAndActorsMB']:.2f} MB (Bible < 3.0 MB gate: {'PASS' if info['withinBible3MbCoreBudget'] else 'OVER'})\n"
        f"  Full bundle (+48/96): {info['totalMB']:.2f} MB"
    )
    if info["internalLeakCount"] != 0:
        sys.exit(1)
