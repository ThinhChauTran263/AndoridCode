#!/usr/bin/env python3
"""
All 9 GĐ4 Fan-Inspired INTERNAL-ONLY Skins (`ip_flag = chi-dung-noi-bo`):
Placed EXCLUSIVELY in `avatars/internal-only/<set>/` — NEVER in `skins/` or public releases!

Strict compliance with Bible Copyright Guards:
- G-HERO (s-vinyl, s-comic, s-emblem): 100% original characters & colors (teal-silver, moss-white,
  violet-silver, amber, midnight-teal, stone-orange, white-cyan, indigo-gold, white-coat, pearl-amber).
  NO red-and-gold armor, NO letter A, NO star on round shield, NO green skin, NO spider, NO real actors.
- G-WIZ (w-chibi, w-grimoire, w-objects): 4 INVENTED houses (indigo-silver, moss-bronze,
  amber-charcoal, teal-pearl). NO real house crests/names, NO lightning scar, NO owls/animals.
- G-MU (mu-quy-do, mu-huy-hieu, mu-chuong-trinh): Original red vinyl devil figurines with PLAIN
  blank red shirts + white collar + big pure-vector shirt numerals ONLY. ZERO club crests, ZERO
  sponsor logos, ZERO brand stripes, ZERO real faces/flags, ZERO text/brand names!
"""

from __future__ import annotations
from pathlib import Path
from typing import Dict, List

import doi_hinh_svg as dh
from .common import (
    AVATARS_DIR,
    OUTLINE,
    cute_eyes,
    poly_pts,
    produce_skin_set,
    shade,
    star_pts,
    wrap_skin_svg,
)

GOLD = "#E6B83A"
GOLD_LT = "#FFF0A8"

# ---------------------------------------------------------------------------
# G-HERO: 10 Original Heroes (s-vinyl, s-comic, s-emblem)
# ---------------------------------------------------------------------------
HERO_SUITS = [
    ("#0D9488", "#E2E8F0", "#22D3EE"),  # Giáp Lõi (teal-silver + hex core)
    ("#4D7C0F", "#F8FAFC", "#A3E635"),  # Khiên Lục Giác (moss-white)
    ("#7C3AED", "#CBD5E1", "#38BDF8"),  # Búa Bão (violet-silver)
    ("#D97706", "#272B30", "#FACC15"),  # Cung Thủ Hổ Phách (amber)
    ("#1E3A8A", "#93C5FD", "#22D3EE"),  # Bóng Đêm Lam (midnight-teal visor + silver-blue trim)
    ("#EA580C", "#78350F", "#FDE047"),  # Người Khổng Lồ Đá (orange stone-lava)
    ("#F8FAFC", "#0EA5E9", "#22D3EE"),  # Lưới Lục Giác (white-cyan)
    ("#3730A3", "#E6B83A", "#FDE047"),  # Pháp Sư Rune (indigo-gold rings)
    ("#F1F5F9", "#334155", "#38BDF8"),  # Chỉ Huy Trưởng (white coat)
    ("#F8FAFC", "#CBD5E1", "#F59E0B"),  # Android Ngọc Trai (pearl-amber)
]

def _hero_emblem(idx: int, core: str) -> str:
    if idx == 0:
        return f'<polygon points="{poly_pts(256, 296, 26, 6, 30)}" fill="{core}" stroke="{OUTLINE}" stroke-width="4.5"/>'
    if idx == 1:
        return f'<polygon points="{poly_pts(256, 296, 30, 6, 0)}" fill="#4D7C0F" stroke="#F8FAFC" stroke-width="5"/>'
    if idx == 2:
        return f'<rect x="234" y="274" width="44" height="28" rx="6" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4.5"/><rect x="250" y="300" width="12" height="28" fill="#78350F"/>'
    if idx == 3:
        return f'<polygon points="256,272 282,318 256,304 230,318" fill="{core}" stroke="{OUTLINE}" stroke-width="4"/>'
    if idx == 4:
        return f'<rect x="220" y="286" width="72" height="16" rx="8" fill="{core}"/>'
    if idx == 5:
        return f'<polygon points="{poly_pts(256, 296, 28, 7, 0)}" fill="#FDE047" stroke="{OUTLINE}" stroke-width="4.5"/>'
    if idx == 6:
        return f'<polygon points="{poly_pts(256, 296, 26, 6, 0)}" fill="none" stroke="{core}" stroke-width="7"/>'
    if idx == 7:
        return f'<circle cx="256" cy="296" r="26" fill="none" stroke="{core}" stroke-width="6"/><circle cx="256" cy="296" r="12" fill="none" stroke="{core}" stroke-width="4"/>'
    if idx == 8:
        return f'<polygon points="{star_pts(256, 296, 26, 10, 4)}" fill="{core}" stroke="{OUTLINE}" stroke-width="4"/>'
    return f'<polygon points="256,270 282,296 256,322 230,296" fill="{core}" stroke="{OUTLINE}" stroke-width="4.5"/>'


def render_s_vinyl(variant: str, idx: int, state: str) -> str:
    c1, c2, core = HERO_SUITS[idx % len(HERO_SUITS)]
    base = '<ellipse cx="256" cy="404" rx="94" ry="18" fill="#1E293B" stroke="#38BDF8" stroke-width="5"/>'
    body = (
        f'<rect x="184" y="248" width="144" height="134" rx="34" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<circle cx="164" cy="292" r="24" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<circle cx="348" cy="292" r="24" fill="{c2}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<ellipse cx="256" cy="182" rx="74" ry="70" fill="{c1}" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<rect x="198" y="168" width="116" height="36" rx="18" fill="#0F172A" stroke="{OUTLINE}" stroke-width="5.5"/>'
        f'<rect x="210" y="178" width="92" height="16" rx="8" fill="{core}"/>'
    )
    return wrap_skin_svg(state=state, base=base, body=body, accessory=_hero_emblem(idx, core), state_accent=core)


