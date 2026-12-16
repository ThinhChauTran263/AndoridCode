#!/usr/bin/env python3
"""
All 23 GĐ4 Public Seasonal / Event Skins — Pure-vector SVG generators:
1.  len-soi       (Amigurumi pastel wool knit code critters)
2.  quan-su       (Vinyl chibi friendly tactical squad + vehicles — G-ARMY)
3.  dua-xe        (Hard enamel racing helmet pins with gold outlines)
4.  cuu-ho        (2D comic halftone rescue gear characters)
5.  bep           (Warm hand-painted gouache kitchen brigade)
6.  dan-nhac      (Art Deco gold-on-black geometric instruments)
7.  phim          (1930s sepia rubber-hose cartoon film crew)
8.  cong-truong   (Safety-yellow low-poly isometric construction gear)
9.  tau-ngam      (Steampunk brass & copper deep-sea diving gear)
10. hang-khong    (Mid-century travel poster flat aviation squad)
11. tarot         (Art Nouveau gold-foil arched Arcana cards)
12. than-thoai    (Dong Ho Vietnamese woodblock folklore heroes)
13. rap-xiec      (Multi-layer cut-paper shadow-box circus diorama)
14. vuon          (Miniature glass terrarium botanical vessels)
15. kien-truc     (Tilt-shift white-card & balsa architectural models)
16. mecha         (Anime cel-shaded rounded bubble-helmet friendly mechas)
17. h-glitch      (Translucent RGB-split holographic glitch shapes)
18. h-heist       (1960s minimalist flat heist-poster tiles)
19. h-bbs         (1980s glossy airbrush retro hacker gadgets)
20. a-poster      (1940s litho poster stylized specialists with tools — G-ARMY)
21. a-dogtag      (Macro stamped steel dog tags with embossed icons — G-ARMY)
22. a-convoy      (Die-cast chunky rounded mini utility vehicles — G-ARMY)
23. a-kit         (Flat long-shadow field-kit circle icons — G-ARMY)
"""

from __future__ import annotations
import math
from typing import Dict, List

