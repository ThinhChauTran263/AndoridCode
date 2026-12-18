#!/usr/bin/env python3
"""
Exports clean ringless transparent 256x256 WebP actor sprites (with `<g id="state-bg">`
and `<style>` stripped) for ALL 56 AndroidCode avatar sets (60 core + 825 skin = 885 sprites).

Used by BOTH:
- Android Jetpack Compose `ExpressiveBotAvatar` / `SkinAvatar` (so spring-physics motion,
  2.5D gaze tilt, pokes, and 14 morph indicators render around the pure character without
  any baked static state ring!)
- `avatars/gallery.html` Live 54-Expression Studio (fast GPU `drawImage` across 54 live cards!)
"""

from __future__ import annotations
from concurrent.futures import ThreadPoolExecutor
import io
import os
import sys
import time
from pathlib import Path
from typing import List, Tuple

from lxml import etree
from PIL import Image
import resvg_py

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

import doi_hinh_svg as dh
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def strip_state_ring_and_style(svg_text: str) -> str:
    """Remove `<g id="state-bg">`, `.anim-ring`, and `<style>` to yield pure actor artwork."""
    root = etree.fromstring(svg_text.encode("utf-8"))
    for ch in list(root):
        tag = etree.QName(ch).localname.lower()
        if tag == "style":
            root.remove(ch)
            continue
        if ch.get("id") == "state-bg" or ch.get("class") == "anim-ring":
            root.remove(ch)
            continue
        # Also remove nested state-bg if wrapped
        for sub in list(ch):
            if sub.get("id") == "state-bg":
                ch.remove(sub)
    return etree.tostring(root, encoding="unicode")


def export_all_actor_sprites(size: int = 256) -> Tuple[int, int]:
    jobs: List[Tuple[Path, Path]] = []

    # 1. Core Đội Hình: 10 members × 6 poses = 60 ringless actor sprites
    core_src = AVATARS_DIR / "core-doi-hinh" / "src" / "doi-hinh"
    core_out = AVATARS_DIR / "core-doi-hinh" / "export" / "actor"
    for m in dh.CORE_MEMBERS:
        v = m["variant"]
        for st in dh.STATES:
            src = core_src / f"doi-hinh_{v}_{st}.svg"
            dst = core_out / f"actor_doi-hinh_{v}_{st}_{size}.webp"
            jobs.append((src, dst))

    # 2. All 55 Skins: 10 members (idle) + rep × 5 non-idle poses = 825 ringless actor sprites
    groups = [
        (FREE_SKIN_DEFS, "free", False),
        (PREMIUM_SKIN_DEFS, "premium", False),
        (SEASONAL_SKIN_DEFS, "seasonal", False),
        (INTERNAL_SKIN_DEFS, "seasonal", True),
    ]
    for defs, tier, is_int in groups:
        for s in defs:
            slug = s["set"]
            rep = s["rep"]
            root = (AVATARS_DIR / "internal-only" / slug) if is_int else (AVATARS_DIR / "skins" / tier / slug)
            src_dir = root / "src" / slug
            out_dir = root / "export" / "actor"
            for m in s["members"]:
                src = src_dir / f"{slug}_{m}.svg"
                dst = out_dir / f"actor_{slug}_{m}_idle_{size}.webp"
                jobs.append((src, dst))
            for st in ("thinking", "working", "success", "error", "sleeping"):
                src = src_dir / f"{slug}_{rep}_{st}.svg"
                dst = out_dir / f"actor_{slug}_{rep}_{st}_{size}.webp"
                jobs.append((src, dst))

    def _run(job: Tuple[Path, Path]) -> int:
        src, dst = job
        raw = src.read_text(encoding="utf-8")
        clean = strip_state_ring_and_style(raw)
        png = resvg_py.svg_to_bytes(svg_string=clean, width=size, height=size)
        im = Image.open(io.BytesIO(png)).convert("RGBA")
        dst.parent.mkdir(parents=True, exist_ok=True)
        im.save(dst, format="WEBP", quality=90, method=4)
        return dst.stat().st_size

    workers = min(8, os.cpu_count() or 4)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        sizes = list(pool.map(_run, jobs))

    return len(sizes), sum(sizes)


if __name__ == "__main__":
    t0 = time.perf_counter()
    n, total_b = export_all_actor_sprites(size=256)
    dt = time.perf_counter() - t0
    print(f"Exported {n} clean ringless actor sprites (256px, {total_b / (1024 * 1024):.2f} MB) in {dt:.2f}s", flush=True)
