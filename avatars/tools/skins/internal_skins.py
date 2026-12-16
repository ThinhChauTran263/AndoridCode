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

def render_w_chibi(variant: str, idx: int, state: str) -> str:
    robe, trim = WIZ_HOUSES[idx % 4]
    base = '<ellipse cx="256" cy="402" rx="92" ry="18" fill="#1E1B4B" opacity="0.22"/>'
    hat = f'<polygon points="154,186 256,88 358,186" fill="{robe}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/><ellipse cx="256" cy="188" rx="112" ry="22" fill="{robe}" stroke="{OUTLINE}" stroke-width="7"/><rect x="196" y="164" width="120" height="18" rx="6" fill="{trim}"/>'
    body = (
        f'<path d="M 164 388 L 194 252 H 318 L 348 388 Z" fill="{robe}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>'
        f'<path d="M 218 252 L 256 306 L 294 252" fill="none" stroke="{trim}" stroke-width="10" stroke-linecap="round"/>'
        f'<circle cx="256" cy="222" r="52" fill="#F7D7B5" stroke="{OUTLINE}" stroke-width="7"/>'
        + cute_eyes(256, 222, spread=20, r=7.5, col=OUTLINE, state=state)
    )
    wand = f'<line x1="330" y1="336" x2="386" y2="232" stroke="#78350F" stroke-width="11" stroke-linecap="round"/><polygon points="{star_pts(388, 226, 20, 8, 4)}" fill="#FDE047"/>'
    return wrap_skin_svg(state=state, base=base, body=body + hat, accessory=wand, state_accent=trim)


def render_w_grimoire(variant: str, idx: int, state: str) -> str:
    robe, trim = WIZ_HOUSES[idx % 4]
    page = (
        f'<rect x="122" y="102" width="268" height="308" rx="18" fill="#EFE2C4" stroke="#5C3D2E" stroke-width="9"/>'
        f'<path d="M 152 382 V 210 A 104 92 0 0 1 360 210 V 382 Z" fill="none" stroke="{GOLD}" stroke-width="7"/>'
    )
    portrait = (
        f'<polygon points="184,194 256,116 328,194" fill="#5C3D2E" stroke="{GOLD}" stroke-width="5"/>'
        f'<circle cx="256" cy="232" r="46" fill="#F6E9CE" stroke="#5C3D2E" stroke-width="6"/>'
        f'<path d="M 176 376 C 184 294 214 276 256 276 C 298 276 328 294 336 376 Z" fill="{robe}" stroke="{GOLD}" stroke-width="5"/>'
        + cute_eyes(256, 232, spread=18, r=6.5, col="#5C3D2E", state=state)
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
        "cau-pha-le":    f'<circle cx="256" cy="242" r="82" fill="#A78BFA" stroke="{lead}" stroke-width="9"/><rect x="196" y="324" width="120" height="36" rx="12" fill="{GOLD}" stroke="{lead}" stroke-width="8"/>',
        "qua-cau-vang":  f'<circle cx="256" cy="256" r="56" fill="{GOLD_LT}" stroke="{lead}" stroke-width="9"/><ellipse cx="256" cy="256" rx="112" ry="34" fill="none" stroke="{GOLD}" stroke-width="9"/>',
    }
    default_o = f'<rect x="184" y="176" width="144" height="176" rx="18" fill="{GOLD}" stroke="{lead}" stroke-width="9"/><polygon points="{star_pts(256, 264, 42, 16, 5)}" fill="#FFF7C2" stroke="{lead}" stroke-width="5"/>'
    return wrap_skin_svg(state=state, base=panel, body=objs.get(variant, default_o), state_accent=GOLD)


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
    # Original chibi red devil head (small curved horns, friendly glossy eyes, pointed tail)
    tail = f'<path d="M 320 342 Q 378 336 376 286" fill="none" stroke="#C81E2B" stroke-width="11" stroke-linecap="round"/><polygon points="376,266 392,294 360,294" fill="#C81E2B" stroke="{OUTLINE}" stroke-width="4.5"/>'
    body = (
        f'<rect x="192" y="246" width="128" height="106" rx="22" fill="{shirt_c}" stroke="{OUTLINE}" stroke-width="7"/>'
        f'<path d="M 226 246 Q 256 274 286 246" fill="none" stroke="#FFFFFF" stroke-width="11" stroke-linecap="round"/>'
        f'<rect x="200" y="348" width="112" height="44" rx="10" fill="{"#1E2228" if is_mgr else "#FFFFFF"}" stroke="{OUTLINE}" stroke-width="6.5"/>'
        f'<path d="M 196 150 Q 172 108 214 128 Z M 316 150 Q 340 108 298 128 Z" fill="#B91C1C" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<ellipse cx="256" cy="186" rx="66" ry="58" fill="#D92638" stroke="{OUTLINE}" stroke-width="7"/>'
        + cute_eyes(256, 186, spread=22, r=9.5, col="#141413", state=state)
    )
    # BLANK chest besides pure-vector shirt numeral (G-MU rule!)
    num_svg = dh.render_number_vector(num, cx=256.0, cy=300.0, height=58.0, fill="#FFFFFF", stroke=OUTLINE, stroke_width=8.0) if num is not None else ""
    acc = ""
    if variant == "trung-ve-doi-truong":
        acc = f'<rect x="308" y="268" width="28" height="16" rx="4" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4"/>'
    elif is_gk:
        acc = f'<circle cx="164" cy="296" r="24" fill="#39FF88" stroke="{OUTLINE}" stroke-width="6"/><circle cx="348" cy="296" r="24" fill="#39FF88" stroke="{OUTLINE}" stroke-width="6"/>'
    return wrap_skin_svg(state=state, base=base, body=tail + body, number=num_svg, accessory=acc, state_accent="#D92638")