def render_s_comic(variant: str, idx: int, state: str) -> str:
    c1, c2, core = HERO_SUITS[idx % len(HERO_SUITS)]
    card = (
        f'<rect x="118" y="102" width="276" height="308" rx="22" fill="#0F172A" stroke="{core}" stroke-width="12"/>'
        f'<polygon points="{star_pts(256, 256, 134, 86, 10)}" fill="{c1}" opacity="0.35"/>'
    )
    bust = (
        f'<path d="M 154 388 C 160 294 196 266 256 266 C 316 266 352 294 358 388 Z" fill="{c1}" stroke="{OUTLINE}" stroke-width="8"/>'
        f'<circle cx="256" cy="196" r="64" fill="{c2}" stroke="{OUTLINE}" stroke-width="8"/>'
        f'<rect x="206" y="180" width="100" height="32" rx="14" fill="#0F172A"/><rect x="216" y="189" width="80" height="14" rx="7" fill="{core}"/>'
    )
    return wrap_skin_svg(state=state, base=card, body=bust, accessory=_hero_emblem(idx, core), state_accent=core)


def render_s_emblem(variant: str, idx: int, state: str) -> str:
    c1, c2, core = HERO_SUITS[idx % len(HERO_SUITS)]
    bg = f'<polygon points="{poly_pts(256, 256, 174, 6, 30)}" fill="#1E293B" stroke="{c2}" stroke-width="12" stroke-linejoin="round"/>'
    inner = f'<polygon points="{poly_pts(256, 256, 136, 6, 30)}" fill="{c1}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
    emb = f'<g transform="translate(256,256) scale(2.3) translate(-256,-296)">{_hero_emblem(idx, core)}</g>'
    return wrap_skin_svg(state=state, base=bg + inner, body=emb, state_accent=core)


# ---------------------------------------------------------------------------
# G-WIZ: 4 INVENTED Houses (w-chibi, w-grimoire, w-objects)
# ---------------------------------------------------------------------------
WIZ_HOUSES = [
    ("#312E81", "#CBD5E1"),  # Nhà Sao Băng (indigo-silver)
    ("#3F6212", "#D97706"),  # Nhà Rễ Sồi (moss-bronze)
    ("#B45309", "#272B30"),  # Nhà Đèn Lồng (amber-charcoal)
    ("#0F766E", "#F1F5F9"),  # Nhà Thủy Triều (teal-pearl)
]

def _wiz_prop(idx: int, trim: str) -> str:
    """10 completely distinct magical academy props & headpieces (G-WIZ compliant)."""
    if idx == 0:  # hieu-truong: long silver beard + half-moon glasses + star cloak pin
        return f'<path d="M 220 250 Q 256 356 292 250 Z" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="5.5"/><circle cx="236" cy="224" r="14" fill="none" stroke="{GOLD}" stroke-width="4.5"/><circle cx="276" cy="224" r="14" fill="none" stroke="{GOLD}" stroke-width="4.5"/>'
    if idx == 1:  # thay-doc-duoc: bubbling cyan potion flask
        return f'<circle cx="348" cy="320" r="30" fill="#22D3EE" stroke="{OUTLINE}" stroke-width="6"/><rect x="338" y="272" width="20" height="24" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="5"/><circle cx="348" cy="248" r="9" fill="#67E8F9"/>'
    if idx == 2:  # co-thao-duoc: terracotta pot with bright sprouting leaf
        return f'<polygon points="324,334 374,334 366,374 332,374" fill="#C25B3F" stroke="{OUTLINE}" stroke-width="5.5"/><ellipse cx="338" cy="312" rx="18" ry="10" transform="rotate(-28 338 312)" fill="#22C55E" stroke="{OUTLINE}" stroke-width="4.5"/><ellipse cx="362" cy="312" rx="18" ry="10" transform="rotate(28 362 312)" fill="#4ADE80" stroke="{OUTLINE}" stroke-width="4.5"/>'
    if idx == 3:  # thay-phong-ve: glowing hexagonal arcane ward shield
        return f'<polygon points="{poly_pts(350, 304, 38, 6, 30)}" fill="#38BDF8" fill-opacity="0.45" stroke="{GOLD}" stroke-width="6"/>'
    if idx == 4:  # thu-thu: floating stack of 3 hardcover books
        return f'<rect x="316" y="324" width="66" height="18" rx="4" fill="#D97706" stroke="{OUTLINE}" stroke-width="5"/><rect x="322" y="302" width="60" height="18" rx="4" fill="#2563EB" stroke="{OUTLINE}" stroke-width="5"/><rect x="318" y="280" width="64" height="18" rx="4" fill="#DC2626" stroke="{OUTLINE}" stroke-width="5"/>'
    if idx == 5:  # tam-thu: aviator goggles + diagonal broomstick
        return f'<circle cx="236" cy="176" r="14" fill="#38BDF8" stroke="{GOLD}" stroke-width="5"/><circle cx="276" cy="176" r="14" fill="#38BDF8" stroke="{GOLD}" stroke-width="5"/><line x1="136" y1="358" x2="378" y2="244" stroke="#92400E" stroke-width="11" stroke-linecap="round"/><polygon points="122,366 154,328 172,366" fill="#E6B83A" stroke="{OUTLINE}" stroke-width="5"/>'
    if idx == 6:  # huynh-truong: gold star prefect badge + notebook
        return f'<polygon points="{star_pts(294, 294, 20, 8, 5)}" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4"/><rect x="324" y="288" width="48" height="62" rx="6" fill="#FEF3C7" stroke="{OUTLINE}" stroke-width="5"/>'
    if idx == 7:  # thay-thien-van: brass telescope pointed skyward
        return f'<rect x="312" y="256" width="76" height="24" rx="8" transform="rotate(-34 350 268)" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5.5"/><circle cx="384" cy="242" r="14" fill="#38BDF8" stroke="{OUTLINE}" stroke-width="4.5"/>'
    if idx == 8:  # hoc-sinh-nam-nhat: oversized drooping hat tip + glowing hand lantern
        return f'<path d="M 256 88 Q 332 102 356 156 L 310 166 Z" fill="{trim}" stroke="{OUTLINE}" stroke-width="5"/><rect x="334" y="302" width="32" height="44" rx="10" fill="#FDE047" stroke="{OUTLINE}" stroke-width="5.5"/>'
    return f'<polygon points="314,274 344,264 374,274 374,344 344,354 314,344" fill="#FEF3C7" stroke="{OUTLINE}" stroke-width="5"/><path d="M 326 296 Q 344 312 362 294" fill="none" stroke="#DC2626" stroke-width="4" stroke-dasharray="6 4"/>'


