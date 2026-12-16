#!/usr/bin/env python3
"""
All 14 GĐ3 Premium Skins — Pure-vector SVG generators:
 1. son-mai     (Vietnamese lacquer medallion charms with gold-leaf & eggshell inlay)
 2. khoi-voxel  (3D isometric glossy voxel creatures with emissive cubes)
 3. tem-thu     (3-color fluorescent Risograph perforated postage stamps)
 4. vu-tru      (Embroidered space-mission patches with merrowed borders)
 5. vo-thuat    (Sumi-e black ink brush circle + belt sash + blank red seal)
 6. co          (Frosted glass chess pieces with glowing luminous core)
 7. tham-tu     (Film-noir black & white ink detective objects + red accent)
 8. roi-nuoc    (Vietnamese glossy lacquered wooden water puppets on rippling pond)
 9. xuc-xac     (Gemstone resin polyhedral dice with gold class inlay)
10. via-he      (Polymer-clay miniature Vietnamese street food stalls + umbrellas)
11. h-mask      (Faceless hooded hacker figures with original glowing geometric masks)
12. h-keycap    (3D sculpted translucent artisan mechanical keycaps with icons)
13. a-patch     (Embroidered tactical-style invented patches — G-ARMY compliant)
14. a-nvg       (Monochrome green night-vision chibi helmet + quad-tube NVG — G-ARMY compliant)
"""

from __future__ import annotations
import math
from typing import Dict, List

from .common import (
    OUTLINE,
    RIM_LIGHT,
    cute_eyes,
    iso_cube,
    poly_pts,
    produce_skin_set,
    shade,
    star_pts,
    wrap_skin_svg,
)

GOLD = "#E6B83A"
GOLD_LT = "#FFF0A8"
CINNABAR = "#B8292F"


# ===========================================================================
# Shared clean vector icon helpers (for emblems, medallions, stamps, patches)
# ===========================================================================

def _animal_face(kind: str, c1: str, c2: str, c3: str, state: str = "idle") -> str:
    """Bold simplified geometric Vietnamese animal silhouette centered around (256, 256)."""
    if kind in ("meo",):
        b = f'<polygon points="172,188 188,128 232,172" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><polygon points="340,188 324,128 280,172" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><ellipse cx="256" cy="264" rx="92" ry="82" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><polygon points="244,274 268,274 256,288" fill="{c2}"/>'
    elif kind in ("ca-chep",):
        b = f'<polygon points="330,256 388,196 374,256 388,316" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><ellipse cx="238" cy="256" rx="102" ry="70" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><path d="M 218 188 Q 256 146 294 192 Z" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/>'
    elif kind in ("rua",):
        b = f'<circle cx="256" cy="158" r="32" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/><ellipse cx="256" cy="274" rx="96" ry="84" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><polygon points="{poly_pts(256, 274, 48, 6, 0)}" fill="none" stroke="{c3}" stroke-width="6"/>'
    elif kind in ("hac", "diec", "hong-hoang"):
        b = f'<path d="M 176 346 Q 214 298 228 226 Q 238 158 288 164 L 368 188 L 296 212 Q 292 290 332 346 Z" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><polygon points="296,174 374,190 294,206" fill="{c2}" stroke="{OUTLINE}" stroke-width="5.5" stroke-linejoin="round"/>'
    elif kind in ("rong-nho",):
        b = f'<path d="M 168 296 C 164 196 226 154 276 164 C 334 176 352 246 312 296 C 282 332 216 336 196 364" fill="none" stroke="{c1}" stroke-width="46" stroke-linecap="round"/><path d="M 168 296 C 164 196 226 154 276 164 C 334 176 352 246 312 296" fill="none" stroke="{c2}" stroke-width="12" stroke-linecap="round"/><circle cx="268" cy="196" r="46" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/>'
    elif kind in ("cu",):
        b = f'<ellipse cx="256" cy="272" rx="86" ry="96" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><polygon points="184,186 206,144 232,182" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="328,186 306,144 280,182" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/><circle cx="226" cy="238" r="28" fill="{c3}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="286" cy="238" r="28" fill="{c3}" stroke="{OUTLINE}" stroke-width="5"/><polygon points="244,264 268,264 256,286" fill="{c2}" stroke="{OUTLINE}" stroke-width="5"/>'
    elif kind in ("trau",):
        b = f'<path d="M 140 166 Q 154 226 206 210 M 372 166 Q 358 226 306 210" fill="none" stroke="{c2}" stroke-width="22" stroke-linecap="round"/><ellipse cx="256" cy="268" rx="88" ry="84" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><ellipse cx="256" cy="306" rx="52" ry="30" fill="{c3}" stroke="{OUTLINE}" stroke-width="5"/>'
    elif kind in ("tho",):
        b = f'<ellipse cx="222" cy="156" rx="22" ry="62" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><ellipse cx="290" cy="156" rx="22" ry="62" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="256" cy="282" r="82" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="256" cy="294" r="12" fill="{c2}"/>'
    elif kind in ("cao",):
        b = f'<polygon points="154,154 222,202 290,202 358,154 342,276 256,364 170,276" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><polygon points="184,274 256,360 328,274 256,298" fill="{c3}"/>'
    elif kind in ("phuong",):
        b = f'<polygon points="{star_pts(256, 256, 118, 62, 7)}" fill="{c2}" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/><circle cx="256" cy="242" r="56" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><polygon points="244,264 268,264 256,288" fill="{c3}"/>'
    elif kind in ("tac-ke",):
        b = f'<ellipse cx="256" cy="256" rx="78" ry="96" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="220" cy="222" r="24" fill="{c2}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="292" cy="222" r="24" fill="{c2}" stroke="{OUTLINE}" stroke-width="5"/><path d="M 224 294 Q 256 320 288 294" fill="none" stroke="{OUTLINE}" stroke-width="7" stroke-linecap="round"/>'
    elif kind in ("rai-ca", "gau-cho", "vooc-cha-va"):
        b = f'<circle cx="182" cy="186" r="28" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/><circle cx="330" cy="186" r="28" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/><ellipse cx="256" cy="264" rx="92" ry="86" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><ellipse cx="256" cy="296" rx="46" ry="32" fill="{c3}" stroke="{OUTLINE}" stroke-width="5"/>'
    else:  # te-te (pangolin)
        b = f'<ellipse cx="256" cy="266" rx="94" ry="88" fill="{c1}" stroke="{OUTLINE}" stroke-width="6.5"/><path d="M 180 226 Q 256 266 332 226 M 176 266 Q 256 306 336 266 M 192 308 Q 256 342 320 308" fill="none" stroke="{c2}" stroke-width="9" stroke-linecap="round"/>'
    return b + cute_eyes(256, 244, spread=28, r=9.5, col=OUTLINE, state=state)


# ===========================================================================
# 1. SƠN MÀI (Vietnamese Lacquer Medallion Charms)
# ===========================================================================

def render_son_mai(variant: str, idx: int, state: str) -> str:
    bg_lacq = "#161418" if idx % 2 == 0 else "#7F1D1D"
    med = (
        f'<circle cx="256" cy="256" r="184" fill="{bg_lacq}" stroke="{GOLD}" stroke-width="12"/>'
        f'<circle cx="256" cy="256" r="168" fill="none" stroke="{GOLD_LT}" stroke-width="3" stroke-dasharray="14 8" opacity="0.65"/>'
        f'<path d="M 122 178 Q 196 108 326 116" fill="none" stroke="#FFFFFF" stroke-width="10" stroke-linecap="round" opacity="0.18"/>'
    )
    eggshell = "".join(
        f'<rect x="{x}" y="{y}" width="10" height="8" rx="2" transform="rotate({(x+y)%40} {x} {y})" fill="#F5EFE6" opacity="0.48"/>'
        for x, y in [(126, 224), (138, 286), (366, 214), (358, 294), (176, 368), (322, 364)]
    )
    creature = _animal_face(variant, GOLD, CINNABAR if idx % 2 == 0 else GOLD_LT, "#F5EFE6", state=state)
    return wrap_skin_svg(state=state, base=med, pattern=eggshell, body=creature, state_accent=GOLD)


# ===========================================================================
# 2. KHỐI VOXEL (3D Isometric Voxel Cube Creatures)
# ===========================================================================

VOXEL_PAL = [
    ("#22C55E", "#22D3EE"), ("#A855F7", "#FDE047"), ("#64748B", "#38BDF8"),
    ("#F59E0B", "#FB7185"), ("#EC4899", "#67E8F9"), ("#EF4444", "#FACC15"),
    ("#10B981", "#F472B6"), ("#F97316", "#A3E635"), ("#34D399", "#FDE047"),
    ("#60A5FA", "#F9A8D4"),
]

