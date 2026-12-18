# -*- coding: utf-8 -*-
"""Build AndroidCode avatars v2: SVG masters (normal + "icon" optical master for 16/24/32 px), WebP 7 sizes x 7 states,
animated WebP, widgets, evolution overlays, QA gates, manifest status.

    python avatars/tools/v2/build_v2.py --out avatars          # full rebuild into the avatars/ tree
    python avatars/tools/v2/build_v2.py --out avatars --qa     # QA only (fails with exit 1)
"""
import argparse, csv, io, json, math, os, re, sys, shutil
from concurrent.futures import ProcessPoolExecutor
sys.path.insert(0, os.path.dirname(__file__))
from botv2 import compose, STATES, CROP_R, lum, contrast, BG_LIGHT, BG_DARK, desat_svg
from skins_v2 import SETS, dedupe_hats
from icon_v2 import compose_icon

ICON_SIZES = (16, 24, 32)   # rendered straight from the icon master (no downsampling)

SIZES = [16, 24, 32, 48, 96, 192, 512]
EXPORT_STATES = STATES + ["disabled"]
ANIM_FRAMES = 12
ANIM_MS = 100  # 12 x 100 ms = 1.2 s loop

def set_dir(slug):
    tier = SETS[slug][0]
    if tier == "core":
        return "core-doi-hinh"
    if tier == "internal":
        return f"internal-only/{slug}"
    return f"skins/{tier}/{slug}"

def load_members(manifest):
    rows = list(csv.DictReader(open(manifest, encoding="utf-8")))
    members = {}
    for r in rows:
        s = "doi-hinh" if r["set"] == "bong-da" else r["set"]
        v = r["variant"]
        if r["priority_phase"] == "2" or v in ("skin-rig", "generator") or s not in SETS:
            continue
        members.setdefault(s, [])
        if v not in members[s]:
            members[s].append(v)
    return rows, members

def _svg2png(svg, px):
    """cairosvg when available (Linux/macOS), else resvg_py (pip wheel, works on Windows without native cairo).
    Force one with AVATAR_RENDERER=cairo|resvg."""
    want = os.environ.get("AVATAR_RENDERER", "")
    if want != "resvg":
        try:
            import cairosvg
            return cairosvg.svg2png(bytestring=svg.encode(), output_width=px, output_height=px)
        except (ImportError, OSError):
            if want == "cairo":
                raise
    import resvg_py
    return bytes(resvg_py.svg_to_bytes(svg_string=svg, width=px, height=px))

def render_png(svg, px):
    from PIL import Image
    return Image.open(io.BytesIO(_svg2png(svg, px))).convert("RGBA")

def export_one(job):
    """job = (out_root, slug, member, spec, anim)"""
    from PIL import Image
    out, slug, member, spec, anim = job
    d = os.path.join(out, set_dir(slug))
    src = os.path.join(d, "src", slug)
    osz = os.path.join(src, "optical-sm")
    exp = os.path.join(d, "export", "webp")
    ani = os.path.join(d, "export", "webp-animated")
    for p in (src, osz, exp):
        os.makedirs(p, exist_ok=True)
    base = f"{slug}_{member}"
    written = 0
    for st in EXPORT_STATES:
        dis = st == "disabled"
        stn = "idle" if dis else st
        big = compose(spec, stn, small=False)
        sm = compose_icon(spec, stn, disabled=dis)
        if dis:
            big = desat_svg(big)
        open(os.path.join(src, f"{base}_{st}.svg"), "w").write(big)
        open(os.path.join(osz, f"{base}_{st}.svg"), "w").write(sm)
        if st == "idle":
            open(os.path.join(src, f"{base}.svg"), "w").write(big)
            if slug == "doi-hinh":
                open(os.path.join(src, f"{base}_glyph24.svg"), "w").write(sm)
        big512 = render_png(big, 512)
        for px in SIZES:
            if px in ICON_SIZES:
                im = render_png(sm, px)
            elif px == 512:
                im = big512
            else:
                im = big512.resize((px, px), Image.LANCZOS)
            if dis:
                a = im.getchannel("A").point(lambda v: int(v * 0.55))
                im = im.copy(); im.putalpha(a)
            im.save(os.path.join(exp, f"avatar_{slug}_{member}_{st}_{px}.webp"), "WEBP", quality=92, method=4, lossless=px <= 48)
            written += 1
    if anim:
        os.makedirs(ani, exist_ok=True)
        for st in STATES:
            frames = []
            for f in range(ANIM_FRAMES):
                svg = compose(spec, st, small=False, t=f / ANIM_FRAMES)
                frames.append(render_png(svg, 384).resize((192, 192), Image.LANCZOS))
            frames[0].save(os.path.join(ani, f"avatar_{slug}_{member}_{st}_192_anim.webp"), "WEBP", save_all=True,
                           append_images=frames[1:], duration=ANIM_MS, loop=0, quality=88, method=4)
            written += 1
    return written