def render_w_chibi(variant: str, idx: int, state: str) -> str:
    robe, trim = WIZ_HOUSES[idx % 4]
    base = '<ellipse cx="256" cy="402" rx="92" ry="18" fill="#1E1B4B" opacity="0.22"/>'
    hat_h = 84 if idx != 8 else 66
    hat = f'<polygon points="154,186 256,{hat_h} 358,186" fill="{robe}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><ellipse cx="256" cy="188" rx="112" ry="22" fill="{robe}" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="164" width="120" height="18" rx="6" fill="{trim}"/>'
    body = (
        f'<path d="M 164 388 L 194 252 H 318 L 348 388 Z" fill="{robe}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        f'<path d="M 218 252 L 256 306 L 294 252" fill="none" stroke="{trim}" stroke-width="10" stroke-linecap="round"/>'
        f'<circle cx="256" cy="222" r="52" fill="#F7D7B5" stroke="{OUTLINE}" stroke-width="7"/>'
        + cute_eyes(256, 222, spread=20, r=7.5, col=OUTLINE, state=state)
    )
    return wrap_skin_svg(state=state, base=base, body=body + hat, accessory=_wiz_prop(idx, trim), state_accent=trim)


def render_w_grimoire(variant: str, idx: int, state: str) -> str:
    robe, trim = WIZ_HOUSES[idx % 4]
    parch = ["#EFE2C4", "#F5E6D3", "#E6ECD8", "#E5E8F4", "#F4E4D4", "#EFE2C4", "#E9E3F5", "#DCE8F2", "#F7E9C8", "#E8E2D0"][idx % 10]
    page = (
        f'<rect x="122" y="102" width="268" height="308" rx="18" fill="{parch}" stroke="#5C3D2E" stroke-width="9"/>'
        f'<path d="M 148 384 V 206 A 108 94 0 0 1 364 206 V 384 Z" fill="{robe}" fill-opacity="0.16" stroke="{GOLD}" stroke-width="7"/>'
    )
    # Bold distinct illustrated figure + iconic foreground relic per Grimoire folio!
    fol_hats = [
        f'<polygon points="180,192 256,112 332,192" fill="{robe}" stroke="{GOLD}" stroke-width="5"/><polygon points="222,256 290,256 256,336" fill="#E2E8F0" stroke="#5C3D2E" stroke-width="5"/>',
        f'<circle cx="256" cy="316" r="56" fill="#10B981" stroke="#5C3D2E" stroke-width="6"/><rect x="236" y="232" width="40" height="36" fill="#CBD5E1" stroke="#5C3D2E" stroke-width="5"/>',
        f'<ellipse cx="256" cy="186" rx="76" ry="20" fill="#16A34A" stroke="#5C3D2E" stroke-width="5"/><circle cx="212" cy="176" r="14" fill="#F472B6"/><circle cx="300" cy="176" r="14" fill="#FACC15"/><path d="M 218 304 H 294 L 284 368 H 228 Z" fill="#B45309" stroke="#5C3D2E" stroke-width="5"/>',
        f'<path d="M 256 266 L 322 290 V 338 C 322 362 292 374 256 382 C 220 374 190 362 190 338 V 290 Z" fill="{trim}" stroke="#5C3D2E" stroke-width="6"/>',
        f'<rect x="190" y="286" width="132" height="28" rx="6" fill="#9A1F2B" stroke="#5C3D2E" stroke-width="5"/><rect x="200" y="316" width="112" height="28" rx="6" fill="#1E3A8A" stroke="#5C3D2E" stroke-width="5"/><rect x="194" y="346" width="124" height="28" rx="6" fill="#1B4332" stroke="#5C3D2E" stroke-width="5"/>',
        f'<line x1="158" y1="364" x2="354" y2="274" stroke="#92400E" stroke-width="14" stroke-linecap="round"/><polygon points="140,374 176,336 196,374" fill="{GOLD}" stroke="#5C3D2E" stroke-width="5"/>',
        f'<polygon points="{star_pts(256, 326, 48, 22, 5)}" fill="{GOLD}" stroke="#5C3D2E" stroke-width="6"/>',
        f'<circle cx="256" cy="322" r="52" fill="none" stroke="{GOLD}" stroke-width="9"/><ellipse cx="256" cy="322" rx="52" ry="20" fill="none" stroke="#5C3D2E" stroke-width="5"/><circle cx="256" cy="322" r="16" fill="#38BDF8"/>',
        f'<polygon points="154,202 256,104 358,202" fill="{robe}" stroke="{GOLD}" stroke-width="6"/><ellipse cx="256" cy="204" rx="108" ry="20" fill="{robe}" stroke="{GOLD}" stroke-width="5"/>',
        f'<polygon points="178,284 228,266 284,284 334,266 334,368 284,382 228,368 178,382" fill="#FEF3C7" stroke="#5C3D2E" stroke-width="6"/><path d="M 196 326 Q 256 294 316 332" fill="none" stroke="#DC2626" stroke-width="6" stroke-dasharray="10 6"/>',
    ]
    portrait = (
        f'<path d="M 172 378 C 180 286 212 268 256 268 C 300 268 332 286 340 378 Z" fill="{robe}" stroke="{GOLD}" stroke-width="5"/>'
        f'<circle cx="256" cy="222" r="44" fill="#F6E9CE" stroke="#5C3D2E" stroke-width="6"/>'
        + cute_eyes(256, 222, spread=18, r=6.5, col="#5C3D2E", state=state)
        + fol_hats[idx % len(fol_hats)]
    )
    return wrap_skin_svg(state=state, base=page, body=portrait, state_accent=GOLD)