def render_khoi_voxel(variant: str, idx: int, state: str) -> str:
    main, glow = VOXEL_PAL[idx % len(VOXEL_PAL)]
    if state == "error":
        glow = "#EF4444"
    elif state == "success":
        glow = "#FACC15"
    t, l, r = shade(main, 1.18), main, shade(main, 0.72)
    gt, gl, gr = shade(glow, 1.25), glow, shade(glow, 0.78)
    # Build distinct voxel cluster layouts per species!
    layouts = {
        "tac-ke":       [(256, 286, False), (206, 260, False), (306, 260, False), (256, 228, True), (344, 294, False), (170, 292, True)],
        "te-te":        [(256, 294, False), (208, 270, False), (304, 270, False), (256, 240, False), (256, 196, True), (176, 308, False)],
        "nghe":         [(256, 296, False), (208, 296, False), (304, 296, False), (256, 236, False), (186, 200, True), (326, 200, True)],
        "chim-se":      [(256, 300, False), (256, 240, False), (198, 248, True), (314, 248, True), (256, 184, False)],
        "sua":          [(256, 212, False), (204, 226, True), (308, 226, True), (216, 306, True), (256, 326, False), (296, 306, True)],
        "cua":          [(256, 286, False), (202, 286, False), (310, 286, False), (156, 230, True), (356, 230, True), (256, 232, False)],
        "tac-ke-hoa":   [(256, 286, False), (204, 256, True), (308, 256, False), (256, 206, False), (336, 316, True)],
        "oc-sen":       [(206, 318, False), (264, 318, False), (322, 318, False), (232, 254, True), (232, 200, False), (326, 266, False)],
        "ech-dam-sen":  [(256, 304, False), (198, 304, False), (314, 304, False), (256, 248, False), (218, 202, True), (294, 202, True)],
        "voi-con":      [(256, 292, False), (200, 264, False), (312, 264, False), (256, 228, False), (256, 338, True), (256, 174, False)],
    }
    cubes = []
    for cx, cy, is_g in layouts.get(variant, layouts["tac-ke"]):
        cubes.append(iso_cube(cx, cy, 42, 36, gt if is_g else t, gl if is_g else l, gr if is_g else r, OUTLINE, 4.5))
    eyes = (
        '<g data-rig="eyes" data-px="256" data-py="228">'
        '<rect x="224" y="218" width="20" height="20" fill="#FFFFFF" stroke="#1A1D24" stroke-width="3.5"/>'
        '<rect x="232" y="224" width="9" height="9" fill="#1A1D24"/>'
        '<rect x="268" y="218" width="20" height="20" fill="#FFFFFF" stroke="#1A1D24" stroke-width="3.5"/>'
        '<rect x="276" y="224" width="9" height="9" fill="#1A1D24"/>'
        '</g>'
    )
    base = '<ellipse cx="256" cy="390" rx="108" ry="20" fill="#1E293B" opacity="0.22"/>'
    return wrap_skin_svg(state=state, base=base, body="\n    ".join(cubes), accessory=eyes, state_accent=glow)


# ===========================================================================
# 3. TEM THƯ (3-Color Risograph Perforated Postage Stamps)
# ===========================================================================

RISO_TRIOS = [
    ("#0B6B74", "#E11D48", "#FACC15"),
    ("#1D4ED8", "#E11D48", "#FDE047"),
    ("#0F766E", "#E11D48", "#FEF08A"),
    ("#1E40AF", "#DB2777", "#FACC15"),
]

def render_tem_thu(variant: str, idx: int, state: str) -> str:
    c1, c2, c3 = RISO_TRIOS[idx % len(RISO_TRIOS)]
    # Perforated stamp frame centered cleanly inside R<=220 (x=118..394, y=104..408)
    perfs = []
    for x in range(132, 392, 28):
        perfs.append(f'<circle cx="{x}" cy="108" r="9" fill="#FAF9F5"/>')
        perfs.append(f'<circle cx="{x}" cy="404" r="9" fill="#FAF9F5"/>')
    for y in range(124, 396, 28):
        perfs.append(f'<circle cx="122" cy="{y}" r="9" fill="#FAF9F5"/>')
        perfs.append(f'<circle cx="390" cy="{y}" r="9" fill="#FAF9F5"/>')
    stamp = (
        f'<rect x="122" y="108" width="268" height="296" rx="10" fill="#F8F3E8" stroke="{OUTLINE}" stroke-width="11"/>'
        f'<rect x="142" y="128" width="228" height="256" rx="6" fill="{c3}" stroke="{c1}" stroke-width="10"/>'
        + "".join(perfs)
    )
    face = f'<g transform="translate(256,256) scale(0.76) translate(-256,-256)">{_animal_face(variant, c1, c2, "#FFFFFF", state=state)}</g>'
    postmark = ""
    if state in ("working", "success"):
        postmark = f'<circle cx="328" cy="176" r="32" fill="none" stroke="{c2}" stroke-width="5" stroke-dasharray="10 6"/><path d="M 294 176 Q 312 162 328 176 T 362 176" fill="none" stroke="{c2}" stroke-width="5"/>'
    return wrap_skin_svg(state=state, base=stamp, body=face, detail=postmark, state_accent=c2)


# ===========================================================================
# 4. SỨ MỆNH (Embroidered Space-Mission Satin-Stitch Patches)
# ===========================================================================

PATCH_SHAPES = ["circle", "shield", "hex", "oval", "tri"]

def _patch_frame(shape_kind: str, bg: str, border: str) -> str:
    if shape_kind == "shield":
        d = "M 256 96 L 386 142 V 262 C 386 346 322 396 256 416 C 190 396 126 346 126 262 V 142 Z"
        return f'<path d="{d}" fill="{bg}" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round"/><path d="{d}" fill="none" stroke="{border}" stroke-width="10" stroke-dasharray="14 6" stroke-linejoin="round"/>'
    if shape_kind == "hex":
        pts = poly_pts(256, 256, 174, 6, 30)
        return f'<polygon points="{pts}" fill="{bg}" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round"/><polygon points="{pts}" fill="none" stroke="{border}" stroke-width="10" stroke-dasharray="14 6" stroke-linejoin="round"/>'
    if shape_kind == "oval":
        return f'<ellipse cx="256" cy="256" rx="146" ry="178" fill="{bg}" stroke="{OUTLINE}" stroke-width="18"/><ellipse cx="256" cy="256" rx="146" ry="178" fill="none" stroke="{border}" stroke-width="10" stroke-dasharray="14 6"/>'
    if shape_kind == "tri":
        pts = "256,96 404,370 108,370"
        return f'<polygon points="{pts}" fill="{bg}" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round"/><polygon points="{pts}" fill="none" stroke="{border}" stroke-width="10" stroke-dasharray="14 6" stroke-linejoin="round"/>'
    return f'<circle cx="256" cy="256" r="174" fill="{bg}" stroke="{OUTLINE}" stroke-width="18"/><circle cx="256" cy="256" r="174" fill="none" stroke="{border}" stroke-width="10" stroke-dasharray="14 6"/>'


def render_vu_tru(variant: str, idx: int, state: str) -> str:
    bg = "#14213D" if state != "error" else "#5B1A22"
    border = "#D4A72C" if state != "error" else "#EF4444"
    frame = _patch_frame(PATCH_SHAPES[idx % len(PATCH_SHAPES)], bg, border)
    stars = f'<circle cx="176" cy="172" r="5" fill="{GOLD_LT}"/><circle cx="338" cy="184" r="6" fill="{GOLD_LT}"/><circle cx="324" cy="336" r="4.5" fill="{GOLD_LT}"/>'

    objs = {
        "ten-lua": f'<path d="M 256 134 C 294 176 302 240 294 316 H 218 C 210 240 218 176 256 134 Z" fill="#F4F4F4" stroke="{OUTLINE}" stroke-width="6.5"/><polygon points="218,266 178,326 218,314" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/><polygon points="294,266 334,326 294,314" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/><polygon points="232,318 256,374 280,318" fill="#FACC15"/>',
        "xe-tu-hanh": f'<rect x="174" y="218" width="164" height="82" rx="18" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="196" cy="322" r="24" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="322" r="24" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/><circle cx="316" cy="322" r="24" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/><line x1="256" y1="218" x2="256" y2="164" stroke="#E2E8F0" stroke-width="10"/><circle cx="256" cy="156" r="18" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5"/>',
        "kinh-thien-van": f'<rect x="164" y="210" width="184" height="68" rx="16" transform="rotate(-24 256 244)" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="326" cy="212" r="34" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/><line x1="256" y1="274" x2="212" y2="358" stroke="{GOLD}" stroke-width="12" stroke-linecap="round"/><line x1="256" y1="274" x2="300" y2="358" stroke="{GOLD}" stroke-width="12" stroke-linecap="round"/>',
        "ve-tinh": f'<rect x="122" y="220" width="84" height="72" rx="8" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/><rect x="306" y="220" width="84" height="72" rx="8" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/><rect x="214" y="198" width="84" height="116" rx="18" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6.5"/>',
        "tram-khong-gian": f'<circle cx="256" cy="256" r="92" fill="none" stroke="#E2E8F0" stroke-width="26"/><circle cx="256" cy="256" r="92" fill="none" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="256" r="38" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="6"/>',
        "tau-do-bo": f'<polygon points="204,196 308,196 326,282 186,282" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="6.5"/><path d="M 200 282 L 166 356 M 312 282 L 346 356 M 256 282 V 356" stroke="#E2E8F0" stroke-width="11" stroke-linecap="round"/>',
        "khoang-tau": f'<path d="M 218 164 H 294 L 332 326 H 180 Z" fill="#F4F4F4" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/><rect x="174" y="322" width="164" height="26" rx="8" fill="#F26B1D" stroke="{OUTLINE}" stroke-width="6"/>',
        "mu-phi-hanh-gia": f'<circle cx="256" cy="256" r="98" fill="#F4F4F4" stroke="{OUTLINE}" stroke-width="7"/><rect x="184" y="206" width="144" height="96" rx="42" fill="#0F172A" stroke="{GOLD}" stroke-width="7"/>',
        "tau-tham-do": f'<path d="M 164 218 Q 256 146 348 218 Z" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6.5"/><rect x="218" y="218" width="76" height="96" rx="14" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="6.5"/><line x1="256" y1="314" x2="256" y2="368" stroke="#F26B1D" stroke-width="10" stroke-linecap="round"/>',
        "chao-ang-ten": f'<path d="M 164 246 A 92 92 0 0 0 348 246 Z" transform="rotate(-24 256 246)" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6.5"/><line x1="256" y1="246" x2="316" y2="164" stroke="{GOLD}" stroke-width="10" stroke-linecap="round"/><circle cx="322" cy="156" r="14" fill="#F26B1D"/><rect x="228" y="316" width="56" height="46" rx="8" fill="#94A3B8" stroke="{OUTLINE}" stroke-width="6"/>',
    }
    eyes = cute_eyes(256, 250, spread=22, r=8.5, col="#67E8F9", state=state, glow="#38BDF8")
    return wrap_skin_svg(state=state, base=frame + stars, body=objs.get(variant, objs["ten-lua"]), accessory=eyes, state_accent=GOLD)


