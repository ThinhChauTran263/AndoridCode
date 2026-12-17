#!/usr/bin/env python3
"""On-demand ringless 256 px actor sprites (v2) for LivingBotAvatar / ExpressiveBotAvatar.

v2 rule: actor sprites are NOT committed (export/actor/ is git-ignored). Generate them when packaging:
    python avatars/tools/export_actor_sprites.py              # release sets only
    python avatars/tools/export_actor_sprites.py --all        # include internal-only (local use)
"""
import argparse, os, sys
from concurrent.futures import ProcessPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "v2"))
from botv2 import compose, STATES
from skins_v2 import SETS
from build_v2 import load_members, specs_for, set_dir, render_png

AVATARS = os.path.dirname(HERE)

def _one(job):
    root, slug, m, spec = job
    from PIL import Image
    d = os.path.join(root, set_dir(slug), "export", "actor")
    os.makedirs(d, exist_ok=True)
    n = 0
    for st in STATES:
        render_png(compose(spec, st), 512).resize((256, 256), Image.LANCZOS).save(os.path.join(d, f"actor_{slug}_{m}_{st}_256.webp"), "WEBP", quality=45, method=6)
        n += 1
    return n

def export_all_actor_sprites(root=AVATARS, include_internal=False, manifest=None):
    manifest = manifest or os.path.join(os.path.dirname(root), "avatar-manifest.csv")
    _, members = load_members(manifest)
    if not include_internal:
        members = {s: v for s, v in members.items() if SETS[s][0] != "internal"}
    specs = specs_for(members)
    jobs = [(root, s, m, specs[s][m]) for s, ms in members.items() for m in ms]
    with ProcessPoolExecutor() as ex:
        return sum(ex.map(_one, jobs, chunksize=4))

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--all", action="store_true")
    a = ap.parse_args()
    print("actor sprites:", export_all_actor_sprites(include_internal=a.all))