from .common import (
    OUTLINE,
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


# ---------------------------------------------------------------------------
# 1. LEN SỢI (Amigurumi Knit Critters)
# ---------------------------------------------------------------------------
YARN_COLS = ["#8FB996", "#E6B655", "#D98A9C", "#B49CE6", "#7CC0E8", "#E69B73", "#F0E6D2", "#8FB996", "#D98A9C", "#7B6B8D"]

def render_len_soi(variant: str, idx: int, state: str) -> str:
    c = YARN_COLS[idx % len(YARN_COLS)]
    c2 = shade(c, 0.78)
    knit = f'<g stroke="{c2}" stroke-width="4" stroke-dasharray="6 8" opacity="0.7">'
    if variant == "sau-commit":
        body = "".join(f'<circle cx="{156 + i * 50}" cy="{276 - (i % 2) * 14}" r="42" fill="{c}" stroke="{OUTLINE}" stroke-width="6.5"/>' for i in range(5))
    elif variant == "muc-nhanh":
        body = f'<circle cx="256" cy="212" r="76" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>' + "".join(f'<path d="M {196 + i * 30} 274 Q {178 + i * 38} 346 {196 + i * 32} 372" fill="none" stroke="{c}" stroke-width="20" stroke-linecap="round"/><path d="M {196 + i * 30} 274 Q {178 + i * 38} 346 {196 + i * 32} 372" fill="none" stroke="{OUTLINE}" stroke-width="5" stroke-linecap="round"/>' for i in range(5))
    elif variant == "nhim-gai":
        body = f'<polygon points="{star_pts(256, 256, 134, 96, 12)}" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="256" cy="268" r="82" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "ngai-ngu":
        body = f'<g data-rig="wing-l" data-px="210" data-py="256"><ellipse cx="164" cy="256" rx="64" ry="82" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/></g><g data-rig="wing-r" data-px="302" data-py="256"><ellipse cx="348" cy="256" rx="64" ry="82" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/></g><ellipse cx="256" cy="260" rx="54" ry="88" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "bo-bug":
        body = f'<ellipse cx="256" cy="272" rx="96" ry="84" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><line x1="256" y1="190" x2="256" y2="354" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="186" r="42" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "nam-sprite":
        body = f'<rect x="206" y="254" width="100" height="114" rx="34" fill="#F5EFE6" stroke="{OUTLINE}" stroke-width="7"/><path d="M 134 264 C 134 156 378 156 378 264 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="204" cy="206" r="16" fill="#FFF7EC"/><circle cx="304" cy="214" r="14" fill="#FFF7EC"/>'
    elif variant == "cuu-bong":
        puffs = "".join(f'<circle cx="{256 + 74 * math.cos(math.radians(a)):.1f}" cy="{256 + 74 * math.sin(math.radians(a)):.1f}" r="42" fill="{c}" stroke="{OUTLINE}" stroke-width="6"/>' for a in range(0, 360, 45))
        body = puffs + f'<circle cx="256" cy="256" r="68" fill="#FFF7EC" stroke="{OUTLINE}" stroke-width="6.5"/>'
    elif variant == "giun-khan":
        body = f'<path d="M 176 352 C 166 256 232 162 288 182 C 334 198 326 286 284 352 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><rect x="192" y="256" width="128" height="28" rx="12" fill="#D7263D" stroke="{OUTLINE}" stroke-width="5.5"/>'
    elif variant == "oc-len":
        body = f'<ellipse cx="268" cy="346" rx="112" ry="34" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="236" cy="248" r="88" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="236" cy="248" r="46" fill="none" stroke="#FFF7EC" stroke-width="10" stroke-dasharray="14 8"/>'
    else:  # doi-dem
        body = f'<g data-rig="wing-l" data-px="196" data-py="256"><polygon points="104,226 196,204 196,304 134,292" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/></g><g data-rig="wing-r" data-px="316" data-py="256"><polygon points="408,226 316,204 316,304 378,292" fill="{c2}" stroke="{OUTLINE}" stroke-width="6.5"/></g><circle cx="256" cy="256" r="78" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'

    stitch = f'{knit}<path d="M 196 296 Q 256 316 316 296 M 204 322 Q 256 340 308 322" fill="none"/></g>'
    cheeks = '<circle cx="212" cy="272" r="11" fill="#FB7185" opacity="0.55"/><circle cx="300" cy="272" r="11" fill="#FB7185" opacity="0.55"/>'
    eyes = cute_eyes(256, 250, spread=26, r=8.5, col=OUTLINE, state=state)
    return wrap_skin_svg(state=state, body=body, pattern=stitch, accessory=cheeks + eyes, state_accent=c)


# ---------------------------------------------------------------------------
# 2. BIỆT ĐỘI (Vinyl Chibi Friendly Tactical Squad — G-ARMY, NO WEAPONS!)
# ---------------------------------------------------------------------------
def render_quan_su(variant: str, idx: int, state: str) -> str:
    olive = ["#6B7A4B", "#D8C6A0", "#5E6266", "#6B7A4B", "#E2E8F0", "#5E6266", "#D8C6A0", "#6B7A4B", "#5E6266", "#D8C6A0"][idx % 10]
    orange = "#E8742A"
    if variant in ("tang-mini", "drone", "xe-jeep"):
        if variant == "tang-mini":
            body = f'<rect x="132" y="294" width="248" height="66" rx="32" fill="#2B313C" stroke="{OUTLINE}" stroke-width="7"/><rect x="156" y="226" width="200" height="82" rx="28" fill="{olive}" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="168" width="120" height="68" rx="24" fill="{shade(olive, 0.85)}" stroke="{OUTLINE}" stroke-width="7"/>'
        elif variant == "drone":
            body = f'<line x1="138" y1="196" x2="374" y2="196" stroke="{OUTLINE}" stroke-width="14" stroke-linecap="round"/><ellipse cx="144" cy="182" rx="44" ry="12" fill="{orange}" stroke="{OUTLINE}" stroke-width="5"/><ellipse cx="368" cy="182" rx="44" ry="12" fill="{orange}" stroke="{OUTLINE}" stroke-width="5"/><rect x="176" y="206" width="160" height="106" rx="42" fill="{olive}" stroke="{OUTLINE}" stroke-width="7"/>'
        else:  # xe-jeep
            body = f'<rect x="148" y="196" width="216" height="136" rx="28" fill="{olive}" stroke="{OUTLINE}" stroke-width="7"/><rect x="172" y="156" width="168" height="62" rx="18" fill="{shade(olive, 1.12)}" stroke="{OUTLINE}" stroke-width="6.5"/><circle cx="192" cy="348" r="30" fill="#2B313C" stroke="{OUTLINE}" stroke-width="7"/><circle cx="320" cy="348" r="30" fill="#2B313C" stroke="{OUTLINE}" stroke-width="7"/>'
        goggles = '<circle cx="218" cy="256" r="26" fill="#38BDF8" stroke="#1A1D24" stroke-width="6.5"/><circle cx="294" cy="256" r="26" fill="#38BDF8" stroke="#1A1D24" stroke-width="6.5"/>'
    else:
        # 7 distinct friendly chibi specialists with unique non-weapon gear!
        gear = {
            "chi-huy":        f'<path d="M 156 176 H 356 L 336 144 H 176 Z" fill="{shade(olive, 0.72)}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="{star_pts(256, 158, 15, 6, 4)}" fill="{GOLD}"/>',
            "cong-binh":      f'<path d="M 332 368 L 382 308" stroke="#CBD5E1" stroke-width="14" stroke-linecap="round"/><circle cx="386" cy="302" r="16" fill="none" stroke="#CBD5E1" stroke-width="7"/>',
            "trinh-sat":      f'<rect x="196" y="128" width="120" height="24" rx="10" fill="{orange}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="222" cy="140" r="14" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="4.5"/><circle cx="290" cy="140" r="14" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="4.5"/>',
            "linh-thong-tin": f'<line x1="344" y1="354" x2="366" y2="114" stroke="#CBD5E1" stroke-width="9" stroke-linecap="round"/><circle cx="366" cy="112" r="12" fill="{orange}" stroke="{OUTLINE}" stroke-width="4.5"/>',
            "quan-y":         f'<rect x="246" y="138" width="20" height="48" rx="4" fill="#22C55E"/><rect x="232" y="152" width="48" height="20" rx="4" fill="#22C55E"/>',
            "canh-ve":        f'<path d="M 326 274 L 382 292 V 342 C 382 368 358 384 354 388 C 350 384 326 368 326 342 Z" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/>',
            "hau-can":        f'<rect x="132" y="294" width="54" height="72" rx="12" fill="{orange}" stroke="{OUTLINE}" stroke-width="6"/><line x1="132" y1="322" x2="186" y2="322" stroke="{OUTLINE}" stroke-width="5"/>',
        }
        body = (
            f'<path d="M 156 246 C 156 138 198 112 256 112 C 314 112 356 138 356 246 Z" fill="{olive}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="176" y="236" width="160" height="68" rx="22" fill="#22262E" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="184" y="302" width="144" height="84" rx="24" fill="{olive}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 212 302 V 386 M 300 302 V 386 M 184 344 H 328" stroke="{orange}" stroke-width="11"/>'
            + gear.get(variant, "")
        )
        goggles = (
            f'<circle cx="218" cy="242" r="32" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="294" cy="242" r="32" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="210" cy="234" r="9" fill="#FFFFFF" opacity="0.7"/><circle cx="286" cy="234" r="9" fill="#FFFFFF" opacity="0.7"/>'
        )
    chev = f'<path d="M 232 356 L 256 340 L 280 356" fill="none" stroke="{GOLD}" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/>'
    return wrap_skin_svg(state=state, body=body, accessory=goggles + chev, state_accent=orange)


# ---------------------------------------------------------------------------
# 3. ĐỘI ĐUA (Hard Enamel Racing Helmet Pins with Gold Outlines)
# ---------------------------------------------------------------------------
RACE_COLS = [
    ("#D7263D", "#FFFFFF", "#38BDF8"), ("#FF8000", "#1B1B1B", "#FACC15"), ("#00A19B", "#C0C6CC", "#38BDF8"),
    ("#2563EB", "#FFD100", "#F97316"), ("#1B1B1B", "#FFD100", "#A855F7"), ("#16A34A", "#FFFFFF", "#FACC15"),
    ("#7C3AED", "#38BDF8", "#F472B6"), ("#DC2626", "#FACC15", "#38BDF8"), ("#0EA5E9", "#1B1B1B", "#FFD100"),
    ("#EA580C", "#FFFFFF", "#38BDF8"),
]

def render_dua_xe(variant: str, idx: int, state: str) -> str:
    c1, c2, vis = RACE_COLS[idx % len(RACE_COLS)]
    lights = "".join(f'<circle cx="{184 + k * 36}" cy="108" r="9" fill="{"#EF4444" if state == "working" else ("#22C55E" if state == "success" else "#475569")}" stroke="{OUTLINE}" stroke-width="3.5"/>' for k in range(5))
    defs = ""
    livery = ""
    if variant == "tay-dua":
        helmet_d = "M 134 274 C 134 152 204 126 276 126 C 344 126 382 174 382 252 C 382 326 336 376 254 376 C 176 376 134 338 134 274 Z"
        defs = f'<clipPath id="hm_{idx}"><path d="{helmet_d}"/></clipPath>'
        body = f'<path d="{helmet_d}" fill="{c1}" stroke="{GOLD}" stroke-width="14" stroke-linejoin="round"/><path d="{helmet_d}" fill="none" stroke="{OUTLINE}" stroke-width="5"/>'
        livery = f'<g clip-path="url(#hm_{idx})"><polygon points="120,164 268,236 120,308 120,264 218,236 120,208" fill="{c2}"/></g>'
        acc = f'<path d="M 232 212 H 374 Q 382 254 358 286 H 248 Q 224 252 232 212 Z" fill="{vis}" stroke="{GOLD}" stroke-width="9" stroke-linejoin="round"/>'
    elif variant == "ky-su-duong-dua":  # Telemetry tablet enamel pin
        body = f'<rect x="136" y="156" width="240" height="200" rx="26" fill="{c1}" stroke="{GOLD}" stroke-width="13"/>'
        acc = f'<rect x="162" y="182" width="188" height="136" rx="12" fill="#0F172A" stroke="{GOLD}" stroke-width="5"/><path d="M 180 286 L 218 228 L 256 262 L 298 206 L 332 236" fill="none" stroke="#22D3EE" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>'
    elif variant == "thay-lop":  # Pit slick tire enamel pin
        body = f'<circle cx="256" cy="264" r="118" fill="#1E293B" stroke="{GOLD}" stroke-width="12"/><circle cx="256" cy="264" r="88" fill="none" stroke="{c1}" stroke-width="14"/>'
        acc = f'<circle cx="256" cy="264" r="46" fill="#CBD5E1" stroke="{GOLD}" stroke-width="7"/><circle cx="256" cy="264" r="18" fill="{c1}"/>'
    elif variant == "bang-pit":  # Pit board enamel pin
        body = f'<rect x="132" y="164" width="248" height="176" rx="18" fill="#1E293B" stroke="{GOLD}" stroke-width="12"/><line x1="256" y1="340" x2="256" y2="392" stroke="{GOLD}" stroke-width="14" stroke-linecap="round"/>'
        acc = f'<rect x="156" y="190" width="200" height="36" rx="8" fill="{vis}"/><rect x="156" y="242" width="136" height="28" rx="6" fill="{c1}"/><rect x="156" y="284" width="172" height="28" rx="6" fill="#FFFFFF"/>'
    elif variant == "vo-lang":  # F1 butterfly steering wheel pin
        body = f'<path d="M 142 204 H 370 L 352 332 H 160 Z" fill="#1E293B" stroke="{GOLD}" stroke-width="12" stroke-linejoin="round"/><rect x="210" y="218" width="92" height="44" rx="8" fill="#38BDF8" stroke="{GOLD}" stroke-width="4"/>'
        acc = f'<circle cx="176" cy="244" r="14" fill="#EF4444"/><circle cx="336" cy="244" r="14" fill="#22C55E"/><circle cx="222" cy="294" r="12" fill="#FACC15"/><circle cx="290" cy="294" r="12" fill="#A855F7"/>'
    elif variant == "tiep-nhien-lieu":  # Fuel nozzle enamel pin
        body = f'<rect x="154" y="176" width="136" height="186" rx="22" fill="{c1}" stroke="{GOLD}" stroke-width="12"/><path d="M 290 226 H 352 V 312 Q 352 346 322 346" fill="none" stroke="{GOLD}" stroke-width="16" stroke-linecap="round"/>'
        acc = f'<rect x="180" y="206" width="84" height="58" rx="10" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="5"/><polygon points="222,284 242,328 202,328" fill="{vis}"/>'
    elif variant == "den-xuat-phat":  # 5-light start gantry pin
        body = f'<rect x="122" y="192" width="268" height="124" rx="22" fill="#141413" stroke="{GOLD}" stroke-width="12"/>'
        acc = "".join(f'<circle cx="{162 + k * 47}" cy="254" r="17" fill="#EF4444" stroke="{GOLD}" stroke-width="4"/>' for k in range(5))
    elif variant == "co-le":  # Pit torque wrench pin
        body = f'<line x1="158" y1="354" x2="334" y2="178" stroke="{c1}" stroke-width="34" stroke-linecap="round"/><line x1="158" y1="354" x2="334" y2="178" stroke="{GOLD}" stroke-width="10" stroke-linecap="round"/>'
        acc = f'<path d="M 304 148 A 42 42 0 1 1 362 206 L 336 180 Z" fill="#E2E8F0" stroke="{GOLD}" stroke-width="9"/><circle cx="158" cy="354" r="24" fill="{vis}" stroke="{GOLD}" stroke-width="7"/>'
    elif variant == "bam-gio":  # Motorsport split stopwatch pin
        body = f'<rect x="228" y="132" width="56" height="32" rx="8" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="256" cy="272" r="106" fill="#1E293B" stroke="{GOLD}" stroke-width="13"/><circle cx="256" cy="272" r="76" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="5"/>'
        acc = f'<line x1="256" y1="272" x2="256" y2="210" stroke="#DC2626" stroke-width="11" stroke-linecap="round"/><line x1="256" y1="272" x2="306" y2="272" stroke="#1E293B" stroke-width="9" stroke-linecap="round"/><circle cx="256" cy="272" r="11" fill="#1E293B"/>'
    else:  # tai-nghe-radio: Pit crew carbon headset pin
        body = f'<path d="M 152 276 A 104 104 0 0 1 360 276" fill="none" stroke="{GOLD}" stroke-width="24" stroke-linecap="round"/><rect x="130" y="256" width="52" height="94" rx="22" fill="{c1}" stroke="{GOLD}" stroke-width="9"/><rect x="330" y="256" width="52" height="94" rx="22" fill="{c1}" stroke="{GOLD}" stroke-width="9"/>'
        acc = f'<path d="M 164 334 Q 214 368 272 356" fill="none" stroke="#1E293B" stroke-width="11" stroke-linecap="round"/><circle cx="276" cy="354" r="14" fill="{vis}" stroke="{GOLD}" stroke-width="5"/>'
    return wrap_skin_svg(state=state, defs=defs, body=body, pattern=livery, accessory=acc + lights, state_accent=c1)


# ---------------------------------------------------------------------------
# 4. ĐỘI CỨU HỘ (2D Comic Halftone Rescue Gear — 10 Unique Silhouettes!)
# ---------------------------------------------------------------------------
def render_cuu_ho(variant: str, idx: int, state: str) -> str:
    c = ["#DC2626", "#EAB308", "#DC2626", "#F97316", "#2563EB", "#DC2626", "#F97316", "#16A34A", "#DC2626", "#2563EB"][idx % 10]
    burst = f'<polygon points="{star_pts(256, 256, 178, 138, 12)}" fill="#FDE047" stroke="{OUTLINE}" stroke-width="7"/>'
    shapes = {
        "xe-thang":       f'<rect x="132" y="216" width="248" height="118" rx="22" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><line x1="154" y1="186" x2="366" y2="146" stroke="#E2E8F0" stroke-width="18" stroke-linecap="round"/><circle cx="184" cy="348" r="26" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="328" cy="348" r="26" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "voi-rong":       f'<circle cx="236" cy="264" r="92" fill="none" stroke="{c}" stroke-width="34"/><circle cx="236" cy="264" r="108" fill="none" stroke="{OUTLINE}" stroke-width="7"/><polygon points="296,214 384,186 384,244 296,232" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>',
        "tru-nuoc":       f'<rect x="196" y="196" width="120" height="154" rx="24" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><path d="M 188 206 C 194 144 318 144 324 206 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><rect x="150" y="232" width="46" height="36" rx="10" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7"/><rect x="316" y="232" width="46" height="36" rx="10" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7"/>',
        "mu-doi-truong":  f'<path d="M 148 308 C 148 164 364 164 364 308 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><rect x="128" y="298" width="256" height="36" rx="16" fill="#FDE047" stroke="{OUTLINE}" stroke-width="8"/><polygon points="232,196 280,196 272,256 240,256" fill="#FACC15" stroke="{OUTLINE}" stroke-width="6"/>',
        "coi-hu":         f'<path d="M 176 312 V 214 A 80 80 0 0 1 336 214 V 312 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><rect x="148" y="304" width="216" height="44" rx="16" fill="#1E293B" stroke="{OUTLINE}" stroke-width="8"/><path d="M 134 176 L 166 196 M 256 108 V 136 M 378 176 L 346 196" stroke="#EF4444" stroke-width="11" stroke-linecap="round"/>',
        "binh-chua-chay": f'<rect x="196" y="186" width="120" height="176" rx="46" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><rect x="232" y="148" width="48" height="42" rx="10" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><path d="M 280 166 Q 348 166 344 264" fill="none" stroke="#1E293B" stroke-width="16" stroke-linecap="round"/>',
        "phao":           f'<circle cx="256" cy="256" r="118" fill="none" stroke="{c}" stroke-width="48"/><circle cx="256" cy="256" r="142" fill="none" stroke="{OUTLINE}" stroke-width="8"/><circle cx="256" cy="256" r="94" fill="none" stroke="{OUTLINE}" stroke-width="8"/>',
        "cang":           f'<line x1="126" y1="226" x2="386" y2="226" stroke="#CBD5E1" stroke-width="16" stroke-linecap="round"/><line x1="126" y1="296" x2="386" y2="296" stroke="#CBD5E1" stroke-width="16" stroke-linecap="round"/><rect x="164" y="214" width="184" height="94" rx="14" fill="{c}" stroke="{OUTLINE}" stroke-width="8"/><rect x="242" y="232" width="28" height="58" fill="#FFFFFF"/><rect x="227" y="247" width="58" height="28" fill="#FFFFFF"/>',
        "riu-cuu-ho":     f'<line x1="168" y1="364" x2="324" y2="172" stroke="#D97706" stroke-width="24" stroke-linecap="round"/><path d="M 276 146 L 368 184 Q 346 246 286 226 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="8" stroke-linejoin="round"/>',
        "bo-dam":         f'<line x1="212" y1="112" x2="212" y2="188" stroke="#1E293B" stroke-width="16" stroke-linecap="round"/><rect x="176" y="182" width="160" height="188" rx="28" fill="{c}" stroke="{OUTLINE}" stroke-width="9"/><rect x="200" y="206" width="112" height="58" rx="10" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="6"/>',
    }
    eyes = cute_eyes(256, 262, spread=26, r=10, col=OUTLINE, state=state)
    return wrap_skin_svg(state=state, base=burst, body=shapes[variant], accessory=eyes, state_accent=c)


# ---------------------------------------------------------------------------
# 5. LỮ ĐOÀN BẾP (Warm Gouache Kitchen Utensil Characters — 10 Unique!)
# ---------------------------------------------------------------------------
def render_bep(variant: str, idx: int, state: str) -> str:
    c = ["#D9483B", "#6B8E4E", "#D97736", "#E5B53A", "#C25B3F", "#6B8E4E", "#B45309", "#D9A441", "#D9483B", "#E5B53A"][idx % 10]
    base = '<ellipse cx="256" cy="392" rx="108" ry="18" fill="#92400E" opacity="0.20"/>'
    if variant == "mu-bep-truong":
        body = f'<circle cx="192" cy="196" r="56" fill="#FFFDF7" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="170" r="64" fill="#FFFDF7" stroke="{OUTLINE}" stroke-width="7"/><circle cx="320" cy="196" r="56" fill="#FFFDF7" stroke="{OUTLINE}" stroke-width="7"/><rect x="174" y="234" width="164" height="114" rx="18" fill="#FFFDF7" stroke="{OUTLINE}" stroke-width="7"/><rect x="174" y="314" width="164" height="24" fill="{c}"/>'
    elif variant == "chao-wok":
        body = f'<line x1="334" y1="246" x2="404" y2="202" stroke="#D99B52" stroke-width="26" stroke-linecap="round"/><ellipse cx="240" cy="242" rx="102" ry="26" fill="#FDE68A" stroke="{OUTLINE}" stroke-width="6"/><circle cx="204" cy="232" r="22" fill="#F97316"/><circle cx="246" cy="224" r="20" fill="#22C55E"/><circle cx="282" cy="234" r="18" fill="#EF4444"/><path d="M 134 246 H 346 C 336 336 296 366 240 366 C 184 366 144 336 134 246 Z" fill="#64748B" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "noi-ham":
        body = f'<path d="M 148 228 H 364 C 360 338 320 374 256 374 C 192 374 152 338 148 228 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><g data-rig="lid" data-px="256" data-py="216"><rect x="136" y="208" width="240" height="26" rx="13" fill="{shade(c, 0.78)}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 218 208 Q 256 156 294 208" fill="none" stroke="{OUTLINE}" stroke-width="11" stroke-linecap="round"/></g>'
    elif variant == "xung-hap":  # Stacked tiered bamboo steamer!
        body = f'<rect x="152" y="286" width="208" height="72" rx="16" fill="#D99B52" stroke="{OUTLINE}" stroke-width="7"/><rect x="152" y="220" width="208" height="72" rx="16" fill="#E6B875" stroke="{OUTLINE}" stroke-width="7"/><g data-rig="lid" data-px="256" data-py="216"><path d="M 152 224 Q 256 158 360 224 Z" fill="#C2833E" stroke="{OUTLINE}" stroke-width="7"/></g>'
    elif variant == "bep-lo":  # Cast-iron gas stove burner with blue flame ring!
        body = f'<rect x="142" y="246" width="228" height="122" rx="24" fill="#334155" stroke="{OUTLINE}" stroke-width="7"/><ellipse cx="256" cy="242" rx="86" ry="22" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/><circle cx="192" cy="316" r="16" fill="{c}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="320" cy="316" r="16" fill="{c}" stroke="{OUTLINE}" stroke-width="5"/>'
    elif variant == "phoi":  # Balloon wire whisk!
        body = f'<rect x="236" y="294" width="40" height="92" rx="16" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/><ellipse cx="256" cy="206" rx="68" ry="86" fill="none" stroke="#94A3B8" stroke-width="11"/><ellipse cx="256" cy="206" rx="34" ry="86" fill="none" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "thot":
        body = f'<rect x="164" y="164" width="184" height="214" rx="28" fill="#D99B52" stroke="{OUTLINE}" stroke-width="7"/><rect x="224" y="122" width="64" height="46" rx="16" fill="#D99B52" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="144" r="10" fill="#FAF9F5" stroke="{OUTLINE}" stroke-width="4"/>'
    elif variant == "muoi-nem":  # Deep soup ladle!
        body = f'<line x1="256" y1="126" x2="256" y2="274" stroke="#94A3B8" stroke-width="24" stroke-linecap="round"/><path d="M 164 268 H 348 A 92 86 0 0 1 164 268 Z" fill="{c}" stroke="{OUTLINE}" stroke-width="7"/>'
    elif variant == "coi-chay":  # Stone mortar & wooden pestle!
        body = f'<line x1="268" y1="246" x2="342" y2="146" stroke="#B45309" stroke-width="28" stroke-linecap="round"/><path d="M 152 246 H 360 L 328 368 H 184 Z" fill="#94A3B8" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    else:  # chuong-goi-mon
        body = f'<path d="M 144 334 A 112 112 0 0 1 368 334 Z" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="7"/><rect x="130" y="328" width="252" height="32" rx="14" fill="#475569" stroke="{OUTLINE}" stroke-width="7"/><g data-rig="lid" data-px="256" data-py="210"><rect x="236" y="196" width="40" height="28" rx="10" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="6"/></g>'
    eyes = cute_eyes(256, 274, spread=26, r=9, col=OUTLINE, state=state)
    return wrap_skin_svg(state=state, base=base, body=body, accessory=eyes, state_accent=c)


# ---------------------------------------------------------------------------
# 6. DÀN NHẠC (Art Deco Gold-on-Black Lacquer Emblems)
# ---------------------------------------------------------------------------
def render_dan_nhac(variant: str, idx: int, state: str) -> str:
    accent = [GOLD, "#E2E8F0", "#F4A261", "#34D399", GOLD][idx % 5]
    frame = (
        f'<circle cx="256" cy="256" r="184" fill="#111114" stroke="{GOLD}" stroke-width="10"/>'
        f'<polygon points="{poly_pts(256, 256, 158, 8, 22.5)}" fill="none" stroke="{GOLD}" stroke-width="4" opacity="0.65"/>'
        + "".join(f'<line x1="256" y1="256" x2="{256 + 150 * math.cos(math.radians(a)):.1f}" y2="{256 + 150 * math.sin(math.radians(a)):.1f}" stroke="{GOLD}" stroke-width="2" opacity="0.22"/>' for a in range(0, 360, 30))
    )
    inst = {
        "dua-nhac-truong": f'<line x1="156" y1="356" x2="356" y2="156" stroke="{accent}" stroke-width="14" stroke-linecap="round"/><circle cx="156" cy="356" r="22" fill="{GOLD}"/>',
        "violon":          f'<ellipse cx="256" cy="222" rx="46" ry="42" fill="{accent}"/><ellipse cx="256" cy="306" rx="64" ry="52" fill="{accent}"/><line x1="256" y1="126" x2="256" y2="352" stroke="#111114" stroke-width="10"/>',
        "trong":           f'<rect x="164" y="206" width="184" height="106" rx="14" fill="{accent}"/><path d="M 176 206 L 216 312 L 256 206 L 296 312 L 336 206" fill="none" stroke="#111114" stroke-width="8"/>',
        "piano":           f'<rect x="156" y="176" width="200" height="160" rx="14" fill="{accent}"/><rect x="192" y="176" width="24" height="96" fill="#111114"/><rect x="244" y="176" width="24" height="96" fill="#111114"/><rect x="296" y="176" width="24" height="96" fill="#111114"/>',
        "ken-trumpet":     f'<rect x="148" y="242" width="156" height="28" rx="10" fill="{accent}"/><polygon points="296,242 372,188 372,324 296,270" fill="{accent}"/>',
        "saxophone":       f'<path d="M 218 144 V 306 A 48 48 0 0 0 314 306 V 248" fill="none" stroke="{accent}" stroke-width="28" stroke-linecap="round"/><ellipse cx="314" cy="242" rx="34" ry="18" fill="{GOLD_LT}"/>',
        "harp":            f'<path d="M 186 356 V 146 Q 286 146 336 226 L 256 356 Z" fill="none" stroke="{accent}" stroke-width="16" stroke-linejoin="round"/><line x1="226" y1="166" x2="226" y2="352" stroke="{GOLD_LT}" stroke-width="5"/><line x1="266" y1="184" x2="266" y2="326" stroke="{GOLD_LT}" stroke-width="5"/>',
        "dan-bau":         f'<rect x="144" y="294" width="224" height="36" rx="10" fill="{accent}"/><path d="M 176 294 Q 186 176 224 156" fill="none" stroke="{accent}" stroke-width="12" stroke-linecap="round"/><line x1="224" y1="156" x2="344" y2="294" stroke="{GOLD_LT}" stroke-width="5"/>',
        "sao":             f'<rect x="136" y="236" width="240" height="38" rx="18" transform="rotate(-24 256 256)" fill="{accent}"/>',
        "micro":           f'<rect x="212" y="142" width="88" height="144" rx="44" fill="{accent}"/><line x1="212" y1="192" x2="300" y2="192" stroke="#111114" stroke-width="7"/><line x1="212" y1="226" x2="300" y2="226" stroke="#111114" stroke-width="7"/><line x1="256" y1="286" x2="256" y2="366" stroke="{accent}" stroke-width="14"/><line x1="208" y1="366" x2="304" y2="366" stroke="{accent}" stroke-width="14" stroke-linecap="round"/>',
    }
    return wrap_skin_svg(state=state, base=frame, body=inst.get(variant, inst["micro"]), state_accent=GOLD)


# ---------------------------------------------------------------------------
# 7. ĐOÀN PHIM (1930s Sepia Rubber-Hose Cartoon Film Crew)
# ---------------------------------------------------------------------------
def render_phim(variant: str, idx: int, state: str) -> str:
    ink = "#1C1917"
    sepia = "#E7DEC8"
    bg = f'<circle cx="256" cy="256" r="184" fill="{sepia}" stroke="{ink}" stroke-width="9"/>'
    arms = f'<path d="M 164 268 Q 114 256 126 210 M 348 268 Q 398 256 386 210" fill="none" stroke="{ink}" stroke-width="14" stroke-linecap="round"/><circle cx="126" cy="204" r="18" fill="#FFFFFF" stroke="{ink}" stroke-width="6"/><circle cx="386" cy="204" r="18" fill="#FFFFFF" stroke="{ink}" stroke-width="6"/>'
    props = {
        "ghe-dao-dien":  f'<rect x="172" y="164" width="168" height="72" rx="10" fill="{ink}"/><rect x="164" y="256" width="184" height="26" rx="8" fill="{ink}"/><line x1="184" y1="282" x2="328" y2="372" stroke="{ink}" stroke-width="14" stroke-linecap="round"/><line x1="328" y1="282" x2="184" y2="372" stroke="{ink}" stroke-width="14" stroke-linecap="round"/>',
        "bang-clapper":  f'<rect x="164" y="206" width="184" height="142" rx="14" fill="{ink}"/><g data-rig="lid" data-px="164" data-py="206"><rect x="164" y="166" width="184" height="36" rx="8" transform="rotate(-12 164 206)" fill="#F8FAFC" stroke="{ink}" stroke-width="7"/></g>',
        "may-quay":      f'<circle cx="212" cy="176" r="42" fill="{ink}"/><circle cx="300" cy="176" r="42" fill="{ink}"/><circle cx="212" cy="176" r="14" fill="{sepia}"/><circle cx="300" cy="176" r="14" fill="{sepia}"/><rect x="172" y="216" width="168" height="122" rx="18" fill="{ink}"/><polygon points="340,248 386,226 386,326 340,304" fill="{ink}"/>',
        "spotlight":     f'<rect x="184" y="164" width="144" height="124" rx="28" fill="{ink}"/><polygon points="154,186 206,214 206,284 154,312" fill="#FDE047" opacity="0.55"/><line x1="256" y1="288" x2="210" y2="374" stroke="{ink}" stroke-width="14"/><line x1="256" y1="288" x2="302" y2="374" stroke="{ink}" stroke-width="14"/>',
        "micro-boom":    f'<line x1="138" y1="148" x2="374" y2="178" stroke="{ink}" stroke-width="14" stroke-linecap="round"/><rect x="196" y="198" width="120" height="136" rx="54" fill="{ink}"/>',
        "cuon-phim":     f'<circle cx="256" cy="256" r="112" fill="{ink}"/><circle cx="256" cy="186" r="22" fill="{sepia}"/><circle cx="256" cy="326" r="22" fill="{sepia}"/><circle cx="186" cy="256" r="22" fill="{sepia}"/><circle cx="326" cy="256" r="22" fill="{sepia}"/>',
        "loa-cam-tay":   f'<polygon points="154,232 346,162 346,342 154,274" fill="{ink}"/><rect x="196" y="294" width="28" height="62" rx="8" fill="{ink}"/>',
        "may-chieu":     f'<rect x="164" y="216" width="164" height="126" rx="18" fill="{ink}"/><circle cx="204" cy="168" r="36" fill="none" stroke="{ink}" stroke-width="14"/><circle cx="304" cy="176" r="30" fill="none" stroke="{ink}" stroke-width="14"/><polygon points="328,248 398,196 398,354 328,302" fill="#FDE047" opacity="0.45"/>',
        "keo-dung-phim": f'<circle cx="204" cy="332" r="28" fill="none" stroke="{ink}" stroke-width="16"/><circle cx="308" cy="332" r="28" fill="none" stroke="{ink}" stroke-width="16"/><path d="M 218 308 L 320 148 M 294 308 L 192 148" stroke="{ink}" stroke-width="20" stroke-linecap="round"/>',
        "kich-ban":      f'<rect x="174" y="156" width="164" height="202" rx="14" fill="#FFFFFF" stroke="{ink}" stroke-width="9"/><line x1="204" y1="202" x2="308" y2="202" stroke="{ink}" stroke-width="8"/><line x1="204" y1="316" x2="294" y2="316" stroke="{ink}" stroke-width="8"/>',
    }
    pie_eyes = (
        '<g data-rig="eyes" data-px="256" data-py="264">'
        '<ellipse cx="228" cy="264" rx="22" ry="30" fill="#FFFFFF" stroke="#1C1917" stroke-width="5"/>'
        '<ellipse cx="284" cy="264" rx="22" ry="30" fill="#FFFFFF" stroke="#1C1917" stroke-width="5"/>'
        '<circle cx="232" cy="266" r="12" fill="#1C1917"/><circle cx="288" cy="266" r="12" fill="#1C1917"/>'
        '<polygon points="232,266 246,256 246,274" fill="#FFFFFF"/><polygon points="288,266 302,256 302,274" fill="#FFFFFF"/>'
        '</g>'
    )
    return wrap_skin_svg(state=state, base=bg, body=arms + props[variant], accessory=pie_eyes, state_accent="#B45309")


# ---------------------------------------------------------------------------
# 8. CÔNG TRƯỜNG (Safety-Yellow Low-Poly Construction — 10 Unique!)
# ---------------------------------------------------------------------------
def render_cong_truong(variant: str, idx: int, state: str) -> str:
    yel = ["#FACC15", "#F59E0B", "#EAB308", "#FB923C", "#FACC15", "#F59E0B", "#EAB308", "#F97316", "#FACC15", "#EAB308"][idx % 10]
    t, l, r = shade(yel, 1.15), yel, shade(yel, 0.72)
    base = '<ellipse cx="256" cy="392" rx="112" ry="20" fill="#334155" opacity="0.22"/>'
    bodies = {
        "can-cau":    f'<rect x="196" y="138" width="38" height="218" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><rect x="134" y="148" width="244" height="34" rx="8" fill="{t}" stroke="{OUTLINE}" stroke-width="7"/><line x1="342" y1="182" x2="342" y2="278" stroke="{OUTLINE}" stroke-width="8"/><path d="M 326 278 A 18 18 0 1 0 356 292" fill="none" stroke="#1E293B" stroke-width="9" stroke-linecap="round"/>',
        "may-xuc":    f'<rect x="148" y="256" width="124" height="82" rx="16" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 256 266 L 316 172 L 368 242" fill="none" stroke="{r}" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/><path d="M 348 232 L 392 268 L 352 294 Z" fill="#475569" stroke="{OUTLINE}" stroke-width="6"/>',
        "xe-ui":      f'<rect x="144" y="218" width="164" height="106" rx="18" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><rect x="176" y="176" width="84" height="48" rx="10" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="6"/><path d="M 324 226 Q 376 268 336 334 H 316 V 226 Z" fill="#475569" stroke="{OUTLINE}" stroke-width="7"/>',
        "xe-lu":      f'<rect x="144" y="212" width="136" height="92" rx="18" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="326" cy="296" r="56" fill="#64748B" stroke="{OUTLINE}" stroke-width="8"/><circle cx="186" cy="316" r="36" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "xe-tron":    f'<ellipse cx="222" cy="242" rx="84" ry="56" transform="rotate(-18 222 242)" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><rect x="292" y="226" width="76" height="96" rx="14" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="7"/><circle cx="184" cy="336" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><circle cx="328" cy="336" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>',
        "xe-ben":     f'<polygon points="134,204 282,174 282,298 144,298" fill="{yel}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><rect x="286" y="224" width="82" height="86" rx="14" fill="{r}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="188" cy="328" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="328" cy="328" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "non-bao-ho": f'<path d="M 142 308 C 142 166 370 166 370 308 Z" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><rect x="236" y="164" width="40" height="142" fill="{t}" stroke="{OUTLINE}" stroke-width="5"/><rect x="122" y="298" width="268" height="32" rx="16" fill="{r}" stroke="{OUTLINE}" stroke-width="7"/>',
        "coc-tieu":   f'<polygon points="256,118 352,356 160,356" fill="#F97316" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><polygon points="218,214 294,214 312,260 200,260" fill="#FFFFFF"/><rect x="136" y="346" width="240" height="32" rx="10" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "gian-giao":  f'<rect x="156" y="142" width="200" height="196" fill="none" stroke="{yel}" stroke-width="18"/><line x1="156" y1="142" x2="356" y2="338" stroke="{OUTLINE}" stroke-width="10"/><line x1="356" y1="142" x2="156" y2="338" stroke="{OUTLINE}" stroke-width="10"/><line x1="156" y1="240" x2="356" y2="240" stroke="{yel}" stroke-width="16"/>',
        "may-khoan":  f'<rect x="148" y="176" width="164" height="84" rx="22" fill="{yel}" stroke="{OUTLINE}" stroke-width="7"/><rect x="184" y="256" width="48" height="88" rx="14" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><polygon points="312,202 396,218 312,234" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="6"/>',
    }
    stripe = '<rect x="172" y="348" width="168" height="18" rx="6" fill="#1E293B"/><path d="M 192 348 L 210 366 M 228 348 L 246 366 M 264 348 L 282 366 M 300 348 L 318 366" stroke="#FACC15" stroke-width="8"/>'
    return wrap_skin_svg(state=state, base=base, body=bodies[variant], accessory=stripe, state_accent=yel)


# ---------------------------------------------------------------------------
# 9. THỦY THỦ ĐOÀN (Steampunk Brass & Copper Deep-Sea Gear — 10 Unique!)
# ---------------------------------------------------------------------------
def render_tau_ngam(variant: str, idx: int, state: str) -> str:
    brass = "#D4A039" if idx % 2 == 0 else "#C87544"
    aqua = "#22D3EE" if state != "error" else "#EF4444"
    bg = f'<circle cx="256" cy="256" r="184" fill="#0B3B46" stroke="{brass}" stroke-width="10"/>'
    bodies = {
        "tau-ngam":       f'<ellipse cx="256" cy="276" rx="126" ry="76" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><rect x="224" y="162" width="64" height="58" rx="14" fill="{shade(brass, 0.82)}" stroke="{OUTLINE}" stroke-width="7"/>',
        "mu-lan":         f'<circle cx="256" cy="248" r="108" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><rect x="174" y="338" width="164" height="32" rx="12" fill="{shade(brass, 0.72)}" stroke="{OUTLINE}" stroke-width="6"/>',
        "chuong-lan":     f'<path d="M 164 344 V 236 A 92 92 0 0 1 348 236 V 344 Z" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><line x1="256" y1="96" x2="256" y2="144" stroke="{brass}" stroke-width="14"/>',
        "kinh-tiem-vong": f'<path d="M 228 366 V 156 H 336" fill="none" stroke="{brass}" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"/><path d="M 228 366 V 156 H 336" fill="none" stroke="{OUTLINE}" stroke-width="6"/>',
        "sonar":          f'<circle cx="256" cy="256" r="118" fill="#064E3B" stroke="{brass}" stroke-width="12"/><circle cx="256" cy="256" r="76" fill="none" stroke="{aqua}" stroke-width="4" opacity="0.6"/><line x1="256" y1="256" x2="332" y2="188" stroke="{aqua}" stroke-width="9" stroke-linecap="round"/>',
        "la-ban":         f'<circle cx="256" cy="256" r="112" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><polygon points="256,162 282,256 256,350 230,256" fill="{aqua}" stroke="{OUTLINE}" stroke-width="5"/>',
        "neo":            f'<circle cx="256" cy="148" r="26" fill="none" stroke="{brass}" stroke-width="16"/><line x1="256" y1="174" x2="256" y2="368" stroke="{brass}" stroke-width="20"/><line x1="186" y1="214" x2="326" y2="214" stroke="{brass}" stroke-width="18" stroke-linecap="round"/><path d="M 154 294 A 104 92 0 0 0 358 294" fill="none" stroke="{brass}" stroke-width="22" stroke-linecap="round"/>',
        "den-bien-sau":   f'<rect x="184" y="182" width="144" height="164" rx="26" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 212 182 Q 256 122 300 182" fill="none" stroke="{brass}" stroke-width="12"/>',
        "banh-lai":       "".join(f'<line x1="256" y1="256" x2="{256 + 132 * math.cos(math.radians(a)):.1f}" y2="{256 + 132 * math.sin(math.radians(a)):.1f}" stroke="{brass}" stroke-width="16" stroke-linecap="round"/>' for a in range(0, 360, 45)) + f'<circle cx="256" cy="256" r="96" fill="none" stroke="{brass}" stroke-width="22"/><circle cx="256" cy="256" r="42" fill="{shade(brass, 0.8)}" stroke="{OUTLINE}" stroke-width="6"/>',
        "binh-duong-khi": f'<rect x="166" y="176" width="76" height="186" rx="38" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><rect x="270" y="176" width="76" height="186" rx="38" fill="{brass}" stroke="{OUTLINE}" stroke-width="7"/><rect x="192" y="146" width="128" height="24" rx="8" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="5"/>',
    }
    porthole = (
        f'<circle cx="256" cy="256" r="46" fill="{aqua}" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<path d="M 212 256 H 300 M 256 212 V 300" stroke="{brass}" stroke-width="7"/>'
        f'<ellipse cx="238" cy="238" rx="12" ry="7" transform="rotate(-28 238 238)" fill="#FFFFFF" opacity="0.65"/>'
    ) if variant in ("tau-ngam", "mu-lan", "chuong-lan", "den-bien-sau") else ""
    return wrap_skin_svg(state=state, base=bg, body=bodies[variant], accessory=porthole, state_accent=aqua)


# ---------------------------------------------------------------------------
# 10. PHI ĐỘI (Mid-Century Travel Poster Aviation — 10 Unique!)
# ---------------------------------------------------------------------------
def render_hang_khong(variant: str, idx: int, state: str) -> str:
    sky = "#F4EBD9"
    c1 = ["#E85D3F", "#1F8A8C", "#1C2A4A", "#E85D3F", "#F2A922", "#1F8A8C", "#E85D3F", "#1C2A4A", "#F2A922", "#1F8A8C"][idx % 10]
    c2 = "#1C2A4A" if c1 != "#1C2A4A" else "#E85D3F"
    bg = f'<circle cx="256" cy="256" r="184" fill="{sky}" stroke="{c2}" stroke-width="8"/><circle cx="316" cy="176" r="44" fill="#F2A922" opacity="0.72"/>'
    bodies = {
        "thap-dieu-khien":    f'<polygon points="168,162 344,162 318,236 194,236" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/><rect x="218" y="236" width="76" height="140" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/><rect x="194" y="182" width="124" height="28" rx="6" fill="#7DD3FC"/>',
        "may-bay-cho-khach":  f'<polygon points="256,122 290,224 396,268 396,304 286,282 282,344 316,374 256,360 196,374 230,344 226,282 116,304 116,268 222,224" fill="{c1}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>',
        "may-bay-canh-quat":  f'<rect x="116" y="206" width="280" height="44" rx="16" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/><rect x="234" y="148" width="44" height="216" rx="22" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/><line x1="206" y1="138" x2="306" y2="138" stroke="#1E293B" stroke-width="14" stroke-linecap="round"/>',
        "truc-thang":         f'<line x1="126" y1="176" x2="386" y2="176" stroke="{OUTLINE}" stroke-width="12" stroke-linecap="round"/><ellipse cx="246" cy="272" rx="102" ry="62" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 246 218 A 56 48 0 0 1 334 268 H 246 Z" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/>',
        "khinh-khi-cau":      f'<ellipse cx="256" cy="212" rx="92" ry="98" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/><ellipse cx="256" cy="212" rx="44" ry="98" fill="#FFF7EC" stroke="{OUTLINE}" stroke-width="5"/><rect x="224" y="332" width="64" height="44" rx="8" fill="#92400E" stroke="{OUTLINE}" stroke-width="6"/>',
        "tau-luon":           f'<polygon points="104,234 408,234 256,266" fill="{c1}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><polygon points="246,156 266,156 262,366 250,366" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/><rect x="214" y="346" width="84" height="20" rx="8" fill="{c1}" stroke="{OUTLINE}" stroke-width="5"/>',
        "ong-gio":            f'<line x1="176" y1="142" x2="176" y2="374" stroke="{c2}" stroke-width="14" stroke-linecap="round"/><polygon points="184,158 376,184 376,226 184,244" fill="{c1}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><rect x="234" y="168" width="38" height="66" fill="#FFFFFF"/><rect x="308" y="178" width="34" height="52" fill="#FFFFFF"/>',
        "den-duong-bang":     f'<rect x="228" y="264" width="56" height="106" rx="10" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="216" r="56" fill="#FDE047" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="216" r="24" fill="{c1}"/>',
        "xe-hanh-ly":         f'<rect x="132" y="264" width="248" height="62" rx="16" fill="{c2}" stroke="{OUTLINE}" stroke-width="7"/><rect x="156" y="206" width="76" height="58" rx="10" fill="{c1}" stroke="{OUTLINE}" stroke-width="6"/><rect x="244" y="218" width="66" height="46" rx="10" fill="#F2A922" stroke="{OUTLINE}" stroke-width="6"/><circle cx="176" cy="342" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><circle cx="336" cy="342" r="24" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>',
        "khi-cau-zeppelin":   f'<ellipse cx="256" cy="236" rx="138" ry="66" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/><line x1="126" y1="236" x2="386" y2="236" stroke="#FFF7EC" stroke-width="12"/><rect x="218" y="302" width="76" height="32" rx="10" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/>',
    }
    return wrap_skin_svg(state=state, base=bg, body=bodies[variant], state_accent=c1)


# ---------------------------------------------------------------------------
# 11. BỘ BÀI ARCANA (Art Nouveau Gold-Foil Tarot Cards)
# ---------------------------------------------------------------------------
TAROT_BGS = ["#14213D", "#0F4C3A", "#641E2B", "#1E1B4B", "#0F4C3A", "#14213D", "#641E2B", "#1E1B4B", "#0F4C3A", "#14213D"]

def render_tarot(variant: str, idx: int, state: str) -> str:
    bg_c = TAROT_BGS[idx % len(TAROT_BGS)]
    card = (
        f'<rect x="136" y="102" width="240" height="308" rx="20" fill="{bg_c}" stroke="{GOLD}" stroke-width="10"/>'
        f'<path d="M 162 384 V 206 A 94 84 0 0 1 350 206 V 384 Z" fill="none" stroke="{GOLD}" stroke-width="5"/>'
    )
    syms = {
        "ngoi-sao":  f'<polygon points="{star_pts(256, 256, 86, 30, 8)}" fill="{GOLD_LT}" stroke="{GOLD}" stroke-width="5"/>',
        "thap":      f'<rect x="212" y="176" width="88" height="176" fill="{GOLD}"/><polygon points="196,176 256,126 316,176" fill="{GOLD_LT}"/>',
        "mat-trang": f'<path d="M 284 176 A 84 84 0 1 0 296 334 A 62 62 0 1 1 284 176 Z" fill="{GOLD_LT}"/>',
        "mat-troi":  f'<polygon points="{star_pts(256, 256, 88, 56, 12)}" fill="{GOLD}"/><circle cx="256" cy="256" r="46" fill="{GOLD_LT}"/>',
        "dua-phep":  f'<line x1="196" y1="344" x2="316" y2="176" stroke="{GOLD}" stroke-width="14" stroke-linecap="round"/><polygon points="{star_pts(316, 176, 36, 14, 5)}" fill="{GOLD_LT}"/>',
        "chen":      f'<path d="M 196 186 H 316 L 296 274 Q 256 296 216 274 Z M 244 282 H 268 V 338 H 244 Z M 212 338 H 300 V 356 H 212 Z" fill="{GOLD}"/>',
        "banh-xe":   f'<circle cx="256" cy="256" r="78" fill="none" stroke="{GOLD}" stroke-width="14"/><circle cx="256" cy="256" r="24" fill="{GOLD_LT}"/>',
        "den-long":  f'<rect x="212" y="188" width="88" height="136" rx="34" fill="{GOLD_LT}" stroke="{GOLD}" stroke-width="10"/>',
        "chia-khoa": f'<circle cx="256" cy="196" r="38" fill="none" stroke="{GOLD}" stroke-width="14"/><path d="M 256 234 V 346 M 256 306 H 294 M 256 334 H 286" stroke="{GOLD}" stroke-width="14" stroke-linecap="round"/>',
        "cuon-giay": f'<rect x="196" y="182" width="120" height="148" rx="14" fill="{GOLD_LT}" stroke="{GOLD}" stroke-width="8"/>',
    }
    return wrap_skin_svg(state=state, base=card, body=syms.get(variant, syms["ngoi-sao"]), state_accent=GOLD)


# ---------------------------------------------------------------------------
# 12. TRUYỀN THUYẾT (Dong Ho Woodblock Folklore Heroes)
# ---------------------------------------------------------------------------
def render_than_thoai(variant: str, idx: int, state: str) -> str:
    mineral = ["#C83E2B", "#2D6A4F", "#2B4C7E", "#D9A426", "#C83E2B", "#2D6A4F", "#D97736", "#C83E2B", "#2B4C7E", "#D9A426"][idx % 10]
    paper = '<circle cx="256" cy="256" r="184" fill="#F3E7CC" stroke="#1C1917" stroke-width="10"/>'
    robe = f'<path d="M 164 374 C 170 274 202 236 256 236 C 310 236 342 274 348 374 Z" fill="{mineral}" stroke="#1C1917" stroke-width="8"/><circle cx="256" cy="186" r="52" fill="#F7D7B5" stroke="#1C1917" stroke-width="8"/>'
    # Distinct folklore props (bamboo stalk, mountain, wave, moon banyan, watermelon, axe, lotus, crown, scroll, carp-hat)
    props = {
        "thanh-giong": '<line x1="336" y1="132" x2="366" y2="366" stroke="#2D6A4F" stroke-width="16" stroke-linecap="round"/>',
        "son-tinh":    '<polygon points="124,376 184,264 236,376" fill="#2D6A4F" stroke="#1C1917" stroke-width="6"/>',
        "thuy-tinh":   '<path d="M 134 352 Q 194 316 256 352 T 378 352" fill="none" stroke="#2B4C7E" stroke-width="16" stroke-linecap="round"/>',
        "chu-cuoi":    '<circle cx="348" cy="158" r="32" fill="#FDE047" stroke="#1C1917" stroke-width="6"/>',
        "mai-an-tiem": '<circle cx="344" cy="316" r="38" fill="#2D6A4F" stroke="#1C1917" stroke-width="6"/>',
        "thach-sanh":  '<path d="M 326 176 L 372 222 L 336 248 Z" fill="#CBD5E1" stroke="#1C1917" stroke-width="6"/><line x1="334" y1="226" x2="334" y2="362" stroke="#92400E" stroke-width="12"/>',
        "co-tam":      '<circle cx="344" cy="276" r="30" fill="#F472B6" stroke="#1C1917" stroke-width="6"/>',
        "nu-tuong":    '<polygon points="206,144 256,98 306,144" fill="#D9A426" stroke="#1C1917" stroke-width="6"/>',
        "ong-do":      '<rect x="206" y="116" width="100" height="36" rx="10" fill="#1C1917"/><rect x="322" y="256" width="44" height="72" rx="6" fill="#C83E2B" stroke="#1C1917" stroke-width="5"/>',
        "tao-quan":    '<path d="M 176 146 H 336 V 126 H 176 Z" fill="#D9A426" stroke="#1C1917" stroke-width="6"/>',
    }
    eyes = cute_eyes(256, 186, spread=20, r=7.5, col="#1C1917", state=state)
    return wrap_skin_svg(state=state, base=paper, body=robe + props.get(variant, ""), accessory=eyes, state_accent=mineral)


# ---------------------------------------------------------------------------
# 13. RẠP XIẾC GIẤY (Layered Paper-Cut Shadow-Box Circus Dioramas)
# ---------------------------------------------------------------------------
def render_rap_xiec(variant: str, idx: int, state: str) -> str:
    pal = [("#D7263D", "#F5EFE6", "#1F8A8C"), ("#7C3AED", "#FDE047", "#EC4899"), ("#1F8A8C", "#F5EFE6", "#D7263D")][idx % 3]
    arch = (
        f'<path d="M 122 384 V 236 A 134 134 0 0 1 390 236 V 384 Z" fill="{pal[2]}" stroke="{OUTLINE}" stroke-width="8"/>'
        f'<path d="M 148 384 V 242 A 108 108 0 0 1 364 242 V 384 Z" fill="{pal[1]}" stroke="{OUTLINE}" stroke-width="6"/>'
    )
    props = {
        "mu-quan-tro":     f'<rect x="196" y="164" width="120" height="156" rx="12" fill="#1E1B4B" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="284" width="120" height="28" fill="{pal[0]}"/><rect x="152" y="314" width="208" height="30" rx="14" fill="#1E1B4B" stroke="{OUTLINE}" stroke-width="7"/>',
        "leu-xiec":        f'<polygon points="156,368 256,164 356,368" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="7"/><polygon points="218,368 256,164 294,368" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5"/>',
        "chuy-tung-hung":  f'<ellipse cx="212" cy="216" rx="22" ry="64" transform="rotate(-24 212 216)" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="6"/><ellipse cx="300" cy="216" rx="22" ry="64" transform="rotate(24 300 216)" fill="#FDE047" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="314" r="24" fill="{pal[2]}" stroke="{OUTLINE}" stroke-width="6"/>',
        "xe-mot-banh":     f'<circle cx="256" cy="306" r="56" fill="none" stroke="#1E1B4B" stroke-width="18"/><line x1="256" y1="206" x2="256" y2="306" stroke="{pal[0]}" stroke-width="14"/><rect x="218" y="192" width="76" height="26" rx="12" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="6"/>',
        "vong-nhay":       f'<circle cx="256" cy="256" r="88" fill="none" stroke="{pal[0]}" stroke-width="20"/><polygon points="{star_pts(256, 168, 28, 12, 5)}" fill="#FDE047" stroke="{OUTLINE}" stroke-width="4"/>',
        "bong-thang-bang": f'<circle cx="256" cy="264" r="78" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="7"/><polygon points="{star_pts(256, 264, 46, 20, 5)}" fill="#FDE047" stroke="{OUTLINE}" stroke-width="5"/>',
        "mat-na-hai":      f'<ellipse cx="256" cy="256" rx="76" ry="92" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7"/>' + cute_eyes(256, 238, 26, 9, OUTLINE, state="success") + f'<path d="M 218 286 Q 256 322 294 286" fill="none" stroke="{pal[0]}" stroke-width="8" stroke-linecap="round"/>',
        "mat-na-bi":       f'<ellipse cx="256" cy="256" rx="76" ry="92" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7"/>' + cute_eyes(256, 238, 26, 9, OUTLINE, state="error") + f'<path d="M 218 312 Q 256 280 294 312" fill="none" stroke="#1E1B4B" stroke-width="8" stroke-linecap="round"/>',
        "du-day":          f'<line x1="204" y1="126" x2="204" y2="286" stroke="{OUTLINE}" stroke-width="7"/><line x1="308" y1="126" x2="308" y2="286" stroke="{OUTLINE}" stroke-width="7"/><rect x="184" y="282" width="144" height="22" rx="10" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="6"/>',
        "dai-bac":         f'<polygon points="168,314 316,204 348,252 216,356" fill="#1E1B4B" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><circle cx="236" cy="336" r="34" fill="{pal[0]}" stroke="{OUTLINE}" stroke-width="7"/><polygon points="{star_pts(354, 198, 28, 12, 5)}" fill="#FDE047"/>',
    }
    return wrap_skin_svg(state=state, base=arch, body=props[variant], state_accent=pal[0])


# ---------------------------------------------------------------------------
# 14. VƯỜN KÍNH (Glass Terrarium Botanical Vessels — 10 Unique!)
# ---------------------------------------------------------------------------
def render_vuon(variant: str, idx: int, state: str) -> str:
    leaf = ["#16A34A", "#22C55E", "#15803D", "#EC4899", "#10B981", "#4D7C0F", "#16A34A", "#FACC15", "#84CC16", "#2DD4BF"][idx % 10]
    glass = (
        f'<polygon points="{poly_pts(256, 256, 170, 6 if idx % 2 == 0 else 8, 30)}" fill="#ECFDF5" fill-opacity="0.82" stroke="#0F766E" stroke-width="8" stroke-linejoin="round"/>'
        f'<path d="M 146 330 H 366 L 326 382 H 186 Z" fill="#92400E" stroke="{OUTLINE}" stroke-width="5"/>'
    )
    plants = {
        "bonsai":      f'<path d="M 256 330 Q 242 266 256 218" stroke="#78350F" stroke-width="18" stroke-linecap="round"/><circle cx="214" cy="212" r="46" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6"/><circle cx="298" cy="212" r="46" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="176" r="50" fill="{shade(leaf, 1.12)}" stroke="{OUTLINE}" stroke-width="6"/>',
        "xuong-rong":  f'<rect x="226" y="168" width="60" height="162" rx="30" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6.5"/><rect x="172" y="218" width="54" height="32" rx="16" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6"/><rect x="286" y="236" width="54" height="32" rx="16" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6"/>',
        "trau-ba":     f'<path d="M 256 330 C 216 274 286 226 246 164" fill="none" stroke="#15803D" stroke-width="10" stroke-linecap="round"/><ellipse cx="206" cy="256" rx="34" ry="22" transform="rotate(-24 206 256)" fill="{leaf}" stroke="{OUTLINE}" stroke-width="5.5"/><ellipse cx="304" cy="224" rx="34" ry="22" transform="rotate(24 304 224)" fill="{leaf}" stroke="{OUTLINE}" stroke-width="5.5"/><ellipse cx="236" cy="174" rx="28" ry="18" transform="rotate(-18 236 174)" fill="{shade(leaf, 1.15)}" stroke="{OUTLINE}" stroke-width="5.5"/>',
        "sen":         f'<line x1="256" y1="256" x2="256" y2="334" stroke="#15803D" stroke-width="12"/><ellipse cx="204" cy="242" rx="46" ry="26" transform="rotate(-32 204 242)" fill="#F472B6" stroke="{OUTLINE}" stroke-width="6"/><ellipse cx="308" cy="242" rx="46" ry="26" transform="rotate(32 308 242)" fill="#F472B6" stroke="{OUTLINE}" stroke-width="6"/><ellipse cx="256" cy="218" rx="34" ry="56" fill="#EC4899" stroke="{OUTLINE}" stroke-width="6"/>',
        "duong-xi":    f'<path d="M 256 330 Q 204 256 176 176 M 256 330 V 154 M 256 330 Q 308 256 336 176" fill="none" stroke="{leaf}" stroke-width="18" stroke-linecap="round"/><path d="M 256 330 Q 204 256 176 176 M 256 330 V 154 M 256 330 Q 308 256 336 176" fill="none" stroke="{OUTLINE}" stroke-width="5" stroke-linecap="round"/>',
        "reu-cau":     f'<circle cx="256" cy="264" r="68" fill="{leaf}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="232" cy="244" r="14" fill="{shade(leaf, 1.2)}"/><circle cx="282" cy="272" r="16" fill="{shade(leaf, 0.8)}"/>',
        "tre":         "".join(f'<rect x="{200 + k * 42}" y="156" width="26" height="174" rx="8" fill="{leaf}" stroke="{OUTLINE}" stroke-width="5.5"/>' for k in range(3)),
        "huong-duong": f'<line x1="256" y1="256" x2="256" y2="334" stroke="#15803D" stroke-width="12"/><polygon points="{star_pts(256, 212, 76, 46, 10)}" fill="#FACC15" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="212" r="32" fill="#78350F" stroke="{OUTLINE}" stroke-width="5"/>',
        "nap-am":      f'<path d="M 256 164 Q 326 164 316 256 C 312 316 226 324 216 266 C 210 232 232 204 264 204" fill="{leaf}" stroke="{OUTLINE}" stroke-width="6.5"/><ellipse cx="264" cy="204" rx="34" ry="12" fill="#EF4444" stroke="{OUTLINE}" stroke-width="5"/>',
        "sen-da":      f'<polygon points="{star_pts(256, 262, 86, 54, 8)}" fill="{shade(leaf, 0.85)}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="{star_pts(256, 262, 52, 30, 8)}" fill="{leaf}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="256" cy="262" r="16" fill="#ECFDF5"/>',
    }
    glint = '<path d="M 164 188 L 214 136" stroke="#FFFFFF" stroke-width="10" stroke-linecap="round" opacity="0.72"/>'
    return wrap_skin_svg(state=state, base=glass, body=plants[variant], accessory=glint, state_accent=leaf)


# ---------------------------------------------------------------------------
# 15. PHỐ MÔ HÌNH (Tilt-Shift White-Card & Balsa Architectural Models — 10 Unique!)
# ---------------------------------------------------------------------------
def render_kien_truc(variant: str, idx: int, state: str) -> str:
    acc = ["#F97316", "#0EA5E9", "#EF4444", "#10B981", "#8B5CF6", "#F59E0B", "#EC4899", "#14B8A6", "#3B82F6", "#D97706"][idx % 10]
    balsa = '<ellipse cx="256" cy="390" rx="122" ry="22" fill="#D4A373" stroke="#1A1D24" stroke-width="6.5"/>'
    lit = "#FDE047" if state in ("working", "success", "thinking") else "#CBD5E1"
    models = {
        "toa-choc-troi": f'<line x1="256" y1="102" x2="256" y2="146" stroke="{OUTLINE}" stroke-width="8"/><rect x="196" y="142" width="120" height="236" rx="8" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="142" width="38" height="236" fill="{acc}" opacity="0.85"/>',
        "nha-ong":       f'<rect x="184" y="176" width="144" height="202" rx="6" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><rect x="174" y="232" width="164" height="20" rx="4" fill="{acc}" stroke="{OUTLINE}" stroke-width="5"/><rect x="174" y="294" width="164" height="20" rx="4" fill="{acc}" stroke="{OUTLINE}" stroke-width="5"/>',
        "nha-san":       f'<polygon points="136,244 256,154 376,244" fill="{acc}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><rect x="164" y="244" width="184" height="72" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><path d="M 184 316 V 378 M 256 316 V 378 M 328 316 V 378" stroke="#92400E" stroke-width="14"/>',
        "hai-dang":      f'<polygon points="218,162 294,162 316,374 196,374" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><rect x="208" y="232" width="96" height="36" fill="{acc}"/><circle cx="256" cy="144" r="24" fill="#FDE047" stroke="{OUTLINE}" stroke-width="6"/>',
        "thap-dong-ho":  f'<polygon points="196,176 256,112 316,176" fill="{acc}" stroke="{OUTLINE}" stroke-width="7"/><rect x="206" y="176" width="100" height="202" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="236" r="34" fill="#FEF3C7" stroke="{OUTLINE}" stroke-width="6"/><path d="M 256 236 V 214 M 256 236 H 276" stroke="{OUTLINE}" stroke-width="6" stroke-linecap="round"/>',
        "mai-vom":       f'<path d="M 156 266 A 100 100 0 0 1 356 266 Z" fill="{acc}" stroke="{OUTLINE}" stroke-width="7"/><rect x="148" y="266" width="216" height="112" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/>',
        "cau-vom":       f'<path d="M 126 322 Q 256 146 386 322" fill="none" stroke="{acc}" stroke-width="18" stroke-linecap="round"/><rect x="122" y="316" width="268" height="26" rx="6" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="6"/><path d="M 184 268 V 316 M 256 234 V 316 M 328 268 V 316" stroke="{OUTLINE}" stroke-width="6"/>',
        "chua-tang":     f'<polygon points="184,186 256,136 328,186" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="164,252 256,196 348,252" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="144,318 256,262 368,318" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/><rect x="184" y="318" width="144" height="58" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/>',
        "dai-quan-sat":  f'<path d="M 156 286 A 100 100 0 0 1 356 286 Z" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><line x1="256" y1="186" x2="322" y2="128" stroke="{acc}" stroke-width="24" stroke-linecap="round"/><rect x="148" y="286" width="216" height="90" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7"/>',
        "coi-xay-gio":   f'<polygon points="214,206 298,206 322,376 190,376" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><path d="M 164 132 L 348 316 M 348 132 L 164 316" stroke="{acc}" stroke-width="20" stroke-linecap="round"/>',
    }
    wins = "".join(f'<rect x="{x}" y="{y}" width="20" height="22" rx="4" fill="{lit}" stroke="{OUTLINE}" stroke-width="3"/>' for x in (238, 276) for y in (276, 314)) if variant in ("toa-choc-troi", "nha-ong", "mai-vom") else ""
    return wrap_skin_svg(state=state, base=balsa, body=models[variant], accessory=wins, state_accent=acc)


# ---------------------------------------------------------------------------
# 16. PHI CÔNG MECHA (Anime Cel-Shaded Rounded Bubble-Helmet Mechas — 10 Unique!)
# ---------------------------------------------------------------------------
MECHA_COLS = ["#2563EB", "#F97316", "#10B981", "#7C3AED", "#0EA5E9", "#EF4444", "#D97706", "#EC4899", "#14B8A6", "#4F46E5"]

def render_mecha(variant: str, idx: int, state: str) -> str:
    acc = MECHA_COLS[idx % len(MECHA_COLS)]
    vis = "#EF4444" if state == "error" else ("#22D3EE" if state != "success" else "#A3E635")
    # Unique mecha headgear/backpack/wing silhouette per unit (ZERO weapons!)
    mods = {
        "mecha-chi-huy":   f'<polygon points="256,142 184,96 232,148 256,120 280,148 328,96" fill="#FACC15" stroke="{OUTLINE}" stroke-width="5.5" stroke-linejoin="round"/>',
        "mecha-ky-thuat":  f'<path d="M 356 296 L 398 228" stroke="#CBD5E1" stroke-width="14" stroke-linecap="round"/><circle cx="402" cy="222" r="16" fill="none" stroke="#CBD5E1" stroke-width="7"/>',
        "mecha-trinh-sat": f'<line x1="212" y1="138" x2="188" y2="88" stroke="{acc}" stroke-width="10" stroke-linecap="round"/><line x1="300" y1="138" x2="324" y2="88" stroke="{acc}" stroke-width="10" stroke-linecap="round"/><circle cx="188" cy="88" r="10" fill="{vis}"/><circle cx="324" cy="88" r="10" fill="{vis}"/>',
        "mecha-hacker":    f'<circle cx="256" cy="206" r="108" fill="none" stroke="{vis}" stroke-width="5" stroke-dasharray="18 12"/>',
        "mecha-khien":     f'<path d="M 116 266 L 166 286 V 348 C 166 374 146 390 141 394 C 136 390 116 374 116 348 Z" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/>',
        "mecha-toc-do":    f'<polygon points="164,284 96,214 134,322" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/><polygon points="348,284 416,214 378,322" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/>',
        "mecha-van-tai":   f'<rect x="116" y="254" width="46" height="86" rx="12" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/><rect x="350" y="254" width="46" height="86" rx="12" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/>',
        "mecha-y-te":      f'<rect x="246" y="302" width="20" height="46" rx="4" fill="#22C55E"/><rect x="233" y="315" width="46" height="20" rx="4" fill="#22C55E"/>',
        "mecha-radar":     f'<path d="M 326 164 A 46 46 0 0 1 394 226 Z" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="6"/><circle cx="378" cy="176" r="10" fill="{vis}"/>',
        "mecha-hang-nang": f'<rect x="122" y="266" width="52" height="72" rx="16" fill="{shade(acc, 0.78)}" stroke="{OUTLINE}" stroke-width="7"/><rect x="338" y="266" width="52" height="72" rx="16" fill="{shade(acc, 0.78)}" stroke="{OUTLINE}" stroke-width="7"/>',
    }
    body = (
        f'<rect x="166" y="274" width="180" height="106" rx="34" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<rect x="206" y="294" width="100" height="62" rx="16" fill="{acc}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<g data-rig="wing-l" data-px="168" data-py="316"><circle cx="152" cy="316" r="28" fill="{acc}" stroke="{OUTLINE}" stroke-width="6.5"/></g>'
        f'<g data-rig="wing-r" data-px="344" data-py="316"><circle cx="360" cy="316" r="28" fill="{acc}" stroke="{OUTLINE}" stroke-width="6.5"/></g>'
        f'<g data-rig="head" data-px="256" data-py="274">'
        f'<ellipse cx="256" cy="206" rx="86" ry="78" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<path d="M 186 156 Q 256 122 326 156" fill="none" stroke="{acc}" stroke-width="18" stroke-linecap="round"/>'
        f'</g>'
        + mods[variant]
    )
    visor = f'<g data-rig="visor" data-px="256" data-py="208"><rect x="184" y="182" width="144" height="52" rx="26" fill="#0F172A" stroke="{OUTLINE}" stroke-width="6.5"/><rect x="198" y="196" width="116" height="24" rx="12" fill="{vis}"/></g>'
    return wrap_skin_svg(state=state, body=body, accessory=visor, state_accent=vis)


# ---------------------------------------------------------------------------
# 17. HỒ MA GLITCH (Translucent RGB-Split Hologram Glitch — 10 Unique!)
# ---------------------------------------------------------------------------
def render_h_glitch(variant: str, idx: int, state: str) -> str:
    bg = '<circle cx="256" cy="256" r="184" fill="#090A12" stroke="#22D3EE" stroke-width="9"/>'
    s_map = {
        "lang-tru":        lambda dx, dy, c: f'<polygon points="{256+dx},{136+dy} {354+dx},{344+dy} {158+dx},{344+dy}" fill="none" stroke="{c}" stroke-width="10"/>',
        "cau-luoi":        lambda dx, dy, c: f'<circle cx="{256+dx}" cy="{256+dy}" r="96" fill="none" stroke="{c}" stroke-width="9"/><ellipse cx="{256+dx}" cy="{256+dy}" rx="48" ry="96" fill="none" stroke="{c}" stroke-width="6"/>',
        "khoi-lap-phuong": lambda dx, dy, c: f'<rect x="{176+dx}" y="{176+dy}" width="160" height="160" fill="none" stroke="{c}" stroke-width="10"/>',
        "vong-xuyen":      lambda dx, dy, c: f'<circle cx="{256+dx}" cy="{256+dy}" r="92" fill="none" stroke="{c}" stroke-width="26"/>',
        "kim-tu-thap":     lambda dx, dy, c: f'<polygon points="{256+dx},{132+dy} {366+dx},{332+dy} {146+dx},{332+dy}" fill="none" stroke="{c}" stroke-width="10"/><line x1="{256+dx}" y1="{132+dy}" x2="{256+dx}" y2="{332+dy}" stroke="{c}" stroke-width="6"/>',
        "xoan-kep":        lambda dx, dy, c: f'<path d="M {196+dx} {146+dy} C {316+dx} {196+dy} {196+dx} {316+dy} {316+dx} {366+dy} M {316+dx} {146+dy} C {196+dx} {196+dy} {316+dx} {316+dy} {196+dx} {366+dy}" fill="none" stroke="{c}" stroke-width="10" stroke-linecap="round"/>',
        "manh-vo":         lambda dx, dy, c: f'<polygon points="{164+dx},{164+dy} {248+dx},{148+dy} {232+dx},{244+dy}" fill="none" stroke="{c}" stroke-width="9"/><polygon points="{272+dx},{186+dy} {362+dx},{246+dy} {264+dx},{302+dy}" fill="none" stroke="{c}" stroke-width="9"/><polygon points="{176+dx},{276+dy} {256+dx},{356+dy} {166+dx},{348+dy}" fill="none" stroke="{c}" stroke-width="9"/>',
        "tia-quet":        lambda dx, dy, c: f'<path d="M {146+dx} {184+dy} H {366+dx} M {126+dx} {256+dy} H {386+dx} M {146+dx} {328+dy} H {366+dx}" stroke="{c}" stroke-width="14" stroke-linecap="round"/>',
        "cong":            lambda dx, dy, c: f'<path d="M {176+dx} {356+dy} V {236+dy} A 80 80 0 0 1 {336+dx} {236+dy} V {356+dy}" fill="none" stroke="{c}" stroke-width="14" stroke-linecap="round"/><path d="M {212+dx} {356+dy} V {236+dy} A 44 44 0 0 1 {300+dx} {236+dy} V {356+dy}" fill="none" stroke="{c}" stroke-width="8"/>',
        "hat-nhan":        lambda dx, dy, c: f'<ellipse cx="{256+dx}" cy="{256+dy}" rx="108" ry="42" transform="rotate(30 {256+dx} {256+dy})" fill="none" stroke="{c}" stroke-width="8"/><ellipse cx="{256+dx}" cy="{256+dy}" rx="108" ry="42" transform="rotate(-30 {256+dx} {256+dy})" fill="none" stroke="{c}" stroke-width="8"/><circle cx="{256+dx}" cy="{256+dy}" r="20" fill="{c}"/>',
    }
    fn = s_map[variant]
    off = 14 if state == "error" else 8
    holo = fn(-off, 0, "#22D3EE") + fn(off, 0, "#F43F5E") + fn(0, 0, "#A3E635")
    scan = "".join(f'<line x1="96" y1="{y}" x2="416" y2="{y}" stroke="#FFFFFF" stroke-width="2" opacity="0.14"/>' for y in range(120, 400, 18))
    return wrap_skin_svg(state=state, base=bg, body=holo, pattern=scan, state_accent="#22D3EE")


# ---------------------------------------------------------------------------
# 18. BĂNG PHÁ KÉT (1960s Minimalist Flat Heist Poster Tiles — 10 Unique!)
# ---------------------------------------------------------------------------
def render_h_heist(variant: str, idx: int, state: str) -> str:
    tile_c = ["#F97316", "#0D9488", "#E11D48", "#F97316", "#1E293B"][idx % 5]
    fg_c = "#141413" if tile_c != "#1E293B" else "#F5EFE6"
    tile = f'<rect x="108" y="108" width="296" height="296" rx="44" fill="{tile_c}" stroke="{OUTLINE}" stroke-width="8"/>'
    icons = {
        "ong-ban-ve":  f'<rect x="176" y="164" width="160" height="184" rx="20" fill="{fg_c}"/><rect x="196" y="186" width="120" height="24" fill="#F5EFE6"/>',
        "bo-mo-khoa":  f'<path d="M 186 344 L 316 176 H 352 M 234 344 L 234 186 L 266 164" fill="none" stroke="{fg_c}" stroke-width="20" stroke-linecap="round"/>',
        "the-tu":      f'<rect x="148" y="192" width="216" height="132" rx="16" fill="#F5EFE6" stroke="{fg_c}" stroke-width="9"/><rect x="148" y="218" width="216" height="30" fill="{fg_c}"/>',
        "mat-so-ket":  f'<circle cx="256" cy="256" r="96" fill="{fg_c}"/><circle cx="256" cy="256" r="46" fill="#F5EFE6"/><line x1="256" y1="164" x2="256" y2="210" stroke="#F5EFE6" stroke-width="14"/>',
        "moc-day":     f'<circle cx="256" cy="256" r="108" fill="#F5EFE6" opacity="0.16"/><line x1="256" y1="142" x2="256" y2="356" stroke="#F5EFE6" stroke-width="24" stroke-linecap="round"/><path d="M 164 246 Q 256 122 348 246" fill="none" stroke="#FACC15" stroke-width="26" stroke-linecap="round"/><circle cx="256" cy="348" r="26" fill="#FACC15" stroke="{OUTLINE}" stroke-width="7"/>',
        "usb":         f'<rect x="206" y="196" width="100" height="156" rx="16" fill="{fg_c}"/><rect x="224" y="142" width="64" height="58" fill="#F5EFE6" stroke="{fg_c}" stroke-width="8"/>',
        "tai-nghe":    f'<path d="M 164 274 A 92 92 0 0 1 348 274" fill="none" stroke="{fg_c}" stroke-width="22"/><rect x="144" y="264" width="44" height="82" rx="18" fill="{fg_c}"/><rect x="324" y="264" width="44" height="82" rx="18" fill="{fg_c}"/>',
        "den-pin":     f'<polygon points="274,174 368,142 368,314 274,282" fill="#FDE047" opacity="0.55"/><rect x="144" y="218" width="136" height="52" rx="14" fill="{fg_c}"/><polygon points="268,196 306,178 306,310 268,292" fill="{fg_c}"/>',
        "gang-tay":    f'<rect x="184" y="226" width="144" height="122" rx="44" fill="{fg_c}"/><rect x="192" y="156" width="24" height="84" rx="12" fill="{fg_c}"/><rect x="226" y="144" width="24" height="94" rx="12" fill="{fg_c}"/><rect x="260" y="144" width="24" height="94" rx="12" fill="{fg_c}"/><rect x="294" y="160" width="24" height="80" rx="12" fill="{fg_c}"/>',
        "tui-do":      f'<path d="M 212 204 V 176 A 44 28 0 0 1 300 176 V 204" fill="none" stroke="{fg_c}" stroke-width="16"/><rect x="148" y="204" width="216" height="136" rx="34" fill="{fg_c}"/><line x1="164" y1="256" x2="348" y2="256" stroke="#F5EFE6" stroke-width="10"/>',
    }
    return wrap_skin_svg(state=state, base=tile, body=icons[variant], state_accent=tile_c)


# ---------------------------------------------------------------------------
# 19. PHREAKER 1985 (80s Airbrush Synthwave Retro Hacker Gadgets — 10 Unique!)
# ---------------------------------------------------------------------------
def render_h_bbs(variant: str, idx: int, state: str) -> str:
    defs = (
        f'<linearGradient id="bbs_{idx}" x1="0%" y1="0%" x2="0%" y2="100%">'
        f'<stop offset="0%" stop-color="#D946EF"/>'
        f'<stop offset="55%" stop-color="#F97316"/>'
        f'<stop offset="100%" stop-color="#0E7490"/>'
        f"</linearGradient>"
    )
    bg = f'<circle cx="256" cy="256" r="184" fill="url(#bbs_{idx})" stroke="{OUTLINE}" stroke-width="8"/>'
    led = "#22C55E" if state in ("idle", "success") else ("#EF4444" if state == "error" else "#38BDF8")
    gadgets = {
        "modem":          f'<rect x="142" y="196" width="228" height="128" rx="18" fill="#E5DEC9" stroke="{OUTLINE}" stroke-width="7"/><rect x="164" y="218" width="184" height="52" rx="8" fill="#1E293B"/><circle cx="196" cy="296" r="10" fill="{led}"/><circle cx="230" cy="296" r="10" fill="#FACC15"/><circle cx="264" cy="296" r="10" fill="#EF4444"/>',
        "dia-mem":        f'<rect x="156" y="156" width="200" height="200" rx="16" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="156" width="120" height="72" fill="#CBD5E1"/><rect x="184" y="256" width="144" height="84" rx="8" fill="#F8FAFC"/>',
        "bot-dien-thoai": f'<rect x="176" y="138" width="160" height="236" rx="14" fill="#DC2626" stroke="{OUTLINE}" stroke-width="7"/><rect x="198" y="176" width="116" height="142" rx="8" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/><line x1="256" y1="176" x2="256" y2="318" stroke="#DC2626" stroke-width="8"/>',
        "cassette":       f'<rect x="132" y="182" width="248" height="156" rx="18" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="204" cy="256" r="28" fill="#F8FAFC"/><circle cx="308" cy="256" r="28" fill="#F8FAFC"/>',
        "can-dieu-khien": f'<rect x="156" y="276" width="200" height="82" rx="18" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><line x1="256" y1="168" x2="256" y2="276" stroke="#CBD5E1" stroke-width="18" stroke-linecap="round"/><circle cx="256" cy="162" r="32" fill="#EF4444" stroke="{OUTLINE}" stroke-width="7"/><circle cx="192" cy="316" r="14" fill="#EF4444"/>',
        "bo-ghep-am":     f'<rect x="142" y="232" width="228" height="96" rx="18" fill="#E5DEC9" stroke="{OUTLINE}" stroke-width="7"/><circle cx="196" cy="232" r="36" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><circle cx="316" cy="232" r="36" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><line x1="196" y1="212" x2="316" y2="212" stroke="#1E293B" stroke-width="22" stroke-linecap="round"/>',
        "may-nhan-tin":   f'<rect x="156" y="186" width="200" height="140" rx="22" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><rect x="180" y="210" width="152" height="58" rx="8" fill="#4ADE80" stroke="{OUTLINE}" stroke-width="5"/><circle cx="212" cy="296" r="11" fill="#CBD5E1"/><circle cx="256" cy="296" r="11" fill="#CBD5E1"/><circle cx="300" cy="296" r="11" fill="{led}"/>',
        "dia-cd":         f'<circle cx="256" cy="256" r="112" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="7"/><circle cx="256" cy="256" r="34" fill="#1E293B"/>',
        "laptop-doi-dau": f'<rect x="156" y="156" width="200" height="122" rx="12" fill="#E5DEC9" stroke="{OUTLINE}" stroke-width="7"/><rect x="176" y="176" width="160" height="84" rx="6" fill="#0F172A"/><polygon points="156,282 356,282 384,352 128,352" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>',
        "ang-ten":        f'<line x1="256" y1="146" x2="256" y2="368" stroke="#E2E8F0" stroke-width="14" stroke-linecap="round"/><line x1="164" y1="176" x2="348" y2="176" stroke="#E2E8F0" stroke-width="14" stroke-linecap="round"/><line x1="184" y1="226" x2="328" y2="226" stroke="#E2E8F0" stroke-width="12" stroke-linecap="round"/><circle cx="256" cy="140" r="14" fill="{led}" stroke="{OUTLINE}" stroke-width="4"/>',
    }
    return wrap_skin_svg(state=state, defs=defs, base=bg, body=gadgets[variant], state_accent=led)


# ---------------------------------------------------------------------------
# 20..23. G-ARMY SEASONAL SETS (100% UNIQUE PER MEMBER, ZERO WEAPONS/FLAGS!)
# ---------------------------------------------------------------------------
def render_a_poster(variant: str, idx: int, state: str) -> str:
    p_cols = [("#F3E9D2", "#C84B31", "#4B5320"), ("#ECFEFF", "#22C55E", "#1E3A5F"), ("#FEF3C7", "#D97706", "#3F4E3A"),
              ("#F3E9D2", "#2563EB", "#334155"), ("#ECFCCB", "#65A30D", "#4B5320"), ("#FFE4E6", "#E11D48", "#374151"),
              ("#FEF9C3", "#EA580C", "#475569"), ("#F3E8FF", "#9333EA", "#556B2F"), ("#E0F2FE", "#0284C7", "#4B5320"),
              ("#FFEDD5", "#B45309", "#334155")]
    paper, band, coat = p_cols[idx % len(p_cols)]
    bg = (
        f'<circle cx="256" cy="256" r="184" fill="{paper}" stroke="{coat}" stroke-width="10"/>'
        f'<path d="M 102 336 H 410 A 184 184 0 0 1 102 336 Z" fill="{band}" opacity="0.28"/>'
    )
    rays = "".join(f'<line x1="256" y1="256" x2="{256 + 170 * math.cos(math.radians(a)):.1f}" y2="{256 + 170 * math.sin(math.radians(a)):.1f}" stroke="{band}" stroke-width="11" opacity="0.2"/>' for a in range(0, 360, 36))
    # Distinct headgear + silhouette + held tool per 1943 vintage poster role (ZERO weapons/flags!)
    figs = {
        "trung-si": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<polygon points="184,186 256,130 332,168 318,196 196,196" fill="{band}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
            f'<path d="M 218 308 L 256 284 L 294 308 M 218 338 L 256 314 L 294 338" fill="none" stroke="{GOLD}" stroke-width="13" stroke-linecap="round"/>'
        ),
        "quan-y": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 188 192 C 190 124 322 124 324 192 Z" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="246" y="138" width="20" height="44" fill="#22C55E"/><rect x="234" y="150" width="44" height="20" fill="#22C55E"/>'
            f'<rect x="206" y="286" width="100" height="78" rx="14" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<rect x="246" y="302" width="20" height="46" fill="#22C55E"/><rect x="233" y="315" width="46" height="20" fill="#22C55E"/>'
        ),
        "cong-binh": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 184 192 C 184 128 328 128 328 192 Z" fill="#F59E0B" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<line x1="172" y1="364" x2="348" y2="256" stroke="#CBD5E1" stroke-width="24" stroke-linecap="round"/>'
            f'<circle cx="352" cy="252" r="24" fill="{paper}" stroke="{OUTLINE}" stroke-width="8"/>'
        ),
        "linh-thong-tin": (
            f'<line x1="344" y1="364" x2="378" y2="108" stroke="{OUTLINE}" stroke-width="11" stroke-linecap="round"/><circle cx="378" cy="106" r="12" fill="{band}"/>'
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 192 204 A 64 64 0 0 1 320 204" fill="none" stroke="{OUTLINE}" stroke-width="14"/>'
            f'<rect x="176" y="186" width="26" height="44" rx="10" fill="{band}" stroke="{OUTLINE}" stroke-width="5"/><rect x="310" y="186" width="26" height="44" rx="10" fill="{band}" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="196" y="286" width="120" height="78" rx="12" fill="#1E293B" stroke="{GOLD}" stroke-width="6"/>'
        ),
        "trinh-sat": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<ellipse cx="256" cy="184" rx="102" ry="22" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 196 184 C 198 134 314 134 316 184 Z" fill="{band}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="322" r="46" fill="#FEF3C7" stroke="{OUTLINE}" stroke-width="7"/><polygon points="256,282 272,322 256,362 240,322" fill="#C84B31"/>'
        ),
        "xa-thu-chinh-xac-khong-sung-ong-nhom": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 176 266 C 172 138 214 114 256 114 C 298 114 340 138 336 266 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="206" r="44" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<circle cx="222" cy="212" r="28" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="7"/><circle cx="290" cy="212" r="28" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="242" y="202" width="28" height="16" fill="{OUTLINE}"/>'
        ),
        "ra-pha-bom-eod": (
            f'<path d="M 142 384 C 148 272 196 246 256 246 C 316 246 364 272 370 384 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="8"/>'
            f'<rect x="176" y="132" width="160" height="134" rx="58" fill="#334155" stroke="{OUTLINE}" stroke-width="8"/>'
            f'<rect x="196" y="176" width="120" height="52" rx="14" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<rect x="196" y="286" width="120" height="72" rx="16" fill="{band}" stroke="{OUTLINE}" stroke-width="6"/>'
        ),
        "hau-can": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<rect x="196" y="140" width="120" height="44" rx="14" fill="{band}" stroke="{OUTLINE}" stroke-width="7"/><rect x="180" y="176" width="152" height="18" rx="8" fill="{OUTLINE}"/>'
            f'<rect x="168" y="274" width="176" height="102" rx="14" fill="#D4A373" stroke="{OUTLINE}" stroke-width="7"/><line x1="168" y1="322" x2="344" y2="322" stroke="{OUTLINE}" stroke-width="7"/><rect x="234" y="302" width="44" height="40" rx="8" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5"/>'
        ),
        "linh-du": (
            f'<path d="M 118 206 A 138 104 0 0 1 394 206 Z" fill="{band}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<line x1="146" y1="206" x2="212" y2="276" stroke="{OUTLINE}" stroke-width="6"/><line x1="366" y1="206" x2="300" y2="276" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<path d="M 184 382 L 204 274 H 308 L 328 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="242" r="36" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="6"/>'
        ),
        "tho-may": (
            f'<path d="M 156 382 C 164 282 204 252 256 252 C 308 252 348 282 356 382 Z" fill="{coat}" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="256" cy="204" r="46" fill="#F0CCA8" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<path d="M 190 192 C 194 128 318 128 322 192 Z" fill="#78350F" stroke="{OUTLINE}" stroke-width="7"/>'
            f'<circle cx="228" cy="170" r="20" fill="#FDE047" stroke="{OUTLINE}" stroke-width="6"/><circle cx="284" cy="170" r="20" fill="#FDE047" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<polygon points="{star_pts(256, 326, 48, 32, 8)}" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="326" r="18" fill="{coat}"/>'
        ),
    }
    return wrap_skin_svg(state=state, base=bg + rays, body=figs[variant], state_accent=band)


