#!/usr/bin/env python3
"""
Regenerates ALL 949 pure-vector SVGs with embedded 60fps CSS @keyframes animations
and exports ALL 390 real multi-frame looping Animated WebPs (192px, full alpha,
compatible with Android API 28+ AnimatedImageDrawable / Coil / Chrome / Edge):
- 60 Core Đội Hình animated WebPs (10 members × 6 states) in core-doi-hinh/export/webp-animated/
- 330 Skin animated WebPs (55 skins × representative member × 6 states) in <skin>/export/webp-animated/
"""

from __future__ import annotations
from concurrent.futures import ThreadPoolExecutor
import os
import sys
import time
from pathlib import Path
from typing import List, Tuple

from PIL import Image

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

import doi_hinh_svg as dh
import evolution_widgets_svg as ew
from svg_animator import export_animated_webp
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def regenerate_all_animated_svgs() -> int:
    count = 0
    # 1. Core Đội Hình (28 components + 10 masters + 60 states + 10 glyphs = 108)
    dh.generate_all_phase1_svgs(AVATARS_DIR / "core-doi-hinh")
    count += 108

    # 2. Evolution layers (12 SVGs)
    evo_dir = AVATARS_DIR / "core-doi-hinh" / "evolution"
    for slug, txt in ew.build_evolution_svgs().items():
        (evo_dir / f"{slug}.svg").write_text(txt, encoding="utf-8")
        count += 1

    # 3. All 55 Skins (829 SVGs)
    groups = [
        (FREE_SKIN_DEFS, "free", False),
        (PREMIUM_SKIN_DEFS, "premium", False),
        (SEASONAL_SKIN_DEFS, "seasonal", False),
        (INTERNAL_SKIN_DEFS, "seasonal", True),
    ]
    for defs, tier, is_int in groups:
        for s in defs:
            slug = s["set"]
            root = (AVATARS_DIR / "internal-only" / slug) if is_int else (AVATARS_DIR / "skins" / tier / slug)
            src_dir = root / "src" / slug
            src_dir.mkdir(parents=True, exist_ok=True)
            members = s["members"]
            rep = s["rep"]
            fn = s["fn"]
            for idx, m in enumerate(members):
                (src_dir / f"{slug}_{m}.svg").write_text(fn(m, idx, "idle"), encoding="utf-8")
                count += 1
            rep_idx = members.index(rep)
            for st in ("thinking", "working", "success", "error", "sleeping"):
                (src_dir / f"{slug}_{rep}_{st}.svg").write_text(fn(rep, rep_idx, st), encoding="utf-8")
                count += 1
    return count


def export_all_animated_webps(size: int = 192) -> Tuple[int, int]:
    jobs: List[Tuple[str, str, Path, float]] = []

    # 1. Core Đội Hình: 10 members × 6 states = 60 Animated WebPs
    core_src = AVATARS_DIR / "core-doi-hinh" / "src" / "doi-hinh"
    core_out = AVATARS_DIR / "core-doi-hinh" / "export" / "webp-animated"
    for m in dh.CORE_MEMBERS:
        v = m["variant"]
        for st in dh.STATES:
            svg_t = (core_src / f"doi-hinh_{v}_{st}.svg").read_text(encoding="utf-8")
            dest = core_out / f"avatar_doi-hinh_{v}_{st}_{size}_anim.webp"
            jobs.append((svg_t, st, dest, 424.0))

    # 2. All 55 Skins: representative × 6 states = 330 Animated WebPs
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
            out_dir = root / "export" / "webp-animated"
            for st in dh.STATES:
                fn = f"{slug}_{rep}.svg" if st == "idle" else f"{slug}_{rep}_{st}.svg"
                svg_t = (src_dir / fn).read_text(encoding="utf-8")
                dest = out_dir / f"avatar_{slug}_{rep}_{st}_{size}_anim.webp"
                jobs.append((svg_t, st, dest, 340.0))

    def _run(j: Tuple[str, str, Path, float]) -> int:
        svg_t, st, dest, piv = j
        return export_animated_webp(svg_t, st, dest, size=size, pivot_y=piv)

    workers = min(8, os.cpu_count() or 4)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        sizes = list(pool.map(_run, jobs))

    # Spot-verify animation metadata on first & last exported file
    for sample in (jobs[0][2], jobs[-1][2]):
        im = Image.open(sample)
        assert getattr(im, "is_animated", False) and getattr(im, "n_frames", 1) >= 12, f"Not animated: {sample}"

    return len(sizes), sum(sizes)


if __name__ == "__main__":
    t0 = time.perf_counter()
    n_svg = regenerate_all_animated_svgs()
    t1 = time.perf_counter()
    print(f"[1/2] Regenerated {n_svg} live 60fps animated SVGs in {t1 - t0:.2f}s", flush=True)

    n_webp, total_b = export_all_animated_webps(size=192)
    t2 = time.perf_counter()
    print(f"[2/2] Exported {n_webp} real multi-frame Animated WebPs ({total_b / (1024 * 1024):.2f} MB) in {t2 - t1:.2f}s", flush=True)
