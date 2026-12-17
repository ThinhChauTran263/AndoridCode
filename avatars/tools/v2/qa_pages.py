# -*- coding: utf-8 -*-
"""QA visual pages: v1->v2 before/after sheets and the 16/24 px comparison against a Grok-style
reference family (generic single-blob + pill-eyes avatars drawn from scratch; style reference only)."""
import os, sys, io
sys.path.insert(0, os.path.dirname(__file__))
from PIL import Image, ImageDraw, ImageFont
from build_v2 import render_png, set_dir
from extras_v2 import grok_style_ref

LIGHT, DARK = "#FAF9F5", "#0E1116"

def font(sz):
    for p in ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"):
        if os.path.exists(p):
            return ImageFont.truetype(p, sz)
    return ImageFont.load_default()

def load(path, px):
    if not os.path.exists(path) and os.path.exists(path.rsplit("_", 1)[0] + "_192.webp"):
        return Image.open(path.rsplit("_", 1)[0] + "_192.webp").convert("RGBA").resize((px, px), Image.LANCZOS)
    if not os.path.exists(path):
        im = Image.new("RGBA", (px, px), (0, 0, 0, 0)); d = ImageDraw.Draw(im); d.line([(0, 0), (px, px)], fill="#f00"); return im
    return Image.open(path).convert("RGBA").resize((px, px), Image.LANCZOS) if Image.open(path).size != (px, px) else Image.open(path).convert("RGBA")

def strip(images, sizes, bg, pad=8):
    w = sum(s + pad for s in sizes) * len(images) + pad
    h = max(sizes) + 2 * pad
    out = Image.new("RGB", (w, h), bg)
    x = pad
    for imgs in images:
        for s, im in zip(sizes, imgs):
            out.paste(im, (x, pad + (max(sizes) - s) // 2), im); x += s + pad
    return out

def before_after(old_root, new_root, out_path, rows, sizes=(128, 48, 24, 16), title=""):
    """rows: list of (label, set, member, state)"""
    F, f2 = font(22), font(15)
    blocks = []
    for label, s, m, st in rows:
        imgs = {}
        for tag, root in (("v1", old_root), ("v2", new_root)):
            base = os.path.join(root, set_dir(s), "export", "webp")
            imgs[tag] = [load(os.path.join(base, f"avatar_{s}_{m}_{st}_{px}.webp"), px) for px in sizes]
        blocks.append((label, imgs))
    sw = sum(s + 8 for s in sizes) + 8
    W = 230 + 4 * sw + 30
    H = 70 + len(blocks) * (max(sizes) + 22)
    img = Image.new("RGB", (W, H), "#C9CCD1"); d = ImageDraw.Draw(img)
    d.text((12, 12), title, fill="#111", font=F)
    for i, hdr in enumerate(["v1 (trước) - sáng", "v1 (trước) - tối", "v2 (sau) - sáng", "v2 (sau) - tối"]):
        d.text((230 + i * sw + (10 if i < 2 else 30), 44), hdr, fill="#111", font=f2)
    for r, (label, imgs) in enumerate(blocks):
        y = 66 + r * (max(sizes) + 22)
        d.text((12, y + max(sizes) // 2), label, fill="#111", font=f2)
        x = 230
        for tag in ("v1", "v2"):
            for bg in (LIGHT, DARK):
                st = strip([imgs[tag]], sizes, bg)
                img.paste(st, (x, y)); x += sw
            x += 30 if tag == "v1" else 0
    img.save(out_path)
    return out_path

def grok_compare(new_root, out_path, picks, sizes=(48, 24, 16)):
    F, f2 = font(22), font(15)
    refs = [render_png(grok_style_ref(c), 192) for c in ("#FF2D3D", "#2F8CFF", "#8B5CF6", "#22B573")]
    ours = []
    for s, m in picks:
        base = os.path.join(new_root, set_dir(s), "export", "webp")
        ours.append([load(os.path.join(base, f"avatar_{s}_{m}_idle_{px}.webp"), px) for px in sizes])
    def row(images_by_size):
        return images_by_size
    reflist = [[r.resize((px, px), Image.LANCZOS) for px in sizes] for r in refs]
    sw = (sum(sizes) + 8 * len(sizes) + 8)
    W = 240 + max(len(reflist), len(ours)) * sw
    H = 60 + 4 * (max(sizes) + 20) + 20
    img = Image.new("RGB", (W, H), "#C9CCD1"); d = ImageDraw.Draw(img)
    d.text((12, 12), "16/24/48 px: mẫu phong cách Grok-style (blob + 2 mắt) vs AndroidCode v2", fill="#111", font=F)
    lines = [("Grok-style - sáng", reflist, LIGHT), ("Grok-style - tối", reflist, DARK), ("AndroidCode v2 - sáng", ours, LIGHT), ("AndroidCode v2 - tối", ours, DARK)]
    for r, (label, imgs, bg) in enumerate(lines):
        y = 50 + r * (max(sizes) + 20)
        d.text((12, y + max(sizes) // 2 - 8), label, fill="#111", font=f2)
        x = 240
        for im in imgs:
            st = strip([im], sizes, bg); img.paste(st, (x, y)); x += st.size[0] + 6
    img.save(out_path)
    return out_path

def zoom(path, k=3):
    im = Image.open(path); im.resize((im.size[0] * k, im.size[1] * k), Image.NEAREST).save(path.replace(".png", f"-x{k}.png"))
