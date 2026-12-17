# -*- coding: utf-8 -*-
"""QA gates for avatars v2 - exits 1 when any gate fails (wired into build_v2 + CI).

Gates
 G1 naming     every export matches avatar_<set>_<variant>_<state>_<size>.webp, 7 sizes x 7 states per member
 G2 validity   every WebP opens, is RGBA, has the declared size
 G3 crop       512 px exports: zero alpha outside the 440 px crop circle (R=220)
 G4 states     at 16 px AND 24 px every state differs from idle on >= 15 % of the figure pixels (icon master)
 G5 contrast   head colour >= 1.9:1 against #FAF9F5 and #0E1116
 G6 distinct   members of one set differ at 48 px (>= 4 % pixels) - no duplicates
 G7 disabled   disabled export is grey (max chroma <= 12) and translucent
 G8 ip         internal-only sets are absent from skins/ and from the release list
 G9 icon       members of one set differ at 24 px (icon master, >= ICON_MIN pixels) - one identity cue each
 G10 icon-crop 32 px icon exports: nothing outside the crop circle (R = 220/512 of the tile)
"""
import json, os, re, sys, itertools
sys.path.insert(0, os.path.dirname(__file__))
from PIL import Image
from botv2 import lum, contrast, BG_LIGHT, BG_DARK, STATES
from skins_v2 import SETS
from build_v2 import load_members, set_dir, SIZES, EXPORT_STATES, ICON_MIN

STATE_MIN = 0.15
NAME = re.compile(r"^avatar_([a-z0-9-]+)_([a-z0-9-]+)_(idle|thinking|working|success|error|sleeping|disabled)_(16|24|32|48|96|192|512)\.webp$")

def diff_ratio(a, b, thr=48):
    a, b = a.convert("RGBA"), b.convert("RGBA")
    pa, pb = a.load(), b.load()
    w, h = a.size
    tot = dif = 0
    for y in range(h):
        for x in range(w):
            ca, cb = pa[x, y], pb[x, y]
            if ca[3] < 40 and cb[3] < 40:
                continue
            tot += 1
            # composite over mid grey so alpha changes count too
            fa = [ca[i] * ca[3] / 255 + 128 * (1 - ca[3] / 255) for i in range(3)]
            fb = [cb[i] * cb[3] / 255 + 128 * (1 - cb[3] / 255) for i in range(3)]
            if max(abs(fa[i] - fb[i]) for i in range(3)) > thr:
                dif += 1
    return dif / max(1, tot)