def render_mu_huy_hieu(variant: str, idx: int, state: str) -> str:
    felt = f'<circle cx="256" cy="256" r="184" fill="#6B141D" stroke="{GOLD}" stroke-width="11"/>'
    if variant == "dinh-ba":
        pin = f'<path d="M 256 146 V 368 M 196 168 V 236 Q 256 266 316 236 V 168" fill="none" stroke="{GOLD}" stroke-width="18" stroke-linecap="round"/><polygon points="256,120 274,158 238,158" fill="{GOLD}"/>'
    elif variant == "ao-so-7":
        pin = f'<path d="M 196 156 L 136 192 L 156 254 L 186 240 V 356 H 326 V 240 L 356 254 L 376 192 L 316 156 Z" fill="#C81E2B" stroke="{GOLD}" stroke-width="9"/>' + dh.render_number_vector(7, 256.0, 266.0, 92.0, "#FFFFFF", OUTLINE, 10.0)
    elif variant == "cup-bac":
        pin = f'<path d="M 184 156 H 328 L 306 264 Q 256 292 206 264 Z M 242 276 H 270 V 336 H 242 Z M 200 336 H 312 V 364 H 200 Z" fill="#E2E8F0" stroke="{GOLD}" stroke-width="8"/>'
    elif variant == "khan-soc":
        pin = f'<rect x="136" y="216" width="240" height="82" rx="18" fill="#C81E2B" stroke="{GOLD}" stroke-width="8"/><rect x="184" y="216" width="32" height="82" fill="#FFFFFF"/><rect x="296" y="216" width="32" height="82" fill="#141413"/>'
    else:  # solid red boot (ZERO stripes/logos!), glove, whistle, stopwatch, helmet, floodlight, flare
        pin = f'<circle cx="256" cy="256" r="102" fill="#C81E2B" stroke="{GOLD}" stroke-width="11"/><polygon points="{star_pts(256, 256, 56, 26, 5)}" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5"/>'
    return wrap_skin_svg(state=state, base=felt, body=pin, state_accent=GOLD)


def render_mu_chuong_trinh(variant: str, idx: int, state: str) -> str:
    num = None if variant == "hlv" else idx + 1
    news = '<rect x="122" y="102" width="268" height="308" rx="14" fill="#F4ECDA" stroke="#141413" stroke-width="9"/>'
    stripes = '<rect x="122" y="102" width="268" height="44" fill="#C81E2B"/>'
    # Featureless retro risograph player figure + bold numeral (ZERO crests/logos!)
    fig = (
        f'<circle cx="256" cy="196" r="34" fill="#141413"/>'
        f'<rect x="196" y="236" width="120" height="96" rx="14" fill="{"#141413" if variant == "hlv" else "#C81E2B"}" stroke="#141413" stroke-width="6"/>'
        f'<rect x="206" y="332" width="100" height="48" fill="#FFFFFF" stroke="#141413" stroke-width="6"/>'
    )
    num_svg = dh.render_number_vector(num, 256.0, 286.0, 56.0, "#FFFFFF", "#141413", 7.0) if num is not None else ""
    return wrap_skin_svg(state=state, base=news + stripes, body=fig, number=num_svg, state_accent="#C81E2B")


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