# ===========================================================================
# 5. VÕ ĐƯỜNG (Sumi-e Ink Brush Circle + Belt Sash + Blank Red Seal)
# ===========================================================================

BELT_COLS = ["#2D5BD7", "#E5B522", "#C8282E", "#F8FAFC", "#1F9EA8", "#D97706", "#2D5BD7", "#E5B522", "#C8282E", "#10B981"]

def render_vo_thuat(variant: str, idx: int, state: str) -> str:
    belt = BELT_COLS[idx % len(BELT_COLS)]
    ring_c = GOLD if state == "success" else ("#C8282E" if state == "error" else "#18181B")
    paper = f'<circle cx="256" cy="256" r="184" fill="#F1ECE0" stroke="{OUTLINE}" stroke-width="5"/>'
    enso = f'<path d="M 256 100 A 156 156 0 1 1 132 162" fill="none" stroke="{ring_c}" stroke-width="22" stroke-linecap="round" opacity="0.92"/>'
    seal = '<rect x="334" y="316" width="38" height="38" rx="4" fill="#C8282E" stroke="#7F1D1D" stroke-width="4"/><rect x="344" y="326" width="18" height="18" fill="none" stroke="#F1ECE0" stroke-width="3"/>'

    # 10 distinct faceless sumi ink martial arts poses
    poses = {
        "chao-vo":   '<circle cx="256" cy="176" r="28"/><path d="M 224 218 H 288 L 298 310 H 214 Z"/><path d="M 226 310 L 218 378 M 286 310 L 294 378" stroke="#141413" stroke-width="22" stroke-linecap="round"/>',
        "da-bay":    '<circle cx="222" cy="174" r="26"/><path d="M 198 206 L 266 226 L 252 292 L 194 274 Z"/><path d="M 252 256 L 352 198 M 214 282 L 184 360" stroke="#141413" stroke-width="22" stroke-linecap="round"/>',
        "the-tan":   '<circle cx="256" cy="182" r="28"/><path d="M 218 222 H 294 L 306 298 H 206 Z"/><path d="M 216 298 L 166 368 M 296 298 L 346 368 M 216 236 L 154 256 M 296 236 L 358 256" stroke="#141413" stroke-width="22" stroke-linecap="round"/>',
        "do-don":    '<circle cx="256" cy="174" r="28"/><path d="M 220 214 H 292 V 304 H 220 Z"/><path d="M 220 232 L 158 178 M 292 232 L 348 256 M 234 304 L 214 374 M 278 304 L 298 374" stroke="#141413" stroke-width="22" stroke-linecap="round"/>',
        "con":       '<circle cx="256" cy="176" r="26"/><path d="M 222 214 H 290 V 302 H 222 Z"/><line x1="138" y1="186" x2="374" y2="274" stroke="#141413" stroke-width="14" stroke-linecap="round"/><path d="M 232 302 L 210 374 M 280 302 L 302 374" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        "thien":     '<circle cx="256" cy="188" r="28"/><path d="M 216 230 H 296 L 314 322 H 198 Z"/><ellipse cx="256" cy="336" rx="84" ry="24"/>',
        "doi-luyen": '<circle cx="204" cy="196" r="22"/><circle cx="308" cy="196" r="22"/><path d="M 184 226 H 226 V 304 H 184 Z M 286 226 H 328 V 304 H 286 Z"/><path d="M 226 246 L 286 246 M 196 304 L 178 368 M 316 304 L 334 368" stroke="#141413" stroke-width="18" stroke-linecap="round"/>',
        "hac-lap":   '<circle cx="256" cy="168" r="26"/><path d="M 224 206 H 288 V 292 H 224 Z"/><path d="M 224 222 L 146 198 M 288 222 L 366 198 M 256 292 V 376 M 256 292 L 308 326 L 274 344" stroke="#141413" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>',
        "quat":      '<circle cx="238" cy="176" r="26"/><path d="M 206 214 H 270 V 302 H 206 Z"/><path d="M 278 240 L 352 178 A 82 82 0 0 1 368 264 Z" fill="#C8282E" stroke="#141413" stroke-width="6"/><path d="M 222 302 L 204 374 M 256 302 L 284 374" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        "chat-gach": '<circle cx="242" cy="172" r="26"/><path d="M 210 210 H 276 V 300 H 210 Z"/><path d="M 274 226 L 344 268 M 224 300 L 204 374 M 264 300 L 286 374" stroke="#141413" stroke-width="20" stroke-linecap="round"/><rect x="308" y="290" width="60" height="22" rx="4" fill="#92400E" stroke="#141413" stroke-width="5"/>',
    }
    fig = f'<g fill="#141413">{poses.get(variant, poses["chao-vo"])}</g>'
    sash = f'<rect x="208" y="274" width="96" height="18" rx="6" fill="{belt}" stroke="#141413" stroke-width="4"/><path d="M 284 288 L 314 334" stroke="{belt}" stroke-width="14" stroke-linecap="round"/>'
    return wrap_skin_svg(state=state, base=paper + enso, body=fig, accessory=sash + seal, state_accent=belt)


# ===========================================================================
# 6. KỲ THỦ (Frosted Glass Chess Pieces with Glowing Core)
# ===========================================================================

CORE_GLOWS = ["#FFB347", "#3FD0FF", "#FF4FD8", "#9BFF4F", "#A970FF", "#3FD0FF", "#FFB347", "#9BFF4F", "#A970FF", "#FF4FD8"]

def render_co(variant: str, idx: int, state: str) -> str:
    core = "#FFD54A" if state == "success" else ("#FF4D4F" if state == "error" else CORE_GLOWS[idx % len(CORE_GLOWS)])
    defs = (
        f'<radialGradient id="cg_{idx}_{state}" cx="50%" cy="50%" r="50%">'
        f'<stop offset="0%" stop-color="#FFFFFF"/>'
        f'<stop offset="45%" stop-color="{core}"/>'
        f'<stop offset="100%" stop-color="{core}" stop-opacity="0"/>'
        f"</radialGradient>"
    )
    bg = f'<circle cx="256" cy="256" r="184" fill="#111622" stroke="{core}" stroke-width="9"/>'
    glass_fill = "#CBD5E1"
    glass_op = "0.42"
    pieces = {
        "vua":          '<path d="M 256 116 V 164 M 234 138 H 278" stroke="#E8EEF5" stroke-width="14" stroke-linecap="round"/><path d="M 202 172 H 310 L 296 346 H 216 Z M 176 346 H 336 V 382 H 176 Z"/>',
        "hau":          '<polygon points="184,186 206,128 236,174 256,118 276,174 306,128 328,186"/><path d="M 206 186 H 306 L 298 346 H 214 Z M 176 346 H 336 V 382 H 176 Z"/>',
        "xe":           '<path d="M 188 140 H 216 V 172 H 242 V 140 H 270 V 172 H 296 V 140 H 324 V 208 H 188 Z M 206 208 H 306 L 314 346 H 198 Z M 176 346 H 336 V 382 H 176 Z"/>',
        "tuong":        '<circle cx="256" cy="134" r="18"/><path d="M 256 154 C 304 186 308 258 292 346 H 220 C 204 258 208 186 256 154 Z M 176 346 H 336 V 382 H 176 Z"/>',
        "ma-khoi-l":    '<polygon points="186,142 326,142 326,216 266,216 266,346 186,346"/><rect x="168" y="346" width="176" height="36" rx="8"/>',
        "tot":          '<circle cx="256" cy="186" r="46"/><path d="M 218 232 H 294 L 316 346 H 196 Z M 176 346 H 336 V 382 H 176 Z"/>',
        "phao":         '<circle cx="256" cy="256" r="118"/><circle cx="256" cy="256" r="78" fill="none"/>',
        "khien":        '<path d="M 256 124 L 348 164 V 264 C 348 326 306 364 256 382 C 206 364 164 326 164 264 V 164 Z"/>',
        "quan-su":      '<polygon points="256,112 316,226 296,356 216,356 196,226"/><rect x="178" y="356" width="156" height="28" rx="8"/>',
        "tot-trinh-sat":'<polygon points="256,148 324,256 256,364 188,256"/>',
    }
    shell = f'<g fill="{glass_fill}" fill-opacity="{glass_op}" stroke="#F8FAFC" stroke-width="6.5" stroke-linejoin="round">{pieces.get(variant, pieces["vua"])}</g>'
    luminous = f'<circle cx="256" cy="264" r="64" fill="url(#cg_{idx}_{state})"/><circle cx="256" cy="264" r="22" fill="{core}" stroke="#FFFFFF" stroke-width="4"/>'
    return wrap_skin_svg(state=state, defs=defs, base=bg, body=luminous + shell, state_accent=core)