def render_a_dogtag(variant: str, idx: int, state: str) -> str:
    pal = [
        ("#CBD5E1", "#4B5320", "#1E293B"), ("#E2E8F0", "#15803D", "#15803D"), ("#FDE68A", "#92400E", "#78350F"),
        ("#94A3B8", "#0284C7", "#0F172A"), ("#E5E7EB", "#7C3AED", "#3B0764"), ("#FCA5A5", "#B91C1C", "#7F1D1D"),
        ("#FDE047", "#EA580C", "#9A3412"), ("#D6D3D1", "#57534E", "#292524"), ("#A7F3D0", "#0F766E", "#134E4A"),
        ("#BFDBFE", "#1D4ED8", "#1E3A8A"),
    ]
    metal, rim, ink = pal[idx % len(pal)]
    chain = "".join(f'<circle cx="{256 + (k - 2) * 14}" cy="{104 + abs(k - 2) * 8}" r="7" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="3"/>' for k in range(5))
    tag = (
        f'<rect x="160" y="128" width="192" height="262" rx="78" fill="{rim}" stroke="{OUTLINE}" stroke-width="8"/>'
        f'<rect x="180" y="148" width="152" height="222" rx="60" fill="{metal}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<circle cx="256" cy="176" r="13" fill="#1E293B"/>'
    )
    embs = {
        "the-mui-ten":  f'<polygon points="256,204 316,274 280,274 280,342 232,342 232,274 196,274" fill="{ink}" stroke="{OUTLINE}" stroke-width="5"/>',
        "the-chu-thap": f'<rect x="236" y="214" width="40" height="116" rx="10" fill="#16A34A" stroke="{OUTLINE}" stroke-width="5"/><rect x="198" y="252" width="116" height="40" rx="10" fill="#16A34A" stroke="{OUTLINE}" stroke-width="5"/>',
        "the-co-le":    f'<line x1="212" y1="336" x2="296" y2="232" stroke="{ink}" stroke-width="26" stroke-linecap="round"/><circle cx="298" cy="230" r="24" fill="{metal}" stroke="{ink}" stroke-width="11"/>',
        "the-song":     f'<path d="M 196 306 Q 256 210 316 306 M 216 332 Q 256 266 296 332" fill="none" stroke="{ink}" stroke-width="16" stroke-linecap="round"/><circle cx="256" cy="330" r="14" fill="{ink}"/>',
        "the-kinh-lup": f'<circle cx="242" cy="256" r="40" fill="#FFFFFF" stroke="{ink}" stroke-width="14"/><line x1="272" y1="286" x2="312" y2="334" stroke="{ink}" stroke-width="18" stroke-linecap="round"/>',
        "the-hong-tam": f'<circle cx="256" cy="274" r="52" fill="{ink}"/><circle cx="256" cy="274" r="34" fill="{metal}"/><circle cx="256" cy="274" r="16" fill="{ink}"/>',
        "the-tia-lua":  f'<polygon points="274,206 206,282 250,282 232,348 308,266 262,266" fill="{ink}" stroke="{OUTLINE}" stroke-width="5"/>',
        "the-hop":      f'<rect x="200" y="226" width="112" height="96" rx="14" fill="{ink}" stroke="{OUTLINE}" stroke-width="6"/><line x1="200" y1="266" x2="312" y2="266" stroke="{metal}" stroke-width="10"/><rect x="240" y="252" width="32" height="28" rx="6" fill="{GOLD}"/>',
        "the-khien":    f'<path d="M 256 210 L 312 234 V 286 C 312 318 286 338 256 348 C 226 338 200 318 200 286 V 234 Z" fill="{ink}" stroke="{OUTLINE}" stroke-width="6"/>',
        "the-la-ban":   f'<circle cx="256" cy="274" r="52" fill="none" stroke="{ink}" stroke-width="10"/><polygon points="256,214 282,274 256,334 230,274" fill="{ink}"/>',
    }
    return wrap_skin_svg(state=state, base=chain, body=tag, accessory=embs[variant], state_accent=rim)