def render_w_objects(variant: str, idx: int, state: str) -> str:
    glass_a, glass_b = WIZ_HOUSES[idx % 4]
    lead = "#18181B"
    panel = (
        f'<path d="M 122 384 V 236 A 134 134 0 0 1 390 236 V 384 Z" fill="{glass_a}" stroke="{lead}" stroke-width="12"/>'
        f'<path d="M 122 256 H 390 M 256 102 V 384" stroke="{lead}" stroke-width="7" opacity="0.55"/>'
    )
    objs = {
        "mu-phan-loai":  f'<polygon points="164,316 256,154 348,316" fill="{GOLD}" stroke="{lead}" stroke-width="9"/><ellipse cx="256" cy="318" rx="108" ry="22" fill="{GOLD}" stroke="{lead}" stroke-width="9"/>',
        "dua":           f'<circle cx="332" cy="178" r="56" fill="#FDE047" opacity="0.28"/><line x1="166" y1="344" x2="346" y2="164" stroke="{GOLD_LT}" stroke-width="22" stroke-linecap="round"/><polygon points="{star_pts(346, 164, 48, 20, 4)}" fill="#FFF7C2" stroke="{lead}" stroke-width="5"/>',
        "binh-doc-duoc": f'<circle cx="256" cy="292" r="76" fill="#22D3EE" stroke="{lead}" stroke-width="9"/><rect x="234" y="168" width="44" height="58" fill="#E2E8F0" stroke="{lead}" stroke-width="8"/>',
        "sach-phep":     f'<path d="M 156 212 Q 206 186 256 212 Q 306 186 356 212 V 336 Q 306 312 256 336 Q 206 312 156 336 Z" fill="#FEF3C7" stroke="{lead}" stroke-width="9"/><line x1="256" y1="212" x2="256" y2="336" stroke="{lead}" stroke-width="7"/><polygon points="{star_pts(206, 268, 22, 9, 4)}" fill="{GOLD}"/>',
        "cau-pha-le":    f'<circle cx="256" cy="242" r="82" fill="#A78BFA" stroke="{lead}" stroke-width="9"/><rect x="196" y="324" width="120" height="36" rx="12" fill="{GOLD}" stroke="{lead}" stroke-width="8"/>',
        "choi-bay":      f'<circle cx="296" cy="214" r="70" fill="#FDE047" opacity="0.34"/><line x1="166" y1="346" x2="348" y2="164" stroke="#F59E0B" stroke-width="24" stroke-linecap="round"/><polygon points="134,374 196,268 246,318" fill="#FDE047" stroke="{lead}" stroke-width="8" stroke-linejoin="round"/><polygon points="{star_pts(334, 174, 34, 14, 4)}" fill="#FFFBEB" stroke="{lead}" stroke-width="4"/>',
        "qua-cau-vang":  f'<circle cx="256" cy="256" r="56" fill="{GOLD_LT}" stroke="{lead}" stroke-width="9"/><ellipse cx="256" cy="256" rx="112" ry="34" fill="none" stroke="{GOLD}" stroke-width="9"/>',
        "la-thu-phep":   f'<rect x="156" y="196" width="200" height="132" rx="14" fill="#FEF3C7" stroke="{lead}" stroke-width="9"/><path d="M 160 200 L 256 274 L 352 200" fill="none" stroke="{lead}" stroke-width="8"/><circle cx="256" cy="272" r="24" fill="#DC2626" stroke="{lead}" stroke-width="6"/>',
        "thap-lau-dai":  f'<polygon points="196,210 256,124 316,210" fill="{GOLD}" stroke="{lead}" stroke-width="9"/><rect x="206" y="210" width="100" height="148" fill="#CBD5E1" stroke="{lead}" stroke-width="9"/><path d="M 234 358 V 288 A 22 22 0 0 1 278 288 V 358 Z" fill="#FDE047" stroke="{lead}" stroke-width="6"/>',
        "ban-do-phep":   f'<polygon points="164,196 226,176 286,196 348,176 348,334 286,354 226,334 164,354" fill="#FEF3C7" stroke="{lead}" stroke-width="9" stroke-linejoin="round"/><path d="M 192 294 Q 256 232 320 264" fill="none" stroke="#DC2626" stroke-width="7" stroke-dasharray="10 8"/>',
    }
    return wrap_skin_svg(state=state, base=panel, body=objs[variant], state_accent=GOLD)


# ---------------------------------------------------------------------------
# G-MU: 3 Original Red-Devil Fan Skins (STRICTLY BLANK CHESTS, ZERO CRESTS/LOGOS!)
# ---------------------------------------------------------------------------
MU_NUMBERS = [1, 2, 3, 4, 5, 6, 8, 7, 10, 9, 12, None]