HAT_POOL = ["antenna", "twin_antenna", "cap", "beanie", "headband", "star", "halo", "bow", "goggles", "headphones",
            "crest", "flower", "propeller", "cat_ears", "horns", "ears_round", "crown", "sprout", "wings", "mohawk"]

ICON_MIN = 0.05   # G9: members of one set differ on >= 5 % of pixels at 24 px (icon master)

def _thumb(spec):
    from PIL import Image
    return render_png(compose(spec, "idle"), 192).resize((48, 48), Image.LANCZOS)

def _icon_thumb(spec):
    return render_png(compose_icon(spec, "idle"), 24)

def specs_for(members, visual=True):
    """dedupe_hats + a visual gate: a member whose 48 px idle is < 4.5 % different from an earlier
    member of the same set, or whose 24 px icon is < ICON_MIN different, gets the next hat from HAT_POOL
    (deterministic, data exported to Kotlin)."""
    from qa_v2 import diff_ratio
    out = {}
    for slug, ms in members.items():
        sp = dedupe_hats(slug, ms)
        if visual:
            thumbs, icons = [], []
            for i, s in enumerate(sp):
                t, ic = _thumb(s), _icon_thumb(s)
                k = 0
                # themed hats of this set first, then the generic pool
                pool = [h for h in (SETS[slug][6] or []) if h != s["hat"]] + [h for h in HAT_POOL if h not in (SETS[slug][6] or [])]
                while (any(diff_ratio(t, o) < 0.045 for o in thumbs) or any(diff_ratio(ic, o) < ICON_MIN for o in icons)) and k < len(pool):
                    s["hat"] = pool[k]; k += 1
                    t, ic = _thumb(s), _icon_thumb(s)
                thumbs.append(t); icons.append(ic)
        out[slug] = dict(zip(ms, sp))
    return out

def finalize(out, specs):
    from extras_v2 import evolution, widgets
    evolution(os.path.join(out, "core-doi-hinh", "evolution"))
    core = specs["doi-hinh"]
    widgets(out, core["tien-dao"], [(core["doi-truong"], "working"), (core["thu-mon"], "idle"), (core["tien-ve-kien-thiet"], "thinking"), (core["tien-dao"], "success")])
    rel = [s for s, v in SETS.items() if v[0] != "internal"]
    json.dump(rel, open(os.path.join(out, "tokens", "v2-release-sets.json"), "w"), indent=1)
    skins = {s: dict(tier=v[0], colors=v[1], visor=v[2], glow=v[3], material=v[4], pattern=v[5], hats=v[6], emblems=v[7]) for s, v in SETS.items()}
    json.dump(skins, open(os.path.join(out, "tokens", "v2-skins.json"), "w"), ensure_ascii=False, indent=1)

def build(out, manifest, only=None):
    rows, members = load_members(manifest)
    specs = specs_for(members)
    jobs = []
    for slug, ms in members.items():
        if only and slug not in only:
            continue
        for i, m in enumerate(ms):
            anim = slug == "doi-hinh" or i == 0
            jobs.append((out, slug, m, specs[slug][m], anim))
    with ProcessPoolExecutor(8) as ex:
        n = sum(ex.map(export_one, jobs, chunksize=2))
    json.dump({s: {m: sp for m, sp in d.items()} for s, d in specs.items()}, open(os.path.join(out, "tokens", "v2-members.json"), "w"), ensure_ascii=False, indent=1)
    finalize(out, specs)
    return n, len(jobs)

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="avatars")
    ap.add_argument("--manifest", default="avatar-manifest.csv")
    ap.add_argument("--only", nargs="*")
    a = ap.parse_args()
    os.makedirs(os.path.join(a.out, "tokens"), exist_ok=True)
    n, j = build(a.out, a.manifest, a.only)
    print(f"members={j} files={n}")