# ===========================================================================
# 7. VĂN PHÒNG THÁM TỬ (Film-Noir Black & White Ink + Red Accent)
# ===========================================================================

def render_tham_tu(variant: str, idx: int, state: str) -> str:
    red = "#D7263D"
    paper = '<circle cx="256" cy="256" r="184" fill="#F2EFE9" stroke="#141413" stroke-width="8"/>'
    blinds = "".join(f'<line x1="112" y1="{y}" x2="400" y2="{y}" stroke="#141413" stroke-width="5" opacity="0.09"/>' for y in range(126, 396, 26))
    objs = {
        "kinh-lup":      f'<circle cx="232" cy="228" r="78" fill="#FFFFFF" stroke="#141413" stroke-width="14"/><circle cx="232" cy="228" r="28" fill="{red}"/><line x1="288" y1="284" x2="360" y2="356" stroke="#141413" stroke-width="26" stroke-linecap="round"/>',
        "mu-phot":       f'<path d="M 164 274 L 194 174 Q 256 196 318 174 L 348 274 Z" fill="#141413"/><rect x="172" y="250" width="168" height="24" fill="{red}"/><ellipse cx="256" cy="284" rx="138" ry="26" fill="#141413"/>',
        "bong-ao-khoac": f'<circle cx="256" cy="176" r="38" fill="#141413"/><path d="M 178 232 L 256 210 L 334 232 L 352 384 H 160 Z" fill="#141413"/><polygon points="244,218 268,218 262,294 256,312 250,294" fill="{red}"/>',
        "den-ban":       f'<polygon points="178,162 334,162 362,240 150,240" fill="#141413"/><polygon points="176,240 336,240 368,348 144,348" fill="{red}" opacity="0.24"/><rect x="244" y="240" width="24" height="114" fill="#141413"/><rect x="184" y="346" width="144" height="28" rx="10" fill="#141413"/>',
        "may-chu":       f'<rect x="186" y="138" width="140" height="92" fill="#FFFFFF" stroke="#141413" stroke-width="8"/><line x1="208" y1="168" x2="304" y2="168" stroke="{red}" stroke-width="8"/><rect x="142" y="220" width="228" height="134" rx="18" fill="#141413"/><g fill="#FFFFFF"><circle cx="196" cy="286" r="10"/><circle cx="236" cy="286" r="10"/><circle cx="276" cy="286" r="10"/><circle cx="316" cy="286" r="10"/><rect x="206" y="316" width="100" height="14" rx="6" fill="{red}"/></g>',
        "van-tay":       f'<g fill="none" stroke="#141413" stroke-width="11" stroke-linecap="round"><path d="M 176 312 V 236 A 80 80 0 0 1 336 236 V 312"/><path d="M 206 328 V 240 A 50 50 0 0 1 306 240 V 328"/><path d="M 234 338 V 246 A 22 22 0 0 1 278 246 V 338" stroke="{red}"/></g>',
        "o-khoa":        f'<path d="M 206 230 V 184 A 50 50 0 0 1 306 184 V 230" fill="none" stroke="#141413" stroke-width="20"/><rect x="166" y="226" width="180" height="144" rx="22" fill="#141413"/><circle cx="256" cy="286" r="22" fill="{red}"/><rect x="248" y="294" width="16" height="44" rx="6" fill="{red}"/>',
        "bang-manh-moi": f'<rect x="142" y="156" width="228" height="196" rx="12" fill="#FFFFFF" stroke="#141413" stroke-width="10"/><line x1="184" y1="204" x2="326" y2="296" stroke="{red}" stroke-width="7"/><line x1="322" y1="202" x2="196" y2="306" stroke="{red}" stroke-width="7"/><circle cx="184" cy="204" r="14" fill="{red}"/><circle cx="326" cy="296" r="14" fill="{red}"/><circle cx="322" cy="202" r="14" fill="#141413"/>',
        "den-pin":       f'<polygon points="282,164 388,126 388,320 282,282" fill="{red}" opacity="0.28"/><rect x="132" y="216" width="152" height="58" rx="14" fill="#141413"/><polygon points="274,196 318,176 318,314 274,294" fill="#141413"/><circle cx="212" cy="245" r="12" fill="{red}"/>',
        "phong-bi":      f'<rect x="142" y="182" width="228" height="156" rx="12" fill="#FFFFFF" stroke="#141413" stroke-width="10"/><path d="M 146 188 L 256 268 L 366 188" fill="none" stroke="#141413" stroke-width="10" stroke-linejoin="round"/><circle cx="256" cy="268" r="24" fill="{red}" stroke="#141413" stroke-width="5"/>',
    }
    return wrap_skin_svg(state=state, base=paper + blinds, body=objs.get(variant, objs["kinh-lup"]), state_accent=red)


# ===========================================================================
# 8. THỦY ĐÌNH (Vietnamese Glossy Lacquered Wooden Water Puppets — Top 1 Premium!)
# ===========================================================================

PUPPET_ROBES = ["#C8282E", "#EC4899", "#854D0E", "#1E40AF", "#0F766E", "#B91C1C", "#D97706", "#16A34A", "#3730A3", "#EA580C"]

def render_roi_nuoc(variant: str, idx: int, state: str) -> str:
    robe = PUPPET_ROBES[idx % len(PUPPET_ROBES)]
    water = (
        '<ellipse cx="256" cy="364" rx="144" ry="40" fill="#134E4A" stroke="#1A1D24" stroke-width="6.5"/>'
        '<ellipse cx="256" cy="362" rx="112" ry="26" fill="none" stroke="#5EEAD4" stroke-width="4.5" opacity="0.65"/>'
        '<ellipse cx="256" cy="362" rx="74" ry="15" fill="none" stroke="#CCFBF1" stroke-width="3.5" opacity="0.55"/>'
    )
    # Glossy carved round cheerful puppet head + cheeks + lacquer costume + distinct role headgear/prop!
    torso = (
        f'<path d="M 186 246 Q 256 218 326 246 L 344 352 Q 256 372 168 352 Z" fill="{robe}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        f'<path d="M 218 242 L 256 296 L 294 242" fill="none" stroke="{GOLD}" stroke-width="10" stroke-linecap="round"/>'
    )
    if variant == "chu-teu":
        # Iconic jolly Chú Tễu: topknot hair tufts + red loin sash + cheerful open arms
        torso = (
            f'<path d="M 186 246 Q 256 220 326 246 L 338 352 Q 256 372 174 352 Z" fill="#F4C79B" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 180 310 H 332 V 352 Q 256 372 180 352 Z" fill="#C8282E" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<circle cx="204" cy="140" r="20" fill="#1A1D24"/><circle cx="308" cy="140" r="20" fill="#1A1D24"/>'
        )
        prop = ""
    elif variant == "co-tien":
        prop = f'<path d="M 152 276 Q 124 210 176 184 M 360 276 Q 388 210 336 184" fill="none" stroke="#F9A8D4" stroke-width="16" stroke-linecap="round"/><polygon points="216,144 256,102 296,144" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5.5"/>'
    elif variant == "nguoi-cay":
        prop = f'<polygon points="154,166 256,108 358,166" fill="#E6C98F" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
    elif variant == "ong-lai-do":
        prop = f'<polygon points="158,168 256,112 354,168" fill="#D4B475" stroke="{OUTLINE}" stroke-width="6"/><line x1="336" y1="224" x2="378" y2="356" stroke="#92400E" stroke-width="14" stroke-linecap="round"/>'
    elif variant == "nguoi-cau":
        prop = f'<path d="M 326 286 Q 368 176 382 134" fill="none" stroke="#B45309" stroke-width="10" stroke-linecap="round"/><line x1="382" y1="134" x2="382" y2="316" stroke="#E2E8F0" stroke-width="3.5"/>'
    elif variant == "linh-kieu":
        prop = f'<path d="M 192 162 Q 256 106 320 162 Z" fill="#B91C1C" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="112" r="14" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4.5"/>'
    elif variant == "nhac-cong":
        prop = f'<circle cx="256" cy="314" r="36" fill="#D97706" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="314" r="24" fill="#FEF3C7"/>'
    elif variant == "co-hai-sen":
        prop = f'<circle cx="348" cy="242" r="28" fill="#F472B6" stroke="{OUTLINE}" stroke-width="6"/><line x1="348" y1="270" x2="334" y2="346" stroke="#16A34A" stroke-width="9"/>'
    elif variant == "thay-do":
        prop = f'<rect x="198" y="114" width="116" height="44" rx="14" fill="#1E1B4B" stroke="{OUTLINE}" stroke-width="6"/><path d="M 244 236 Q 256 266 268 236" fill="#E2E8F0"/>'
    else:  # cau-be-tha-dieu
        prop = f'<polygon points="354,114 388,154 354,194 320,154" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5.5"/><line x1="354" y1="194" x2="318" y2="274" stroke="#F8FAFC" stroke-width="4"/>'

    head = (
        f'<g data-rig="head" data-px="256" data-py="236">'
        f'<circle cx="256" cy="192" r="56" fill="#F7D3AE" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<circle cx="218" cy="206" r="10" fill="#FB7185" opacity="0.55"/><circle cx="294" cy="206" r="10" fill="#FB7185" opacity="0.55"/>'
        f'<ellipse cx="236" cy="166" rx="14" ry="9" transform="rotate(-20 236 166)" fill="#FFFFFF" opacity="0.65"/>'
        + cute_eyes(256, 188, spread=20, r=7.5, col=OUTLINE, state=state)
        + ("" if state in ("error", "sleeping") else f'<path d="M 242 212 Q 256 226 270 212" fill="none" stroke="#B91C1C" stroke-width="5.5" stroke-linecap="round"/>')
        + '</g>'
    )
    return wrap_skin_svg(state=state, base=water, body=torso + head, accessory=prop, state_accent=GOLD)


