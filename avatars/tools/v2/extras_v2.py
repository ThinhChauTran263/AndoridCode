# -*- coding: utf-8 -*-
"""v2 evolution overlays, widgets and the 16/24 px comparison page (QA)."""
import json, os, sys, io
sys.path.insert(0, os.path.dirname(__file__))
from botv2 import compose, circ, rr, path, EMBLEMS, STATES, desat_svg
from build_v2 import render_png

HEAD = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512"><defs><clipPath id="crop"><circle cx="256" cy="256" r="220"/></clipPath></defs><g clip-path="url(#crop)">'
TAIL = "</g></svg>"
CHIP = (378, 378, 40)       # rank chip, bottom-right, inside R220
MEDAL = (134, 382, 34)      # medal slot, bottom-left (stacks upward)

LEVELS = [("l1-tap-su", "#B07A47", 1, "chev"), ("l2-chinh-thuc", "#8E99A6", 2, "chev"), ("l3-ky-cuu", "#D9A33A", 3, "chev"),
          ("l4-huyen-thoai", "#7B4FD6", 1, "star"), ("l5-huyen-thoai-vang", "#D9A33A", 2, "star")]
MEDALS = [("bug", "#D7263D", "bug"), ("release", "#2E9E5B", "rocket"), ("review", "#2F6FD6", "eye"), ("night", "#7B4FD6", "moon"), ("streak", "#D4A73A", "flame")]

def chip(color, n, kind):
    x, y, r = CHIP
    out = circ(x, y, r + 7, "#FFFFFF") + circ(x, y, r, color)
    if kind == "chev":
        for i in range(n):
            yy = y + 10 - (n - 1) * 9 + i * 18
            out += path(f"M{x-17} {yy} L{x} {yy-12} L{x+17} {yy}", stroke="#FFFFFF", sw=8)
    else:
        for i in range(n):
            ox = x + (i - (n - 1) / 2) * 24
            s = 0.34 if n == 1 else 0.26
            out += f'<g transform="translate({ox-50*s} {y-50*s}) scale({s})">{EMBLEMS["star"]("#FFFFFF")}</g>'
    return out

def medal(color, icon):
    x, y, r = MEDAL
    return circ(x, y, r + 7, "#FFFFFF") + circ(x, y, r, color) + f'<g transform="translate({x-20} {y-20}) scale(0.4)">{EMBLEMS[icon]("#FFFFFF")}</g>'

def evolution(out_dir):
    os.makedirs(out_dir, exist_ok=True)
    for slug, col, n, kind in LEVELS:
        open(os.path.join(out_dir, f"evo-{slug}.svg"), "w").write(HEAD + chip(col, n, kind) + TAIL)
    specks = "".join(circ(x, y, r, "#9A8F7E", ' opacity="0.85"') for x, y, r in [(170, 120, 7), (214, 96, 5), (330, 110, 6), (366, 150, 4), (150, 300, 6), (352, 296, 5), (300, 82, 4)])
    open(os.path.join(out_dir, "evo-dust.svg"), "w").write(HEAD + specks + TAIL)
    web = path("M120 150 Q150 150 160 112 M120 150 Q156 126 150 96 M120 150 L172 132", stroke="#B8B0A2", sw=4, extra=' opacity="0.9"')
    open(os.path.join(out_dir, "evo-faded.svg"), "w").write(HEAD + specks + web + TAIL)
    for slug, col, icon in MEDALS:
        open(os.path.join(out_dir, f"evo-medal-{slug}.svg"), "w").write(HEAD + medal(col, icon) + TAIL)

def card(w, h, bg, inner):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">{rr(0, 0, w, h, 48, bg)}{inner}</svg>'

STATE_DOT = {"idle": "#9AA0A6", "thinking": "#F2B53C", "working": "#2F6FD6", "success": "#2E9E5B", "error": "#D7263D", "sleeping": "#7B4FD6"}

def nest(svg, x, y, s):
    inner = svg.split(">", 1)[1].rsplit("</svg>", 1)[0]
    return f'<g transform="translate({x} {y}) scale({s})">{inner}</g>'

def widgets(root, spec_core, squad):
    from PIL import Image
    ws = os.path.join(root, "widgets", "widget-small"); wm = os.path.join(root, "widgets", "widget-medium")
    os.makedirs(ws, exist_ok=True); os.makedirs(wm, exist_ok=True)
    for st in STATES:
        av = compose(spec_core, st)
        inner = nest(av, 40, 22, 0.625) + circ(332, 332, 26, "#FFFFFF") + circ(332, 332, 18, STATE_DOT[st])
        svg = card(400, 400, "#FFFFFF", inner)
        open(os.path.join(ws, f"widget_small_tien-dao_{st}.svg"), "w").write(svg)
        render_png(svg, 400).save(os.path.join(ws, f"widget_small_tien-dao_{st}.webp"), "WEBP", quality=92)
    inner = ""
    for i, (sp, st) in enumerate(squad):
        x = 24 + i * 190
        inner += nest(compose(sp, st), x, 70, 0.36) + circ(x + 160, 250, 14, "#FFFFFF") + circ(x + 160, 250, 9, STATE_DOT[st])
    svg = card(800, 400, "#FFFFFF", inner)
    open(os.path.join(wm, "widget_medium_squad.svg"), "w").write(svg)
    im = render_png(svg, 800)
    im.save(os.path.join(wm, "widget_medium_squad.webp"), "WEBP", quality=92)

def grok_style_ref(color):
    """generic 'single blob + two pill eyes + gloss' reference drawn from scratch (style only, not a logo)"""
    return (HEAD + circ(256, 256, 200, color) + rr(196, 196, 34, 92, 17, "#FFFFFF") + rr(282, 196, 34, 92, 17, "#FFFFFF") +
            rr(150, 120, 26, 60, 13, "#FFFFFF", ' opacity="0.85" transform="rotate(-38 163 150)"') + TAIL)
