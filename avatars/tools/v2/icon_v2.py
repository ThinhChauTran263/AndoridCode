# -*- coding: utf-8 -*-
"""AndroidCode avatars v2 - "icon" optical master for 16/24/32 px (and the Compose <= 32 dp path).

One bold blob: head + visor fill the crop circle, two big glowing eyes, ONE identity cue
(head colour + a single-colour hat silhouette). No rod, handles, torso, belly number, pattern or material.
Status lives in a clean corner dot (cut out of the head) and only when the bot is not idle.
Mirrored 1:1 by compose/.../v2/BotV2Spec.kt (BotV2Geometry.ICON) and BotV2HatPaths.ICON.
"""
import re
from botv2 import HATS, hat_none, rr, circ, path, shade, contrast, lum, desaturate, ERROR_RED, ERROR_VISOR, SLEEP_VISOR, CROP_R, BG_LIGHT, BG_DARK

ICON = dict(
    head=(52, 146, 408, 304, 150),
    visor=(116, 208, 280, 176, 88),
    eye=(80, 126), eye_dx=74, eye_cy=296,
    hat_box=(116, 152, 280, 200),       # virtual head box the hat silhouettes are fitted to
    hat_scale=1.6,                      # ... then scaled about (256, head top) so the cue reads at 16 px
    dot=(372, 372, 52), dot_cut=76,     # status dot (cx, cy, r) and the cut-out radius in the head
)

HAT_MIN = 1.8

STATUS_DOT = {
    "thinking": "#F2B53C",
    "working": "#2F8CFF",
    "success": "#22B573",
    "error": "#FF4D5E",
    "sleeping": "#8A94A6",
}

def hat_colour(c):
    """single hat colour that separates from the head (>= 1.45:1) - the member's one identity cue"""
    acc, head = c["acc"], c["head"]
    if contrast(acc, head) >= HAT_MIN:
        return acc
    k = 0.2 if lum(head) < 0.18 else -0.2
    for i in range(1, 6):
        cand = shade(acc, k * i / 2)
        if contrast(cand, head) >= HAT_MIN:
            return cand
    return shade(head, 0.35 if lum(head) < 0.18 else -0.3)

def _mono(frag, col):
    """flatten a hat fragment to one colour, drop thin decoration (opacity / dashes)"""
    frag = re.sub(r'(fill|stroke)="#[0-9A-Fa-f]{6}"', lambda m: f'{m.group(1)}="{col}"', frag)
    return frag

def hat_icon(c):
    fn = HATS.get(c.get("hat", "none"), hat_none)
    col = hat_colour(c)
    back, front = fn(ICON["hat_box"], dict(acc=col, acc2=col), True)
    k, ty = ICON["hat_scale"], ICON["head"][1]
    g = lambda f: f'<g transform="translate(256 {ty}) scale({k}) translate(-256 {-ty})">{_mono(f, col)}</g>' if f else ""
    return g(back), g(front)

def icon_eyes(state, glow):
    vx, vy, vw, vh, vr = ICON["visor"]
    ew, eh = ICON["eye"]
    m = vx + vw / 2
    ey, dx = ICON["eye_cy"], ICON["eye_dx"]
    out = []
    for side in (-1, 1):
        ex = m + side * dx
        if state == "idle":
            out.append(rr(ex - ew / 2, ey - eh / 2, ew, eh, ew / 2, glow))
        elif state == "thinking":
            h2 = eh * 0.72
            out.append(rr(ex - ew / 2 + ew * 0.28, ey - eh / 2 - eh * 0.24, ew, h2, ew / 2, glow))
        elif state == "working":
            # focused: flat bars glancing down-left at the work
            h2 = eh * 0.32
            out.append(rr(ex - ew * 0.62 - ew * 0.22, ey + eh * 0.12, ew * 1.24, h2, h2 / 2, glow))
        elif state == "success":
            out.append(path(f"M{ex-ew*0.78} {ey+eh*0.16} Q{ex} {ey-eh*0.66} {ex+ew*0.78} {ey+eh*0.16}", stroke=glow, sw=ew * 0.5))
        elif state == "error":
            s = ew * 0.6
            out.append(path(f"M{ex-s} {ey-s} L{ex+s} {ey+s} M{ex+s} {ey-s} L{ex-s} {ey+s}", stroke=ERROR_RED, sw=ew * 0.46))
        elif state == "sleeping":
            out.append(path(f"M{ex-ew*0.7} {ey+eh*0.2} Q{ex} {ey+eh*0.56} {ex+ew*0.7} {ey+eh*0.2}", stroke=glow, sw=ew * 0.36, extra=' opacity="0.7"'))
    return "".join(out)

def compose_icon(spec, state, disabled=False):
    c = dict(spec)
    visor = ERROR_VISOR if state == "error" else SLEEP_VISOR if state == "sleeping" else c["visor"]
    hx, hy, hw, hh, hr = ICON["head"]
    vx, vy, vw, vh, vr = ICON["visor"]
    back, front = hat_icon(c)
    gloss = rr(hx + 40, hy + 92, 26, 64, 13, "#FFFFFF", f' opacity="0.85" transform="rotate(24 {hx+53} {hy+124})"')
    body = back + rr(hx, hy, hw, hh, hr, c["head"]) + gloss + rr(vx, vy, vw, vh, vr, visor) + icon_eyes(state, c["glow"]) + front
    dcx, dcy, dr = ICON["dot"]
    show_dot = state in STATUS_DOT and not disabled
    defs = f'<clipPath id="crop"><circle cx="256" cy="256" r="{CROP_R}"/></clipPath>'
    if show_dot:
        defs += (f'<mask id="cut" maskUnits="userSpaceOnUse" x="0" y="0" width="512" height="512">'
                 f'<rect x="0" y="0" width="512" height="512" fill="#FFFFFF"/>{circ(dcx, dcy, ICON["dot_cut"], "#000000")}</mask>')
        body = f'<g mask="url(#cut)">{body}</g>' + circ(dcx, dcy, dr, STATUS_DOT[state])
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">'
           f'<defs>{defs}</defs><g clip-path="url(#crop)">{body}</g></svg>')
    if disabled:
        svg = re.sub(r"#[0-9A-Fa-f]{6}", lambda m: m.group(0) if m.group(0) in ("#FFFFFF", "#000000") else desaturate(m.group(0)), svg).replace('<svg ', '<svg opacity="0.55" ', 1)
    return svg