def render_mu_quy_do(variant: str, idx: int, state: str) -> str:
    num = MU_NUMBERS[idx % len(MU_NUMBERS)]
    is_gk = variant == "thu-mon"
    is_mgr = variant == "hlv"
    shirt_c = "#2B313C" if (is_gk or is_mgr) else "#C81E2B"
    base = '<ellipse cx="256" cy="408" rx="94" ry="18" fill="#7F1D1D" stroke="#1A1D24" stroke-width="6.5"/>'
    tail = f'<path d="M 320 342 Q 378 336 376 286" fill="none" stroke="#C81E2B" stroke-width="11" stroke-linecap="round"/><polygon points="376,266 392,294 360,294" fill="#C81E2B" stroke="{OUTLINE}" stroke-width="4.5"/>'
    # Distinct arm poses & role accessories per squad member!
    arm_poses = [
        ("192,262 140,224", "320,262 372,224"),  # thu-mon dive reach
        ("192,266 146,296", "320,266 364,234"),  # hau-ve-phai
        ("192,266 148,234", "320,266 366,296"),  # hau-ve-trai
        ("192,268 144,284", "320,268 368,284"),  # tien-ve-phong-ngu
        ("192,266 154,306", "320,266 358,306"),  # trung-ve firm stance
        ("192,262 152,188", "320,266 362,294"),  # trung-ve-doi-truong raised hand
        ("192,266 138,256", "320,266 364,296"),  # tien-ve-kien-thiet pointing pass
        ("192,264 142,246", "320,264 374,242"),  # canh-phai sprint
        ("192,264 148,214", "320,264 364,214"),  # tien-ve-tan-cong celebrate arms
        ("192,266 140,266", "320,266 372,248"),  # tien-dao strike balance
        ("192,268 156,314", "320,268 356,314"),  # du-bi bib bench
        ("192,268 158,312", "320,268 356,288"),  # hlv clipboard
    ]
    aL, aR = arm_poses[idx % len(arm_poses)]
    lx1, ly1 = aL.split()[0].split(","); lx2, ly2 = aL.split()[1].split(",")
    rx1, ry1 = aR.split()[0].split(","); rx2, ry2 = aR.split()[1].split(",")
    arms = (
        f'<line x1="{lx1}" y1="{ly1}" x2="{lx2}" y2="{ly2}" stroke="{OUTLINE}" stroke-width="28" stroke-linecap="round"/>'
        f'<line x1="{lx1}" y1="{ly1}" x2="{lx2}" y2="{ly2}" stroke="{shirt_c}" stroke-width="16" stroke-linecap="round"/>'
        f'<line x1="{rx1}" y1="{ry1}" x2="{rx2}" y2="{ry2}" stroke="{OUTLINE}" stroke-width="28" stroke-linecap="round"/>'
        f'<line x1="{rx1}" y1="{ry1}" x2="{rx2}" y2="{ry2}" stroke="{shirt_c}" stroke-width="16" stroke-linecap="round"/>'
    )
    body = (
        arms
        + f'<rect x="192" y="246" width="128" height="106" rx="22" fill="{shirt_c}" stroke="{OUTLINE}" stroke-width="7"/>'
        + f'<path d="M 226 246 Q 256 274 286 246" fill="none" stroke="#FFFFFF" stroke-width="11" stroke-linecap="round"/>'
        + f'<rect x="200" y="348" width="112" height="44" rx="10" fill="{"#1E2228" if is_mgr else "#FFFFFF"}" stroke="{OUTLINE}" stroke-width="6.5"/>'
        + f'<path d="M 196 150 Q 172 108 214 128 Z M 316 150 Q 340 108 298 128 Z" fill="#B91C1C" stroke="{OUTLINE}" stroke-width="6"/>'
        + f'<ellipse cx="256" cy="186" rx="66" ry="58" fill="#D92638" stroke="{OUTLINE}" stroke-width="7"/>'
        + cute_eyes(256, 186, spread=22, r=9.5, col="#141413", state=state)
    )
    num_svg = dh.render_number_vector(num, cx=256.0, cy=300.0, height=58.0, fill="#FFFFFF", stroke=OUTLINE, stroke_width=8.0) if num is not None else ""
    acc_map = {
        "thu-mon": f'<circle cx="136" cy="220" r="22" fill="#39FF88" stroke="{OUTLINE}" stroke-width="6"/><circle cx="376" cy="220" r="22" fill="#39FF88" stroke="{OUTLINE}" stroke-width="6"/>',
        "trung-ve-doi-truong": f'<rect x="308" y="268" width="28" height="16" rx="4" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4"/>',
        "tien-dao": f'<circle cx="348" cy="390" r="20" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5.5"/><polygon points="348,382 356,388 353,397 343,397 340,388" fill="{OUTLINE}"/>',
        "tien-ve-kien-thiet": f'<circle cx="164" cy="390" r="19" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5.5"/>',
        "du-bi": f'<rect x="204" y="256" width="104" height="84" rx="12" fill="#F97316" fill-opacity="0.88" stroke="{OUTLINE}" stroke-width="5"/>',
        "hlv": f'<rect x="336" y="268" width="44" height="58" rx="6" fill="#D8C6A0" stroke="{OUTLINE}" stroke-width="5.5"/><line x1="346" y1="286" x2="370" y2="286" stroke="{OUTLINE}" stroke-width="4"/><line x1="346" y1="302" x2="370" y2="302" stroke="{OUTLINE}" stroke-width="4"/>',
    }
    return wrap_skin_svg(state=state, base=base, body=tail + body, number=num_svg, accessory=acc_map.get(variant, ""), state_accent="#D92638")