def render_a_convoy(variant: str, idx: int, state: str) -> str:
    paint = ["#556B2F", "#C9B386", "#64748B", "#556B2F", "#C9B386"][idx % 5]
    base = '<ellipse cx="256" cy="378" rx="126" ry="20" fill="#A89F91" opacity="0.35"/>'
    vehs = {
        "xe-boc-thep":       f'<polygon points="136,256 176,192 336,192 376,256 368,324 144,324" fill="{paint}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><circle cx="186" cy="336" r="26" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><circle cx="256" cy="336" r="26" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/><circle cx="326" cy="336" r="26" fill="#1E293B" stroke="{OUTLINE}" stroke-width="6"/>',
        "jeep":              f'<rect x="148" y="236" width="216" height="86" rx="18" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><line x1="286" y1="236" x2="268" y2="176" stroke="{OUTLINE}" stroke-width="11" stroke-linecap="round"/><circle cx="192" cy="336" r="32" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="320" cy="336" r="32" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "truc-thang":        f'<line x1="126" y1="176" x2="386" y2="176" stroke="{OUTLINE}" stroke-width="12" stroke-linecap="round"/><ellipse cx="256" cy="276" rx="112" ry="62" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><rect x="256" y="232" width="82" height="44" rx="16" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/>',
        "xe-tang-tron":      f'<rect x="132" y="294" width="248" height="62" rx="30" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><rect x="164" y="226" width="184" height="78" rx="28" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><path d="M 196 226 A 60 50 0 0 1 316 226 Z" fill="{shade(paint, 1.15)}" stroke="{OUTLINE}" stroke-width="7"/>',
        "xe-tai":            f'<rect x="132" y="182" width="164" height="142" rx="14" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><rect x="296" y="224" width="84" height="100" rx="18" fill="{shade(paint, 1.12)}" stroke="{OUTLINE}" stroke-width="7"/><rect x="314" y="238" width="48" height="36" rx="8" fill="#BAE6FD" stroke="{OUTLINE}" stroke-width="5"/><circle cx="186" cy="340" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="334" cy="340" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "may-bay-canh-quay": f'<line x1="126" y1="196" x2="206" y2="196" stroke="{OUTLINE}" stroke-width="12" stroke-linecap="round"/><line x1="306" y1="196" x2="386" y2="196" stroke="{OUTLINE}" stroke-width="12" stroke-linecap="round"/><rect x="148" y="226" width="216" height="36" rx="14" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><ellipse cx="256" cy="276" rx="54" ry="74" fill="{shade(paint, 1.1)}" stroke="{OUTLINE}" stroke-width="7"/>',
        "xe-cuu-thuong":     f'<rect x="136" y="196" width="240" height="132" rx="26" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><rect x="218" y="226" width="24" height="68" fill="#22C55E"/><rect x="196" y="248" width="68" height="24" fill="#22C55E"/><circle cx="192" cy="342" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="320" cy="342" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
        "thung-tiep-te":     f'<path d="M 156 184 A 100 68 0 0 1 356 184 Z" fill="#E6B83A" stroke="{OUTLINE}" stroke-width="7"/><line x1="176" y1="184" x2="212" y2="262" stroke="{OUTLINE}" stroke-width="5"/><line x1="336" y1="184" x2="300" y2="262" stroke="{OUTLINE}" stroke-width="5"/><rect x="184" y="262" width="144" height="102" rx="14" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/>',
        "xuong":             f'<polygon points="122,276 390,276 348,348 164,348" fill="{paint}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><rect x="196" y="216" width="112" height="60" rx="14" fill="#F8FAFC" stroke="{OUTLINE}" stroke-width="7"/><rect x="236" y="232" width="54" height="26" rx="6" fill="#BAE6FD"/>',
        "xe-cau":            f'<line x1="206" y1="246" x2="356" y2="146" stroke="#E6B83A" stroke-width="20" stroke-linecap="round"/><rect x="134" y="246" width="240" height="84" rx="20" fill="{paint}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="188" cy="342" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/><circle cx="326" cy="342" r="28" fill="#1E293B" stroke="{OUTLINE}" stroke-width="7"/>',
    }
    return wrap_skin_svg(state=state, base=base, body=vehs[variant], state_accent=paint)