# ===========================================================================
# 9. HỘI PHIÊU LƯU (Gemstone Resin Polyhedral Dice + Gold Class Emblem)
# ===========================================================================

GEM_COLS = [
    ("#7C3AED", 6), ("#10B981", 10), ("#D97706", 8), ("#2563EB", 4), ("#DC2626", 6),
    ("#0891B2", 3), ("#EC4899", 8), ("#059669", 6), ("#F59E0B", 8), ("#4F46E5", 10),
]

def render_xuc_xac(variant: str, idx: int, state: str) -> str:
    gem, sides = GEM_COLS[idx % len(GEM_COLS)]
    if state == "error":
        gem = "#B91C1C"
    outer = poly_pts(256, 256, 166, sides, -90)
    inner = poly_pts(256, 256, 108, sides, -90)
    # Facet spoke lines connecting inner to outer vertices
    spokes = []
    for k in range(sides):
        a = math.radians(-90 + k * (360.0 / sides))
        spokes.append(
            f'<line x1="{256 + 108 * math.cos(a):.1f}" y1="{256 + 108 * math.sin(a):.1f}" '
            f'x2="{256 + 166 * math.cos(a):.1f}" y2="{256 + 166 * math.sin(a):.1f}" stroke="{GOLD_LT}" stroke-width="4" opacity="0.65"/>'
        )
    die = (
        f'<polygon points="{outer}" fill="{shade(gem, 0.72)}" stroke="{OUTLINE}" stroke-width="8" stroke-linejoin="round"/>'
        + "".join(spokes)
        + f'<polygon points="{inner}" fill="{gem}" stroke="{GOLD}" stroke-width="6" stroke-linejoin="round"/>'
        + '<ellipse cx="222" cy="196" rx="28" ry="12" transform="rotate(-24 222 196)" fill="#FFFFFF" opacity="0.40"/>'
    )
    # Gold class emblem inside center facet
    emblems = {
        "phu-thuy-d20": '<polygon points="256,198 296,292 216,292"/><ellipse cx="256" cy="296" rx="54" ry="14"/>',
        "hiep-si-khien-d12": '<path d="M 256 202 L 302 222 V 270 C 302 298 282 316 256 326 C 230 316 210 298 210 270 V 222 Z"/>',
        "thi-si-lute-d10": '<ellipse cx="242" cy="284" rx="34" ry="38"/><line x1="264" y1="256" x2="306" y2="202" stroke="#FFD54A" stroke-width="14" stroke-linecap="round"/>',
        "cung-thu-d8": '<path d="M 226 206 Q 302 256 226 306" fill="none" stroke="#FFD54A" stroke-width="12" stroke-linecap="round"/><line x1="212" y1="256" x2="306" y2="256" stroke="#FFD54A" stroke-width="10"/>',
        "hoc-gia-cuon-d6": '<rect x="218" y="212" width="76" height="92" rx="10"/><rect x="206" y="204" width="100" height="18" rx="8"/><rect x="206" y="294" width="100" height="18" rx="8"/>',
        "dao-tac-chia-d4": '<circle cx="236" cy="242" r="24" fill="none" stroke="#FFD54A" stroke-width="12"/><path d="M 256 258 L 304 306 M 286 288 L 302 272" stroke="#FFD54A" stroke-width="12" stroke-linecap="round"/>',
        "tu-si-chen": '<path d="M 214 212 H 298 L 284 268 Q 256 284 228 268 Z M 248 274 H 264 V 306 H 248 Z M 224 306 H 288 V 320 H 224 Z"/>',
        "nguoi-dan-duong-ban-do": '<polygon points="204,218 240,204 274,218 308,204 308,298 274,312 240,298 204,312"/>',
        "den-dau": '<path d="M 206 282 H 306 L 288 310 H 224 Z M 256 218 Q 274 246 256 268 Q 238 246 256 218 Z"/>',
        "la-ban": f'<circle cx="256" cy="256" r="46" fill="none" stroke="{GOLD}" stroke-width="9"/><polygon points="256,214 270,256 256,298 242,256"/>',
    }
    emb = f'<g fill="{GOLD_LT}" stroke="{OUTLINE}" stroke-width="4" stroke-linejoin="round">{emblems.get(variant, emblems["la-ban"])}</g>'
    return wrap_skin_svg(state=state, body=die, accessory=emb, state_accent=GOLD)


# ===========================================================================
# 10. PHỐ ẨM THỰC (Polymer-Clay Miniature Vietnamese Street Food Stalls)
# ===========================================================================

STALL_COLS = [
    ("#EF4444", "#FDE047"), ("#2563EB", "#F97316"), ("#16A34A", "#FACC15"), ("#92400E", "#F59E0B"),
    ("#DC2626", "#38BDF8"), ("#D97706", "#A855F7"), ("#EC4899", "#38BDF8"), ("#0D9488", "#FDE047"),
    ("#EA580C", "#22C55E"), ("#8B5CF6", "#F472B6"),
]

def render_via_he(variant: str, idx: int, state: str) -> str:
    umb_c, cart_c = STALL_COLS[idx % len(STALL_COLS)]
    base = '<ellipse cx="256" cy="396" rx="116" ry="20" fill="#78716C" opacity="0.24"/>'
    # Umbrella / awning top (articulates with gentle breeze & tilts in error!)
    umb_tf = ' transform="rotate(24 256 176) translate(18,16)"' if state == "error" else ""
    umbrella = (
        f'<g data-rig="lid" data-px="256" data-py="264"><g{umb_tf}>'
        f'<line x1="256" y1="156" x2="256" y2="274" stroke="#78716C" stroke-width="11" stroke-linecap="round"/>'
        f'<path d="M 134 198 Q 256 102 378 198 Z" fill="{umb_c}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        f'<path d="M 196 198 Q 256 112 316 198 Z" fill="#FFF7EC" stroke="{OUTLINE}" stroke-width="5"/>'
        f'</g></g>'
    )
    # Distinct food stall body (pole baskets vs wheeled cart vs soup pot stool)
    if variant in ("ganh-pho", "noi-bun", "noi-che"):
        stall = (
            f'<line x1="128" y1="264" x2="384" y2="264" stroke="#92400E" stroke-width="14" stroke-linecap="round"/>'
            f'<rect x="148" y="276" width="88" height="92" rx="26" fill="{cart_c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="276" y="276" width="88" height="92" rx="26" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="320" cy="276" rx="42" ry="14" fill="#F97316" stroke="{OUTLINE}" stroke-width="5"/>'
        )
    elif variant == "tra-da":
        stall = (
            f'<rect x="164" y="264" width="184" height="96" rx="18" fill="{cart_c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="196" y="218" width="44" height="48" rx="8" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="272" y="226" width="44" height="40" rx="8" fill="#FDE68A" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="176" y="360" width="22" height="34" rx="6" fill="#2563EB" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="314" y="360" width="22" height="34" rx="6" fill="#2563EB" stroke="{OUTLINE}" stroke-width="5"/>'
        )
    else:
        stall = (
            f'<rect x="154" y="246" width="204" height="114" rx="22" fill="{cart_c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="172" y="222" width="168" height="38" rx="10" fill="#FFF7EC" stroke="{OUTLINE}" stroke-width="5.5"/>'
            f'<circle cx="196" cy="374" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<circle cx="316" cy="374" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<circle cx="196" cy="374" r="9" fill="#E2E8F0"/><circle cx="316" cy="374" r="9" fill="#E2E8F0"/>'
        )
    food_dots = (
        '<ellipse cx="222" cy="240" rx="24" ry="12" fill="#D97706" stroke="#1A1D24" stroke-width="4"/>'
        '<ellipse cx="288" cy="240" rx="22" ry="11" fill="#16A34A" stroke="#1A1D24" stroke-width="4"/>'
    )
    return wrap_skin_svg(state=state, base=base, body=umbrella + stall, accessory=food_dots, state_accent=umb_c)