def render_mu_huy_hieu(variant: str, idx: int, state: str) -> str:
    felt = f'<circle cx="256" cy="256" r="184" fill="#6B141D" stroke="{GOLD}" stroke-width="11"/>'
    pins = {
        "dinh-ba":        f'<path d="M 256 146 V 368 M 196 168 V 236 Q 256 266 316 236 V 168" fill="none" stroke="{GOLD}" stroke-width="18" stroke-linecap="round"/><polygon points="256,120 274,158 238,158" fill="{GOLD}"/>',
        "mu-sung-quy":    f'<path d="M 184 196 Q 146 132 206 160 Z M 328 196 Q 366 132 306 160 Z" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/><path d="M 164 294 C 164 176 348 176 348 294 Z" fill="#C81E2B" stroke="{GOLD}" stroke-width="9"/><rect x="184" y="264" width="144" height="24" rx="10" fill="#141413" stroke="{GOLD}" stroke-width="5"/>',
        "ao-so-7":        f'<path d="M 196 156 L 136 192 L 156 254 L 186 240 V 356 H 326 V 240 L 356 254 L 376 192 L 316 156 Z" fill="#C81E2B" stroke="{GOLD}" stroke-width="9"/>' + dh.render_number_vector(7, 256.0, 266.0, 92.0, "#FFFFFF", OUTLINE, 10.0),
        "cup-bac":        f'<path d="M 184 156 H 328 L 306 264 Q 256 292 206 264 Z M 242 276 H 270 V 336 H 242 Z M 200 336 H 312 V 364 H 200 Z" fill="#E2E8F0" stroke="{GOLD}" stroke-width="8"/><path d="M 184 174 Q 142 184 154 226 Q 166 254 196 246 M 328 174 Q 370 184 358 226 Q 346 254 316 246" fill="none" stroke="{GOLD}" stroke-width="9" stroke-linecap="round"/>',
        "dong-ho-bam-gio":f'<rect x="234" y="130" width="44" height="28" rx="8" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5"/><circle cx="256" cy="268" r="96" fill="#F8FAFC" stroke="{GOLD}" stroke-width="11"/><line x1="256" y1="268" x2="256" y2="202" stroke="#C81E2B" stroke-width="10" stroke-linecap="round"/><line x1="256" y1="268" x2="308" y2="268" stroke="#141413" stroke-width="9" stroke-linecap="round"/><circle cx="256" cy="268" r="10" fill="#141413"/>',
        "giay-do":        f'<path d="M 136 308 Q 144 224 206 206 L 252 248 L 358 264 Q 382 272 382 312 V 334 H 136 Z" fill="#C81E2B" stroke="{GOLD}" stroke-width="9" stroke-linejoin="round"/><rect x="136" y="318" width="246" height="20" rx="8" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5"/><circle cx="168" cy="346" r="8" fill="{GOLD}"/><circle cx="232" cy="346" r="8" fill="{GOLD}"/><circle cx="300" cy="346" r="8" fill="{GOLD}"/><circle cx="352" cy="346" r="8" fill="{GOLD}"/>',
        "gang-tay":       f'<rect x="184" y="214" width="144" height="122" rx="44" fill="#F8FAFC" stroke="{GOLD}" stroke-width="9"/><rect x="192" y="148" width="26" height="84" rx="13" fill="#F8FAFC" stroke="{GOLD}" stroke-width="7"/><rect x="226" y="136" width="26" height="94" rx="13" fill="#F8FAFC" stroke="{GOLD}" stroke-width="7"/><rect x="260" y="136" width="26" height="94" rx="13" fill="#F8FAFC" stroke="{GOLD}" stroke-width="7"/><rect x="294" y="152" width="26" height="80" rx="13" fill="#F8FAFC" stroke="{GOLD}" stroke-width="7"/><rect x="196" y="318" width="120" height="36" rx="10" fill="#C81E2B" stroke="{GOLD}" stroke-width="7"/>',
        "coi":            f'<circle cx="174" cy="212" r="24" fill="none" stroke="{GOLD}" stroke-width="11"/><path d="M 188 228 H 348 V 262 L 296 276 A 64 64 0 1 1 188 228 Z" fill="#E2E8F0" stroke="{GOLD}" stroke-width="9" stroke-linejoin="round"/><circle cx="242" cy="290" r="20" fill="#141413"/>',
        "cot-den":        f'<line x1="256" y1="214" x2="256" y2="368" stroke="#CBD5E1" stroke-width="16" stroke-linecap="round"/><rect x="156" y="154" width="200" height="72" rx="12" fill="#1E293B" stroke="{GOLD}" stroke-width="8"/><circle cx="192" cy="190" r="14" fill="#FEF08A"/><circle cx="236" cy="190" r="14" fill="#FEF08A"/><circle cx="276" cy="190" r="14" fill="#FEF08A"/><circle cx="320" cy="190" r="14" fill="#FEF08A"/>',
        "khan-soc":       f'<rect x="136" y="216" width="240" height="82" rx="18" fill="#C81E2B" stroke="{GOLD}" stroke-width="8"/><rect x="184" y="216" width="32" height="82" fill="#FFFFFF"/><rect x="296" y="216" width="32" height="82" fill="#141413"/>',
        "phao-khoi":      f'<circle cx="256" cy="176" r="46" fill="#FB7185" opacity="0.88"/><circle cx="216" cy="198" r="34" fill="#FDE047" opacity="0.82"/><circle cx="296" cy="198" r="34" fill="#F43F5E" opacity="0.82"/><rect x="218" y="238" width="76" height="122" rx="14" fill="#C81E2B" stroke="{GOLD}" stroke-width="9"/><rect x="218" y="276" width="76" height="28" fill="#FFFFFF"/>',
    }
    return wrap_skin_svg(state=state, base=felt, body=pins[variant], state_accent=GOLD)