def render_a_kit(variant: str, idx: int, state: str) -> str:
    bg_c = ["#556B2F", "#C9B386", "#475569", "#556B2F", "#C9B386"][idx % 5]
    fg_c = "#FAF9F5" if bg_c != "#C9B386" else "#272B30"
    bg = f'<circle cx="256" cy="256" r="184" fill="{bg_c}" stroke="{OUTLINE}" stroke-width="8"/>'
    shadow = '<polygon points="210,210 380,380 280,420 180,320" fill="#000000" opacity="0.14"/>'
    icons = {
        "mu-sat":          f'<path d="M 156 296 C 156 176 356 176 356 296 Z" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/>',
        "radio":           f'<line x1="206" y1="114" x2="206" y2="188" stroke="{fg_c}" stroke-width="14" stroke-linecap="round"/><rect x="176" y="182" width="160" height="176" rx="22" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><rect x="200" y="206" width="112" height="52" rx="8" fill="#EA580C"/>',
        "la-ban":          f'<circle cx="256" cy="256" r="96" fill="none" stroke="{fg_c}" stroke-width="14"/><polygon points="256,184 278,256 256,328 234,256" fill="#EA580C"/>',
        "ban-do":          f'<polygon points="152,184 222,164 290,184 360,164 360,336 290,356 222,336 152,356" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><path d="M 184 286 Q 256 222 326 264" fill="none" stroke="#EA580C" stroke-width="9" stroke-dasharray="12 8"/>',
        "ong-nhom":        f'<circle cx="204" cy="264" r="50" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><circle cx="308" cy="264" r="50" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><rect x="226" y="242" width="60" height="24" fill="{fg_c}"/>',
        "hop-cuu-thuong":  f'<rect x="156" y="182" width="200" height="156" rx="22" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><rect x="242" y="216" width="28" height="88" fill="#22C55E"/><rect x="212" y="246" width="88" height="28" fill="#22C55E"/>',
        "dao-da-nang":     f'<rect x="148" y="226" width="216" height="68" rx="34" fill="#EA580C" stroke="{OUTLINE}" stroke-width="7"/><path d="M 196 226 L 236 146 L 266 226 Z" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="6"/>',
        "den-pin":         f'<polygon points="274,174 368,142 368,314 274,282" fill="#FDE047" opacity="0.55"/><rect x="148" y="222" width="136" height="52" rx="14" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><polygon points="270,200 308,184 308,312 270,296" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/>',
        "bi-dong":         f'<rect x="230" y="138" width="52" height="34" rx="8" fill="#EA580C" stroke="{OUTLINE}" stroke-width="6"/><ellipse cx="256" cy="274" rx="82" ry="96" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7"/><rect x="180" y="264" width="152" height="32" fill="#EA580C"/>',
        "mre":             f'<polygon points="168,162 344,162 356,356 156,356" fill="{fg_c}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><line x1="168" y1="204" x2="344" y2="204" stroke="#EA580C" stroke-width="10" stroke-dasharray="14 8"/><rect x="206" y="248" width="100" height="56" rx="10" fill="#EA580C"/>',
    }
    return wrap_skin_svg(state=state, base=bg + shadow, body=icons[variant], state_accent="#EA580C")


