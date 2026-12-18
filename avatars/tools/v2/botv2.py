# -*- coding: utf-8 -*-
"""AndroidCode avatars v2 - one shared foosball-bot skeleton for every set.

Geometry, state faces and poses live here and are mirrored 1:1 by
compose/.../v2/BotV2Skeleton.kt (same numbers, 512x512 design space).
No gradients, no filters, no text: flat shapes only, clipped to the 440px crop circle.
"""
import colorsys, math

W = 512
CX = CY = 256
CROP_R = 220

STATES = ["idle", "thinking", "working", "success", "error", "sleeping"]

# ---------------------------------------------------------------- geometry
# (x, y, w, h, r) rounded rects in the 512 design space
GEOM = {
    "normal": dict(
        head=(112, 96, 288, 232, 110),
        visor=(142, 150, 228, 136, 66),
        eye=(38, 62), eye_dx=48, eye_cy=218,
        torso=(174, 322, 164, 110, 44),
        foot=(220, 418, 72, 32, 14),
        rod=(76, 360, 360, 24, 12),
        grip=32,
        pivot=(256, 450),
    ),
    # optical size for <= 24 px: bigger head, bigger eyes, thicker rod, no small details
    "small": dict(
        head=(84, 80, 344, 280, 132),
        visor=(116, 144, 280, 170, 82),
        eye=(64, 100), eye_dx=62, eye_cy=229,
        torso=(152, 346, 208, 102, 48),
        foot=(206, 430, 100, 20, 10),
        rod=(90, 376, 332, 40, 20),
        grip=0,
        pivot=(256, 450),
    ),
}

HAT_SCALE = 1.22

POSES = {
    "idle": "",
    "thinking": "rotate(-8 256 450)",
    "working": "rotate(7 256 450)",
    "success": "translate(0 -16)",
    "error": "translate(0 6) rotate(-4 256 450)",
    "sleeping": "translate(0 8) rotate(6 256 450)",
}

ERROR_RED = "#FF4D5E"
ERROR_VISOR = "#3D1018"
SLEEP_VISOR = "#0A0D12"
INK = "#151A22"
WHITE = "#FFFFFF"

# ---------------------------------------------------------------- colour helpers
def hex2rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))

def rgb2hex(c):
    return "#%02X%02X%02X" % tuple(max(0, min(255, round(v * 255))) for v in c)

def lum(h):
    def ch(v):
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = hex2rgb(h)
    return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)

def contrast(a, b):
    la, lb = lum(a), lum(b)
    if la < lb:
        la, lb = lb, la
    return (la + 0.05) / (lb + 0.05)

BG_LIGHT, BG_DARK = "#FAF9F5", "#0E1116"

def fit_body(h, lo=0.075, hi=0.42):
    """Move lightness until the colour reads on BOTH #FAF9F5 and #0E1116 (>=1.95:1 each)."""
    r, g, b = hex2rgb(h)
    hh, ll, ss = colorsys.rgb_to_hls(r, g, b)
    for _ in range(80):
        y = lum(rgb2hex(colorsys.hls_to_rgb(hh, ll, ss)))
        if y < lo:
            ll += 0.01
        elif y > hi:
            ll -= 0.01
        else:
            break
    return rgb2hex(colorsys.hls_to_rgb(hh, ll, ss))

def shade(h, k):
    r, g, b = hex2rgb(h)
    hh, ll, ss = colorsys.rgb_to_hls(r, g, b)
    ll = max(0, min(1, ll + k))
    return rgb2hex(colorsys.hls_to_rgb(hh, ll, ss))

def desaturate(h):
    y = lum(h)
    v = y ** (1 / 2.2)
    return rgb2hex((v, v, v))

# ---------------------------------------------------------------- svg helpers
def rr(x, y, w, h, r, fill, extra=""):
    return f'<rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="{r:g}" fill="{fill}"{extra}/>'

def circ(cx, cy, r, fill, extra=""):
    return f'<circle cx="{cx:g}" cy="{cy:g}" r="{r:g}" fill="{fill}"{extra}/>'

def path(d, fill="none", stroke=None, sw=0, extra=""):
    s = f' stroke="{stroke}" stroke-width="{sw:g}" stroke-linecap="round" stroke-linejoin="round"' if stroke else ""
    return f'<path d="{d}" fill="{fill}"{s}{extra}/>'

# ---------------------------------------------------------------- hats (head accessories)
# every hat gets the head box (x, y, w, h) and the accessory colours; returns (back, front)
def _hx(b):
    x, y, w, h = b
    return x, y, w, h, x + w / 2

def hat_none(b, c, small):
    return "", ""