# ===========================================================================
# 11. MẶT NẠ NEON (Faceless Hooded Hacker + Original Geometric Glowing Masks)
# ===========================================================================

MASK_TEAM = ["#FF3B5C", "#FF3B5C", "#FF3B5C", "#FF3B5C", "#38BDF8", "#38BDF8", "#38BDF8", "#F8FAFC", "#F8FAFC", "#C084FC"]

def render_h_mask(variant: str, idx: int, state: str) -> str:
    glow = "#22C55E" if state == "success" else ("#EF4444" if state == "error" else MASK_TEAM[idx % len(MASK_TEAM)])
    hood = (
        f'<circle cx="256" cy="256" r="184" fill="#0B1020" stroke="{glow}" stroke-width="9"/>'
        f'<path d="M 142 384 C 142 292 178 242 256 242 C 334 242 370 292 370 384 Z" fill="#1E2430" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<path d="M 164 268 C 154 174 192 114 256 114 C 320 114 358 174 348 268 C 340 318 302 346 256 346 C 210 346 172 318 164 268 Z" fill="#232A38" stroke="{glow}" stroke-width="5"/>'
        f'<ellipse cx="256" cy="236" rx="68" ry="82" fill="#0B0E14" stroke="{OUTLINE}" stroke-width="6"/>'
    )
    masks = {
        "mat-na-luc-giac": f'<polygon points="{poly_pts(256, 236, 52, 6, 30)}" fill="none" stroke="{glow}" stroke-width="11"/><polygon points="{poly_pts(256, 236, 22, 6, 30)}" fill="{glow}"/>',
        "mat-na-khe":      f'<rect x="198" y="220" width="116" height="24" rx="12" fill="{glow}"/><rect x="218" y="262" width="76" height="10" rx="5" fill="{glow}" opacity="0.7"/>',
        "mat-na-vong":     f'<circle cx="256" cy="236" r="50" fill="none" stroke="{glow}" stroke-width="10"/><circle cx="256" cy="236" r="24" fill="none" stroke="{glow}" stroke-width="8"/>',
        "mat-na-chu-thap": f'<path d="M 256 182 V 290 M 204 236 H 308" stroke="{glow}" stroke-width="16" stroke-linecap="round"/>',
        "mat-na-mach":     f'<path d="M 206 206 H 242 V 266 H 270 V 206 H 306 M 206 266 H 228 M 284 266 H 306" fill="none" stroke="{glow}" stroke-width="10" stroke-linecap="round"/><circle cx="206" cy="206" r="8" fill="{glow}"/><circle cx="306" cy="206" r="8" fill="{glow}"/>',
        "mat-na-khoa":     f'<circle cx="256" cy="216" r="26" fill="{glow}"/><polygon points="242,232 270,232 280,288 232,288" fill="{glow}"/>',
        "mat-na-khien":    f'<path d="M 256 182 L 306 204 V 248 C 306 278 282 296 256 306 C 230 296 206 278 206 248 V 204 Z" fill="none" stroke="{glow}" stroke-width="11"/>',
        "mat-na-mat":      f'<path d="M 196 236 Q 256 184 316 236 Q 256 288 196 236 Z" fill="none" stroke="{glow}" stroke-width="10"/><circle cx="256" cy="236" r="18" fill="{glow}"/>',
        "mat-na-trang":    f'<ellipse cx="256" cy="236" rx="54" ry="68" fill="#F8FAFC" stroke="{glow}" stroke-width="7"/>',
        "mat-na-song":     f'<path d="M 196 236 L 218 236 L 234 196 L 256 276 L 278 206 L 294 236 L 316 236" fill="none" stroke="{glow}" stroke-width="10" stroke-linecap="round" stroke-linejoin="round"/>',
    }
    return wrap_skin_svg(state=state, base=hood, body=masks.get(variant, masks["mat-na-luc-giac"]), state_accent=glow)


# ===========================================================================
# 12. HỘI PHÍM CƠ (3D Artisan Mechanical Keycaps with Raised Symbol Icons)
# ===========================================================================

KEY_COLS = [
    ("#F3E9D2", "#22D3EE"), ("#1F9EA8", "#FFF7EC"), ("#F472B6", "#FFF7EC"), ("#65A30D", "#FEF08A"),
    ("#7C3AED", "#67E8F9"), ("#2563EB", "#FACC15"), ("#EA580C", "#FFF7EC"), ("#0D9488", "#FDE047"),
    ("#475569", "#38BDF8"), ("#EC4899", "#A3E635"),
]

def render_h_keycap(variant: str, idx: int, state: str) -> str:
    cap_c, sym_c = KEY_COLS[idx % len(KEY_COLS)]
    if state == "error":
        cap_c = "#EF4444"
    w_outer = 290 if variant == "phim-space" else 248
    h_outer = 148 if variant == "phim-space" else 248
    x0 = 256 - w_outer / 2
    y0 = 256 - h_outer / 2
    # Separate 3D switch outer bevel skirt (#base) from depressing raised keycap top (#body)!
    skirt = f'<rect x="{x0:.1f}" y="{y0:.1f}" width="{w_outer}" height="{h_outer}" rx="34" fill="{shade(cap_c, 0.72)}" stroke="{OUTLINE}" stroke-width="8"/>'
    keycap = (
        f'<rect x="{x0 + 22:.1f}" y="{y0 + 16:.1f}" width="{w_outer - 44}" height="{h_outer - 44}" rx="22" fill="{cap_c}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<rect x="{x0 + 34:.1f}" y="{y0 + 26:.1f}" width="{w_outer - 68}" height="18" rx="9" fill="#FFFFFF" opacity="0.38"/>'
    )
    icons = {
        "phim-esc":       f'<polygon points="{poly_pts(256, 248, 56, 8, 22.5)}" fill="none" stroke="{sym_c}" stroke-width="14"/>',
        "phim-enter":     f'<path d="M 298 206 V 264 H 214 M 238 240 L 210 264 L 238 288" fill="none" stroke="{sym_c}" stroke-width="15" stroke-linecap="round" stroke-linejoin="round"/>',
        "phim-tab":       f'<path d="M 206 248 H 286 M 262 222 L 290 248 L 262 274 M 304 218 V 278" fill="none" stroke="{sym_c}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/>',
        "phim-space":     f'<path d="M 184 242 V 264 H 328 V 242" fill="none" stroke="{sym_c}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/>',
        "phim-mui-ten":   f'<polygon points="256,196 306,282 256,262 206,282" fill="{sym_c}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>',
        "phim-khien":     f'<path d="M 256 196 L 304 216 V 260 C 304 288 282 304 256 314 C 230 304 208 288 208 260 V 216 Z" fill="{sym_c}" stroke="{OUTLINE}" stroke-width="5"/>',
        "phim-kinh-lup":  f'<circle cx="244" cy="238" r="34" fill="none" stroke="{sym_c}" stroke-width="14"/><line x1="270" y1="264" x2="302" y2="296" stroke="{sym_c}" stroke-width="16" stroke-linecap="round"/>',
        "phim-tia-set":   f'<polygon points="270,192 216,256 254,256 238,306 298,240 260,240" fill="{sym_c}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>',
        "phim-banh-rang": f'<polygon points="{star_pts(256, 248, 56, 40, 8)}" fill="{sym_c}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="256" cy="248" r="20" fill="{cap_c}"/>',
        "phim-bo":        f'<circle cx="256" cy="248" r="34" fill="none" stroke="{sym_c}" stroke-width="12" stroke-dasharray="18 10"/><circle cx="256" cy="248" r="14" fill="{sym_c}"/>',
    }
    return wrap_skin_svg(state=state, base=skirt, body=keycap, accessory=icons.get(variant, icons["phim-esc"]), state_accent=sym_c)


# ===========================================================================
# 13. PHÙ HIỆU THÊU (Embroidered Tactical-Style Invented Patches — G-ARMY)
# ===========================================================================

ARMY_PALS = [
    ("#4B5320", "#D4A73A"), ("#5C5340", "#22C55E"), ("#272B30", "#E6B83A"), ("#3F4E3A", "#FACC15"),
    ("#4B5320", "#E2E8F0"), ("#272B30", "#F97316"), ("#5C5340", "#FACC15"), ("#3F4E3A", "#D8C6A0"),
    ("#272B30", "#38BDF8"), ("#4B5320", "#F5F5F0"),
]