def render_mu_chuong_trinh(variant: str, idx: int, state: str) -> str:
    num = None if variant == "hlv" else idx + 1
    news = '<rect x="122" y="102" width="268" height="308" rx="14" fill="#F4ECDA" stroke="#141413" stroke-width="9"/>'
    # Distinct 1990s risograph cover layout + silhouette per matchday programme issue!
    layouts = [
        '<rect x="122" y="102" width="268" height="54" fill="#141413"/><polygon points="122,356 390,308 390,410 122,410" fill="#C81E2B"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#C81E2B"/><rect x="122" y="146" width="54" height="264" fill="#141413" opacity="0.14"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#C81E2B"/><rect x="336" y="146" width="54" height="264" fill="#C81E2B" opacity="0.18"/>',
        '<polygon points="122,102 390,102 390,186 122,146" fill="#C81E2B"/><rect x="122" y="370" width="268" height="40" fill="#141413"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#141413"/><polygon points="122,146 390,226 390,264 122,184" fill="#C81E2B" opacity="0.22"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#C81E2B"/><rect x="142" y="160" width="228" height="232" fill="none" stroke="#C81E2B" stroke-width="8"/>',
        '<polygon points="122,102 256,102 186,410 122,410" fill="#C81E2B" opacity="0.22"/><rect x="122" y="102" width="268" height="44" fill="#C81E2B"/>',
        '<polygon points="256,102 390,102 390,410 326,410" fill="#141413" opacity="0.14"/><rect x="122" y="102" width="268" height="44" fill="#C81E2B"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#C81E2B"/><circle cx="256" cy="276" r="106" fill="#C81E2B" opacity="0.16"/>',
        '<rect x="122" y="102" width="268" height="44" fill="#141413"/><polygon points="122,256 256,162 390,256 390,296 256,202 122,296" fill="#C81E2B" opacity="0.24"/>',
        '<rect x="122" y="102" width="268" height="62" fill="#141413"/><rect x="122" y="366" width="268" height="44" fill="#C81E2B"/>',
    ]
    poses = [
        '<path d="M 196 248 L 138 192 M 316 248 L 374 192" stroke="#141413" stroke-width="20" stroke-linecap="round"/><circle cx="256" cy="154" r="22" fill="#FFFFFF" stroke="#141413" stroke-width="6"/>',
        '<path d="M 196 254 L 146 308 M 316 254 L 370 218" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 254 L 144 218 M 316 254 L 366 308" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 254 L 154 316 M 316 254 L 358 316" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 254 L 144 274 M 316 254 L 368 274" stroke="#141413" stroke-width="20" stroke-linecap="round"/><rect x="298" y="252" width="32" height="16" fill="#E6B83A" stroke="#141413" stroke-width="4"/>',
        '<path d="M 196 246 L 140 202 M 316 254 L 366 296" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 254 L 136 254 M 316 254 L 376 254" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 254 L 146 296 M 316 246 L 372 202" stroke="#141413" stroke-width="20" stroke-linecap="round"/>',
        '<path d="M 196 248 L 146 196 M 316 248 L 366 196" stroke="#141413" stroke-width="20" stroke-linecap="round"/><circle cx="348" cy="364" r="22" fill="#FFFFFF" stroke="#141413" stroke-width="6"/>',
        '<path d="M 196 254 L 140 242 M 316 254 L 372 266" stroke="#141413" stroke-width="20" stroke-linecap="round"/><circle cx="164" cy="364" r="22" fill="#FFFFFF" stroke="#141413" stroke-width="6"/>',
        '<rect x="316" y="254" width="52" height="68" rx="8" fill="#D8C6A0" stroke="#141413" stroke-width="6"/><line x1="328" y1="276" x2="356" y2="276" stroke="#C81E2B" stroke-width="5"/><line x1="328" y1="296" x2="356" y2="296" stroke="#141413" stroke-width="5"/>',
    ]
    shirt = "#141413" if variant in ("hlv", "cau-thu-1") else "#C81E2B"
    fig = (
        poses[idx % len(poses)]
        + f'<circle cx="256" cy="196" r="34" fill="#141413"/>'
        + f'<rect x="196" y="236" width="120" height="96" rx="14" fill="{shirt}" stroke="#141413" stroke-width="6"/>'
        + f'<rect x="206" y="332" width="100" height="48" fill="#FFFFFF" stroke="#141413" stroke-width="6"/>'
    )
    num_svg = dh.render_number_vector(num, 256.0, 286.0, 56.0, "#FFFFFF", "#141413", 7.0) if num is not None else ""
    return wrap_skin_svg(state=state, base=news + layouts[idx % len(layouts)], body=fig, number=num_svg, state_accent="#C81E2B")


# ===========================================================================
# Registry & Runner for all 9 Internal-Only Skins (148 manifest rows)
# ===========================================================================