# ===========================================================================
# Registry & Runner for all 23 Public Seasonal Skins (368 manifest rows)
# ===========================================================================

SEASONAL_SKIN_DEFS: List[Dict] = [
    {"set": "len-soi", "title_vi": "Len Sợi", "ip_flag": "goc", "style": "3D len móc amigurumi sinh vật lập trình",
     "members": ["sau-commit", "muc-nhanh", "nhim-gai", "ngai-ngu", "bo-bug", "nam-sprite", "cuu-bong", "giun-khan", "oc-len", "doi-dem"], "rep": "sau-commit", "fn": render_len_soi, "states": {}},
    {"set": "quan-su", "title_vi": "Biệt Đội", "ip_flag": "luu-y-thuong-hieu", "style": "3D đồ chơi vinyl chibi biệt đội thân thiện (G-ARMY, không súng)",
     "members": ["chi-huy", "cong-binh", "trinh-sat", "linh-thong-tin", "quan-y", "canh-ve", "hau-can", "tang-mini", "drone", "xe-jeep"], "rep": "chi-huy", "fn": render_quan_su, "states": {}},
    {"set": "dua-xe", "title_vi": "Đội Đua", "ip_flag": "goc", "style": "2.5D huy hiệu men cứng enamel pin viền vàng mũ đua",
     "members": ["tay-dua", "ky-su-duong-dua", "thay-lop", "bang-pit", "vo-lang", "tiep-nhien-lieu", "den-xuat-phat", "co-le", "bam-gio", "tai-nghe-radio"], "rep": "tay-dua", "fn": render_dua_xe, "states": {}},
    {"set": "cuu-ho", "title_vi": "Đội Cứu Hộ", "ip_flag": "goc", "style": "Comic halftone 2D đồ nghề cứu hộ",
     "members": ["xe-thang", "voi-rong", "tru-nuoc", "mu-doi-truong", "coi-hu", "binh-chua-chay", "phao", "cang", "riu-cuu-ho", "bo-dam"], "rep": "xe-thang", "fn": render_cuu_ho, "states": {}},
    {"set": "bep", "title_vi": "Lữ Đoàn Bếp", "ip_flag": "goc", "style": "Gouache vẽ tay dụng cụ bếp ấm áp",
     "members": ["mu-bep-truong", "chao-wok", "noi-ham", "phoi", "thot", "muoi-nem", "coi-chay", "xung-hap", "bep-lo", "chuong-goi-mon"], "rep": "mu-bep-truong", "fn": render_bep, "states": {}},
    {"set": "dan-nhac", "title_vi": "Dàn Nhạc", "ip_flag": "goc", "style": "Art Deco vàng–đen nhạc cụ hình học",
     "members": ["dua-nhac-truong", "violon", "trong", "piano", "ken-trumpet", "saxophone", "harp", "dan-bau", "sao", "micro"], "rep": "dua-nhac-truong", "fn": render_dan_nhac, "states": {}},
    {"set": "phim", "title_vi": "Đoàn Phim", "ip_flag": "goc", "style": "Hoạt hình rubber-hose thập niên 1930 sepia",
     "members": ["ghe-dao-dien", "bang-clapper", "may-quay", "spotlight", "micro-boom", "cuon-phim", "loa-cam-tay", "may-chieu", "keo-dung-phim", "kich-ban"], "rep": "ghe-dao-dien", "fn": render_phim, "states": {}},
    {"set": "cong-truong", "title_vi": "Công Trường", "ip_flag": "goc", "style": "3D low-poly isometric máy công trình vàng an toàn",
     "members": ["can-cau", "may-xuc", "xe-ui", "xe-lu", "xe-tron", "xe-ben", "non-bao-ho", "coc-tieu", "gian-giao", "may-khoan"], "rep": "can-cau", "fn": render_cong_truong, "states": {}},
    {"set": "tau-ngam", "title_vi": "Thủy Thủ Đoàn", "ip_flag": "goc", "style": "Steampunk đồng thau thiết bị lặn biển sâu",
     "members": ["tau-ngam", "mu-lan", "chuong-lan", "kinh-tiem-vong", "sonar", "la-ban", "neo", "den-bien-sau", "banh-lai", "binh-duong-khi"], "rep": "tau-ngam", "fn": render_tau_ngam, "states": {}},
    {"set": "hang-khong", "title_vi": "Phi Đội", "ip_flag": "goc", "style": "Poster du lịch giữa thế kỷ 20 hàng không",
     "members": ["thap-dieu-khien", "may-bay-cho-khach", "may-bay-canh-quat", "truc-thang", "khinh-khi-cau", "tau-luon", "ong-gio", "den-duong-bang", "xe-hanh-ly", "khi-cau-zeppelin"], "rep": "thap-dieu-khien", "fn": render_hang_khong, "states": {}},
    {"set": "tarot", "title_vi": "Bộ Bài Arcana", "ip_flag": "goc", "style": "Art Nouveau lá bài viền vàng kim biểu tượng",
     "members": ["ngoi-sao", "thap", "mat-trang", "mat-troi", "dua-phep", "chen", "banh-xe", "den-long", "chia-khoa", "cuon-giay"], "rep": "ngoi-sao", "fn": render_tarot, "states": {}},
    {"set": "than-thoai", "title_vi": "Truyền Thuyết", "ip_flag": "goc", "style": "Tranh khắc gỗ Đông Hồ màu khoáng nhân vật dân gian Việt",
     "members": ["thanh-giong", "son-tinh", "thuy-tinh", "chu-cuoi", "mai-an-tiem", "thach-sanh", "co-tam", "nu-tuong", "ong-do", "tao-quan"], "rep": "thanh-giong", "fn": render_than_thoai, "states": {}},
    {"set": "rap-xiec", "title_vi": "Rạp Xiếc Giấy", "ip_flag": "goc", "style": "Diorama giấy cắt nhiều lớp khung vòm",
     "members": ["mu-quan-tro", "leu-xiec", "chuy-tung-hung", "xe-mot-banh", "vong-nhay", "bong-thang-bang", "mat-na-hai", "mat-na-bi", "du-day", "dai-bac"], "rep": "mu-quan-tro", "fn": render_rap_xiec, "states": {}},
    {"set": "vuon", "title_vi": "Vườn Kính", "ip_flag": "goc", "style": "Bình thủy tinh terrarium mini thực vật",
     "members": ["bonsai", "xuong-rong", "trau-ba", "sen", "duong-xi", "reu-cau", "tre", "huong-duong", "nap-am", "sen-da"], "rep": "bonsai", "fn": render_vuon, "states": {}},
    {"set": "kien-truc", "title_vi": "Phố Mô Hình", "ip_flag": "goc", "style": "Mô hình kiến trúc bìa trắng + gỗ balsa tilt-shift",
     "members": ["toa-choc-troi", "nha-ong", "nha-san", "hai-dang", "thap-dong-ho", "mai-vom", "cau-vom", "chua-tang", "dai-quan-sat", "coi-xay-gio"], "rep": "toa-choc-troi", "fn": render_kien_truc, "states": {}},
    {"set": "mecha", "title_vi": "Phi Công Mecha", "ip_flag": "goc", "style": "Anime cel-shaded mecha chibi mũ tròn thân thiện",
     "members": ["mecha-chi-huy", "mecha-ky-thuat", "mecha-trinh-sat", "mecha-hacker", "mecha-khien", "mecha-toc-do", "mecha-van-tai", "mecha-y-te", "mecha-radar", "mecha-hang-nang"], "rep": "mecha-chi-huy", "fn": render_mecha, "states": {}},
    {"set": "h-glitch", "title_vi": "Hồ Ma Glitch", "ip_flag": "goc", "style": "Hologram lệch kênh RGB cyan/magenta + scanline",
     "members": ["lang-tru", "cau-luoi", "khoi-lap-phuong", "vong-xuyen", "kim-tu-thap", "xoan-kep", "manh-vo", "tia-quet", "cong", "hat-nhan"], "rep": "lang-tru", "fn": render_h_glitch, "states": {}},
    {"set": "h-heist", "title_vi": "Băng Phá Két", "ip_flag": "goc", "style": "Poster phim heist 1960 tối giản phẳng",
     "members": ["ong-ban-ve", "bo-mo-khoa", "the-tu", "mat-so-ket", "moc-day", "usb", "tai-nghe", "den-pin", "gang-tay", "tui-do"], "rep": "ong-ban-ve", "fn": render_h_heist, "states": {}},
    {"set": "h-bbs", "title_vi": "Phreaker 1985", "ip_flag": "goc", "style": "Minh họa airbrush thập niên 80 thiết bị BBS",
     "members": ["modem", "dia-mem", "bot-dien-thoai", "cassette", "can-dieu-khien", "bo-ghep-am", "may-nhan-tin", "dia-cd", "laptop-doi-dau", "ang-ten"], "rep": "modem", "fn": render_h_bbs, "states": {}},
    {"set": "a-poster", "title_vi": "Áp Phích 1943", "ip_flag": "luu-y-thuong-hieu", "style": "Tranh cổ động lito thập niên 40 cầm công cụ (G-ARMY, không súng)",
     "members": ["trung-si", "quan-y", "cong-binh", "linh-thong-tin", "trinh-sat", "xa-thu-chinh-xac-khong-sung-ong-nhom", "ra-pha-bom-eod", "hau-can", "linh-du", "tho-may"], "rep": "trung-si", "fn": render_a_poster, "states": {}},
    {"set": "a-dogtag", "title_vi": "Thẻ Bài", "ip_flag": "luu-y-thuong-hieu", "style": "Thẻ bài thép khắc dập biểu tượng (G-ARMY)",
     "members": ["the-mui-ten", "the-chu-thap", "the-co-le", "the-song", "the-kinh-lup", "the-hong-tam", "the-tia-lua", "the-hop", "the-khien", "the-la-ban"], "rep": "the-mui-ten", "fn": render_a_dogtag, "states": {}},
    {"set": "a-convoy", "title_vi": "Đoàn Xe Đúc", "ip_flag": "luu-y-thuong-hieu", "style": "Mô hình xe đúc die-cast bo tròn (G-ARMY)",
     "members": ["xe-boc-thep", "jeep", "truc-thang", "xe-tang-tron", "xe-tai", "may-bay-canh-quay", "xe-cuu-thuong", "thung-tiep-te", "xuong", "xe-cau"], "rep": "xe-boc-thep", "fn": render_a_convoy, "states": {}},
    {"set": "a-kit", "title_vi": "Ba Lô Dã Chiến", "ip_flag": "luu-y-thuong-hieu", "style": "Icon phẳng bóng đổ dài đồ dã chiến (G-ARMY)",
     "members": ["mu-sat", "radio", "la-ban", "ban-do", "ong-nhom", "hop-cuu-thuong", "dao-da-nang", "den-pin", "bi-dong", "mre"], "rep": "mu-sat", "fn": render_a_kit, "states": {}},
]


def produce_all_seasonal_skins(export_webp: bool = True) -> List[Dict]:
    results = []
    for s in SEASONAL_SKIN_DEFS:
        res = produce_skin_set(
            set_slug=s["set"], title_vi=s["title_vi"], tier="seasonal",
            ip_flag=s["ip_flag"], style_desc=s["style"], members=s["members"],
            rep_member=s["rep"], render_fn=s["fn"], state_notes=s["states"],
            export_webp=export_webp,
        )
        results.append(res)
        print(f"  [SEAS] {s['set']:12s}: svgs={res['svg_count']} qa={res['qa_passed']}/{res['svg_count']} webps={res['webp_count']} ({res['webp_bytes']/1024:.0f}KB)", flush=True)
    return results