def render_a_patch(variant: str, idx: int, state: str) -> str:
    bg, thread = ARMY_PALS[idx % len(ARMY_PALS)]
    if state == "error":
        thread = "#EF4444"
    frame = _patch_frame(PATCH_SHAPES[idx % len(PATCH_SHAPES)], bg, thread)
    # 10 invented emblems (G-ARMY: zero military stars, zero real unit seals, zero red cross — green cross for medic!)
    embs = {
        "patch-mui-ten-vang": f'<polygon points="256,162 326,246 286,246 286,342 226,342 226,246 186,246" fill="{thread}"/>',
        "patch-chu-thap":     f'<rect x="230" y="176" width="52" height="160" rx="10" fill="#22C55E"/><rect x="176" y="230" width="160" height="52" rx="10" fill="#22C55E"/>',
        "patch-banh-rang":    f'<polygon points="{star_pts(256, 256, 86, 62, 8)}" fill="{thread}"/><circle cx="256" cy="256" r="32" fill="{bg}"/>',
        "patch-tia-chop":     f'<polygon points="276,158 192,268 250,268 228,354 320,240 262,240" fill="{thread}"/>',
        "patch-ong-nhom":     f'<circle cx="212" cy="264" r="44" fill="{thread}"/><circle cx="300" cy="264" r="44" fill="{thread}"/><rect x="236" y="242" width="40" height="24" fill="{thread}"/><circle cx="212" cy="264" r="24" fill="{bg}"/><circle cx="300" cy="264" r="24" fill="{bg}"/>',
        "patch-hong-tam":     f'<circle cx="256" cy="256" r="76" fill="none" stroke="{thread}" stroke-width="14"/><circle cx="256" cy="256" r="38" fill="none" stroke="{thread}" stroke-width="12"/><circle cx="256" cy="256" r="14" fill="{thread}"/>',
        "patch-ngoi-no":      f'<polygon points="{star_pts(256, 256, 88, 36, 8)}" fill="{thread}"/>',
        "patch-thung-hang":   f'<rect x="176" y="192" width="160" height="128" rx="14" fill="none" stroke="{thread}" stroke-width="14"/><line x1="176" y1="242" x2="336" y2="242" stroke="{thread}" stroke-width="12"/><rect x="234" y="226" width="44" height="32" rx="6" fill="{thread}"/>',
        "patch-du":           f'<path d="M 164 244 A 92 84 0 0 1 348 244 Z" fill="{thread}"/><path d="M 184 244 L 256 340 M 256 244 V 340 M 328 244 L 256 340" stroke="{thread}" stroke-width="8"/><rect x="232" y="330" width="48" height="26" rx="6" fill="{thread}"/>',
        "patch-nui":          f'<polygon points="152,332 232,188 286,282 316,232 362,332" fill="{thread}"/>',
    }
    emb = f'<g stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round">{embs.get(variant, embs["patch-nui"])}</g>'
    return wrap_skin_svg(state=state, base=frame, body=emb, state_accent=thread)


# ===========================================================================
# 14. ĐỘI MẮT ĐÊM (Monochrome Green NVG Chibi Helmets — G-ARMY, NO WEAPONS!)
# ===========================================================================

def render_a_nvg(variant: str, idx: int, state: str) -> str:
    g_hi = "#E8FFF0" if state == "error" else "#4ADE80"
    g_mid = "#22C55E" if state != "error" else "#86EFAC"
    g_dk = "#0D2818"
    bg = f'<circle cx="256" cy="256" r="184" fill="{g_dk}" stroke="{g_hi}" stroke-width="9"/>'
    # Chibi tactical rounded helmet + dark shadowed face + glowing NVG tubes (1, 2, or 4 tubes!)
    helmet = (
        f'<path d="M 152 268 C 152 162 192 128 256 128 C 320 128 360 162 360 268 Z" fill="#166534" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<path d="M 182 268 H 330 V 326 Q 256 356 182 326 Z" fill="#0A1F12" stroke="{OUTLINE}" stroke-width="6.5"/>'
        f'<path d="M 188 336 H 324 L 336 392 H 176 Z" fill="#15803D" stroke="{OUTLINE}" stroke-width="7"/>'
    )
    # Quad-tube / dual-tube NVG mount (flipped up in thinking!)
    nvg_y = 176 if state == "thinking" else 258
    tubes = 4 if idx % 3 == 0 else (2 if idx % 3 == 1 else 4)
    if tubes == 4:
        goggles = "".join(
            f'<circle cx="{cx}" cy="{nvg_y}" r="24" fill="#14532D" stroke="{OUTLINE}" stroke-width="5.5"/>'
            f'<circle cx="{cx}" cy="{nvg_y}" r="14" fill="{g_hi}"/>'
            for cx in (194, 236, 276, 318)
        )
    else:
        goggles = "".join(
            f'<circle cx="{cx}" cy="{nvg_y}" r="30" fill="#14532D" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<circle cx="{cx}" cy="{nvg_y}" r="18" fill="{g_hi}"/>'
            for cx in (224, 288)
        )
    # Distinct non-weapon role indicator on helmet/shoulder (IR strobe, antenna, medic patch, wrench, drone, tablet!)
    role_props = {
        "truong-nhom":           f'<rect x="242" y="114" width="28" height="22" rx="6" fill="{g_hi}" stroke="{OUTLINE}" stroke-width="4"/>',
        "nguoi-dan-duong":       f'<polygon points="344,322 384,310 384,368 344,378" fill="{g_hi}" stroke="{OUTLINE}" stroke-width="5"/>',
        "trinh-sat":             f'<path d="M 148 206 H 178 M 334 206 H 364" stroke="{g_hi}" stroke-width="12" stroke-linecap="round"/>',
        "linh-thong-tin":        f'<line x1="342" y1="336" x2="364" y2="122" stroke="{g_hi}" stroke-width="8" stroke-linecap="round"/><circle cx="364" cy="118" r="10" fill="{g_hi}"/>',
        "quan-y":                f'<rect x="248" y="346" width="16" height="36" fill="{g_hi}"/><rect x="238" y="356" width="36" height="16" fill="{g_hi}"/>',
        "cong-binh":             f'<path d="M 332 372 L 372 324" stroke="{g_hi}" stroke-width="14" stroke-linecap="round"/><circle cx="376" cy="320" r="14" fill="none" stroke="{g_hi}" stroke-width="7"/>',
        "eod":                   f'<rect x="172" y="218" width="168" height="16" rx="6" fill="{g_mid}" stroke="{OUTLINE}" stroke-width="4"/>',
        "quan-sat-vien":         f'<circle cx="356" cy="212" r="24" fill="#14532D" stroke="{g_hi}" stroke-width="6"/>',
        "nguoi-dieu-khien-drone":f'<path d="M 326 150 H 386 M 336 142 V 158 M 376 142 V 158" stroke="{g_hi}" stroke-width="7" stroke-linecap="round"/>',
        "hau-can":               f'<rect x="148" y="330" width="34" height="54" rx="8" fill="{g_mid}" stroke="{OUTLINE}" stroke-width="5"/>',
    }
    beam = f'<polygon points="194,274 318,274 366,386 146,386" fill="{g_hi}" opacity="0.22"/>' if state == "working" else ""
    rig_goggles = f'<g data-rig="visor" data-px="256" data-py="{nvg_y}">{goggles}</g>'
    return wrap_skin_svg(state=state, base=bg, body=helmet + beam, accessory=rig_goggles + role_props.get(variant, ""), state_accent=g_hi)


# ===========================================================================
# Registry & Runner for all 14 Premium Skins (224 manifest rows)
# ===========================================================================

