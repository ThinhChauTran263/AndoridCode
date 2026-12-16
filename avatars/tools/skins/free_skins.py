#!/usr/bin/env python3
"""
All 9 GĐ3 Free Skins — Pure-vector SVG generators:
1. gom-lam     (Bat Trang cobalt-on-white & celadon ceramic spirit vessels)
2. giay-xep    (Origami paper creatures folded into code symbols)
3. den-long    (Glowing Hoi An silk lanterns with bamboo ribs & tassels)
4. mach-sang   (Continuous glowing neon circuit-trace creatures)
5. the-thao    (Die-cut flat vector sports gear stickers)
6. thoi-tiet   (Liquid chrome iridescent Y2K weather icons)
7. thi-nghiem  (Crisp 16-bit vector pixel-art alchemy & lab items)
8. ban-ve      (Technical white-on-blue blueprint stationery)
9. h-ascii     (Phosphor-green CRT ASCII-symbol terminal sprites — pure vector, zero <text>)
"""

from __future__ import annotations
import math
from typing import Dict, List

from .common import (
    OUTLINE,
    RIM_LIGHT,
    cute_eyes,
    pixel_grid,
    poly_pts,
    produce_skin_set,
    shade,
    star_pts,
    wrap_skin_svg,
)

# ===========================================================================
# 1. GỐM LAM (Ceramic Spirits — Bat Trang Cobalt & Celadon Porcelain)
# ===========================================================================