def hat_antenna(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 16 if not small else 26
    r = 20 if not small else 30
    return "", path(f"M{m} {y+6} L{m} {y-22}", stroke=c["acc"], sw=sw) + circ(m, y - 30, r, c["acc2"])

def hat_twin_antenna(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 14 if not small else 24
    r = 16 if not small else 24
    o = w * 0.22
    return "", (path(f"M{m-o} {y+14} L{m-o-18} {y-14}", stroke=c["acc"], sw=sw) + circ(m - o - 22, y - 20, r, c["acc2"]) +
                path(f"M{m+o} {y+14} L{m+o+18} {y-14}", stroke=c["acc"], sw=sw) + circ(m + o + 22, y - 20, r, c["acc2"]))

def hat_cap(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{x+w*0.14} {y+h*0.26} Q{m} {y-h*0.22} {x+w*0.86} {y+h*0.26} Z"
    brim = rr(m - w * 0.06, y + h * 0.2, w * 0.56, h * 0.1, h * 0.05, shade(c["acc"], -0.12))
    btn = "" if small else circ(m, y - h * 0.02, 10, c["acc2"])
    return "", path(d, fill=c["acc"]) + brim + btn

def hat_beanie(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{x+w*0.12} {y+h*0.3} Q{m} {y-h*0.3} {x+w*0.88} {y+h*0.3} Z"
    band = rr(x + w * 0.1, y + h * 0.2, w * 0.8, h * 0.13, h * 0.065, shade(c["acc"], -0.12))
    return "", path(d, fill=c["acc"]) + band + circ(m, y - h * 0.06, (22 if not small else 30), c["acc2"])

def hat_hardhat(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{x+w*0.12} {y+h*0.28} Q{m} {y-h*0.28} {x+w*0.88} {y+h*0.28} Z"
    brim = rr(x + w * 0.04, y + h * 0.22, w * 0.92, h * 0.1, h * 0.05, c["acc"])
    ridge = "" if small else rr(m - 12, y - h * 0.04, 24, h * 0.3, 12, c["acc2"])
    return "", path(d, fill=c["acc"]) + ridge + brim

def hat_chef(b, c, small):
    x, y, w, h, m = _hx(b)
    f, k = "#F3F0E8", ' stroke="#BDB6A6" stroke-width="7"'
    puff = circ(m - w * 0.2, y - h * 0.02, w * 0.17, f, k) + circ(m + w * 0.2, y - h * 0.02, w * 0.17, f, k) + circ(m, y - h * 0.1, w * 0.2, f, k)
    band = rr(x + w * 0.2, y - h * 0.02, w * 0.6, h * 0.2, 14, f, k)
    cover = rr(x + w * 0.2 + 4, y - h * 0.02 - 10, w * 0.6 - 8, 20, 6, f)
    return "", puff + band + cover

def hat_tophat(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", (rr(m - w * 0.22, y - h * 0.14, w * 0.44, h * 0.3, 10, c["acc"]) +
                ("" if small else rr(m - w * 0.22, y + h * 0.06, w * 0.44, 12, 0, c["acc2"])) +
                rr(m - w * 0.34, y + h * 0.1, w * 0.68, h * 0.08, h * 0.04, c["acc"]))

def hat_crown(b, c, small):
    x, y, w, h, m = _hx(b)
    l, r_ = m - w * 0.24, m + w * 0.24
    t, bt = y - h * 0.12, y + h * 0.1
    d = f"M{l} {bt} L{l} {t} L{l+w*0.12} {y} L{m} {t-8} L{r_-w*0.12} {y} L{r_} {t} L{r_} {bt} Z"
    return "", path(d, fill=c["acc"]) + ("" if small else circ(m, y + h * 0.02, 9, c["acc2"]))

def hat_halo(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 14 if not small else 22
    return "", f'<ellipse cx="{m}" cy="{y-h*0.04}" rx="{w*0.26}" ry="{h*0.06}" fill="none" stroke="{c["acc"]}" stroke-width="{sw}"/>'

def hat_headphones(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 18 if not small else 26
    band = path(f"M{x+w*0.06} {y+h*0.42} Q{x+w*0.06} {y-h*0.08} {m} {y-h*0.08} Q{x+w*0.94} {y-h*0.08} {x+w*0.94} {y+h*0.42}", stroke=c["acc"], sw=sw)
    cups = rr(x - w * 0.05, y + h * 0.34, w * 0.13, h * 0.34, w * 0.06, c["acc2"]) + rr(x + w * 0.92, y + h * 0.34, w * 0.13, h * 0.34, w * 0.06, c["acc2"])
    return band, cups

def hat_cat_ears(b, c, small):
    x, y, w, h, m = _hx(b)
    e1 = f"M{x+w*0.12} {y+h*0.24} L{x+w*0.16} {y-h*0.12} L{x+w*0.4} {y+h*0.06} Z"
    e2 = f"M{x+w*0.88} {y+h*0.24} L{x+w*0.84} {y-h*0.12} L{x+w*0.6} {y+h*0.06} Z"
    return path(e1, fill=c["acc"]) + path(e2, fill=c["acc"]), ""

def hat_horns(b, c, small):
    x, y, w, h, m = _hx(b)
    e1 = f"M{x+w*0.18} {y+h*0.18} Q{x+w*0.02} {y-h*0.06} {x+w*0.1} {y-h*0.16} Q{x+w*0.2} {y+h*0.0} {x+w*0.34} {y+h*0.06} Z"
    e2 = f"M{x+w*0.82} {y+h*0.18} Q{x+w*0.98} {y-h*0.06} {x+w*0.9} {y-h*0.16} Q{x+w*0.8} {y+h*0.0} {x+w*0.66} {y+h*0.06} Z"
    return path(e1, fill=c["acc"]) + path(e2, fill=c["acc"]), ""

def hat_sprout(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 12 if not small else 20
    l1 = f"M{m} {y-h*0.06} Q{m-w*0.2} {y-h*0.24} {m-w*0.24} {y-h*0.04} Q{m-w*0.1} {y+h*0.02} {m} {y-h*0.06} Z"
    l2 = f"M{m} {y-h*0.06} Q{m+w*0.2} {y-h*0.26} {m+w*0.24} {y-h*0.06} Q{m+w*0.1} {y+h*0.02} {m} {y-h*0.06} Z"
    return "", path(f"M{m} {y+8} L{m} {y-h*0.06}", stroke=c["acc"], sw=sw) + path(l1, fill=c["acc"]) + path(l2, fill=c["acc2"])

def hat_flame(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{m-w*0.16} {y+h*0.06} Q{m-w*0.2} {y-h*0.1} {m-w*0.06} {y-h*0.2} Q{m-w*0.04} {y-h*0.08} {m+w*0.02} {y-h*0.1} Q{m+w*0.04} {y-h*0.2} {m+w*0.12} {y-h*0.18} Q{m+w*0.22} {y-h*0.04} {m+w*0.16} {y+h*0.06} Z"
    return "", path(d, fill=c["acc"])

def hat_mohawk(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{m-w*0.2} {y+h*0.06} Q{m-w*0.1} {y-h*0.18} {m+w*0.18} {y-h*0.16} Q{m+w*0.08} {y-h*0.04} {m+w*0.2} {y+h*0.06} Z"
    return "", path(d, fill=c["acc"])

def hat_propeller(b, c, small):
    x, y, w, h, m = _hx(b)
    dome = path(f"M{m-w*0.18} {y+h*0.06} Q{m} {y-h*0.16} {m+w*0.18} {y+h*0.06} Z", fill=c["acc2"])
    blades = f'<ellipse cx="{m}" cy="{y-h*0.13}" rx="{w*0.24}" ry="{h*0.04 if not small else h*0.05}" fill="{c["acc"]}"/>'
    return "", dome + path(f"M{m} {y-h*0.06} L{m} {y-h*0.12}", stroke=c["acc"], sw=10) + blades

def hat_beret(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", f'<ellipse cx="{m-w*0.06}" cy="{y+h*0.04}" rx="{w*0.36}" ry="{h*0.1}" fill="{c["acc"]}"/>' + circ(m - w * 0.06, y - h * 0.06, 10 if not small else 14, c["acc"])

def hat_fedora(b, c, small):
    x, y, w, h, m = _hx(b)
    crown = path(f"M{m-w*0.24} {y+h*0.1} L{m-w*0.2} {y-h*0.1} Q{m} {y-h*0.02} {m+w*0.2} {y-h*0.1} L{m+w*0.24} {y+h*0.1} Z", fill=c["acc"])
    band = "" if small else rr(m - w * 0.235, y + h * 0.02, w * 0.47, 14, 0, c["acc2"])
    brim = f'<ellipse cx="{m}" cy="{y+h*0.11}" rx="{w*0.42}" ry="{h*0.05}" fill="{c["acc"]}"/>'
    return "", crown + band + brim

def hat_goggles(b, c, small):
    x, y, w, h, m = _hx(b)
    band = rr(x - 2, y + h * 0.12, w + 4, h * 0.09, h * 0.045, c["acc"])
    lenses = circ(m - w * 0.15, y + h * 0.16, h * 0.1, c["acc2"]) + circ(m + w * 0.15, y + h * 0.16, h * 0.1, c["acc2"])
    return "", band + lenses

def hat_helmet(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{x-6} {y+h*0.42} Q{x-6} {y-h*0.06} {m} {y-h*0.06} Q{x+w+6} {y-h*0.06} {x+w+6} {y+h*0.42} L{x+w-14} {y+h*0.42} Q{x+w-14} {y+h*0.06} {m} {y+h*0.06} Q{x+14} {y+h*0.06} {x+14} {y+h*0.42} Z"
    fin = "" if small else rr(m - 10, y - h * 0.12, 20, h * 0.16, 10, c["acc2"])
    return "", path(d, fill=c["acc"]) + fin

def hat_star(b, c, small):
    x, y, w, h, m = _hx(b)
    R = 34 if not small else 44
    pts = []
    for i in range(10):
        a = -math.pi / 2 + i * math.pi / 5
        rad = R if i % 2 == 0 else R * 0.45
        pts.append(f"{m+rad*math.cos(a):.1f} {y-14+rad*math.sin(a):.1f}")
    return "", path("M" + " L".join(pts) + " Z", fill=c["acc"])

def hat_bolt(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{m+6} {y-h*0.2} L{m-w*0.1} {y-h*0.0} L{m} {y-h*0.0} L{m-8} {y+h*0.12} L{m+w*0.1} {y-h*0.06} L{m} {y-h*0.06} Z"
    return "", path(d, fill=c["acc"])

def hat_bun(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", circ(m, y - h * 0.04, w * 0.12, c["acc"]) + rr(m - w * 0.1, y + h * 0.02, w * 0.2, 12, 6, c["acc2"])

def hat_flower(b, c, small):
    x, y, w, h, m = _hx(b)
    fx, fy, r = m + w * 0.24, y + h * 0.02, w * 0.07
    pet = "".join(circ(fx + r * math.cos(a), fy + r * math.sin(a), r * 0.8, c["acc"]) for a in [i * math.pi * 2 / 5 for i in range(5)])
    return "", pet + circ(fx, fy, r * 0.7, c["acc2"])

def hat_headband(b, c, small):
    x, y, w, h, m = _hx(b)
    band = rr(x + 2, y + h * 0.1, w - 4, h * 0.1, h * 0.05, c["acc"])
    knot = "" if small else path(f"M{x+w-6} {y+h*0.15} L{x+w+18} {y+h*0.06} L{x+w+14} {y+h*0.26} Z", fill=c["acc"])
    return "", band + knot

def hat_cone(b, c, small):  # party / wizard style cone
    x, y, w, h, m = _hx(b)
    d = f"M{m-w*0.2} {y+h*0.08} L{m+w*0.04} {y-h*0.22} L{m+w*0.2} {y+h*0.08} Z"
    return "", path(d, fill=c["acc"]) + ("" if small else circ(m + w * 0.04, y - h * 0.22, 12, c["acc2"]))

def hat_mortar(b, c, small):
    x, y, w, h, m = _hx(b)
    top = path(f"M{m-w*0.32} {y-h*0.02} L{m} {y-h*0.12} L{m+w*0.32} {y-h*0.02} L{m} {y+h*0.08} Z", fill=c["acc"])
    tas = "" if small else path(f"M{m+w*0.2} {y-h*0.02} L{m+w*0.22} {y+h*0.14}", stroke=c["acc2"], sw=8)
    return "", rr(m - w * 0.16, y, w * 0.32, h * 0.12, 8, c["acc"]) + top + tas

def hat_nonla(b, c, small):  # conical leaf hat
    x, y, w, h, m = _hx(b)
    d = f"M{x-w*0.06} {y+h*0.16} L{m} {y-h*0.2} L{x+w*1.06} {y+h*0.16} Z"
    rib = "" if small else path(f"M{x+w*0.18} {y+h*0.07} L{x+w*0.82} {y+h*0.07}", stroke=c["acc2"], sw=6)
    return "", path(d, fill=c["acc"]) + rib

def hat_radar(b, c, small):
    x, y, w, h, m = _hx(b)
    dish = path(f"M{m-w*0.18} {y-h*0.16} Q{m} {y+h*0.06} {m+w*0.18} {y-h*0.16} Z", fill=c["acc"])
    return "", path(f"M{m} {y+6} L{m} {y-h*0.06}", stroke=c["acc"], sw=14) + dish + ("" if small else circ(m, y - h * 0.14, 9, c["acc2"]))

def hat_periscope(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 26 if not small else 34
    return "", path(f"M{m+w*0.14} {y+10} L{m+w*0.14} {y-h*0.16} L{m+w*0.02} {y-h*0.16}", stroke=c["acc"], sw=sw) + ("" if small else circ(m + w * 0.0, y - h * 0.16, 10, c["acc2"]))

def hat_dome(b, c, small):  # space / diving bubble arc over head
    x, y, w, h, m = _hx(b)
    sw = 12 if not small else 18
    return f'<ellipse cx="{m}" cy="{y+h*0.5}" rx="{w*0.56}" ry="{h*0.62}" fill="none" stroke="{c["acc"]}" stroke-width="{sw}"/>', ""

def hat_keycap(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", rr(m - w * 0.17, y - h * 0.14, w * 0.34, h * 0.22, 14, c["acc"]) + ("" if small else rr(m - w * 0.12, y - h * 0.12, w * 0.24, h * 0.13, 10, c["acc2"]))

def hat_gear(b, c, small):
    x, y, w, h, m = _hx(b)
    gy, R = y - h * 0.06, w * 0.12
    teeth = "".join(rr(m - 9, gy - R - 12, 18, 24, 4, c["acc"], f' transform="rotate({a} {m} {gy})"') for a in range(0, 360, 45))
    return "", teeth + circ(m, gy, R, c["acc"]) + circ(m, gy, R * 0.4, c["acc2"])

def hat_note(b, c, small):
    x, y, w, h, m = _hx(b)
    sw = 14 if not small else 20
    return "", path(f"M{m+w*0.08} {y+4} L{m+w*0.08} {y-h*0.2} L{m+w*0.2} {y-h*0.14}", stroke=c["acc"], sw=sw) + f'<ellipse cx="{m+w*0.02}" cy="{y+2}" rx="{w*0.08}" ry="{h*0.05}" fill="{c["acc"]}"/>'

def hat_cloud(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", circ(m - w * 0.12, y - h * 0.02, w * 0.1, c["acc"]) + circ(m + w * 0.04, y - h * 0.08, w * 0.13, c["acc"]) + circ(m + w * 0.18, y - h * 0.0, w * 0.09, c["acc"]) + rr(m - w * 0.2, y - h * 0.02, w * 0.46, h * 0.1, 18, c["acc"])

def hat_sun(b, c, small):
    x, y, w, h, m = _hx(b)
    gy = y - h * 0.06
    rays = "".join(rr(m - 7, gy - 46, 14, 22, 7, c["acc"], f' transform="rotate({a} {m} {gy})"') for a in range(-90, 91, 30))
    return "", rays + circ(m, gy, 24, c["acc2"])

def hat_drop(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{m} {y-h*0.22} Q{m+w*0.12} {y-h*0.04} {m} {y+h*0.06} Q{m-w*0.12} {y-h*0.04} {m} {y-h*0.22} Z"
    return "", path(d, fill=c["acc"])

def hat_moon(b, c, small):
    x, y, w, h, m = _hx(b)
    d = f"M{m+w*0.06} {y-h*0.22} A{w*0.13} {w*0.13} 0 1 0 {m+w*0.1} {y+h*0.06} A{w*0.1} {w*0.1} 0 1 1 {m+w*0.06} {y-h*0.22} Z"
    return "", path(d, fill=c["acc"])

def hat_bow(b, c, small):
    x, y, w, h, m = _hx(b)
    bx, by = m + w * 0.26, y + h * 0.04
    return "", path(f"M{bx} {by} L{bx-34} {by-24} L{bx-34} {by+24} Z M{bx} {by} L{bx+34} {by-24} L{bx+34} {by+24} Z", fill=c["acc"]) + circ(bx, by, 11, c["acc2"])

def hat_lantern(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", (rr(m - 6, y - h * 0.08, 12, h * 0.12, 6, c["acc2"]) + f'<ellipse cx="{m}" cy="{y-h*0.14}" rx="{w*0.13}" ry="{h*0.08}" fill="{c["acc"]}"/>' +
                rr(m - w * 0.06, y - h * 0.24, w * 0.12, 10, 5, c["acc2"]))

def hat_die(b, c, small):
    x, y, w, h, m = _hx(b)
    s = w * 0.22
    pips = "" if small else "".join(circ(m + dx * s * 0.25, y - h * 0.08 - s * 0.1 + dy * s * 0.25, 7, c["acc2"]) for dx, dy in [(-1, -1), (0, 0), (1, 1)])
    return "", rr(m - s / 2, y - h * 0.08 - s * 0.6, s, s, 14, c["acc"], f' transform="rotate(10 {m} {y-h*0.12})"') + pips

def hat_card(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", rr(m - w * 0.08, y - h * 0.24, w * 0.16, h * 0.28, 8, c["acc"], f' transform="rotate(-12 {m} {y})"') + ("" if small else circ(m - 4, y - h * 0.1, 10, c["acc2"]))

def hat_ears_round(b, c, small):
    x, y, w, h, m = _hx(b)
    return circ(x + w * 0.16, y + h * 0.08, w * 0.12, c["acc"]) + circ(x + w * 0.84, y + h * 0.08, w * 0.12, c["acc"]), ""

def hat_wings(b, c, small):
    x, y, w, h, m = _hx(b)
    l = f"M{x+6} {y+h*0.36} Q{x-w*0.1} {y+h*0.08} {x-w*0.04} {y+h*0.02} Q{x+w*0.04} {y+h*0.18} {x+w*0.1} {y+h*0.24} Z"
    r_ = f"M{x+w-6} {y+h*0.36} Q{x+w*1.1} {y+h*0.08} {x+w*1.04} {y+h*0.02} Q{x+w*0.96} {y+h*0.18} {x+w*0.9} {y+h*0.24} Z"
    return path(l, fill=c["acc"]) + path(r_, fill=c["acc"]), ""

def hat_flag(b, c, small):
    x, y, w, h, m = _hx(b)
    px = m + w * 0.2
    return "", path(f"M{px} {y+10} L{px} {y-h*0.2}", stroke=c["acc2"], sw=10) + path(f"M{px} {y-h*0.2} L{px+w*0.16} {y-h*0.14} L{px} {y-h*0.07} Z", fill=c["acc"])

def hat_crest(b, c, small):  # tall fin crest
    x, y, w, h, m = _hx(b)
    d = f"M{m-w*0.28} {y+h*0.06} Q{m} {y-h*0.3} {m+w*0.28} {y+h*0.06} Q{m} {y-h*0.12} {m-w*0.28} {y+h*0.06} Z"
    return "", path(d, fill=c["acc"])

def hat_visorcap(b, c, small):
    x, y, w, h, m = _hx(b)
    return "", rr(x + w * 0.06, y + h * 0.04, w * 0.88, h * 0.12, h * 0.06, c["acc"]) + path(f"M{x+w*0.2} {y+h*0.12} Q{m} {y+h*0.3} {x+w*0.8} {y+h*0.12} Z", fill=c["acc2"])

HATS = {k[4:]: v for k, v in globals().items() if k.startswith("hat_")}

# ---------------------------------------------------------------- chest emblems (>= 48 px only)
# icons drawn in a 100x100 box, ink colour on a light badge
EMBLEMS = {
    "magnifier": lambda k: circ(44, 44, 22, "none", f' stroke="{k}" stroke-width="12"') + path("M60 60 L80 80", stroke=k, sw=14),
    "wrench": lambda k: path("M30 70 L62 38", stroke=k, sw=16) + circ(66, 34, 16, k) + circ(72, 28, 7, "#FFFFFF"),
    "pencil": lambda k: path("M28 72 L68 32", stroke=k, sw=18) + path("M22 78 L28 62 L38 72 Z", fill=k),
    "ruler": lambda k: rr(18, 38, 64, 24, 4, k) + "".join(rr(26 + i * 12, 38, 4, 12, 1, "#FFFFFF") for i in range(5)),
    "star": lambda k: path("M50 16 L59 39 L84 40 L64 55 L71 80 L50 66 L29 80 L36 55 L16 40 L41 39 Z", fill=k),
    "heart": lambda k: path("M50 80 L22 52 Q12 40 22 28 Q36 16 50 32 Q64 16 78 28 Q88 40 78 52 Z", fill=k),
    "plus": lambda k: rr(40, 18, 20, 64, 6, k) + rr(18, 40, 64, 20, 6, k),
    "bolt": lambda k: path("M56 12 L26 56 L48 56 L42 88 L74 42 L52 42 Z", fill=k),
    "gear": lambda k: "".join(rr(44, 14, 12, 72, 4, k, f' transform="rotate({a} 50 50)"') for a in (0, 45, 90, 135)) + circ(50, 50, 22, k) + circ(50, 50, 9, "#FFFFFF"),
    "leaf": lambda k: path("M24 76 Q20 30 74 22 Q82 70 24 76 Z", fill=k),
    "drop": lambda k: path("M50 14 Q78 50 70 64 Q60 84 40 80 Q22 72 28 56 Q34 40 50 14 Z", fill=k),
    "flame": lambda k: path("M50 12 Q76 40 70 62 Q64 84 50 84 Q30 84 28 64 Q28 48 42 40 Q40 54 50 56 Q58 40 50 12 Z", fill=k),
    "note": lambda k: path("M40 70 L40 22 L74 16 L74 62", stroke=k, sw=10) + circ(32, 70, 12, k) + circ(66, 64, 12, k),
    "eye": lambda k: path("M14 50 Q50 14 86 50 Q50 86 14 50 Z", fill=k) + circ(50, 50, 12, "#FFFFFF"),
    "key": lambda k: circ(34, 50, 16, "none", f' stroke="{k}" stroke-width="10"') + path("M50 50 L84 50 M74 50 L74 64 M84 50 L84 60", stroke=k, sw=10),
    "lock": lambda k: rr(26, 44, 48, 38, 8, k) + path("M36 46 L36 34 Q50 16 64 34 L64 46", stroke=k, sw=10),
    "shield": lambda k: path("M50 14 L80 26 Q80 64 50 86 Q20 64 20 26 Z", fill=k),
    "arrow": lambda k: path("M20 50 L74 50 M56 30 L78 50 L56 70", stroke=k, sw=14),
    "compass": lambda k: circ(50, 50, 30, "none", f' stroke="{k}" stroke-width="10"') + path("M50 26 L58 50 L50 74 L42 50 Z", fill=k),
    "anchor": lambda k: path("M50 22 L50 80 M30 40 L70 40 M24 62 Q50 92 76 62", stroke=k, sw=10) + circ(50, 20, 8, k),
    "pips": lambda k: "".join(circ(x, y, 9, k) for x, y in [(30, 30), (50, 50), (70, 70), (70, 30), (30, 70)]),
    "moon": lambda k: path("M60 16 A34 34 0 1 0 84 62 A26 26 0 1 1 60 16 Z", fill=k),
    "sun": lambda k: circ(50, 50, 18, k) + "".join(rr(46, 10, 8, 16, 4, k, f' transform="rotate({a} 50 50)"') for a in range(0, 360, 45)),
    "cloud": lambda k: circ(36, 56, 16, k) + circ(56, 46, 20, k) + circ(70, 60, 12, k) + rr(24, 56, 56, 18, 9, k),
    "snow": lambda k: path("M50 16 L50 84 M20 33 L80 67 M20 67 L80 33", stroke=k, sw=10),
    "wave": lambda k: path("M14 56 Q26 38 38 56 Q50 74 62 56 Q74 38 86 56", stroke=k, sw=12),
    "film": lambda k: rr(20, 26, 60, 48, 6, k) + "".join(rr(26 + i * 14, 32, 6, 6, 1, "#FFFFFF") + rr(26 + i * 14, 62, 6, 6, 1, "#FFFFFF") for i in range(4)),
    "camera": lambda k: rr(16, 34, 68, 44, 10, k) + rr(36, 24, 24, 14, 4, k) + circ(50, 56, 13, "#FFFFFF"),
    "terminal": lambda k: path("M24 34 L42 50 L24 66", stroke=k, sw=12) + rr(48, 62, 28, 10, 4, k),
    "bug": lambda k: f'<ellipse cx="50" cy="56" rx="18" ry="24" fill="{k}"/>' + circ(50, 28, 10, k) + path("M26 46 L36 50 M26 66 L36 62 M74 46 L64 50 M74 66 L64 62", stroke=k, sw=8),
    "pawn": lambda k: circ(50, 32, 14, k) + path("M38 48 L62 48 L68 78 L32 78 Z", fill=k),
    "rook": lambda k: path("M28 22 L38 22 L38 32 L46 32 L46 22 L54 22 L54 32 L62 32 L62 22 L72 22 L72 42 L64 46 L68 78 L32 78 L36 46 L28 42 Z", fill=k),
    "knight": lambda k: path("M34 80 L34 60 Q28 42 44 26 L56 16 L58 26 Q76 34 74 50 L62 46 L66 80 Z", fill=k),
    "crown": lambda k: path("M20 72 L20 32 L36 48 L50 24 L64 48 L80 32 L80 72 Z", fill=k),
    "whistle": lambda k: circ(40, 58, 20, k) + rr(40, 38, 42, 16, 6, k),
    "glove": lambda k: rr(30, 34, 40, 46, 14, k) + "".join(rr(30 + i * 11, 18, 9, 26, 4, k) for i in range(4)),
    "rocket": lambda k: path("M50 12 Q70 34 66 64 L34 64 Q30 34 50 12 Z", fill=k) + path("M34 54 L22 74 L36 68 Z M66 54 L78 74 L64 68 Z", fill=k) + circ(50, 40, 8, "#FFFFFF"),
    "planet": lambda k: circ(50, 50, 20, k) + f'<ellipse cx="50" cy="52" rx="38" ry="10" fill="none" stroke="{k}" stroke-width="7"/>',
    "cup": lambda k: path("M28 24 L72 24 L68 60 Q50 76 32 60 Z", fill=k) + rr(36, 72, 28, 10, 4, k),
    "bowl": lambda k: path("M16 44 L84 44 Q80 80 50 80 Q20 80 16 44 Z", fill=k) + path("M38 34 Q42 22 38 14 M56 34 Q60 22 56 14", stroke=k, sw=6),
    "flower": lambda k: "".join(circ(50 + 18 * math.cos(a), 50 + 18 * math.sin(a), 14, k) for a in [i * math.pi * 2 / 5 for i in range(5)]) + circ(50, 50, 10, "#FFFFFF"),
    "house": lambda k: path("M16 52 L50 20 L84 52 L74 52 L74 82 L26 82 L26 52 Z", fill=k),
    "chip": lambda k: rr(28, 28, 44, 44, 6, k) + "".join(rr(34 + i * 12, 16, 6, 12, 2, k) + rr(34 + i * 12, 72, 6, 12, 2, k) for i in range(3)),
    "hex": lambda k: path("M50 14 L82 32 L82 68 L50 86 L18 68 L18 32 Z", fill=k),
    "target": lambda k: circ(50, 50, 32, "none", f' stroke="{k}" stroke-width="9"') + circ(50, 50, 13, k),
    "box": lambda k: rr(20, 30, 60, 48, 6, k) + rr(20, 44, 60, 6, 0, "#FFFFFF"),
    "wheel": lambda k: circ(50, 50, 30, "none", f' stroke="{k}" stroke-width="10"') + path("M50 20 L50 80 M20 50 L80 50", stroke=k, sw=7),
    "spark": lambda k: path("M50 12 L58 42 L88 50 L58 58 L50 88 L42 58 L12 50 L42 42 Z", fill=k),
    "mask": lambda k: path("M14 36 Q50 26 86 36 Q86 70 62 70 Q50 58 38 70 Q14 70 14 36 Z", fill=k) + circ(34, 46, 7, "#FFFFFF") + circ(66, 46, 7, "#FFFFFF"),
    "scroll": lambda k: rr(26, 22, 48, 56, 6, k) + path("M36 38 L64 38 M36 50 L64 50 M36 62 L56 62", stroke="#FFFFFF", sw=5),
    "number": None,
}

def seven_seg(n, x, y, h, color):
    """jersey number drawn as 7-segment bars (no fonts, no <text>)"""
    segs = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg"}
    out = []
    t = h * 0.16
    wd = h * 0.55
    digits = str(n)
    total = len(digits) * wd + (len(digits) - 1) * t * 1.1
    ox = x - total / 2
    for d in digits:
        s = segs[d]
        hh = h / 2
        bars = {
            "a": (ox, y, wd, t), "g": (ox, y + hh - t / 2, wd, t), "d": (ox, y + h - t, wd, t),
            "f": (ox, y, t, hh), "b": (ox + wd - t, y, t, hh), "e": (ox, y + hh, t, hh), "c": (ox + wd - t, y + hh, t, hh),
        }
        for k in s:
            bx, by, bw, bh = bars[k]
            out.append(rr(bx, by, bw, bh, t / 2, color))
        ox += wd + t * 1.1
    return "".join(out)

# ---------------------------------------------------------------- patterns on the torso
def pattern_svg(kind, tx, ty, tw, th, col):
    if kind == "stripes":
        return "".join(rr(tx + 18 + i * 36, ty - 4, 16, th + 8, 0, col) for i in range(5))
    if kind == "hoops":
        return "".join(rr(tx - 4, ty + 22 + i * 36, tw + 8, 16, 0, col) for i in range(3))
    if kind == "sash":
        return path(f"M{tx-10} {ty+20} L{tx+30} {ty-10} L{tx+tw+10} {ty+th-20} L{tx+tw-30} {ty+th+10} Z", fill=col)
    if kind == "halves":
        return rr(tx + tw / 2, ty - 4, tw / 2 + 8, th + 8, 0, col)
    if kind == "chevron":
        return path(f"M{tx-6} {ty+16} L{tx+tw/2} {ty+56} L{tx+tw+6} {ty+16} L{tx+tw+6} {ty+40} L{tx+tw/2} {ty+80} L{tx-6} {ty+40} Z", fill=col)
    if kind == "dots":
        return "".join(circ(tx + 26 + (i % 4) * 42, ty + 26 + (i // 4) * 40, 9, col) for i in range(12))
    if kind == "check":
        return "".join(rr(tx + (i % 5) * 36, ty + (i // 5) * 36, 36, 36, 0, col) for i in range(20) if (i % 5 + i // 5) % 2 == 0)
    if kind == "collar":
        return path(f"M{tx+tw*0.3} {ty-2} L{tx+tw/2} {ty+30} L{tx+tw*0.7} {ty-2} Z", fill=col)
    return ""

# ---------------------------------------------------------------- material overlays on the head
def material_svg(kind, hx, hy, hw, hh, c, small):
    m = hx + hw / 2
    if kind == "gloss":
        if small:
            return ""
        return (rr(hx + hw * 0.16, hy + hh * 0.12, 22, 52, 11, WHITE, f' opacity="0.9" transform="rotate(-38 {hx+hw*0.16+11} {hy+hh*0.12+26})"') +
                rr(hx + hw * 0.27, hy + hh * 0.06, 18, 34, 9, WHITE, f' opacity="0.9" transform="rotate(-38 {hx+hw*0.27+9} {hy+hh*0.06+17})"'))
    if kind == "paper":
        return path(f"M{m} {hy-4} L{hx+hw+4} {hy-4} L{hx+hw+4} {hy+hh+4} L{m} {hy+hh+4} Z", fill=shade(c["head"], -0.07))
    if kind == "clay":
        return f'<ellipse cx="{m}" cy="{hy+hh*1.02}" rx="{hw*0.62}" ry="{hh*0.3}" fill="{shade(c["head"], -0.08)}"/>'
    if kind == "metal":
        return rr(hx - 4, hy + hh * 0.12, hw + 8, hh * 0.08, 0, shade(c["head"], 0.12)) + ("" if small else "".join(circ(hx + hw * f, hy + hh * 0.86, 7, shade(c["head"], -0.12)) for f in (0.2, 0.8)))
    if kind == "ceramic":
        return "" if small else rr(hx - 4, hy + hh * 0.84, hw + 8, 10, 0, c["acc2"]) + rr(hx - 4, hy + hh * 0.9, hw + 8, 5, 0, c["acc2"])
    if kind == "pixel":
        return "" if small else "".join(rr(hx + hw * fx, hy + hh * fy, 22, 22, 0, shade(c["head"], 0.1)) for fx, fy in ((0.18, 0.1), (0.26, 0.1), (0.18, 0.18)))
    if kind == "fabric":
        return "" if small else rr(hx + 14, hy + 14, hw - 28, hh - 28, max(0, hh * 0.42), "none", f' stroke="{shade(c["head"], 0.14)}" stroke-width="5" stroke-dasharray="14 12"')
    if kind == "lacquer":
        return material_svg("gloss", hx, hy, hw, hh, c, small)
    return ""

# ---------------------------------------------------------------- faces
def eyes_svg(state, g, c, small, blink=1.0, phase=None):
    vx, vy, vw, vh, vr = g["visor"]
    ew, eh = g["eye"]
    eh = eh * blink
    m = vx + vw / 2
    ey = g["eye_cy"]
    dx = g["eye_dx"]
    glow = c["glow"]
    out = []
    for side in (-1, 1):
        ex = m + side * dx
        if state == "idle":
            out.append(rr(ex - ew / 2, ey - eh / 2, ew, eh, ew / 2, glow))
        elif state == "thinking":
            h2 = eh * 0.78
            out.append(rr(ex - ew / 2 + ew * 0.32, ey - eh / 2 - eh * 0.28, ew, h2, ew / 2, glow))
        elif state == "working":
            h2 = eh * 0.36
            out.append(rr(ex - ew * 0.62, ey - h2 / 2 + eh * 0.06, ew * 1.24, h2, h2 / 2, glow, f' transform="rotate({-side*12} {ex} {ey})"'))
        elif state == "success":
            sw = ew * 0.5
            out.append(path(f"M{ex-ew*0.75} {ey+eh*0.14} Q{ex} {ey-eh*0.62} {ex+ew*0.75} {ey+eh*0.14}", stroke=glow, sw=sw))
        elif state == "error":
            sw = ew * 0.44
            s = ew * 0.62
            out.append(path(f"M{ex-s} {ey-s} L{ex+s} {ey+s} M{ex+s} {ey-s} L{ex-s} {ey+s}", stroke=ERROR_RED, sw=sw))
        elif state == "sleeping":
            sw = ew * 0.42
            out.append(path(f"M{ex-ew*0.7} {ey+eh*0.02} Q{ex} {ey+eh*0.46} {ex+ew*0.7} {ey+eh*0.02}", stroke=glow, sw=sw, extra=' opacity="0.75"'))
    # extra face marks
    if state == "thinking":
        r = 11 if not small else 17
        by = vy + vh - (26 if not small else 34)
        sp = 30 if not small else 46
        ops = (0.45, 0.7, 1.0) if phase is None else tuple(0.35 + 0.65 * (1 if int(phase * 3) % 3 == i else 0) for i in range(3))
        for i, a in enumerate(ops):
            out.append(circ(m - sp + i * sp, by, r, glow, f' opacity="{a}"'))
    if state == "success" and not small:
        out.append(path(f"M{m-34} {vy+vh-40} Q{m} {vy+vh-14} {m+34} {vy+vh-40}", stroke=glow, sw=12))
    if state == "error" and not small:
        out.append(path(f"M{m-30} {vy+vh-22} Q{m} {vy+vh-44} {m+30} {vy+vh-22}", stroke=ERROR_RED, sw=11))
    if state == "sleeping":
        out.append(zzz(vx + vw - (64 if not small else 86), vy + (26 if not small else 22), small, glow))
    return "".join(out)

def zzz(x, y, small, col):
    out = []
    sizes = [(0, 26, 22), (30, 4, 16)] if not small else [(0, 10, 40)]
    for ox, oy, s in sizes:
        sw = max(5, s * 0.24) if not small else 12
        X, Y = x + ox, y + oy
        out.append(path(f"M{X} {Y} L{X+s} {Y} L{X} {Y+s} L{X+s} {Y+s}", stroke=col, sw=sw))
    return "".join(out)

def work_marks(state, small, c):
    """state marks outside the head (still inside the crop circle)"""
    if small:
        return ""
    if state == "success":
        sp = lambda x, y, s: path(f"M{x} {y-s} L{x+s*0.28} {y-s*0.28} L{x+s} {y} L{x+s*0.28} {y+s*0.28} L{x} {y+s} L{x-s*0.28} {y+s*0.28} L{x-s} {y} L{x-s*0.28} {y-s*0.28} Z", fill=c["spark"])
        return sp(96, 300, 22) + sp(420, 250, 18)
    if state == "working":
        return path("M74 236 L50 242 M78 272 L48 276 M84 308 L58 314", stroke=c["motion"], sw=10)
    return ""

# ---------------------------------------------------------------- composer
def anim_params(state, t):
    """cheap 1.2 s loops - mirrors BotV2Motion in Kotlin"""
    s2 = math.sin(2 * math.pi * t)
    if state == "idle":
        return dict(xf=f"translate(0 {3*s2:.2f})", blink=0.12 if 0.46 < t < 0.56 else 1.0)
    if state == "thinking":
        return dict(xf=f"rotate({1.5*s2:.2f} 256 450)", phase=t)
    if state == "working":
        return dict(xf=f"rotate({2.5*math.sin(4*math.pi*t):.2f} 256 450)")
    if state == "success":
        return dict(xf=f"translate(0 {-14*abs(math.sin(math.pi*t)):.2f})")
    if state == "error":
        return dict(xf=f"translate({(7*math.sin(6*math.pi*t) if t < 0.5 else 0):.2f} 0)")
    if state == "sleeping":
        return dict(xf=f"translate(0 {2.5*s2:.2f})", zdy=-10 * t)
    return dict(xf="")

def compose(spec, state, small=False, disabled=False, t=None):
    """spec: dict(head, jersey, pattern_col, visor, glow, acc, acc2, rod, hat, emblem, number, material, pattern)"""
    g = GEOM["small" if small else "normal"]
    c = dict(spec)
    c.setdefault("spark", "#FFC83D")
    c.setdefault("motion", "#8A94A6")
    if state == "error":
        c["visor_now"] = ERROR_VISOR
    elif state == "sleeping":
        c["visor_now"] = SLEEP_VISOR
    else:
        c["visor_now"] = c["visor"]
    hx, hy, hw, hh, hr = g["head"]
    vx, vy, vw, vh, vr = g["visor"]
    tx, ty, tw, th, tr = g["torso"]
    fx, fy, fw, fh, fr = g["foot"]
    rx_, ry_, rw_, rh_, rr_ = g["rod"]
    hat = HATS.get(c.get("hat", "none"), hat_none)
    back, front = hat((hx, hy, hw, hh), c, small)
    parts = []
    # rod (behind everything) with grips
    parts.append(rr(rx_, ry_, rw_, rh_, rr_, c["rod"]))
    if g["grip"]:
        parts.append(rr(rx_, ry_ - 6, g["grip"], rh_ + 12, 12, c["grip"]))
        parts.append(rr(rx_ + rw_ - g["grip"], ry_ - 6, g["grip"], rh_ + 12, 12, c["grip"]))
    parts.append(rr(fx, fy, fw, fh, fr, c["foot"]))
    # torso with pattern
    parts.append(f'<clipPath id="tc"><rect x="{tx}" y="{ty}" width="{tw}" height="{th}" rx="{tr}"/></clipPath>')
    parts.append(rr(tx, ty, tw, th, tr, c["jersey"]))
    if not small and c.get("pattern") and c["pattern"] != "plain":
        parts.append(f'<g clip-path="url(#tc)">{pattern_svg(c["pattern"], tx, ty, tw, th, c["pattern_col"])}</g>')
    if not small:
        num, emb = c.get("number"), c.get("emblem")
        if num is not None:
            parts.append(rr(256 - 40, ty + 36, 80, 68, 20, c["badge"]))
            parts.append(seven_seg(num, 256, ty + 46, 48, c["badge_ink"]))
        elif emb and EMBLEMS.get(emb):
            parts.append(circ(256, ty + 70, 36, c["badge"]))
            parts.append(f'<g transform="translate({256-27} {ty+70-27}) scale(0.54)">{EMBLEMS[emb](c["badge_ink"])}</g>')
    hs = 1.0 if small else HAT_SCALE
    hat_g = lambda frag: f'<g transform="translate({hx+hw/2} {hy}) scale({hs}) translate({-(hx+hw/2)} {-hy})">{frag}</g>' if frag else ""
    parts.append(hat_g(back))
    # head + material
    parts.append(f'<clipPath id="hc"><rect x="{hx}" y="{hy}" width="{hw}" height="{hh}" rx="{hr}"/></clipPath>')
    parts.append(rr(hx, hy, hw, hh, hr, c["head"]))
    mat = material_svg(c.get("material", "gloss"), hx, hy, hw, hh, c, small)
    if mat and c.get("material") in ("paper", "clay", "ceramic", "metal", "pixel", "fabric"):
        parts.append(f'<g clip-path="url(#hc)">{mat}</g>')
    # visor + eyes
    parts.append(rr(vx, vy, vw, vh, vr, c["visor_now"]))
    if c.get("material") == "lacquer" and not small:
        parts.append(rr(vx, vy, vw, vh, vr, "none", f' stroke="{c["acc2"]}" stroke-width="8"'))
    if c.get("material") == "neon" and not small:
        parts.append(rr(vx - 2, vy - 2, vw + 4, vh + 4, vr + 2, "none", f' stroke="{c["glow"]}" stroke-width="6" opacity="0.8"'))
    ap = anim_params(state, t) if t is not None else {}
    parts.append(eyes_svg(state, g, c, small, ap.get("blink", 1.0), ap.get("phase")))
    if mat and c.get("material") in ("gloss", "lacquer", None):
        parts.append(mat)
    parts.append(hat_g(front))
    body = "".join(parts)
    pose = POSES[state]
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">'
           f'<defs><clipPath id="crop"><circle cx="256" cy="256" r="{CROP_R}"/></clipPath></defs>'
           f'<g clip-path="url(#crop)"><g transform="{ap.get("xf", "")}"><g transform="{pose}">{body}</g></g>{work_marks(state, small, c)}</g></svg>')
    if disabled:
        svg = desat_svg(svg)
    return svg

import re
def desat_svg(svg):
    return re.sub(r"#[0-9A-Fa-f]{6}", lambda m: desaturate(m.group(0)), svg).replace('<svg ', '<svg opacity="0.55" ', 1)