PREMIUM_SKIN_DEFS: List[Dict] = [
    {"set": "son-mai", "title_vi": "Sơn Mài", "ip_flag": "goc", "style": "2.5D phù điêu sơn mài đen/đỏ son dát vàng khảm vỏ trứng",
     "members": ["meo", "ca-chep", "rua", "hac", "rong-nho", "cu", "trau", "tho", "cao", "phuong"], "rep": "meo", "fn": render_son_mai,
     "states": {"idle": "Ánh sheen lướt mặt sơn", "thinking": "Viền vàng chạy vòng", "working": "Mắt vàng rực sáng", "success": "Lấp lánh vàng lá", "error": "Vết nứt đỏ"}},
    {"set": "khoi-voxel", "title_vi": "Khối Voxel", "ip_flag": "goc", "style": "3D voxel isometric khối lập phương phát sáng",
     "members": ["tac-ke", "te-te", "nghe", "chim-se", "sua", "cua", "tac-ke-hoa", "oc-sen", "ech-dam-sen", "voi-con"], "rep": "tac-ke", "fn": render_khoi_voxel,
     "states": {"idle": "Lắc nhẹ", "thinking": "3 khối lơ lửng", "working": "Khối lưng phát sáng", "success": "Confetti khối vàng", "error": "Khối đỏ lệch"}},
    {"set": "tem-thu", "title_vi": "Tem Thư", "ip_flag": "goc", "style": "2D in risograph 3 màu khung răng cưa",
     "members": ["diec", "tac-ke", "meo", "trau", "rai-ca", "te-te", "gau-cho", "hong-hoang", "ca-chep", "vooc-cha-va"], "rep": "diec", "fn": render_tem_thu,
     "states": {"idle": "Tem tĩnh", "thinking": "Xoáy chấm ở góc", "working": "Dấu bưu điện đóng", "success": "Dấu sóng hoàn tất", "error": "Góc tem lỗi đỏ"}},
    {"set": "vu-tru", "title_vi": "Sứ Mệnh", "ip_flag": "goc", "style": "Phù hiệu thêu satin viền vắt sổ sứ mệnh vũ trụ",
     "members": ["ten-lua", "xe-tu-hanh", "kinh-thien-van", "ve-tinh", "tram-khong-gian", "tau-do-bo", "khoang-tau", "mu-phi-hanh-gia", "tau-tham-do", "chao-ang-ten"], "rep": "ten-lua", "fn": render_vu_tru,
     "states": {"idle": "Trên bệ phóng", "thinking": "Quỹ đạo nét đứt", "working": "Phóng lửa thêu", "success": "Vòng sao vàng quỹ đạo", "error": "Viền đỏ cảnh báo"}},
    {"set": "vo-thuat", "title_vi": "Võ Đường", "ip_flag": "goc", "style": "2D mực tàu sumi vòng tròn cọ + đai màu + ấn đỏ",
     "members": ["chao-vo", "da-bay", "the-tan", "do-don", "con", "thien", "doi-luyen", "hac-lap", "quat", "chat-gach"], "rep": "chao-vo", "fn": render_vo_thuat,
     "states": {"idle": "Cúi chào", "thinking": "Thiền khói mực", "working": "Đá bay văng mực", "success": "Vòng tròn vàng kim", "error": "Vòng vỡ đỏ"}},
    {"set": "co", "title_vi": "Kỳ Thủ", "ip_flag": "goc", "style": "3D thủy tinh mờ lõi phát sáng quân cờ",
     "members": ["vua", "hau", "xe", "tuong", "ma-khoi-l", "tot", "phao", "khien", "quan-su", "tot-trinh-sat"], "rep": "vua", "fn": render_co,
     "states": {"idle": "Lõi sáng mờ", "thinking": "Vòng sáng xoay", "working": "Lõi rực tia sáng", "success": "Lõi vàng lấp lánh", "error": "Lõi đỏ nứt"}},
    {"set": "tham-tu", "title_vi": "Văn Phòng Thám Tử", "ip_flag": "goc", "style": "Mực đen trắng noir + 1 điểm đỏ",
     "members": ["kinh-lup", "mu-phot", "bong-ao-khoac", "den-ban", "may-chu", "van-tay", "o-khoa", "bang-manh-moi", "den-pin", "phong-bi"], "rep": "kinh-lup", "fn": render_tham_tu,
     "states": {"idle": "Mưa rèm mờ", "thinking": "Chỉ đỏ nối manh mối", "working": "Đèn pin quét", "success": "Đóng dấu hoàn tất", "error": "Cảnh báo kính vỡ"}},
    {"set": "roi-nuoc", "title_vi": "Thủy Đình", "ip_flag": "goc", "style": "3D gỗ sơn bóng rối nước Việt trên mặt hồ gợn sóng",
     "members": ["chu-teu", "co-tien", "nguoi-cay", "ong-lai-do", "nguoi-cau", "linh-kieu", "nhac-cong", "co-hai-sen", "thay-do", "cau-be-tha-dieu"], "rep": "chu-teu", "fn": render_roi_nuoc,
     "states": {"idle": "Nổi bập bềnh", "thinking": "Gợn nước đồng tâm", "working": "Tung nước bắn", "success": "Pháo hoa giấy thủy đình", "error": "Nghiêng chìm nửa"}},
    {"set": "xuc-xac", "title_vi": "Hội Phiêu Lưu", "ip_flag": "goc", "style": "Xúc xắc đa diện đá quý resin khảm biểu tượng vàng",
     "members": ["phu-thuy-d20", "hiep-si-khien-d12", "thi-si-lute-d10", "cung-thu-d8", "hoc-gia-cuon-d6", "dao-tac-chia-d4", "tu-si-chen", "nguoi-dan-duong-ban-do", "den-dau", "la-ban"], "rep": "phu-thuy-d20", "fn": render_xuc_xac,
     "states": {"idle": "Nằm yên", "thinking": "Xoay chậm", "working": "Lăn đa diện", "success": "Mặt sáng critical", "error": "Nứt đỏ critical fail"}},
    {"set": "via-he", "title_vi": "Phố Ẩm Thực", "ip_flag": "goc", "style": "Đất sét polymer mini hàng quán vỉa hè Việt có ô dù",
     "members": ["xe-banh-mi", "ganh-pho", "xe-nuoc-mia", "xe-ca-phe", "noi-bun", "xe-xoi", "xe-kem", "tra-da", "bap-nuong", "noi-che"], "rep": "xe-banh-mi", "fn": render_via_he,
     "states": {"idle": "Dọn hàng", "thinking": "Hơi khói nhẹ", "working": "Khói bếp thơm", "success": "Món ra + đèn sáng", "error": "Mưa lật dù"}},
    {"set": "h-mask", "title_vi": "Mặt Nạ Neon", "ip_flag": "goc", "style": "3D hoodie tối + mặt nạ hình học phát sáng (không Guy Fawkes)",
     "members": ["mat-na-luc-giac", "mat-na-khe", "mat-na-vong", "mat-na-chu-thap", "mat-na-mach", "mat-na-khoa", "mat-na-khien", "mat-na-mat", "mat-na-trang", "mat-na-song"], "rep": "mat-na-luc-giac", "fn": render_h_mask,
     "states": {"idle": "Mặt nạ thở sáng", "thinking": "Tia quét ngang", "working": "Sáng rực mã bay", "success": "Chuyển xanh lá", "error": "Nứt đỏ chớp"}},
    {"set": "h-keycap", "title_vi": "Hội Phím Cơ", "ip_flag": "goc", "style": "Keycap artisan 3D mờ khắc biểu tượng nổi",
     "members": ["phim-esc", "phim-enter", "phim-tab", "phim-space", "phim-mui-ten", "phim-khien", "phim-kinh-lup", "phim-tia-set", "phim-banh-rang", "phim-bo"], "rep": "phim-esc", "fn": render_h_keycap,
     "states": {"idle": "Đèn nền dịu", "thinking": "Đèn thở", "working": "Nhấn liên tục sóng RGB", "success": "Chớp xanh lá", "error": "Kẹt phím đỏ"}},
    {"set": "a-patch", "title_vi": "Phù Hiệu Thêu", "ip_flag": "luu-y-thuong-hieu", "style": "Phù hiệu thêu chỉ nổi nguyên bản (G-ARMY, không dấu hiệu thật)",
     "members": ["patch-mui-ten-vang", "patch-chu-thap", "patch-banh-rang", "patch-tia-chop", "patch-ong-nhom", "patch-hong-tam", "patch-ngoi-no", "patch-thung-hang", "patch-du", "patch-nui"], "rep": "patch-mui-ten-vang", "fn": render_a_patch,
     "states": {"idle": "Patch phẳng", "thinking": "Chỉ sáng nhẹ", "working": "Đang khâu viền", "success": "Tab vàng hoàn tất", "error": "Chỉ sổ đỏ"}},
    {"set": "a-nvg", "title_vi": "Đội Mắt Đêm", "ip_flag": "luu-y-thuong-hieu", "style": "Kính nhìn đêm xanh lục đơn sắc chibi (G-ARMY, không súng)",
     "members": ["truong-nhom", "nguoi-dan-duong", "trinh-sat", "linh-thong-tin", "quan-y", "cong-binh", "eod", "quan-sat-vien", "nguoi-dieu-khien-drone", "hau-can"], "rep": "truong-nhom", "fn": render_a_nvg,
     "states": {"idle": "Đèn IR nháy chậm", "thinking": "Ống NVG nâng lên", "working": "Tia IR quét", "success": "Đèn hiệu xanh", "error": "Lóa trắng bloom"}},
]


def produce_all_premium_skins(export_webp: bool = True) -> List[Dict]:
    results = []
    for s in PREMIUM_SKIN_DEFS:
        res = produce_skin_set(
            set_slug=s["set"],
            title_vi=s["title_vi"],
            tier="premium",
            ip_flag=s["ip_flag"],
            style_desc=s["style"],
            members=s["members"],
            rep_member=s["rep"],
            render_fn=s["fn"],
            state_notes=s["states"],
            export_webp=export_webp,
        )
        results.append(res)
        print(f"  [PREM] {s['set']:12s}: svgs={res['svg_count']} qa={res['qa_passed']}/{res['svg_count']} webps={res['webp_count']} ({res['webp_bytes']/1024:.0f}KB)", flush=True)
    return results