def render_gom_lam(variant: str, idx: int, state: str) -> str:
    glaze = "#F2F5F7" if idx % 3 != 1 else "#D9EFE4"  # white porcelain / pale celadon
    cobalt = "#1E4B9A" if idx % 3 != 2 else "#1A3A75"
    cobalt_lt = "#4B7FD1"
    defs = (
        f'<radialGradient id="glz_{idx}" cx="36%" cy="30%" r="70%">'
        f'<stop offset="0%" stop-color="#FFFFFF"/>'
        f'<stop offset="65%" stop-color="{glaze}"/>'
        f'<stop offset="100%" stop-color="{shade(glaze, 0.86)}"/>'
        f"</radialGradient>"
    )
    base = f'<ellipse cx="256" cy="398" rx="92" ry="18" fill="{cobalt}" opacity="0.22"/>'

    # 10 distinct vessel silhouettes
    if variant == "am-tra":
        body = (
            f'<path d="M 164 256 Q 112 246 116 202 Q 134 214 170 232 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<path d="M 332 232 Q 392 222 384 282 Q 378 320 330 310" fill="none" stroke="{OUTLINE}" stroke-width="24" stroke-linecap="round"/>'
            f'<path d="M 332 232 Q 392 222 384 282 Q 378 320 330 310" fill="none" stroke="{glaze}" stroke-width="11" stroke-linecap="round"/>'
            f'<ellipse cx="252" cy="286" rx="94" ry="82" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<g data-rig="lid" data-px="252" data-py="208">'
            f'<path d="M 192 214 Q 252 178 312 214 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<circle cx="252" cy="180" r="16" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6"/>'
            f'</g>'
        )
        pat = f'<path d="M 170 320 Q 204 300 238 320 T 306 320 T 338 316" fill="none" stroke="{cobalt}" stroke-width="9" stroke-linecap="round"/>'
        ey_x, ey_y = 252, 266
    elif variant == "chum":
        body = (
            f'<path d="M 196 174 H 316 L 306 202 C 358 228 362 324 316 376 H 196 C 150 324 154 228 206 202 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<g data-rig="lid" data-px="256" data-py="174"><ellipse cx="256" cy="174" rx="64" ry="16" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6.5"/></g>'
        )
        pat = f'<path d="M 174 326 Q 214 304 256 326 T 338 326" fill="none" stroke="{cobalt}" stroke-width="10" stroke-linecap="round"/><circle cx="256" cy="354" r="8" fill="{cobalt_lt}"/>'
        ey_x, ey_y = 256, 264
    elif variant == "lo-la":
        body = (
            f'<path d="M 206 164 Q 152 124 176 200 Z M 306 164 Q 360 124 336 200 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<path d="M 222 140 H 290 L 284 204 C 330 232 332 330 296 382 H 216 C 180 330 182 232 228 204 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        )
        pat = f'<path d="M 202 332 Q 256 300 310 332 M 214 358 H 298" fill="none" stroke="{cobalt}" stroke-width="8" stroke-linecap="round"/>'
        ey_x, ey_y = 256, 270
    elif variant == "nghien-muc":
        body = (
            f'<rect x="148" y="216" width="216" height="156" rx="44" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="256" cy="216" rx="92" ry="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6.5"/>'
            f'<path d="M 326 146 L 352 214" stroke="#8B5E3C" stroke-width="14" stroke-linecap="round"/>'
            f'<path d="M 322 138 L 356 218" stroke="{OUTLINE}" stroke-width="6" stroke-linecap="round"/>'
        )
        pat = f'<rect x="172" y="330" width="168" height="14" rx="7" fill="{cobalt}"/>'
        ey_x, ey_y = 256, 286
    elif variant == "bat-nap":
        body = (
            f'<path d="M 152 250 H 360 C 354 344 314 382 256 382 C 198 382 158 344 152 250 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<g data-rig="lid" data-px="256" data-py="236">'
            f'<path d="M 156 248 C 174 176 338 176 356 248 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<ellipse cx="256" cy="182" rx="34" ry="13" fill="{glaze}" stroke="{OUTLINE}" stroke-width="6"/>'
            f'</g>'
        )
        pat = f'<path d="M 184 334 Q 256 356 328 334" fill="none" stroke="{cobalt}" stroke-width="9" stroke-linecap="round"/>'
        ey_x, ey_y = 256, 294
    elif variant == "ho-lo":
        body = (
            f'<circle cx="256" cy="316" r="76" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="202" r="52" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<g data-rig="lid" data-px="256" data-py="145"><rect x="238" y="132" width="36" height="26" rx="8" fill="#B45309" stroke="{OUTLINE}" stroke-width="6"/></g>'
            f'<path d="M 212 246 H 300" stroke="#D7263D" stroke-width="11" stroke-linecap="round"/>'
        )
        pat = f'<circle cx="256" cy="336" r="24" fill="none" stroke="{cobalt}" stroke-width="7" stroke-dasharray="10 8"/>'
        ey_x, ey_y = 256, 200
    elif variant == "lu-huong":
        body = (
            f'<path d="M 188 344 L 176 392 M 256 352 V 396 M 324 344 L 336 392" stroke="{cobalt}" stroke-width="18" stroke-linecap="round"/>'
            f'<path d="M 188 344 L 176 392 M 256 352 V 396 M 324 344 L 336 392" stroke="{OUTLINE}" stroke-width="6" stroke-linecap="round"/>'
            f'<rect x="166" y="218" width="180" height="134" rx="52" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<g data-rig="lid" data-px="256" data-py="210">'
            f'<path d="M 176 218 Q 256 146 336 218 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="156" r="14" fill="{glaze}" stroke="{OUTLINE}" stroke-width="5.5"/>'
            f'</g>'
        )
        pat = f'<path d="M 192 318 H 320" stroke="{cobalt}" stroke-width="9" stroke-linecap="round"/>'
        ey_x, ey_y = 256, 274
    elif variant == "ca-cham":
        body = (
            f'<path d="M 332 266 L 398 214 L 386 266 L 398 318 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<ellipse cx="242" cy="268" rx="112" ry="74" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 218 194 Q 258 158 292 198 Z" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
        )
        pat = f'<path d="M 248 242 Q 266 266 248 292 M 278 238 Q 296 266 278 296" fill="none" stroke="{cobalt}" stroke-width="8" stroke-linecap="round"/>'
        ey_x, ey_y = 192, 262
    elif variant == "chuong":
        body = (
            f'<circle cx="256" cy="144" r="22" fill="none" stroke="{cobalt}" stroke-width="14"/>'
            f'<circle cx="256" cy="144" r="22" fill="none" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<path d="M 256 164 C 318 164 338 228 344 312 L 368 362 H 144 L 168 312 C 174 228 194 164 256 164 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<circle cx="256" cy="376" r="18" fill="{cobalt}" stroke="{OUTLINE}" stroke-width="6"/>'
        )
        pat = f'<path d="M 164 330 H 348" stroke="{cobalt}" stroke-width="12" stroke-linecap="round"/>'
        ey_x, ey_y = 256, 266
    else:  # chen-doi
        body = (
            f'<path d="M 170 272 H 342 L 326 374 Q 322 388 304 388 H 208 Q 190 388 186 374 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<path d="M 188 172 H 324 L 312 266 Q 308 278 292 278 H 220 Q 204 278 200 266 Z" fill="url(#glz_{idx})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        )
        pat = f'<path d="M 186 344 H 326 M 198 192 H 314" stroke="{cobalt}" stroke-width="10" stroke-linecap="round"/>'
        ey_x, ey_y = 256, 228

    # Gloss highlight & eyes
    gloss = f'<ellipse cx="{ey_x - 36}" cy="{ey_y - 26}" rx="12" ry="22" transform="rotate(-18 {ey_x - 36} {ey_y - 26})" fill="#FFFFFF" opacity="0.72"/>'
    eyes = cute_eyes(ey_x, ey_y, spread=22, r=8.5, col=cobalt, state=state)
    smile = "" if state in ("error", "sleeping") else f'<path d="M {ey_x - 10} {ey_y + 18} Q {ey_x} {ey_y + 28} {ey_x + 10} {ey_y + 18}" fill="none" stroke="{cobalt}" stroke-width="5" stroke-linecap="round"/>'

    extra = ""
    if state == "thinking":
        extra = f'<path d="M 122 186 Q 112 152 140 138 Q 162 126 154 100" fill="none" stroke="{cobalt_lt}" stroke-width="7" stroke-linecap="round"/>'
    elif state == "working":
        extra = f'<circle cx="114" cy="176" r="14" fill="#FFFFFF" stroke="{cobalt}" stroke-width="5"/><circle cx="136" cy="146" r="18" fill="#FFFFFF" stroke="{cobalt}" stroke-width="5"/>'
    elif state == "error":
        extra = f'<path d="M 244 214 L 260 250 L 246 286 L 268 332" fill="none" stroke="#D7263D" stroke-width="6" stroke-linecap="round"/>'

    return wrap_skin_svg(
        state=state,
        defs=defs,
        base=base,
        body=body + gloss,
        pattern=pat,
        accessory=eyes + smile,
        detail=extra,
        state_accent=cobalt_lt,
    )


# ===========================================================================
# 2. GIẤY XẾP (Origami Creatures Folded into Code Symbols)
# ===========================================================================

ORIGAMI_COLS = [
    ("#FF7F6E", "#D95747"), ("#F2B53C", "#C98D1D"), ("#1F9EA8", "#14727A"),
    ("#7C85FF", "#4E55C4"), ("#58C996", "#2E9E6E"), ("#F06CA8", "#C44580"),
    ("#5AB0F2", "#2F7FC4"), ("#F28C28", "#C4630E"), ("#9B7EDE", "#6F50B5"),
    ("#E65C4F", "#B5382C"),
]

def render_giay_xep(variant: str, idx: int, state: str) -> str:
    c_hi, c_lo = ORIGAMI_COLS[idx % len(ORIGAMI_COLS)]
    c_mid = shade(c_hi, 0.90)
    base = f'<ellipse cx="256" cy="404" rx="92" ry="14" fill="#000000" opacity="0.16"/>'
    eye_pt = (256, 224)

    if variant == "hac-ngoac":  # Crane whose wings form { }
        body = (
            f'<g data-rig="wing-l" data-px="194" data-py="256"><path d="M 164 134 L 122 174 L 146 232 L 106 256 L 146 280 L 122 338 L 164 374 L 194 316 L 176 256 L 194 196 Z" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/></g>'
            f'<g data-rig="wing-r" data-px="318" data-py="256"><path d="M 348 134 L 390 174 L 366 232 L 406 256 L 366 280 L 390 338 L 348 374 L 318 316 L 336 256 L 318 196 Z" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/></g>'
            f'<polygon points="256,120 296,244 256,374 216,244" fill="{c_mid}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<polygon points="256,120 296,244 256,244" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="4" stroke-linejoin="round"/>'
        )
        eye_pt = (256, 178)
    elif variant == "cao-lambda":  # Fox shaped like λ
        body = (
            f'<polygon points="186,126 248,142 364,378 300,378 244,258 176,378 118,378 220,214" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="244,258 300,378 364,378 264,174" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>'
            f'<polygon points="186,126 210,88 238,136" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/>'
        )
        eye_pt = (224, 176)
    elif variant == "chim-mui-ten":  # Bird shaped like >
        body = (
            f'<polygon points="124,132 396,256 124,380 218,256" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="218,256 396,256 124,380" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/>'
        )
        eye_pt = (284, 246)
    elif variant == "oc":  # Snail with @ shell
        body = (
            f'<polygon points="126,348 386,348 358,386 148,386" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="{poly_pts(242, 248, 108, 8, 22.5)}" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="{poly_pts(242, 248, 64, 6, 0)}" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/>'
            f'<circle cx="242" cy="248" r="24" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<polygon points="340,286 384,322 364,352 320,348" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
        )
        eye_pt = (352, 326)
    elif variant == "ech-cham-phay":  # Frog as ;
        body = (
            f'<polygon points="{poly_pts(256, 172, 62, 6, 30)}" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="196,252 316,252 332,318 232,394 202,374 260,318 188,318" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="196,252 316,252 256,318" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>'
        )
        eye_pt = (256, 170)
    elif variant == "ca-voi-tilde":  # Whale as ~
        body = (
            f'<polygon points="102,292 178,188 266,246 346,192 410,276 342,334 252,276 168,334" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<polygon points="102,292 252,276 168,334" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>'
            f'<polygon points="266,246 410,276 342,334" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>'
        )
        eye_pt = (182, 248)
    elif variant == "tho-thang":  # Rabbit on # grid
        body = (
            f'<polygon points="184,116 218,116 212,380 178,380" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<polygon points="294,116 328,116 322,380 288,380" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<polygon points="124,200 388,200 388,236 124,236" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
            f'<polygon points="124,292 388,292 388,328 124,328" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
        )
        eye_pt = (256, 264)
    elif variant == "buom-gach":  # Moth as //
        body = (
            f'<g data-rig="wing-l" data-px="214" data-py="254"><polygon points="196,124 248,124 176,384 124,384" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/></g>'
            f'<g data-rig="wing-r" data-px="278" data-py="254"><polygon points="316,124 368,124 296,384 244,384" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/></g>'
            f'<polygon points="244,210 278,254 244,298 214,254" fill="#FFF7EC" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/>'
        )
        eye_pt = (246, 254)
    elif variant == "rua-ngoac":  # Turtle as ( )
        body = (
            f'<g data-rig="wing-l" data-px="188" data-py="256"><polygon points="204,132 134,198 134,314 204,380 174,314 174,198" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/></g>'
            f'<g data-rig="wing-r" data-px="324" data-py="256"><polygon points="308,132 378,198 378,314 308,380 338,314 338,198" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/></g>'
            f'<polygon points="{poly_pts(256, 256, 68, 6, 0)}" fill="{c_mid}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        )
        eye_pt = (256, 174)
    else:  # ca-chep-vo-cuc: Koi bent into ∞
        body = (
            f'<g data-rig="wing-l" data-px="256" data-py="256"><polygon points="104,256 176,178 256,256 176,334" fill="{c_hi}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><polygon points="154,256 176,226 198,256 176,286" fill="#FAF9F5" stroke="{OUTLINE}" stroke-width="5"/></g>'
            f'<g data-rig="wing-r" data-px="256" data-py="256"><polygon points="256,256 336,178 408,256 336,334" fill="{c_lo}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><polygon points="314,256 336,226 358,256 336,286" fill="#FAF9F5" stroke="{OUTLINE}" stroke-width="5"/></g>'
        )
        eye_pt = (176, 214)

    # Punched paper hole eyes (rigged for natural blinking & cursor gaze!)
    ex, ey = eye_pt
    eyes = f'<g data-rig="eyes" data-px="{ex}" data-py="{ey}"><circle cx="{ex - 12}" cy="{ey}" r="6.5" fill="{OUTLINE}"/><circle cx="{ex + 12}" cy="{ey}" r="6.5" fill="{OUTLINE}"/></g>'
    if state == "sleeping":
        eyes = cute_eyes(ex, ey, 14, 6, OUTLINE, state="sleeping")
    elif state == "error":
        eyes = cute_eyes(ex, ey, 14, 6, "#D7263D", state="error")
    extra = f'<polygon points="{star_pts(256, 108, 22, 9, 5)}" fill="#FFD54A" stroke="{OUTLINE}" stroke-width="4"/>' if state == "success" else ""
    return wrap_skin_svg(state=state, base=base, body=body, accessory=eyes, detail=extra, state_accent=c_hi)


# ===========================================================================
# 3. ĐÈN LỒNG (Glowing Hoi An Silk Lanterns)
# ===========================================================================

LANTERN_COLS = [
    ("#D7263D", "#FF8FA3"), ("#F2A922", "#FFE28A"), ("#1E9E6E", "#7FF2C6"),
    ("#7C3AED", "#C4B5FD"), ("#0E8CA8", "#67E8F9"), ("#E14D8C", "#FBCFE8"),
    ("#E65C2E", "#FDBA74"), ("#2F6FD6", "#93C5FD"), ("#C23B5A", "#FDA4AF"),
    ("#D97706", "#FDE68A"),
]

def render_den_long(variant: str, idx: int, state: str) -> str:
    c_silk, c_glow = LANTERN_COLS[idx % len(LANTERN_COLS)]
    if state == "error":
        c_silk, c_glow = "#2563EB", "#93C5FD"  # Blue error flame per Bible!
    elif state == "success":
        c_glow = "#FFF5A5"
    gold = "#E6B422"
    defs = (
        f'<radialGradient id="ln_{idx}_{state}" cx="50%" cy="46%" r="54%">'
        f'<stop offset="0%" stop-color="{c_glow}"/>'
        f'<stop offset="58%" stop-color="{c_silk}"/>'
        f'<stop offset="100%" stop-color="{shade(c_silk, 0.65)}"/>'
        f"</radialGradient>"
    )
    # Top string + gold caps + articulated double-pendulum bottom tassel
    tassel = (
        f'<line x1="256" y1="74" x2="256" y2="122" stroke="{gold}" stroke-width="7" stroke-linecap="round"/>'
        f'<rect x="218" y="114" width="76" height="22" rx="7" fill="{gold}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<rect x="224" y="346" width="64" height="20" rx="6" fill="{gold}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<g data-rig="tassel" data-px="256" data-py="366">'
        f'<path d="M 244 366 L 234 426 M 256 366 V 434 M 268 366 L 278 426" stroke="{c_silk}" stroke-width="8" stroke-linecap="round"/>'
        f'</g>'
    )
    fill_ref = f"url(#ln_{idx}_{state})"
    if variant == "den-tron":
        shape = f'<ellipse cx="256" cy="240" rx="116" ry="112" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        ribs = f'<ellipse cx="256" cy="240" rx="68" ry="112" fill="none" stroke="{OUTLINE}" stroke-width="4" opacity="0.45"/><ellipse cx="256" cy="240" rx="28" ry="112" fill="none" stroke="{OUTLINE}" stroke-width="4" opacity="0.45"/>'
    elif variant == "den-tru":
        shape = f'<rect x="176" y="132" width="160" height="218" rx="56" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        ribs = f'<line x1="216" y1="134" x2="216" y2="348" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/><line x1="296" y1="134" x2="296" y2="348" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/>'
    elif variant == "den-thoi":
        shape = f'<polygon points="256,120 374,240 256,360 138,240" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        ribs = f'<line x1="256" y1="120" x2="256" y2="360" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/><line x1="138" y1="240" x2="374" y2="240" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/>'
    elif variant == "den-sen":
        shape = (
            f'<ellipse cx="192" cy="256" rx="58" ry="96" transform="rotate(-18 192 256)" fill="{shade(c_silk, 0.85)}" stroke="{OUTLINE}" stroke-width="6.5"/>'
            f'<ellipse cx="320" cy="256" rx="58" ry="96" transform="rotate(18 320 256)" fill="{shade(c_silk, 0.85)}" stroke="{OUTLINE}" stroke-width="6.5"/>'
            f'<ellipse cx="256" cy="244" rx="76" ry="112" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
        ribs = ""
    elif variant == "den-sao":
        shape = f'<polygon points="{star_pts(256, 240, 126, 62, 5)}" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        ribs = ""
    elif variant == "den-trong":
        shape = f'<rect x="142" y="164" width="228" height="156" rx="44" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        ribs = f'<line x1="196" y1="166" x2="196" y2="318" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/><line x1="316" y1="166" x2="316" y2="318" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/>'
    elif variant == "den-cu-toi":
        shape = f'<path d="M 256 124 C 296 154 366 196 364 268 C 362 326 314 354 256 354 C 198 354 150 326 148 268 C 146 196 216 154 256 124 Z" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        ribs = f'<path d="M 256 126 Q 214 236 232 352 M 256 126 Q 298 236 280 352" fill="none" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/>'
    elif variant == "den-luc-giac":
        shape = f'<polygon points="{poly_pts(256, 240, 118, 6, 30)}" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        ribs = f'<polygon points="{poly_pts(256, 240, 74, 6, 30)}" fill="none" stroke="{gold}" stroke-width="4" opacity="0.6"/>'
    elif variant == "den-ca":
        shape = (
            f'<polygon points="344,240 404,186 392,240 404,294" fill="{c_silk}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<ellipse cx="242" cy="240" rx="116" ry="84" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
        ribs = f'<path d="M 248 164 Q 272 240 248 316 M 286 176 Q 308 240 286 304" fill="none" stroke="{OUTLINE}" stroke-width="4" opacity="0.4"/>'
    else:  # den-trang
        shape = f'<path d="M 304 128 A 118 118 0 1 0 324 342 A 84 84 0 1 1 304 128 Z" fill="{fill_ref}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        ribs = ""

    flame = f'<g data-rig="flame" data-px="256" data-py="242"><ellipse cx="256" cy="242" rx="44" ry="58" fill="#FFFBEB" opacity="0.28"/><ellipse cx="256" cy="244" rx="22" ry="30" fill="#FEF08A" opacity="0.34"/></g>'
    eyes = cute_eyes(256 if variant != "den-ca" else 206, 240, spread=28, r=11, col="#FFFBE0", state=state, glow="#FFF59D")
    return wrap_skin_svg(state=state, defs=defs, base="", body=tassel + shape + flame, pattern=ribs, accessory=eyes, state_accent=c_glow)


# ===========================================================================
# 4. MẠCH SÁNG (Continuous Neon Circuit-Trace Creatures on Deep Indigo PCB)
# ===========================================================================

NEON_COLS = [
    "#22D3EE", "#F472B6", "#A3E635", "#FBBF24", "#C084FC",
    "#FB7185", "#34D399", "#60A5FA", "#F97316", "#E879F9",
]

def render_mach_sang(variant: str, idx: int, state: str) -> str:
    neon = "#A3E635" if state == "success" else ("#FF5252" if state == "error" else NEON_COLS[idx % len(NEON_COLS)])
    pcb = (
        f'<circle cx="256" cy="256" r="184" fill="#0F1528" stroke="{neon}" stroke-width="10"/>'
        f'<g fill="#334155" opacity="0.55">'
        + "".join(f'<circle cx="{x}" cy="{y}" r="3"/>' for x in range(148, 370, 36) for y in range(148, 370, 36))
        + "</g>"
    )
    paths = {
        "meo-mach": "M 164 344 V 214 L 182 146 L 224 192 H 288 L 330 146 L 348 214 V 332 H 196 L 196 364 H 316",
        "chuon-chuon": "M 256 132 V 376 M 256 206 L 128 164 L 146 232 L 256 226 L 366 232 L 384 164 L 256 206 M 256 266 L 154 274 L 176 318 L 256 286 L 336 318 L 358 274 L 256 266",
        "ca-ngua": "M 226 154 H 284 L 314 192 L 278 232 L 304 282 L 266 356 L 214 352 L 204 316 L 236 316",
        "tac-ke": "M 152 178 L 216 154 L 256 184 L 256 308 L 316 358 L 356 326 M 206 226 L 156 254 M 306 226 L 356 254 M 214 294 L 164 328",
        "cu": "M 184 146 L 216 178 H 296 L 328 146 V 326 L 256 374 L 184 326 Z",
        "sua": "M 152 246 Q 152 146 256 146 Q 360 146 360 246 Z M 186 246 V 352 M 232 246 V 372 M 280 246 V 372 M 326 246 V 352",
        "cao": "M 156 146 L 222 198 H 290 L 356 146 L 342 268 L 256 368 L 170 268 Z",
        "oc": "M 136 346 H 374 L 348 294 L 298 312 M 236 286 C 176 286 164 198 228 182 C 288 168 320 232 276 266 C 248 286 218 258 236 232",
        "chim-ruoi": "M 128 228 L 208 212 L 258 148 L 296 226 L 382 178 L 342 278 L 254 344 L 206 268 Z",
        "tinh-linh-sen": "M 256 132 L 304 236 L 378 214 L 326 326 H 186 L 134 214 L 208 236 Z",
    }
    d = paths.get(variant, paths["meo-mach"])
    dash = ' stroke-dasharray="28 18"' if state == "error" else ""
    trace = (
        f'<path d="{d}" fill="none" stroke="{neon}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round" opacity="0.28"{dash}/>'
        f'<path d="{d}" fill="none" stroke="{neon}" stroke-width="10" stroke-linecap="round" stroke-linejoin="round"{dash}/>'
        f'<path d="{d}" fill="none" stroke="#FFFFFF" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round" opacity="0.75"{dash}/>'
    )
    pads = f'<g data-rig="eyes" data-px="256" data-py="236"><circle cx="222" cy="236" r="11" fill="#0F1528" stroke="{neon}" stroke-width="6"/><circle cx="290" cy="236" r="11" fill="#0F1528" stroke="{neon}" stroke-width="6"/></g>'
    if state == "sleeping":
        pads = cute_eyes(256, 236, 32, 9, neon, state="sleeping")
    elif state == "error":
        pads = cute_eyes(256, 236, 32, 9, "#FF5252", state="error")
    return wrap_skin_svg(state=state, base=pcb, body=trace, accessory=pads, state_accent=neon)


# ===========================================================================
# 5. ĐỒ NGHỀ (Die-Cut Vector Sports Equipment Stickers)
# ===========================================================================

STICKER_COLS = [
    "#2563EB", "#FF5A5F", "#84CC16", "#F59E0B", "#8B5CF6",
    "#14B8A6", "#EC4899", "#0EA5E9", "#F97316", "#10B981",
]

def render_the_thao(variant: str, idx: int, state: str) -> str:
    c = STICKER_COLS[idx % len(STICKER_COLS)]
    c2 = "#FFF7EC"
    # Render shape twice: thick white die-cut sticker halo behind crisp outlined vector!
    def sticker(svg_shapes: str, halo_shapes: str) -> str:
        return f'<g stroke="{OUTLINE}" stroke-width="32" stroke-linejoin="round" stroke-linecap="round">{halo_shapes}</g><g stroke="#FFFFFF" stroke-width="22" stroke-linejoin="round" stroke-linecap="round" fill="#FFFFFF">{halo_shapes}</g>{svg_shapes}'

    if variant == "dong-ho":
        halo = '<rect x="230" y="108" width="52" height="32" rx="10"/><circle cx="256" cy="274" r="112"/>'
        fg = (
            f'<rect x="230" y="108" width="52" height="32" rx="10" fill="#FACC15" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="274" r="112" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="274" r="88" fill="{c2}" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<line x1="256" y1="274" x2="256" y2="210" stroke="#EF4444" stroke-width="8" stroke-linecap="round"/>'
            f'<line x1="256" y1="274" x2="304" y2="274" stroke="{OUTLINE}" stroke-width="8" stroke-linecap="round"/>'
        )
        ex, ey = 256, 308
    elif variant == "bia-cung":
        halo = '<circle cx="256" cy="256" r="120"/>'
        fg = (
            f'<circle cx="256" cy="256" r="120" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="256" r="90" fill="#2563EB" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<circle cx="256" cy="256" r="58" fill="#EF4444" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<circle cx="256" cy="256" r="28" fill="#FACC15" stroke="{OUTLINE}" stroke-width="5"/>'
        )
        ex, ey = 256, 256
    elif variant == "vot":
        halo = '<ellipse cx="256" cy="210" rx="88" ry="102"/><rect x="238" y="308" width="36" height="92" rx="12"/>'
        fg = (
            f'<rect x="238" y="308" width="36" height="92" rx="12" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="256" cy="210" rx="88" ry="102" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="256" cy="210" rx="68" ry="82" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<path d="M 224 134 V 286 M 256 128 V 292 M 288 134 V 286 M 192 180 H 320 M 192 210 H 320 M 192 240 H 320" stroke="#94A3B8" stroke-width="4"/>'
        )
        ex, ey = 256, 210
    elif variant == "giay-chay":
        halo = '<path d="M 118 310 Q 126 226 196 204 L 244 248 L 368 266 Q 396 274 396 318 V 344 H 118 Z"/>'
        fg = (
            f'<path d="M 118 310 Q 126 226 196 204 L 244 248 L 368 266 Q 396 274 396 318 V 344 H 118 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<rect x="118" y="324" width="278" height="24" rx="10" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="6"/>'
        )
        ex, ey = 278, 290
    elif variant == "qua-ta":
        halo = '<rect x="114" y="182" width="56" height="148" rx="18"/><rect x="342" y="182" width="56" height="148" rx="18"/><rect x="164" y="234" width="184" height="44" rx="12"/>'
        fg = (
            f'<rect x="164" y="234" width="184" height="44" rx="12" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="114" y="182" width="56" height="148" rx="18" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="342" y="182" width="56" height="148" rx="18" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
        ex, ey = 256, 256
    elif variant == "cau-long":
        halo = '<polygon points="154,132 358,132 304,306 208,306"/><circle cx="256" cy="336" r="46"/>'
        fg = (
            f'<polygon points="154,132 358,132 304,306 208,306" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<path d="M 206 132 L 232 304 M 256 132 V 304 M 306 132 L 280 304" stroke="#94A3B8" stroke-width="5"/>'
            f'<circle cx="256" cy="336" r="46" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
        ex, ey = 256, 336
    elif variant == "kinh-boi":
        halo = '<rect x="108" y="198" width="126" height="116" rx="46"/><rect x="278" y="198" width="126" height="116" rx="46"/><rect x="224" y="242" width="64" height="28" rx="10"/>'
        fg = (
            f'<rect x="224" y="242" width="64" height="28" rx="10" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<rect x="108" y="198" width="126" height="116" rx="46" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="278" y="198" width="126" height="116" rx="46" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="128" y="218" width="86" height="76" rx="30" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="298" y="218" width="86" height="76" rx="30" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/>'
        )
        ex, ey = 256, 256
    elif variant == "van-truot":
        halo = '<rect x="112" y="206" width="288" height="86" rx="43"/><circle cx="174" cy="322" r="28"/><circle cx="338" cy="322" r="28"/>'
        fg = (
            f'<circle cx="174" cy="322" r="28" fill="#FACC15" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="338" cy="322" r="28" fill="#FACC15" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="112" y="206" width="288" height="86" rx="43" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="148" y="232" width="216" height="34" rx="17" fill="#FFFFFF" opacity="0.35"/>'
        )
        ex, ey = 256, 248
    elif variant == "bong-chuyen":
        halo = '<circle cx="256" cy="256" r="118"/>'
        fg = (
            f'<circle cx="256" cy="256" r="118" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 152 204 Q 256 266 360 204 M 256 138 Q 204 256 256 374 M 156 312 Q 256 262 356 312" fill="none" stroke="{c}" stroke-width="14" stroke-linecap="round"/>'
            f'<circle cx="256" cy="256" r="118" fill="none" stroke="{OUTLINE}" stroke-width="7"/>'
        )
        ex, ey = 256, 256
    else:  # coi
        halo = '<path d="M 156 200 H 374 V 256 L 310 278 A 88 88 0 1 1 156 200 Z"/>'
        fg = (
            f'<path d="M 156 200 H 374 V 256 L 310 278 A 88 88 0 1 1 156 200 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<circle cx="232" cy="286" r="46" fill="#FFFFFF" opacity="0.28"/>'
        )
        ex, ey = 234, 286

    eyes = cute_eyes(ex, ey, spread=24 if variant != "kinh-boi" else 84, r=9.5, col=OUTLINE, state=state)
    return wrap_skin_svg(state=state, body=sticker(fg, halo), accessory=eyes, state_accent=c)


# ===========================================================================
# 6. TRẠM KHÍ TƯỢNG (Liquid Chrome Iridescent Weather Icons)
# ===========================================================================

def render_thoi_tiet(variant: str, idx: int, state: str) -> str:
    c_a = "#E2E8F0" if state != "error" else "#FCA5A5"
    c_b = "#A5B4FC" if state != "success" else "#FDE68A"
    c_c = "#67E8F9" if state != "error" else "#F87171"
    c_d = "#F9A8D4" if state != "success" else "#F59E0B"
    defs = (
        f'<linearGradient id="chr_{idx}_{state}" x1="15%" y1="10%" x2="85%" y2="90%">'
        f'<stop offset="0%" stop-color="#FFFFFF"/>'
        f'<stop offset="28%" stop-color="{c_c}"/>'
        f'<stop offset="56%" stop-color="{c_b}"/>'
        f'<stop offset="82%" stop-color="{c_d}"/>'
        f'<stop offset="100%" stop-color="#475569"/>'
        f"</linearGradient>"
    )
    fill = f"url(#chr_{idx}_{state})"
    base = '<ellipse cx="256" cy="404" rx="88" ry="15" fill="#64748B" opacity="0.22"/>'

    if variant == "mat-troi":
        body = (
            f'<polygon points="{star_pts(256, 256, 132, 92, 10)}" fill="{fill}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<circle cx="256" cy="256" r="76" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
    elif variant == "may":
        body = f'<path d="M 164 330 H 348 A 54 54 0 0 0 342 224 A 72 72 0 0 0 202 204 A 62 62 0 0 0 164 330 Z" fill="{fill}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    elif variant == "set":
        body = f'<polygon points="286,108 164,268 248,268 214,404 352,232 268,232" fill="{fill}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    elif variant == "giot-mua":
        body = f'<path d="M 256 112 C 316 196 356 244 356 300 A 100 100 0 1 1 156 300 C 156 244 196 196 256 112 Z" fill="{fill}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    elif variant == "bong-tuyet":
        spokes = "".join(
            f'<line x1="{256 - 116 * math.cos(math.radians(a)):.1f}" y1="{256 - 116 * math.sin(math.radians(a)):.1f}" '
            f'x2="{256 + 116 * math.cos(math.radians(a)):.1f}" y2="{256 + 116 * math.sin(math.radians(a)):.1f}" stroke="{OUTLINE}" stroke-width="30" stroke-linecap="round"/>'
            f'<line x1="{256 - 116 * math.cos(math.radians(a)):.1f}" y1="{256 - 116 * math.sin(math.radians(a)):.1f}" '
            f'x2="{256 + 116 * math.cos(math.radians(a)):.1f}" y2="{256 + 116 * math.sin(math.radians(a)):.1f}" stroke="{fill}" stroke-width="16" stroke-linecap="round"/>'
            for a in (0, 60, 120)
        )
        body = spokes + f'<circle cx="256" cy="256" r="42" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "loc-xoay":
        body = (
            f'<ellipse cx="256" cy="166" rx="116" ry="30" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="268" cy="222" rx="88" ry="26" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="246" cy="276" rx="64" ry="22" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="264" cy="326" rx="42" ry="18" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="252" cy="368" rx="22" ry="12" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
        )
    elif variant == "cau-vong":
        body = (
            f'<path d="M 122 332 A 134 134 0 0 1 390 332" fill="none" stroke="{OUTLINE}" stroke-width="58" stroke-linecap="round"/>'
            f'<path d="M 122 332 A 134 134 0 0 1 390 332" fill="none" stroke="{fill}" stroke-width="44" stroke-linecap="round"/>'
            f'<path d="M 156 332 A 100 100 0 0 1 356 332" fill="none" stroke="#FFFFFF" stroke-width="10" stroke-linecap="round" opacity="0.7"/>'
        )
    elif variant == "trang":
        body = f'<path d="M 304 126 A 122 122 0 1 0 326 356 A 88 88 0 1 1 304 126 Z" fill="{fill}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    elif variant == "gio":
        body = (
            f'<path d="M 116 208 H 316 A 36 36 0 1 0 284 156" fill="none" stroke="{OUTLINE}" stroke-width="32" stroke-linecap="round"/>'
            f'<path d="M 116 208 H 316 A 36 36 0 1 0 284 156" fill="none" stroke="{fill}" stroke-width="18" stroke-linecap="round"/>'
            f'<path d="M 108 268 H 352 A 36 36 0 1 1 320 320" fill="none" stroke="{OUTLINE}" stroke-width="32" stroke-linecap="round"/>'
            f'<path d="M 108 268 H 352 A 36 36 0 1 1 320 320" fill="none" stroke="{fill}" stroke-width="18" stroke-linecap="round"/>'
        )
    else:  # nhiet-ke
        body = (
            f'<rect x="220" y="114" width="72" height="214" rx="36" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="340" r="56" fill="{fill}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="242" y="198" width="28" height="140" rx="14" fill="#EF4444"/>'
            f'<circle cx="256" cy="340" r="32" fill="#EF4444"/>'
        )

    shine = '<ellipse cx="222" cy="206" rx="22" ry="12" transform="rotate(-30 222 206)" fill="#FFFFFF" opacity="0.72"/>'
    return wrap_skin_svg(state=state, defs=defs, base=base, body=body + shine, state_accent=c_c)


# ===========================================================================
# 7. PHÒNG GIẢ KIM (16-bit Pixel Art Lab & Alchemy Items — pure <rect> grids!)
# ===========================================================================

PIXEL_PAL_BASE = {
    "K": "#0F172A", "W": "#F8FAFC", "G": "#94A3B8", "B": "#92400E",
    "Y": "#FACC15", "R": "#EF4444", "C": "#22D3EE", "M": "#C084FC",
    "E": "#34D399", "O": "#FB923C", "D": "#334155",
}

PIXEL_SPRITES: Dict[str, List[str]] = {
    "binh-cau": [
        "....KKKK....",
        "....KBBK....",
        "....KWWK....",
        "...KWGGWK...",
        "..KWGGGGWK..",
        ".KWWCCCCWWK.",
        ".KWCCCCCCWK.",
        ".KWCCWWCCWK.",
        ".KWCCCCCCWK.",
        "..KWCCCCWK..",
        "...KKKKKK...",
        "............",
    ],
    "ong-nghiem": [
        "...KKKKKK...",
        "....KBBK....",
        "....KWWK....",
        "....KWWK....",
        "....KEEK....",
        "....KEWK....",
        "....KEEK....",
        "....KEEK....",
        "....KEEK....",
        "....KEEK....",
        ".....KK.....",
        "............",
    ],
    "noi-phu-thuy": [
        "...E..E.....",
        "....E..E....",
        ".KKKKKKKKKK.",
        ".KDDDDDDDDK.",
        "..KDDDDDDK..",
        ".KDDWWWWDDK.",
        ".KDDDDDDDDK.",
        ".KDDDDDDDDK.",
        "..KDDDDDDK..",
        "..KK....KK..",
        ".KK......KK.",
        "............",
    ],
    "den-con": [
        ".....YY.....",
        "....YOOY....",
        "....YOOY....",
        ".....KK.....",
        "....KGGK....",
        "..KKGGGGKK..",
        ".KWWCCCCWWK.",
        ".KWCCCCCCWK.",
        ".KWCCCCCCWK.",
        ".KKKKKKKKKK.",
        "............",
        "............",
    ],
    "kinh-hien-vi": [
        ".....KKK....",
        "....KGGK....",
        "...KGGGK....",
        "..KCCKKK....",
        "...KK..KK...",
        "........KK..",
        "..KKKK..KK..",
        "........KK..",
        "..KKKKKKKK..",
        ".KGGGGGGGGK.",
        ".KKKKKKKKKK.",
        "............",
    ],
    "nam-cham": [
        "..KKK..KKK..",
        ".KGGK..KGGK.",
        ".KGGK..KGGK.",
        ".KRRK..KRRK.",
        ".KRRK..KRRK.",
        ".KRRK..KRRK.",
        ".KRRK..KRRK.",
        ".KRRKKKKRRK.",
        "..KRRRRRRK..",
        "...KKKKKK...",
        "............",
        "............",
    ],
    "da-triet-gia": [
        ".....KK.....",
        "....KMMK....",
        "...KMWMMK...",
        "..KMWMMMMK..",
        ".KMMWMMMMMK.",
        ".KMMMMMMMMK.",
        ".KMMMMMMMMK.",
        "..KMMMMMMK..",
        "...KMMMMK...",
        "....KMMK....",
        ".....KK.....",
        "............",
    ],
    "ong-chung-cat": [
        "..KKKKKKKK..",
        ".KWWCCCCWWK.",
        ".KWWKKKKWWK.",
        "........KCK.",
        "..KKKKKKKCK.",
        ".KCCWWWWCCK.",
        ".KCKKKKKKKKK",
        ".KCK........",
        ".KCCWWWWCCK.",
        "..KKKKKKKK..",
        "............",
        "............",
    ],
    "sach-cong-thuc": [
        "..KKKKKKKK..",
        ".KMMMMMMMMK.",
        ".KMMYYYYMMK.",
        ".KMMYWWYMMK.",
        ".KMMYYYYMMK.",
        ".KMMMMMMMMK.",
        ".KMMMMMMMMK.",
        ".KWWWWWWWWK.",
        ".KGGGGGGGGK.",
        "..KKKKKKKK..",
        "............",
        "............",
    ],
    "binh-tam-giac": [
        "....KKKK....",
        "....KBBK....",
        "....KWWK....",
        "....KWWK....",
        "...KWGGWK...",
        "..KWWOOOWK..",
        "..KWOOOOOWK.",
        ".KWOOWOOOWK.",
        ".KWOOOOOOOWK",
        ".KKKKKKKKKK.",
        "............",
        "............",
    ],
}

def render_thi_nghiem(variant: str, idx: int, state: str) -> str:
    pal = dict(PIXEL_PAL_BASE)
    if state == "success":
        pal["C"] = "#FACC15"
    elif state == "error":
        pal["C"] = "#EF4444"
    grid = PIXEL_SPRITES.get(variant, PIXEL_SPRITES["binh-cau"])
    bg = (
        '<circle cx="256" cy="256" r="184" fill="#17153B" stroke="#818CF8" stroke-width="10"/>'
        '<rect x="132" y="132" width="10" height="10" fill="#FDE047" opacity="0.6"/>'
        '<rect x="366" y="156" width="10" height="10" fill="#67E8F9" opacity="0.6"/>'
        '<rect x="150" y="366" width="10" height="10" fill="#C084FC" opacity="0.6"/>'
    )
    sprite = pixel_grid(grid, pal, x0=124.0, y0=124.0, cell=22.0)
    return wrap_skin_svg(state=state, base=bg, body=sprite, state_accent="#A78BFA")


# ===========================================================================
# 8. BÀN VẼ KỸ THUẬT (Technical Blueprint White-on-Blue Stationery)
# ===========================================================================

def render_ban_ve(variant: str, idx: int, state: str) -> str:
    bp_bg = "#13407E" if state != "error" else "#5C1B28"
    stroke_c = "#F8FAFC"
    cyan = "#7DD3FC"
    grid_lines = "".join(
        f'<line x1="{x}" y1="88" x2="{x}" y2="424" stroke="{cyan}" stroke-width="1.5" opacity="0.22"/>'
        for x in range(112, 412, 32)
    ) + "".join(
        f'<line x1="88" y1="{y}" x2="424" y2="{y}" stroke="{cyan}" stroke-width="1.5" opacity="0.22"/>'
        for y in range(112, 412, 32)
    )
    defs = '<clipPath id="bp_c"><circle cx="256" cy="256" r="182"/></clipPath>'
    base = (
        f'<circle cx="256" cy="256" r="184" fill="{bp_bg}" stroke="{cyan}" stroke-width="6"/>'
        f'<g clip-path="url(#bp_c)">{grid_lines}</g>'
    )

    shapes = {
        "but-chi": '<polygon points="154,344 176,282 326,132 372,178 222,328" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linejoin="round"/><line x1="296" y1="162" x2="342" y2="208" stroke="#7DD3FC" stroke-width="7"/><line x1="176" y1="282" x2="222" y2="328" stroke="#7DD3FC" stroke-width="7"/>',
        "thuoc": '<rect x="122" y="212" width="268" height="88" rx="8" fill="none" stroke="#F8FAFC" stroke-width="9"/>' + "".join(f'<line x1="{x}" y1="212" x2="{x}" y2="{246 if i % 2 == 0 else 234}" stroke="#7DD3FC" stroke-width="6"/>' for i, x in enumerate(range(150, 370, 24))),
        "compa": '<circle cx="256" cy="146" r="24" fill="none" stroke="#F8FAFC" stroke-width="9"/><path d="M 244 170 L 178 368 M 268 170 L 334 368 M 196 296 Q 256 322 316 296" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linecap="round"/>',
        "dap-ghim": '<path d="M 132 322 H 378 V 348 H 132 Z M 148 256 L 352 198 L 368 242 L 154 294 Z" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linejoin="round"/>',
        "kep-giay": '<path d="M 206 312 V 188 A 50 50 0 0 1 306 188 V 322 A 34 34 0 0 1 238 322 V 206 A 18 18 0 0 1 274 206 V 302" fill="none" stroke="#F8FAFC" stroke-width="11" stroke-linecap="round"/>',
        "tay": '<polygon points="152,294 268,178 360,236 244,352" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linejoin="round"/><line x1="214" y1="232" x2="306" y2="290" stroke="#7DD3FC" stroke-width="7"/>',
        "giay-note": '<path d="M 156 156 H 356 V 296 L 296 356 H 156 Z M 296 356 V 296 H 356" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linejoin="round"/><line x1="186" y1="208" x2="322" y2="208" stroke="#7DD3FC" stroke-width="6"/><line x1="186" y1="246" x2="294" y2="246" stroke="#7DD3FC" stroke-width="6"/>',
        "keo": '<circle cx="178" cy="322" r="36" fill="none" stroke="#F8FAFC" stroke-width="9"/><circle cx="334" cy="322" r="36" fill="none" stroke="#F8FAFC" stroke-width="9"/><line x1="204" y1="296" x2="318" y2="146" stroke="#F8FAFC" stroke-width="10" stroke-linecap="round"/><line x1="308" y1="296" x2="194" y2="146" stroke="#F8FAFC" stroke-width="10" stroke-linecap="round"/>',
        "da-quang": '<polygon points="164,332 198,298 232,332 184,354" fill="#7DD3FC"/><rect x="204" y="152" width="84" height="176" rx="14" transform="rotate(42 256 240)" fill="none" stroke="#F8FAFC" stroke-width="9"/>',
        "kep-buom": '<polygon points="172,344 340,344 316,226 196,226" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linejoin="round"/><path d="M 224 226 C 184 144 256 118 256 192 C 256 118 328 144 288 226" fill="none" stroke="#7DD3FC" stroke-width="8" stroke-linecap="round"/>',
    }
    dim = f'<line x1="146" y1="384" x2="366" y2="384" stroke="{cyan}" stroke-width="4" stroke-dasharray="10 8"/><path d="M 158 376 L 146 384 L 158 392 M 354 376 L 366 384 L 354 392" fill="none" stroke="{cyan}" stroke-width="4"/>'
    return wrap_skin_svg(state=state, defs=defs, base=base, body=shapes.get(variant, shapes["but-chi"]), pattern=dim, state_accent=cyan)


# ===========================================================================
# 9. BÓNG MA PHỐT PHO (CRT Green Phosphor ASCII-Symbol Sprites — ZERO <text>!)
# ===========================================================================

def _ascii_hash(cx: float, cy: float, s: float, col: str) -> str:
    """Pure vector '#' symbol built from 4 crisp strokes (ZERO <text>!)."""
    return (
        f'<path d="M {cx - s * 0.35:.1f} {cy - s:.1f} V {cy + s:.1f} '
        f'M {cx + s * 0.35:.1f} {cy - s:.1f} V {cy + s:.1f} '
        f'M {cx - s:.1f} {cy - s * 0.35:.1f} H {cx + s:.1f} '
        f'M {cx - s:.1f} {cy + s * 0.35:.1f} H {cx + s:.1f}" '
        f'stroke="{col}" stroke-width="4.5" stroke-linecap="round"/>'
    )


def render_h_ascii(variant: str, idx: int, state: str) -> str:
    phos = "#FF5555" if state == "error" else ("#FFD54A" if state == "thinking" else "#39FF88")
    crt_bg = (
        f'<circle cx="256" cy="256" r="184" fill="#07120A" stroke="{phos}" stroke-width="10"/>'
        + "".join(f'<line x1="88" y1="{y}" x2="424" y2="{y}" stroke="{phos}" stroke-width="1.5" opacity="0.11"/>' for y in range(100, 420, 14))
    )

    # Distinct ASCII-block silhouettes built with crisp vector pixel/stroke glyphs (no <text>!)
    blocks: List[str] = []
    if variant == "con-tro-nhap-nhay":
        blocks.append(f'<circle cx="256" cy="222" r="76" fill="none" stroke="{phos}" stroke-width="10" stroke-dasharray="18 10"/>')
        blocks.append(f'<rect x="226" y="298" width="60" height="68" fill="{phos}" opacity="0.88"/>')
        blocks.append(_ascii_hash(226, 214, 14, phos) + _ascii_hash(286, 214, 14, phos))
    elif variant == "dau-root":
        blocks.append(f'<polygon points="172,188 192,130 228,168 256,120 284,168 320,130 340,188" fill="none" stroke="{phos}" stroke-width="10" stroke-linejoin="round"/>')
        blocks.append(f'<rect x="176" y="206" width="160" height="148" rx="18" fill="none" stroke="{phos}" stroke-width="10" stroke-dasharray="20 8"/>')
        blocks.append(_ascii_hash(222, 264, 14, phos) + _ascii_hash(290, 264, 14, phos))
    elif variant == "ke-grep":
        blocks.append(f'<circle cx="236" cy="236" r="78" fill="none" stroke="{phos}" stroke-width="11" stroke-dasharray="22 10"/>')
        blocks.append(f'<line x1="292" y1="292" x2="356" y2="356" stroke="{phos}" stroke-width="18" stroke-linecap="round"/>')
        blocks.append(_ascii_hash(236, 236, 22, phos))
    elif variant == "tho-pipe":
        blocks.append(f'<path d="M 152 174 H 256 V 338 H 360" fill="none" stroke="{phos}" stroke-width="26" stroke-dasharray="22 10" stroke-linejoin="round"/>')
        blocks.append(f'<rect x="226" y="226" width="60" height="60" fill="#07120A" stroke="{phos}" stroke-width="8"/>')
    elif variant == "bong-cron":
        blocks.append(f'<circle cx="256" cy="244" r="96" fill="none" stroke="{phos}" stroke-width="10" stroke-dasharray="16 10"/>')
        blocks.append(f'<line x1="256" y1="244" x2="256" y2="178" stroke="{phos}" stroke-width="11" stroke-linecap="round"/><line x1="256" y1="244" x2="314" y2="244" stroke="{phos}" stroke-width="11" stroke-linecap="round"/>')
    elif variant == "daemon":
        blocks.append(f'<path d="M 184 184 L 154 128 L 214 162 M 328 184 L 358 128 L 298 162" fill="none" stroke="{phos}" stroke-width="10" stroke-linejoin="round"/>')
        blocks.append(f'<path d="M 176 218 A 80 80 0 0 1 336 218 V 348 L 304 322 L 272 348 L 240 322 L 208 348 L 176 322 Z" fill="none" stroke="{phos}" stroke-width="10" stroke-linejoin="round"/>')
        blocks.append(_ascii_hash(226, 236, 13, phos) + _ascii_hash(286, 236, 13, phos))
    elif variant == "ke-diff":
        blocks.append(f'<rect x="148" y="166" width="96" height="180" rx="12" fill="none" stroke="#EF4444" stroke-width="9" stroke-dasharray="18 8"/>')
        blocks.append(f'<rect x="268" y="166" width="96" height="180" rx="12" fill="none" stroke="{phos}" stroke-width="9"/>')
        blocks.append(f'<line x1="172" y1="256" x2="220" y2="256" stroke="#EF4444" stroke-width="11"/><path d="M 292 256 H 340 M 316 232 V 280" stroke="{phos}" stroke-width="11"/>')
    elif variant == "tho-go-roi":
        blocks.append(f'<path d="M 178 334 L 294 218 A 48 48 0 1 1 328 252 L 212 368 Z" fill="none" stroke="{phos}" stroke-width="10" stroke-linejoin="round"/>')
        blocks.append(_ascii_hash(256, 256, 16, phos))
    elif variant == "nguoi-gac-firewall":
        blocks.append(f'<path d="M 256 128 L 352 168 V 264 C 352 326 308 366 256 384 C 204 366 160 326 160 264 V 168 Z" fill="none" stroke="{phos}" stroke-width="10" stroke-linejoin="round" stroke-dasharray="22 8"/>')
        blocks.append(_ascii_hash(256, 256, 24, phos))
    else:  # ke-ping
        blocks.append(f'<circle cx="256" cy="256" r="108" fill="none" stroke="{phos}" stroke-width="8" stroke-dasharray="16 12"/>')
        blocks.append(f'<circle cx="256" cy="256" r="64" fill="none" stroke="{phos}" stroke-width="8"/>')
        blocks.append(f'<line x1="256" y1="256" x2="334" y2="178" stroke="{phos}" stroke-width="10" stroke-linecap="round"/><circle cx="256" cy="256" r="16" fill="{phos}"/>')

    return wrap_skin_svg(state=state, base=crt_bg, body="\n    ".join(blocks), state_accent=phos)


# ===========================================================================
# Registry & Runner for all 9 Free Skins (144 manifest rows)
# ===========================================================================

FREE_SKIN_DEFS: List[Dict] = [
    {
        "set": "gom-lam", "title_vi": "Gốm Lam", "ip_flag": "goc",
        "style": "3D gốm men lam Bát Tràng / men ngọc (2.5D vector)",
        "members": ["am-tra", "chum", "lo-la", "nghien-muc", "bat-nap", "ho-lo", "lu-huong", "ca-cham", "chuong", "chen-doi"],
        "rep": "am-tra", "fn": render_gom_lam,
        "states": {"idle": "Thở nhẹ scale 1→1.02", "thinking": "Vệt hơi xoắn từ vòi", "working": "Hơi phụt nhịp 0.8s", "success": "Mắt cong + tia sáng vàng kim", "error": "Vết rạn chân chim đỏ"},
    },
    {
        "set": "giay-xep", "title_vi": "Giấy Xếp", "ip_flag": "goc",
        "style": "2.5D origami giấy gấp thành ký hiệu code",
        "members": ["hac-ngoac", "cao-lambda", "chim-mui-ten", "oc", "ech-cham-phay", "ca-voi-tilde", "tho-thang", "buom-gach", "rua-ngoac", "ca-chep-vo-cuc"],
        "rep": "hac-ngoac", "fn": render_giay_xep,
        "states": {"idle": "Nếp gấp thở nhẹ", "thinking": "Mẩu giấy gấp trên đầu", "working": "Cánh gập mở theo nhịp", "success": "Mở bung tạo sao giấy", "error": "Cánh nhàu nghiêng đỏ"},
    },
    {
        "set": "den-long", "title_vi": "Đèn Lồng", "ip_flag": "goc",
        "style": "2.5D lụa phát sáng Hội An có khung tre & tua",
        "members": ["den-tron", "den-tru", "den-thoi", "den-sen", "den-sao", "den-trong", "den-cu-toi", "den-luc-giac", "den-ca", "den-trang"],
        "rep": "den-tron", "fn": render_den_long,
        "states": {"idle": "Lửa ấm dịu", "thinking": "Lửa chập chờn mắt liếc", "working": "Sáng rực tua đung đưa", "success": "Hào quang vàng + tia sáng", "error": "Lửa chuyển xanh cảnh báo"},
    },
    {
        "set": "mach-sang", "title_vi": "Mạch Sáng", "ip_flag": "goc",
        "style": "2D vector nét neon mạch in liên tục + chấm hàn",
        "members": ["meo-mach", "chuon-chuon", "ca-ngua", "tac-ke", "cu", "sua", "cao", "oc", "chim-ruoi", "tinh-linh-sen"],
        "rep": "meo-mach", "fn": render_mach_sang,
        "states": {"idle": "Sáng neon đều", "thinking": "Xung sáng chạy dọc nét", "working": "Tia lửa tại chấm hàn", "success": "Chuyển xanh lime + hào quang", "error": "Nét đứt đỏ nhấp nháy"},
    },
    {
        "set": "the-thao", "title_vi": "Đồ Nghề", "ip_flag": "goc",
        "style": "2D sticker vector viền trắng die-cut",
        "members": ["dong-ho", "bia-cung", "vot", "giay-chay", "qua-ta", "cau-long", "kinh-boi", "van-truot", "bong-chuyen", "coi"],
        "rep": "dong-ho", "fn": render_the_thao,
        "states": {"idle": "Đứng nghỉ", "thinking": "Chấm quỹ đạo suy nghĩ", "working": "Chạy nhanh + vạch tốc độ", "success": "Ăn mừng + sao vàng", "error": "Xuất phát sai + tia đỏ"},
    },
    {
        "set": "thoi-tiet", "title_vi": "Trạm Khí Tượng", "ip_flag": "goc",
        "style": "Liquid chrome kim loại ánh cầu vồng Y2K",
        "members": ["mat-troi", "may", "set", "giot-mua", "bong-tuyet", "loc-xoay", "cau-vong", "trang", "gio", "nhiet-ke"],
        "rep": "mat-troi", "fn": render_thoi_tiet,
        "states": {"idle": "Phản chiếu tĩnh", "thinking": "Ánh kim chảy lăn tăn", "working": "Gợn sóng ánh cầu vồng", "success": "Lóe sáng vàng kim", "error": "Chrome ngả đỏ méo"},
    },
    {
        "set": "thi-nghiem", "title_vi": "Phòng Giả Kim", "ip_flag": "goc",
        "style": "Pixel art 16-bit sắc nét bằng lưới vector",
        "members": ["binh-cau", "ong-nghiem", "noi-phu-thuy", "den-con", "kinh-hien-vi", "nam-cham", "da-triet-gia", "ong-chung-cat", "sach-cong-thuc", "binh-tam-giac"],
        "rep": "binh-cau", "fn": render_thi_nghiem,
        "states": {"idle": "Dung dịch lặng", "thinking": "Bọt khí nhỏ", "working": "Sôi sùng sục + hơi", "success": "Lóe sáng sao vàng", "error": "Dung dịch đỏ nứt"},
    },
    {
        "set": "ban-ve", "title_vi": "Bàn Vẽ Kỹ Thuật", "ip_flag": "goc",
        "style": "Bản vẽ blueprint nét trắng trên nền xanh kỹ thuật",
        "members": ["but-chi", "thuoc", "compa", "dap-ghim", "kep-giay", "tay", "giay-note", "keo", "da-quang", "kep-buom"],
        "rep": "but-chi", "fn": render_ban_ve,
        "states": {"idle": "Nét bản vẽ tĩnh", "thinking": "Đường kích thước hiện", "working": "Trim-path đang vẽ", "success": "Dấu duyệt tròn xanh", "error": "Nền cảnh báo đỏ gạch sửa"},
    },
    {
        "set": "h-ascii", "title_vi": "Bóng Ma Phốt Pho", "ip_flag": "goc",
        "style": "ASCII-symbol phát sáng phốt pho xanh trên CRT đen",
        "members": ["con-tro-nhap-nhay", "dau-root", "ke-grep", "tho-pipe", "bong-cron", "daemon", "ke-diff", "tho-go-roi", "nguoi-gac-firewall", "ke-ping"],
        "rep": "con-tro-nhap-nhay", "fn": render_h_ascii,
        "states": {"idle": "Con trỏ nhấp nháy", "thinking": "Ký hiệu xáo trộn vàng", "working": "Dòng phốt pho chạy", "success": "Khung xanh + dấu duyệt", "error": "CRT chuyển đỏ nhiễu"},
    },
]


def produce_all_free_skins(export_webp: bool = True) -> List[Dict]:
    results = []
    for s in FREE_SKIN_DEFS:
        res = produce_skin_set(
            set_slug=s["set"],
            title_vi=s["title_vi"],
            tier="free",
            ip_flag=s["ip_flag"],
            style_desc=s["style"],
            members=s["members"],
            rep_member=s["rep"],
            render_fn=s["fn"],
            state_notes=s["states"],
            export_webp=export_webp,
        )
        results.append(res)
        print(f"  [FREE] {s['set']:12s}: svgs={res['svg_count']} qa={res['qa_passed']}/{res['svg_count']} webps={res['webp_count']} ({res['webp_bytes']/1024:.0f}KB)", flush=True)
    return results