INTERNAL_SKIN_DEFS: List[Dict] = [
    {"set": "s-vinyl", "title_vi": "Liên Minh Vinyl (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "3D vinyl sưu tầm siêu anh hùng nguyên bản (G-HERO, nội bộ)",
     "members": ["giap-loi-bo-giap-cong-nghe-teal-bac-loi-luc-giac", "khien-luc-giac-linh-sieu-cap-khien-luc-giac-xanh-reu-trang", "bua-bao-than-sam-chuy-da-sam-tim-bac", "cung-thu-ho-phach-cung-cam", "bong-dem-lam-diep-vien-kinh-visor-teal", "nguoi-khong-lo-da-khong-lo-da-cam-nham-thach", "luoi-luc-giac-hiep-si-nhao-lon-trang-cyan-day-luoi-nang-luong", "phap-su-rune-phap-su-vong-rune-vang-ao-cham", "chi-huy-truong-ao-khoac-trang-dai-tai-nghe", "android-ngoc-trai-nguoi-may-trang-loi-ho-phach"],
     "rep": "giap-loi-bo-giap-cong-nghe-teal-bac-loi-luc-giac", "fn": render_s_vinyl, "states": {}},
    {"set": "s-comic", "title_vi": "Thẻ Anh Hùng (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Thẻ truyện tranh halftone nguyên bản (G-HERO, nội bộ)",
     "members": ["giap-loi-bo-giap-cong-nghe-teal-bac-loi-luc-giac", "khien-luc-giac-linh-sieu-cap-khien-luc-giac-xanh-reu-trang", "bua-bao-than-sam-chuy-da-sam-tim-bac", "cung-thu-ho-phach-cung-cam", "bong-dem-lam-diep-vien-kinh-visor-teal", "nguoi-khong-lo-da-khong-lo-da-cam-nham-thach", "luoi-luc-giac-hiep-si-nhao-lon-trang-cyan-day-luoi-nang-luong", "phap-su-rune-phap-su-vong-rune-vang-ao-cham", "chi-huy-truong-ao-khoac-trang-dai-tai-nghe", "android-ngoc-trai-nguoi-may-trang-loi-ho-phach"],
     "rep": "giap-loi-bo-giap-cong-nghe-teal-bac-loi-luc-giac", "fn": render_s_comic, "states": {}},
    {"set": "s-emblem", "title_vi": "Huy Hiệu Ngực (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Huy hiệu hình học kim loại tối giản (G-HERO, nội bộ)",
     "members": ["giap-loi", "khien-luc-giac", "bua-bao", "cung-thu-ho-phach", "bong-dem-lam", "nguoi-khong-lo-da", "luoi-luc-giac", "phap-su-rune", "chi-huy-truong", "android-ngoc-trai"],
     "rep": "giap-loi", "fn": render_s_emblem, "states": {}},
    {"set": "w-chibi", "title_vi": "Học Viện Bốn Nhà (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "3D chibi đất sét 4 nhà tự sáng tác (G-WIZ, nội bộ)",
     "members": ["hieu-truong-rau-bac-ao-choang-sao", "thay-doc-duoc-binh-nghi-ngut", "co-thao-duoc-chau-cay-phep", "thay-phong-ve-khien-phep", "thu-thu-chong-sach-bay", "tam-thu-choi-bay-kinh-bao-ho", "huynh-truong-huy-hieu-ngoi-sao-so-tay", "thay-thien-van-kinh-vien-vong", "hoc-sinh-nam-nhat-mu-qua-kho", "nguoi-giu-ban-do-ban-do-phep"],
     "rep": "hieu-truong-rau-bac-ao-choang-sao", "fn": render_w_chibi, "states": {}},
    {"set": "w-grimoire", "title_vi": "Trang Sách Cổ (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Minh họa mực nâu nhũ vàng giấy da (G-WIZ, nội bộ)",
     "members": ["hieu-truong-rau-bac-ao-choang-sao", "thay-doc-duoc-binh-nghi-ngut", "co-thao-duoc-chau-cay-phep", "thay-phong-ve-khien-phep", "thu-thu-chong-sach-bay", "tam-thu-choi-bay-kinh-bao-ho", "huynh-truong-huy-hieu-ngoi-sao-so-tay", "thay-thien-van-kinh-vien-vong", "hoc-sinh-nam-nhat-mu-qua-kho", "nguoi-giu-ban-do-ban-do-phep"],
     "rep": "hieu-truong-rau-bac-ao-choang-sao", "fn": render_w_grimoire, "states": {}},
    {"set": "w-objects", "title_vi": "Kính Màu Phép Thuật (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Kính màu chì stained-glass đồ vật phép (G-WIZ, nội bộ)",
     "members": ["mu-phan-loai", "dua", "binh-doc-duoc", "sach-phep", "cau-pha-le", "choi-bay", "qua-cau-vang", "la-thu-phep", "thap-lau-dai", "ban-do-phep"],
     "rep": "mu-phan-loai", "fn": render_w_objects, "states": {}},
    {"set": "mu-quy-do", "title_vi": "Quỷ Nhỏ Vinyl (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Soft-vinyl chibi quỷ nhỏ áo đỏ ngực trống chỉ có số (G-MU, nội bộ)",
     "members": ["thu-mon", "hau-ve-phai", "hau-ve-trai", "tien-ve-phong-ngu", "trung-ve", "trung-ve-doi-truong", "tien-ve-kien-thiet", "canh-phai", "tien-ve-tan-cong", "tien-dao", "du-bi", "hlv"],
     "rep": "thu-mon", "fn": render_mu_quy_do, "states": {}},
    {"set": "mu-huy-hieu", "title_vi": "Huy Hiệu Khán Đài (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Pin men vàng + khăn cổ động trên nỉ đỏ (G-MU, nội bộ)",
     "members": ["dinh-ba", "mu-sung-quy", "ao-so-7", "cup-bac", "dong-ho-bam-gio", "giay-do", "gang-tay", "coi", "cot-den", "khan-soc", "phao-khoi"],
     "rep": "dinh-ba", "fn": render_mu_huy_hieu, "states": {}},
    {"set": "mu-chuong-trinh", "title_vi": "Chương Trình Trận Đấu (Nội bộ)", "ip_flag": "chi-dung-noi-bo", "style": "Riso đỏ-đen giấy báo thập niên 90 không mặt (G-MU, nội bộ)",
     "members": ["cau-thu-1", "cau-thu-2", "cau-thu-3", "cau-thu-4", "cau-thu-5", "cau-thu-6", "cau-thu-7", "cau-thu-8", "cau-thu-9", "cau-thu-10", "hlv"],
     "rep": "cau-thu-1", "fn": render_mu_chuong_trinh, "states": {}},
]


def produce_all_internal_skins(export_webp: bool = True) -> List[Dict]:
    notice = AVATARS_DIR / "internal-only" / "README-INTERNAL-ONLY.md"
    notice.parent.mkdir(parents=True, exist_ok=True)
    notice.write_text(
        "# CHỈ DÙNG NỘI BỘ — KHÔNG ĐÓNG GÓI PHÁT HÀNH\n\n"
        "9 bộ trong thư mục này (`s-vinyl`, `s-comic`, `s-emblem`, `w-chibi`, `w-grimoire`, `w-objects`, "
        "`mu-quy-do`, `mu-huy-hieu`, `mu-chuong-trinh`) có `ip_flag = chi-dung-noi-bo` theo Bible mục 9.\n\n"
        "- KHÔNG đưa vào build phát hành (`SkinRegistry.kt` loại trừ cứng tiền tố `mu-`, `s-`, `w-`).\n"
        "- Không dùng logo, huy hiệu CLB, thương hiệu, nhân vật hay người thật.\n",
        encoding="utf-8",
    )
    results = []
    for s in INTERNAL_SKIN_DEFS:
        res = produce_skin_set(
            set_slug=s["set"], title_vi=s["title_vi"], tier="seasonal",
            ip_flag="chi-dung-noi-bo", style_desc=s["style"], members=s["members"],
            rep_member=s["rep"], render_fn=s["fn"], state_notes=s["states"],
            export_webp=export_webp,
        )
        results.append(res)
        print(f"  [INTL] {s['set']:16s}: svgs={res['svg_count']} qa={res['qa_passed']}/{res['svg_count']} webps={res['webp_count']} ({res['webp_bytes']/1024:.0f}KB)", flush=True)
    return results