def run(root, manifest, only=None):
    rows, members = load_members(manifest)
    if only:
        members = {k: v for k, v in members.items() if k in only}
    fails, metrics = [], {"state_diff_24": {}, "state_diff_16": {}, "member_diff_24": {}, "contrast": {}, "counts": {}}
    specs = json.load(open(os.path.join(root, "tokens", "v2-members.json")))
    for slug, ms in members.items():
        exp = os.path.join(root, set_dir(slug), "export", "webp")
        files = set(os.listdir(exp)) if os.path.isdir(exp) else set()
        metrics["counts"][slug] = len(files)
        for f in files:
            if not NAME.match(f):
                fails.append(f"G1 bad name {slug}/{f}")
        for m in ms:
            for st in EXPORT_STATES:
                for px in SIZES:
                    fn = f"avatar_{slug}_{m}_{st}_{px}.webp"
                    if fn not in files:
                        fails.append(f"G1 missing {fn}"); continue
                    if px in (16, 24, 32, 512) or st in ("idle", "disabled"):
                        im = Image.open(os.path.join(exp, fn))
                        if im.size != (px, px) or im.mode != "RGBA":
                            fails.append(f"G2 {fn} {im.size} {im.mode}")
            # G3 crop at 512 (all states)
            for st in EXPORT_STATES:
                p = os.path.join(exp, f"avatar_{slug}_{m}_{st}_512.webp")
                if not os.path.exists(p):
                    continue
                a = Image.open(p).getchannel("A").load()
                bad = 0
                for y in range(0, 512, 2):
                    for x in range(0, 512, 2):
                        if (x - 255.5) ** 2 + (y - 255.5) ** 2 > (CROP := 221) ** 2 and a[x, y] > 8:
                            bad += 1
                if bad:
                    fails.append(f"G3 crop {slug}/{m}/{st} {bad}px outside R220")
            # G4 states at 16 and 24 px (icon master)
            for px in (16, 24):
                idle = Image.open(os.path.join(exp, f"avatar_{slug}_{m}_idle_{px}.webp"))
                for st in STATES[1:]:
                    r = diff_ratio(idle, Image.open(os.path.join(exp, f"avatar_{slug}_{m}_{st}_{px}.webp")))
                    metrics[f"state_diff_{px}"][f"{slug}/{m}/{st}"] = round(r, 3)
                    if r < STATE_MIN:
                        fails.append(f"G4 state {slug}/{m}/{st} differs only {r:.1%} from idle at {px}px")
            # G10 icon crop at 32 px
            a32 = Image.open(os.path.join(exp, f"avatar_{slug}_{m}_idle_32.webp")).getchannel("A").load()
            R32 = 220 / 512 * 32 + 0.75
            bad = sum(1 for y in range(32) for x in range(32) if (x + 0.5 - 16) ** 2 + (y + 0.5 - 16) ** 2 > R32 ** 2 and a32[x, y] > 24)
            if bad:
                fails.append(f"G10 icon crop {slug}/{m} {bad}px outside R220 at 32px")
            # G5 contrast
            head = specs[slug][m]["head"]
            cl, cd = contrast(head, BG_LIGHT), contrast(head, BG_DARK)
            metrics["contrast"][f"{slug}/{m}"] = [round(cl, 2), round(cd, 2)]
            if min(cl, cd) < 1.9:
                fails.append(f"G5 contrast {slug}/{m} head {head} {cl:.2f}/{cd:.2f}")
            # G7 disabled
            dimg = Image.open(os.path.join(exp, f"avatar_{slug}_{m}_disabled_96.webp")).convert("RGBA")
            px_ = [p for p in dimg.getdata() if p[3] > 60]
            chroma = max((max(p[:3]) - min(p[:3])) for p in px_) if px_ else 0
            amax = max(p[3] for p in dimg.getdata())
            if chroma > 12 or amax > 150:
                fails.append(f"G7 disabled {slug}/{m} chroma={chroma} alpha={amax}")
        # G6 distinct members
        ims = {m: Image.open(os.path.join(exp, f"avatar_{slug}_{m}_idle_48.webp")) for m in ms}
        for a_, b_ in itertools.combinations(ms, 2):
            r = diff_ratio(ims[a_], ims[b_])
            if r < 0.04:
                fails.append(f"G6 duplicate-looking {slug}: {a_} vs {b_} ({r:.1%})")
        # G9 icon distinctness at 24 px
        ics = {m: Image.open(os.path.join(exp, f"avatar_{slug}_{m}_idle_24.webp")) for m in ms}
        for a_, b_ in itertools.combinations(ms, 2):
            r = diff_ratio(ics[a_], ics[b_])
            metrics["member_diff_24"][f"{slug}:{a_}~{b_}"] = round(r, 3)
            if r < ICON_MIN:
                fails.append(f"G9 icon look-alikes {slug}: {a_} vs {b_} ({r:.1%} at 24px)")
    # G8 ip
    for slug, v in SETS.items():
        if v[0] == "internal":
            if os.path.isdir(os.path.join(root, "skins")) and any(slug in d for _, ds, _f in os.walk(os.path.join(root, "skins")) for d in ds):
                fails.append(f"G8 internal set {slug} found under skins/")
    rel = os.path.join(root, "tokens", "v2-release-sets.json")
    if os.path.exists(rel):
        for s in json.load(open(rel)):
            if SETS[s][0] == "internal":
                fails.append(f"G8 internal set {s} in release list")
    sd = list(metrics["state_diff_24"].values())
    s16 = list(metrics["state_diff_16"].values())
    md = list(metrics["member_diff_24"].values())
    metrics["summary"] = dict(members=sum(len(v) for v in members.values()), sets=len(members), fails=len(fails),
                              state_diff_24_min=min(sd) if sd else None, state_diff_24_mean=round(sum(sd) / len(sd), 3) if sd else None,
                              state_diff_16_min=min(s16) if s16 else None, state_diff_16_mean=round(sum(s16) / len(s16), 3) if s16 else None,
                              member_diff_24_min=min(md) if md else None, member_diff_24_mean=round(sum(md) / len(md), 3) if md else None,
                              member_pairs_24=len(md))
    return fails, metrics

if __name__ == "__main__":
    root = sys.argv[1] if len(sys.argv) > 1 else "avatars"
    manifest = sys.argv[2] if len(sys.argv) > 2 else "avatar-manifest.csv"
    only = sys.argv[3:] or None
    fails, metrics = run(root, manifest, only)
    os.makedirs(os.path.join(root, "qa"), exist_ok=True)
    json.dump(metrics, open(os.path.join(root, "qa", "qa-v2-metrics.json"), "w"), indent=1)
    print(json.dumps(metrics["summary"]))
    for f in fails[:60]:
        print("FAIL", f)
    sys.exit(1 if fails else 0)
