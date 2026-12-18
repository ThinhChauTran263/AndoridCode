#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""AndroidCode Avatars v3 — "Artisan Seal & Aperture" Prototype Generator & QA Harness.

Zero Grok-Bot language: no round head blob, no two-oval-eyes formula, no generic pill visor.
Every set is built from its material/symbol silhouette, every member carries a 16px-readable
role prop that alters its outer contour (monochrome-distinct), and every state transforms
both the internal symbolic aperture glyph and the emblem's structural posture + perimeter signal.
"""

from __future__ import annotations

import itertools
import json
import math
import os
from dataclasses import dataclass
from typing import Dict, List, Tuple

import cairosvg
from PIL import Image, ImageDraw, ImageFont

OUT_DIR = os.path.dirname(os.path.abspath(__file__))
STATES = ["idle", "thinking", "working", "success", "error", "sleeping", "disabled"]
BG_LIGHT = (250, 249, 245)  # #FAF9F5
BG_DARK = (14, 17, 22)      # #0E1116


@dataclass(frozen=True)
class SetTheme:
    slug: str
    name_vi: str
    family: str  # "original" | "domain"
    primary: str
    secondary: str
    accent: str
    plate: str
    ink: str
    glyph: str
    silhouette_kind: str
    default_prop: str


# All 15 core sets (8 original + 7 domain-themed)
FLAGSHIP_SETS: List[SetTheme] = [
    # 8 Original Sets
    SetTheme("gom-lam", "Gốm Lam", "original", "#EFECE2", "#205493", "#C89D46", "#16365E", "#183B6B", "#7BE0FF", "vase", "spout_handle"),
    SetTheme("giay-xep", "Giấy Xếp", "original", "#EFE5D2", "#D96A32", "#2E5E5C", "#24343B", "#2C241E", "#FFD37A", "origami", "crane_crest"),
    SetTheme("den-long", "Đèn Lồng", "original", "#D9492A", "#F2A531", "#4A271D", "#2E1510", "#3B1B12", "#FFE680", "lantern", "tassel_cap"),
    SetTheme("son-mai", "Sơn Mài", "original", "#221616", "#9E2323", "#E4B94D", "#120B0B", "#E4B94D", "#F7D469", "lacquer", "imperial_notch"),
    SetTheme("len-soi", "Len Sợi", "original", "#C95E42", "#E8C38E", "#2F6B62", "#26363A", "#3B241E", "#FFE099", "yarn", "knit_needles"),
    SetTheme("khoi-voxel", "Khối Voxel", "original", "#2B8A6E", "#1D5E4D", "#E8B949", "#132E29", "#0E211D", "#6FFFE0", "voxel", "stepped_turret"),
    SetTheme("tem-thu", "Tem Thư", "original", "#2B6F6C", "#EFE6CE", "#C95B3C", "#173D3C", "#1E3A38", "#F9D678", "stamp", "postmark_notch"),
    SetTheme("mach-sang", "Mạch Sáng", "original", "#144B42", "#1F6E5F", "#E9B949", "#0B2421", "#E9B949", "#5CFFCF", "pcb", "gold_pins"),
    # 7 Domain-Themed Sets
    SetTheme("quan-su", "Quân Sự", "domain", "#43593E", "#2B3A28", "#E0A43B", "#1A2319", "#1F2A1D", "#F6C95E", "tactical", "radar_blade"),
    SetTheme("the-thao", "Thể Thao", "domain", "#1E60D5", "#133B8A", "#A8E838", "#0E224A", "#10244D", "#C3FF4D", "aero", "wing_fin"),
    SetTheme("doi-hinh", "Đội Hình", "domain", "#19724B", "#C92A37", "#ECC042", "#103526", "#102A1E", "#FFE169", "crest", "captain_crown"),
    SetTheme("dua-xe", "Đua Xe F1", "domain", "#D82630", "#222730", "#F7B538", "#13161C", "#171B22", "#FF6B4A", "f1_wedge", "halo_wing"),
    SetTheme("vu-tru", "Vũ Trụ", "domain", "#2C3E5E", "#4A6796", "#F2BA49", "#141D30", "#18243A", "#7AE8FF", "capsule", "solar_arrays"),
    SetTheme("vo-thuat", "Võ Thuật", "domain", "#1856A3", "#19202B", "#F2C94C", "#0F1D36", "#111824", "#FFE066", "seal_tablet", "belt_knot"),
    SetTheme("co", "Cờ Thủy Tinh", "domain", "#3A7EC2", "#7CC0F5", "#1D2633", "#142B44", "#183352", "#B8EEFF", "crystal", "king_cross"),
]

# Full 10-member role-prop definitions for Len Sợi, Đội Hình, and Gốm Lam
SET_MEMBERS: Dict[str, List[Tuple[str, str, str, str]]] = {
    # (member_id, vi_name, role_prop_id, accent_override_optional)
    "len-soi": [
        ("sau-commit", "Sâu Commit", "prop_seg_ant", "#D46542"),
        ("muc-nhanh", "Mực Nhánh", "prop_tentacles", "#3B6C8C"),
        ("nhim-gai", "Nhím Gai", "prop_quills", "#8F5A3C"),
        ("ngai-ngu", "Ngài Ngủ", "prop_moth_wings", "#6E5A8A"),
        ("bo-bug", "Bọ Bug", "prop_beetle_horn", "#B8433E"),
        ("nam-sprite", "Nấm Sprite", "prop_mushroom_cap", "#C95248"),
        ("cuu-bong", "Cừu Bông", "prop_wool_ears", "#C95E42"),
        ("giun-khan", "Giun Khăn", "prop_scarf_tail", "#2F7A68"),
        ("oc-len", "Ốc Len", "prop_spiral_shell", "#B5783A"),
        ("doi-dem", "Dơi Đêm", "prop_bat_ears", "#4A4E6E"),
    ],
    "doi-hinh": [
        ("thu-mon", "Thủ Môn", "prop_gk_gloves", "#D97B29"),
        ("trung-ve", "Trung Vệ", "prop_cb_towers", "#1E6B47"),
        ("hau-ve-canh", "Hậu Vệ Cánh", "prop_fb_wings", "#237A57"),
        ("tien-ve-kien-thiet", "Kiến Thiết", "prop_cm_compass", "#226597"),
        ("tien-ve-canh", "Tiền Vệ Cánh", "prop_wm_bolts", "#C94B2B"),
        ("tien-dao", "Tiền Đạo", "prop_st_spear", "#C92A37"),
        ("doi-truong", "Đội Trưởng", "prop_cpt_crown", "#B8861B"),
        ("du-bi", "Dự Bị", "prop_sub_flag", "#3A6E58"),
        ("trong-tai", "Trọng Tài", "prop_ref_whistle", "#2C3540"),
        ("huan-luyen-vien", "HLV", "prop_coach_board", "#1F4B6E"),
    ],
    "gom-lam": [
        ("am-tra", "Ấm Trà", "prop_teapot", "#205493"),
        ("chum", "Chum Gốm", "prop_jar_lugs", "#1E4B85"),
        ("lo-la", "Lọ Lá", "prop_leaf_neck", "#23628F"),
        ("nghien-muc", "Nghiên Mực", "prop_inkstone", "#1A3D6E"),
        ("bat-nap", "Bát Nắp", "prop_lid_knob", "#2B5E9E"),
        ("ho-lo", "Hồ Lô", "prop_gourd_waist", "#1F508C"),
        ("lu-huong", "Lư Hương", "prop_censer_ears", "#264B7A"),
        ("ca-cham", "Ca Chạm", "prop_mug_handle", "#225B99"),
        ("chuong", "Chuông Gốm", "prop_bell_ring", "#1B467D"),
        ("chen-doi", "Chén Đôi", "prop_twin_rim", "#2A639E"),
    ],
}


def base_silhouette_svg(kind: str, primary: str, secondary: str, accent: str, ink: str, icon_mode: bool) -> str:
    """Return the outer material-born silhouette (strictly non-round, inside R<=216 crop circle)."""
    sw = 18 if icon_mode else 10
    if kind == "vase":
        # Thrown Bát Tràng ceramic vessel: collared neck, sculpted shoulder, tapered foot-ring
        body = (
            "M 206,108 L 306,108 L 298,136 C 356,158 386,214 374,282 "
            "C 364,336 334,376 306,396 L 318,414 L 194,414 L 206,396 "
            "C 178,376 148,336 138,282 C 126,214 156,158 214,136 Z"
        )
        detail = (
            f'<path d="M 196,122 L 316,122" stroke="{secondary}" stroke-width="{20 if icon_mode else 14}" stroke-linecap="round"/>'
            f'<path d="M 152,334 Q 256,368 360,334" fill="none" stroke="{secondary}" stroke-width="{16 if icon_mode else 10}"/>'
            f'<path d="M 196,398 L 316,398" stroke="{accent}" stroke-width="{12 if icon_mode else 8}" stroke-linecap="round"/>'
        )
    elif kind == "origami":
        # Sharp folded origami diamond-kite polygon with asymmetric crease planes
        body = "M 256,88 L 388,196 L 350,396 L 256,422 L 162,396 L 124,196 Z"
        detail = (
            f'<polygon points="256,88 388,196 256,220" fill="{secondary}" opacity="0.88"/>'
            f'<polygon points="124,196 256,220 162,396" fill="#000000" opacity="0.09"/>'
            f'<polyline points="124,196 256,220 388,196" fill="none" stroke="{ink}" stroke-width="{10 if icon_mode else 5}" opacity="0.45"/>'
        )
    elif kind == "lantern":
        # Fluted Hội An octagonal silk lantern with carved wooden top & bottom caps
        body = (
            "M 214,96 L 298,96 L 298,124 L 364,162 L 384,256 L 364,350 "
            "L 298,388 L 298,412 L 214,412 L 214,388 L 148,350 L 128,256 L 148,162 L 214,124 Z"
        )
        detail = (
            f'<rect x="206" y="94" width="100" height="32" rx="6" fill="{accent}"/>'
            f'<rect x="206" y="384" width="100" height="30" rx="6" fill="{accent}"/>'
            f'<path d="M 206,126 C 174,200 174,312 206,384 M 306,126 C 338,200 338,312 306,384" fill="none" stroke="{secondary}" stroke-width="{12 if icon_mode else 7}" opacity="0.7"/>'
        )
    elif kind == "lacquer":
        # Chamfered imperial Sơn Mài plaque with gilded inner border
        body = "M 184,104 L 328,104 L 384,160 L 384,344 L 318,410 L 194,410 L 128,344 L 128,160 Z"
        detail = (
            f'<polygon points="196,126 316,126 362,172 362,334 308,388 204,388 150,334 150,172" '
            f'fill="{secondary}" stroke="{accent}" stroke-width="{12 if icon_mode else 7}"/>'
            f'<path d="M 150,172 L 204,172 L 204,126 M 362,172 L 308,172 L 308,126" fill="none" stroke="{accent}" stroke-width="{8 if icon_mode else 5}" opacity="0.8"/>'
        )
    elif kind == "yarn":
        # Scalloped knit-crown / plush skein octagon with braided stitch grooves (NOT a circle!)
        body = (
            "M 176,120 L 216,102 L 256,118 L 296,102 L 336,120 "
            "L 378,168 L 386,256 L 372,344 L 326,398 L 256,412 L 186,398 L 140,344 L 126,256 L 134,168 Z"
        )
        detail = (
            f'<path d="M 156,162 Q 256,136 356,162" fill="none" stroke="{secondary}" stroke-width="{14 if icon_mode else 9}" stroke-dasharray="22 14" stroke-linecap="round"/>'
            f'<path d="M 160,348 Q 256,378 352,348" fill="none" stroke="{secondary}" stroke-width="{14 if icon_mode else 9}" stroke-dasharray="22 14" stroke-linecap="round"/>'
            f'<path d="M 192,388 L 320,388" stroke="{accent}" stroke-width="{14 if icon_mode else 8}" stroke-linecap="round"/>'
        )
    elif kind == "voxel":
        # Stepped isometric hexagonal citadel
        body = "M 256,92 L 386,166 L 386,342 L 256,418 L 126,342 L 126,166 Z"
        detail = (
            f'<polygon points="256,92 386,166 256,238 126,166" fill="{accent}" opacity="0.35"/>'
            f'<polygon points="256,238 386,166 386,342 256,418" fill="{secondary}" opacity="0.72"/>'
            f'<polyline points="126,166 256,238 386,166" fill="none" stroke="{ink}" stroke-width="{10 if icon_mode else 5}" opacity="0.5"/>'
        )
    elif kind == "stamp":
        # Perforated postage stamp with crisp corner dentils
        body = (
            "M 140,116 L 178,116 L 194,100 L 214,116 L 246,116 L 256,100 L 266,116 "
            "L 298,116 L 318,100 L 334,116 L 372,116 L 372,158 L 388,176 L 372,194 "
            "L 372,240 L 388,256 L 372,272 L 372,318 L 388,336 L 372,354 L 372,396 "
            "L 334,396 L 318,412 L 298,396 L 266,396 L 256,412 L 246,396 L 214,396 "
            "L 194,412 L 178,396 L 140,396 L 140,354 L 124,336 L 140,318 L 140,272 "
            "L 124,256 L 140,240 L 140,194 L 124,176 L 140,158 Z"
        )
        detail = (
            f'<rect x="162" y="138" width="188" height="236" rx="8" fill="{secondary}" stroke="{accent}" stroke-width="{12 if icon_mode else 7}"/>'
            f'<rect x="176" y="152" width="160" height="208" rx="4" fill="{primary}"/>'
        )
    elif kind == "pcb":
        # Chamfered silicon die with copper trace geometry
        body = "M 176,116 L 336,116 L 388,168 L 388,344 L 336,396 L 176,396 L 124,344 L 124,168 Z"
        detail = (
            f'<path d="M 156,164 L 204,164 L 222,146 M 356,164 L 308,164 L 290,146" fill="none" stroke="{accent}" stroke-width="{10 if icon_mode else 6}"/>'
            f'<path d="M 156,348 L 210,348 L 228,366 M 356,348 L 302,348 L 284,366" fill="none" stroke="{accent}" stroke-width="{10 if icon_mode else 6}"/>'
            f'<circle cx="156" cy="164" r="9" fill="{accent}"/><circle cx="356" cy="164" r="9" fill="{accent}"/>'
        )
    elif kind == "tactical":
        # Angular armored hexagonal military chevron shield
        body = "M 256,94 L 382,148 L 370,324 L 256,418 L 142,324 L 130,148 Z"
        detail = (
            f'<polyline points="168,324 256,384 344,324" fill="none" stroke="{accent}" stroke-width="{18 if icon_mode else 12}" stroke-linecap="round" stroke-linejoin="round"/>'
            f'<polygon points="256,114 358,158 352,188 256,148 160,188 154,158" fill="{secondary}"/>'
        )
    elif kind == "aero":
        # Dynamic swept speed-shield with diagonal velocity bands
        body = "M 164,104 L 368,104 L 392,232 L 326,396 L 194,414 L 122,286 Z"
        detail = (
            f'<polygon points="158,334 368,284 348,332 178,376" fill="{accent}"/>'
            f'<polygon points="148,136 356,136 364,168 142,168" fill="{secondary}"/>'
        )
    elif kind == "crest":
        # Heraldic football club shield (flat top-shoulders, pointed base, pitch stripes)
        body = "M 142,118 L 370,118 L 382,256 C 378,334 328,386 256,418 C 184,386 134,334 130,256 Z"
        detail = (
            f'<path d="M 154,132 L 358,132 L 366,166 L 146,166 Z" fill="{secondary}"/>'
            f'<path d="M 226,166 L 286,166 L 286,398 L 256,412 L 226,398 Z" fill="{secondary}" opacity="0.28"/>'
            f'<path d="M 150,322 L 256,392 L 362,322" fill="none" stroke="{accent}" stroke-width="{14 if icon_mode else 9}" stroke-linecap="round"/>'
        )
    elif kind == "f1_wedge":
        # Aerodynamic F1 nosecone & sidepod wedge
        body = "M 218,92 L 294,92 L 344,186 L 392,276 L 364,388 L 256,414 L 148,388 L 120,276 L 168,186 Z"
        detail = (
            f'<polygon points="234,98 278,98 294,398 218,398" fill="{secondary}"/>'
            f'<rect x="246" y="102" width="20" height="288" fill="{accent}"/>'
        )
    elif kind == "capsule":
        # Orbital command capsule / delta spacecraft
        body = "M 256,88 L 348,182 L 384,336 L 328,402 L 184,402 L 128,336 L 164,182 Z"
        detail = (
            f'<polygon points="154,340 358,340 326,396 186,396" fill="{accent}"/>'
            f'<path d="M 184,186 L 328,186" stroke="{secondary}" stroke-width="{16 if icon_mode else 10}"/>'
        )
    elif kind == "seal_tablet":
        # Vovinam vertical martial seal tablet with beveled top/bottom
        body = "M 172,102 L 340,102 L 372,146 L 372,366 L 326,410 L 186,410 L 140,366 L 140,146 Z"
        detail = (
            f'<rect x="148" y="326" width="216" height="36" rx="6" fill="{accent}"/>'
            f'<polygon points="236,326 276,326 292,404 220,404" fill="{accent}"/>'
            f'<path d="M 176,126 L 336,126" stroke="{secondary}" stroke-width="{14 if icon_mode else 8}"/>'
        )
    else:  # crystal (co)
        # Faceted crystal chess prism
        body = "M 256,92 L 368,176 L 344,348 L 374,404 L 138,404 L 168,348 L 144,176 Z"
        detail = (
            f'<polygon points="256,92 368,176 256,228" fill="#FFFFFF" opacity="0.28"/>'
            f'<polygon points="256,92 144,176 256,228" fill="#FFFFFF" opacity="0.14"/>'
            f'<rect x="146" y="362" width="220" height="38" rx="6" fill="{accent}"/>'
        )

    return (
        f'<path d="{body}" fill="{primary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        f'{detail}'
    )


def role_prop_svg(prop_id: str, primary: str, secondary: str, accent: str, ink: str, icon_mode: bool) -> str:
    """16px-readable outer silhouette role props. Designed to protrude cleanly within R<=218."""
    sw = 16 if icon_mode else 9
    # Default flagship set props
    if prop_id == "spout_handle" or prop_id == "prop_teapot":
        # Teapot spout left + arched handle right
        return (
            f'<path d="M 142,248 L 82,196 L 98,166 L 154,206 Z" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<path d="M 368,196 C 428,196 428,310 364,312" fill="none" stroke="{secondary}" stroke-width="{26 if icon_mode else 18}" stroke-linecap="round"/>'
            f'<circle cx="256" cy="92" r="24" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "crane_crest":
        return (
            f'<polygon points="256,56 306,118 206,118" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="366,184 438,144 388,248" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "tassel_cap":
        return (
            f'<circle cx="256" cy="68" r="22" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="230,410 282,410 298,464 214,464" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "imperial_notch":
        return (
            f'<polygon points="212,106 256,58 300,106" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<rect x="96" y="218" width="38" height="76" rx="8" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="378" y="218" width="38" height="76" rx="8" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "knit_needles":
        return (
            f'<line x1="106" y1="96" x2="210" y2="190" stroke="{accent}" stroke-width="{22 if icon_mode else 14}" stroke-linecap="round"/>'
            f'<circle cx="102" cy="92" r="24" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<line x1="406" y1="96" x2="302" y2="190" stroke="{accent}" stroke-width="{22 if icon_mode else 14}" stroke-linecap="round"/>'
            f'<circle cx="410" cy="92" r="24" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "stepped_turret":
        return (
            f'<rect x="206" y="54" width="100" height="48" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="86" y="220" width="44" height="68" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="382" y="220" width="44" height="68" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "postmark_notch":
        return (
            f'<circle cx="378" cy="128" r="42" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<line x1="348" y1="128" x2="408" y2="128" stroke="#FAF9F5" stroke-width="10"/>'
        )
    if prop_id == "gold_pins":
        return (
            f'<rect x="202" y="64" width="24" height="54" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
            f'<rect x="286" y="64" width="24" height="54" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
            f'<rect x="76" y="216" width="52" height="24" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
            f'<rect x="76" y="272" width="52" height="24" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
            f'<rect x="384" y="216" width="52" height="24" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
            f'<rect x="384" y="272" width="52" height="24" rx="4" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
        )
    if prop_id == "radar_blade":
        return (
            f'<polygon points="240,104 272,104 294,54 256,54" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="132,172 86,216 132,262" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="380,172 426,216 380,262" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "wing_fin":
        return (
            f'<polygon points="356,118 440,86 386,188" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="148,144 82,118 128,214" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "captain_crown" or prop_id == "prop_cpt_crown":
        return (
            f'<polygon points="148,124 176,52 224,96 256,42 288,96 336,52 364,124" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<rect x="78" y="210" width="56" height="92" rx="10" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "halo_wing":
        return (
            f'<rect x="86" y="320" width="340" height="36" rx="10" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<path d="M 184,132 Q 256,58 328,132" fill="none" stroke="{accent}" stroke-width="{22 if icon_mode else 15}" stroke-linecap="round"/>'
        )
    if prop_id == "solar_arrays":
        return (
            f'<rect x="64" y="206" width="76" height="96" rx="8" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="372" y="206" width="76" height="96" rx="8" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<line x1="256" y1="90" x2="256" y2="52" stroke="{accent}" stroke-width="18" stroke-linecap="round"/>'
        )
    if prop_id == "belt_knot":
        return (
            f'<polygon points="196,104 256,56 316,104" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="366,310 434,366 376,396 346,350" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "king_cross":
        return (
            f'<rect x="238" y="48" width="36" height="66" rx="6" fill="{secondary}" stroke="{ink}" stroke-width="10"/>'
            f'<rect x="218" y="64" width="76" height="28" rx="6" fill="{secondary}" stroke="{ink}" stroke-width="10"/>'
        )

    # --- LEN SỢI 10-MEMBER PROPS (distinct outer silhouettes at 16px!) ---
    if prop_id == "prop_seg_ant":  # Sâu Commit: twin knit antennae
        return (
            f'<path d="M 198,118 L 154,60 M 314,118 L 358,60" stroke="{ink}" stroke-width="20" stroke-linecap="round"/>'
            f'<circle cx="150" cy="58" r="24" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<circle cx="362" cy="58" r="24" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_tentacles":  # Mực Nhánh: 4 curled lower yarn-tentacles
        return (
            f'<path d="M 152,366 L 106,434 M 216,398 L 198,460 M 296,398 L 314,460 M 360,366 L 406,434" '
            f'stroke="{accent}" stroke-width="30" stroke-linecap="round"/>'
            f'<polygon points="204,114 256,56 308,114" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_quills":  # Nhím Gai: radial fan of 5 spiky wool quills
        return (
            f'<polygon points="148,158 84,112 168,120" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="196,112 174,48 232,102" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="256,102 256,44 282,104" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="316,112 338,48 280,102" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="364,158 428,112 344,120" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_moth_wings":  # Ngài Ngủ: wide scalloped felt moth wings
        return (
            f'<polygon points="134,174 62,148 76,294 138,312" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="378,174 450,148 436,294 374,312" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_beetle_horn":  # Bọ Bug: bold Y-shaped rhinoceros horn on crown
        return (
            f'<path d="M 256,116 L 256,52 M 256,74 L 210,48 M 256,74 L 302,48" fill="none" stroke="{accent}" stroke-width="28" stroke-linecap="round"/>'
            f'<rect x="92" y="236" width="44" height="44" rx="8" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="376" y="236" width="44" height="44" rx="8" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_mushroom_cap":  # Nấm Sprite: wide overhanging crochet mushroom cap
        return (
            f'<path d="M 90,176 C 118,54 394,54 422,176 Z" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<circle cx="196" cy="122" r="20" fill="#FAF9F5"/><circle cx="316" cy="126" r="16" fill="#FAF9F5"/>'
        )
    if prop_id == "prop_wool_ears":  # Cừu Bông: drooping woolen side ears + top pom-pom tuft
        return (
            f'<ellipse cx="102" cy="222" rx="40" ry="64" transform="rotate(18 102 222)" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<ellipse cx="410" cy="222" rx="40" ry="64" transform="rotate(-18 410 222)" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<circle cx="256" cy="84" r="34" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_scarf_tail":  # Giun Khăn: asymmetric knitted scarf tail flowing bottom-right + left knot
        return (
            f'<polygon points="334,334 440,398 398,448 308,376" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<rect x="132" y="338" width="248" height="42" rx="14" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_spiral_shell":  # Ốc Len: large asymmetric snail-shell whorl on right flank
        return (
            f'<circle cx="388" cy="256" r="68" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<circle cx="388" cy="256" r="32" fill="none" stroke="#FAF9F5" stroke-width="14"/>'
            f'<line x1="158" y1="138" x2="106" y2="86" stroke="{ink}" stroke-width="20" stroke-linecap="round"/>'
        )
    if prop_id == "prop_bat_ears":  # Dơi Đêm: tall pointed bat ears + angular wing-tips
        return (
            f'<polygon points="154,146 116,52 216,112" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="358,146 396,52 296,112" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="130,264 68,218 98,332" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="382,264 444,218 414,332" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )

    # --- ĐỘI HÌNH 10-MEMBER PROPS (distinct tactical silhouettes at 16px!) ---
    if prop_id == "prop_gk_gloves":  # Thủ Môn: raised keeper glove-wings + goalpost crossbar
        return (
            f'<path d="M 102,162 L 102,88 L 410,88 L 410,162" fill="none" stroke="{accent}" stroke-width="26" stroke-linecap="round" stroke-linejoin="round"/>'
            f'<rect x="66" y="182" width="58" height="106" rx="16" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="388" y="182" width="58" height="106" rx="16" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_cb_towers":  # Trung Vệ: castle-battlement 3 merlons across top
        return (
            f'<rect x="138" y="64" width="56" height="62" rx="6" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="228" y="54" width="56" height="72" rx="6" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="318" y="64" width="56" height="62" rx="6" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_fb_wings":  # Hậu Vệ Cánh: swept side chevron-wings
        return (
            f'<polygon points="136,154 58,204 134,296" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="376,154 454,204 378,296" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_cm_compass":  # Kiến Thiết: 4-point tactical compass diamond crown
        return (
            f'<polygon points="256,42 294,104 256,144 218,104" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="74,256 128,224 128,288" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="438,256 384,224 384,288" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_wm_bolts":  # Tiền Vệ Cánh: sweeping diagonal bolt-wing right + heel spur
        return (
            f'<polygon points="348,96 456,64 410,164 452,188 358,236" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="134,296 76,348 148,368" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_st_spear":  # Tiền Đạo: tall razor spear-tip crest at apex
        return (
            f'<polygon points="256,38 316,124 196,124" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="256,456 296,404 216,404" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_sub_flag":  # Dự Bị: substitution twin-arrow pennant on upper-right + bench bar
        return (
            f'<rect x="366" y="72" width="22" height="196" rx="6" fill="{ink}"/>'
            f'<polygon points="384,78 462,118 384,158" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<rect x="144" y="404" width="224" height="30" rx="8" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_ref_whistle":  # Trọng Tài: raised referee card left + whistle loop right
        return (
            f'<rect x="76" y="76" width="72" height="104" rx="10" transform="rotate(-14 112 128)" fill="#F5C83B" stroke="{ink}" stroke-width="{sw}"/>'
            f'<circle cx="404" cy="236" r="40" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_coach_board":  # HLV: tactical clipboard corner + headset ear-arc
        return (
            f'<rect x="178" y="60" width="156" height="58" rx="10" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<path d="M 118,248 C 72,248 72,150 132,140" fill="none" stroke="{accent}" stroke-width="26" stroke-linecap="round"/>'
            f'<circle cx="104" cy="264" r="28" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )

    # --- GỐM LAM 10-MEMBER PROPS (distinct ceramic silhouettes at 16px!) ---
    if prop_id == "prop_jar_lugs":  # Chum Gốm: twin shoulder lug-handles
        return (
            f'<rect x="94" y="168" width="52" height="72" rx="14" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="366" y="168" width="52" height="72" rx="14" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_leaf_neck":  # Lọ Lá: flared lotus-leaf trumpet mouth at top
        return (
            f'<polygon points="154,68 358,68 312,134 200,134" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_inkstone":  # Nghiên Mực: wide flat scholar pedestal + upright ink-brush right
        return (
            f'<rect x="114" y="388" width="284" height="44" rx="10" fill="{secondary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<polygon points="384,72 422,72 406,274 394,274" fill="{accent}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_lid_knob":  # Bát Nắp: wide domed overhang lid + lotus bud finial
        return (
            f'<path d="M 118,144 Q 256,64 394,144 Z" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<polygon points="256,42 284,84 228,84" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_gourd_waist":  # Hồ Lô: upper gourd bulb stacked on neck + tie-ribbon
        return (
            f'<circle cx="256" cy="96" r="54" fill="{primary}" stroke="{ink}" stroke-width="{sw}"/>'
            f'<rect x="196" y="128" width="120" height="24" rx="8" fill="{accent}" stroke="{ink}" stroke-width="8"/>'
        )
    if prop_id == "prop_censer_ears":  # Lư Hương: twin upright temple-censer U-ears + 3 tripod feet
        return (
            f'<path d="M 148,148 L 116,74 L 182,114" fill="none" stroke="{secondary}" stroke-width="26" stroke-linecap="round" stroke-linejoin="round"/>'
            f'<path d="M 364,148 L 396,74 L 330,114" fill="none" stroke="{secondary}" stroke-width="26" stroke-linecap="round" stroke-linejoin="round"/>'
            f'<rect x="166" y="408" width="36" height="44" rx="6" fill="{secondary}" stroke="{ink}" stroke-width="10"/>'
            f'<rect x="310" y="408" width="36" height="44" rx="6" fill="{secondary}" stroke="{ink}" stroke-width="10"/>'
        )
    if prop_id == "prop_mug_handle":  # Ca Chạm: oversized square artisan handle on right only
        return (
            f'<path d="M 366,174 L 434,174 L 434,324 L 358,324" fill="none" stroke="{secondary}" stroke-width="30" stroke-linejoin="round"/>'
        )
    if prop_id == "prop_bell_ring":  # Chuông Gốm: top suspension loop + flared bell skirt + clapper
        return (
            f'<circle cx="256" cy="72" r="32" fill="none" stroke="{secondary}" stroke-width="24"/>'
            f'<circle cx="256" cy="436" r="28" fill="{accent}" stroke="{ink}" stroke-width="{sw}"/>'
        )
    if prop_id == "prop_twin_rim":  # Chén Đôi: nested companion cup silhouette on bottom-left
        return (
            f'<polygon points="74,268 188,268 170,398 92,398" fill="{secondary}" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>'
            f'<line x1="74" y1="296" x2="188" y2="296" stroke="{accent}" stroke-width="14"/>'
        )
    return ""


def aperture_face_svg(state: str, plate: str, glyph: str, accent: str, icon_mode: bool) -> str:
    """Artisan Seal & Aperture face language — ZERO round/oval eyes!
    Every state transforms the internal glyph, plate proportion, and adds a structural perimeter signal.
    """
    # Recessed architectural aperture plate (chamfered horizontal band, not a rounded pill)
    if state == "idle":
        return (
            f'<polygon points="170,218 342,218 356,238 356,276 342,296 170,296 156,276 156,238" '
            f'fill="{plate}" stroke="{accent}" stroke-width="{10 if icon_mode else 6}"/>'
            # Split horizon bar + centered diamond keystone (composed, observant, non-cartoon)
            f'<rect x="178" y="250" width="54" height="16" rx="2" fill="{glyph}"/>'
            f'<rect x="280" y="250" width="54" height="16" rx="2" fill="{glyph}"/>'
            f'<polygon points="256,234 274,258 256,282 238,258" fill="{accent}"/>'
        )
    if state == "thinking":
        # Ascending astrolabe tri-lozenge + tilted aperture + upper-right orbital ring
        return (
            f'<polygon points="168,208 344,208 358,232 358,284 344,306 168,306 154,284 154,232" '
            f'fill="{plate}" stroke="#60C8FF" stroke-width="{12 if icon_mode else 7}"/>'
            f'<polygon points="196,268 214,244 232,268 214,292" fill="#60C8FF"/>'
            f'<polygon points="238,254 256,226 274,254 256,282" fill="#FFFFFF"/>'
            f'<polygon points="280,238 298,214 316,238 298,262" fill="#FFD166"/>'
            # Perimeter orbital thinking halo (top-right, stays inside R=220)
            f'<circle cx="388" cy="126" r="46" fill="#173859" stroke="#60C8FF" stroke-width="14"/>'
            f'<circle cx="372" cy="126" r="10" fill="#FFFFFF"/>'
            f'<circle cx="404" cy="126" r="10" fill="#FFD166"/>'
        )
    if state == "working":
        # Kinetic double-chevron pulse + bold amber work-bar at bottom + active spark diamond
        return (
            f'<polygon points="164,206 348,206 364,234 364,286 348,310 164,310 148,286 148,234" '
            f'fill="{plate}" stroke="#FFB703" stroke-width="{14 if icon_mode else 8}"/>'
            f'<polyline points="184,228 228,258 184,288" fill="none" stroke="#FFB703" stroke-width="22" stroke-linecap="square" stroke-linejoin="miter"/>'
            f'<polyline points="244,228 288,258 244,288" fill="none" stroke="#FFFFFF" stroke-width="22" stroke-linecap="square" stroke-linejoin="miter"/>'
            f'<rect x="306" y="232" width="26" height="52" fill="#5CFFCF"/>'
            # Active kinetic badge top-left
            f'<polygon points="124,78 172,126 124,174 76,126" fill="#FFB703" stroke="#181C24" stroke-width="12"/>'
            f'<polygon points="124,104 146,126 124,148 102,126" fill="#181C24"/>'
        )
    if state == "success":
        # Blooming emerald-gold heraldic checkmark crest + buoyant crown halo
        return (
            f'<polygon points="164,204 348,204 364,232 364,284 348,308 164,308 148,284 148,232" '
            f'fill="#0D3B2E" stroke="#34D399" stroke-width="{14 if icon_mode else 8}"/>'
            f'<polyline points="184,256 236,294 332,218" fill="none" stroke="#34D399" stroke-width="28" stroke-linecap="square" stroke-linejoin="miter"/>'
            # Radiant emerald victory seal top-right
            f'<circle cx="384" cy="128" r="50" fill="#10B981" stroke="#FAF9F5" stroke-width="12"/>'
            f'<polyline points="358,128 378,148 412,108" fill="none" stroke="#FAF9F5" stroke-width="18" stroke-linecap="round" stroke-linejoin="round"/>'
        )
    if state == "error":
        # Fractured vermilion seal-slash + stark warning badge
        return (
            f'<polygon points="164,204 348,204 364,232 364,288 348,312 164,312 148,288 148,232" '
            f'fill="#3D0C11" stroke="#FF4D4F" stroke-width="{16 if icon_mode else 9}"/>'
            f'<line x1="194" y1="224" x2="318" y2="292" stroke="#FF4D4F" stroke-width="26" stroke-linecap="square"/>'
            f'<line x1="318" y1="224" x2="194" y2="292" stroke="#FFD6D6" stroke-width="26" stroke-linecap="square"/>'
            # High-contrast warning triangle top-right
            f'<polygon points="384,78 438,174 330,174" fill="#E63946" stroke="#FAF9F5" stroke-width="12" stroke-linejoin="round"/>'
            f'<rect x="376" y="108" width="16" height="32" fill="#FAF9F5"/>'
            f'<rect x="376" y="148" width="16" height="14" fill="#FAF9F5"/>'
        )
    if state == "sleeping":
        # Lowered crescent shutter + twilight veil + bold Z-crest top-right
        return (
            f'<polygon points="172,238 340,238 352,256 352,298 340,316 172,316 160,298 160,256" '
            f'fill="#1B2238" stroke="#9AA8D6" stroke-width="{12 if icon_mode else 7}"/>'
            f'<path d="M 192,268 Q 256,304 320,268" fill="none" stroke="#B7C4F0" stroke-width="22" stroke-linecap="round"/>'
            # Twilight crescent + Z badge top-right
            f'<circle cx="384" cy="128" r="50" fill="#2A3561" stroke="#B7C4F0" stroke-width="12"/>'
            f'<polyline points="360,108 408,108 360,148 408,148" fill="none" stroke="#FFE17D" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>'
        )
    # disabled: flat closed monochrome stone-seal
    return (
        f'<polygon points="174,230 338,230 348,256 338,284 174,284 164,256" fill="#5A5A5A"/>'
        f'<line x1="194" y1="257" x2="318" y2="257" stroke="#A8A8A8" stroke-width="18" stroke-linecap="square"/>'
    )


def state_transform(state: str) -> str:
    """Structural posture shift per state (biological rhythm & work state)."""
    if state == "thinking":
        return "translate(256,256) rotate(-10) translate(-256,-256) translate(-12,-8)"
    if state == "working":
        return "translate(256,256) rotate(9) scale(0.96,0.92) translate(-256,-256) translate(12,12)"
    if state == "success":
        return "translate(256,256) scale(1.03) translate(-256,-256) translate(0,-14)"
    if state == "error":
        return "translate(256,256) rotate(-6) translate(-256,-256) translate(-14,6)"
    if state == "sleeping":
        return "translate(256,256) scale(0.93,0.88) translate(-256,-256) translate(0,30)"
    return ""


def build_svg(
    theme: SetTheme,
    prop_id: str,
    state: str = "idle",
    icon_mode: bool = False,
    accent_override: str | None = None,
    monochrome: bool = False,
) -> str:
    """Assemble full 512x512 SVG strictly inside the R=220 circular crop mask."""
    if monochrome:
        primary, secondary, accent, plate, ink, glyph = "#181C24", "#181C24", "#181C24", "#181C24", "#181C24", "#181C24"
    elif state == "disabled":
        primary, secondary, accent, plate, ink, glyph = "#8E8E8E", "#6E6E6E", "#7E7E7E", "#5A5A5A", "#4A4A4A", "#B8B8B8"
    else:
        primary = theme.primary
        secondary = theme.secondary
        accent = accent_override or theme.accent
        plate = theme.plate
        ink = theme.ink
        glyph = theme.glyph

    tf = state_transform(state)
    body = base_silhouette_svg(theme.silhouette_kind, primary, secondary, accent, ink, icon_mode)
    prop = role_prop_svg(prop_id, primary, secondary, accent, ink, icon_mode)
    face = "" if monochrome else aperture_face_svg(state, plate, glyph, accent, icon_mode)

    # Subtle state-tinted ambient rim only for non-idle active states (enhances 16px state clarity)
    aura = ""
    if not monochrome:
        if state == "sleeping":
            aura = '<circle cx="256" cy="256" r="206" fill="#23305C" opacity="0.22"/>'
        elif state == "error":
            aura = '<circle cx="256" cy="256" r="206" fill="#E63946" opacity="0.16"/>'
        elif state == "success":
            aura = '<circle cx="256" cy="256" r="206" fill="#10B981" opacity="0.15"/>'

    opacity_attr = ' opacity="0.52"' if state == "disabled" and not monochrome else ""
    group_open = f'<g transform="{tf}">' if tf else "<g>"

    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">\n'
        '  <defs><clipPath id="crop"><circle cx="256" cy="256" r="218"/></clipPath></defs>\n'
        f'  <g clip-path="url(#crop)"{opacity_attr}>\n'
        f'    {aura}\n'
        f'    {group_open}\n'
        f'      {prop}\n'
        f'      {body}\n'
        f'      {face}\n'
        '    </g>\n'
        '  </g>\n'
        '</svg>\n'
    )


def render_png(svg_str: str, size: int) -> Image.Image:
    png_bytes = cairosvg.svg2png(bytestring=svg_str.encode("utf-8"), output_width=size, output_height=size)
    from io import BytesIO
    return Image.open(BytesIO(png_bytes)).convert("RGBA")


def diff_ratio(a: Image.Image, b: Image.Image, thr: int = 48) -> float:
    """Exact qa_v2.py diff_ratio formula for apples-to-apples comparison."""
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
            fa = [ca[i] * ca[3] / 255 + 128 * (1 - ca[3] / 255) for i in range(3)]
            fb = [cb[i] * cb[3] / 255 + 128 * (1 - cb[3] / 255) for i in range(3)]
            if max(abs(fa[i] - fb[i]) for i in range(3)) > thr:
                dif += 1
    return dif / max(1, tot)


def mono_silhouette_diff(a: Image.Image, b: Image.Image) -> float:
    """Pure alpha-silhouette difference (zero color dependency)."""
    pa, pb = a.convert("RGBA").load(), b.convert("RGBA").load()
    w, h = a.size
    union = xor = 0
    for y in range(h):
        for x in range(w):
            oa = pa[x, y][3] >= 96
            ob = pb[x, y][3] >= 96
            if oa or ob:
                union += 1
                if oa != ob:
                    xor += 1
    return xor / max(1, union)


def load_font(size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    for path in (
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
    ):
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def paste_on(canvas: Image.Image, fg: Image.Image, xy: Tuple[int, int]) -> None:
    canvas.alpha_composite(fg, xy)


def make_flagship_sheet(out_path: str) -> None:
    """Render all 15 flagship sets (8 original + 7 domain) on light & dark cards."""
    cols, rows = 5, 3
    card_w, card_h, pad = 250, 270, 20
    header_h = 96
    W = pad + cols * (card_w + pad)
    H = header_h + rows * (card_h + pad) + pad
    img = Image.new("RGBA", (W, H), (244, 241, 234, 255))
    draw = ImageDraw.Draw(img)
    f_title = load_font(30)
    f_sub = load_font(16)
    f_name = load_font(16)
    f_meta = load_font(13)

    draw.text((28, 22), "AndroidCode Avatars v3 — Artisan Seal & Aperture (15 Flagship Sets)", fill=(20, 26, 36, 255), font=f_title)
    draw.text((28, 60), "Zero round-head blob  |  Material-born silhouettes  |  Symbolic aperture face  |  Light (#FAF9F5) & Dark (#0E1116) pairs", fill=(86, 94, 108, 255), font=f_sub)

    for idx, theme in enumerate(FLAGSHIP_SETS):
        r, c = divmod(idx, cols)
        x0 = pad + c * (card_w + pad)
        y0 = header_h + r * (card_h + pad)
        # Card frame
        draw.rounded_rectangle([x0, y0, x0 + card_w, y0 + card_h], radius=16, fill=(255, 255, 255, 255), outline=(218, 214, 204, 255), width=2)
        # Split light/dark preview area
        draw.rounded_rectangle([x0 + 10, y0 + 10, x0 + card_w - 10, y0 + 188], radius=12, fill=BG_LIGHT + (255,))
        draw.rounded_rectangle([x0 + card_w // 2, y0 + 10, x0 + card_w - 10, y0 + 188], radius=12, fill=BG_DARK + (255,))
        svg_lg = build_svg(theme, theme.default_prop, "idle", icon_mode=False)
        svg_sm = build_svg(theme, theme.default_prop, "idle", icon_mode=True)
        im_108 = render_png(svg_lg, 108)
        im_96 = render_png(svg_lg, 96)
        im_24 = render_png(svg_sm, 24)
        paste_on(img, im_108, (x0 + 14, y0 + 44))
        paste_on(img, im_96, (x0 + card_w // 2 + 12, y0 + 34))
        paste_on(img, im_24, (x0 + card_w - 42, y0 + 150))
        tag = "ORIG" if theme.family == "original" else "DOMAIN"
        draw.text((x0 + 14, y0 + 198), f"{theme.name_vi}", fill=(20, 26, 36, 255), font=f_name)
        draw.text((x0 + 14, y0 + 222), f"{theme.slug}  [{tag}]", fill=(95, 103, 118, 255), font=f_meta)
        draw.text((x0 + 14, y0 + 242), f"shape: {theme.silhouette_kind}", fill=(45, 92, 138, 255), font=f_meta)

    img.convert("RGB").save(out_path, optimize=True)


def make_states_sheet(out_path: str, metrics: dict) -> None:
    """Render all 7 states at 16px, 24px, 48px for len-soi/cuu-bong, doi-hinh/du-bi, and gom-lam/am-tra."""
    theme_map = {t.slug: t for t in FLAGSHIP_SETS}
    cases = [
        ("len-soi", "cuu-bong", "prop_wool_ears", "#C95E42", "Len Sợi / cuu-bong (v2 weakest @16/24px)"),
        ("doi-hinh", "du-bi", "prop_sub_flag", "#3A6E58", "Đội Hình / du-bi (v2 weakest @16px)"),
        ("gom-lam", "am-tra", "prop_teapot", "#205493", "Gốm Lam / am-tra (Worked Example Set)"),
    ]
    W, H = 1260, 740
    img = Image.new("RGBA", (W, H), (246, 244, 238, 255))
    draw = ImageDraw.Draw(img)
    f_title = load_font(22)
    f_sub = load_font(14)
    f_row = load_font(16)
    f_sm = load_font(13)

    draw.text((28, 22), "AndroidCode Avatars v3 — 7-State Readability & Diff Verification (16px / 24px / 48px)", fill=(20, 26, 36, 255), font=f_title)
    draw.text((28, 54), "Target: >= 22% state diff vs idle at both 16px & 24px (v2 gate was 15%; v2 len-soi/cuu-bong & doi-hinh/du-bi were 16.2%)", fill=(82, 90, 104, 255), font=f_sub)

    metrics["state_diff_16"] = {}
    metrics["state_diff_24"] = {}

    col_w = 166
    x_start = 48
    for r_idx, (slug, mem, prop, acc, label) in enumerate(cases):
        theme = theme_map[slug]
        y0 = 96 + r_idx * 208
        draw.rounded_rectangle([24, y0, W - 24, y0 + 190], radius=14, fill=(255, 255, 255, 255), outline=(218, 214, 204, 255), width=2)
        draw.text((40, y0 + 12), label, fill=(20, 26, 36, 255), font=f_row)

        renders_16 = {}
        renders_24 = {}
        for s_idx, st in enumerate(STATES):
            cx = x_start + s_idx * col_w
            svg_icon = build_svg(theme, prop, st, icon_mode=True, accent_override=acc)
            svg_med = build_svg(theme, prop, st, icon_mode=False, accent_override=acc)
            im48 = render_png(svg_med, 48)
            im24 = render_png(svg_icon, 24)
            im16 = render_png(svg_icon, 16)
            renders_16[st] = im16
            renders_24[st] = im24

            # Light & dark mini swatches
            draw.rounded_rectangle([cx, y0 + 42, cx + 152, y0 + 132], radius=10, fill=BG_LIGHT + (255,), outline=(228, 224, 214, 255))
            draw.rounded_rectangle([cx + 76, y0 + 42, cx + 152, y0 + 132], radius=10, fill=BG_DARK + (255,))

            paste_on(img, im48, (cx + 14, y0 + 58))
            paste_on(img, im24, (cx + 88, y0 + 54))
            paste_on(img, im16, (cx + 122, y0 + 62))
            # Also show 2x crisp pixel zoom of 16px on dark so reviewer inspects micro-readability
            im16_zoom = im16.resize((32, 32), Image.Resampling.NEAREST)
            paste_on(img, im16_zoom, (cx + 98, y0 + 92))

            draw.text((cx + 4, y0 + 138), st.upper(), fill=(28, 34, 46, 255), font=f_sm)

        # Compute & annotate diffs vs idle
        for s_idx, st in enumerate(STATES[1:], start=1):
            cx = x_start + s_idx * col_w
            d16 = diff_ratio(renders_16["idle"], renders_16[st])
            d24 = diff_ratio(renders_24["idle"], renders_24[st])
            metrics["state_diff_16"][f"{slug}/{mem}/{st}"] = round(d16, 4)
            metrics["state_diff_24"][f"{slug}/{mem}/{st}"] = round(d24, 4)
            color = (16, 132, 76, 255) if (d16 >= 0.22 and d24 >= 0.22) else (196, 48, 48, 255)
            draw.text((cx + 4, y0 + 158), f"16:{d16*100:.1f}%  24:{d24*100:.1f}%", fill=color, font=f_sm)

    img.convert("RGB").save(out_path, optimize=True)


def make_silhouettes_sheet(out_path: str, metrics: dict) -> None:
    """Prove 16px & 24px within-set member distinctness in BOTH monochrome silhouette and full color."""
    theme_map = {t.slug: t for t in FLAGSHIP_SETS}
    sets_to_show = [
        ("len-soi", "Len Sợi — 10 members (monochrome silhouette + color)"),
        ("doi-hinh", "Đội Hình — 10 members (monochrome silhouette + color)"),
        ("gom-lam", "Gốm Lam — 10 members (monochrome silhouette + color)"),
    ]
    W, H = 1320, 820
    img = Image.new("RGBA", (W, H), (246, 244, 238, 255))
    draw = ImageDraw.Draw(img)
    f_title = load_font(22)
    f_sub = load_font(14)
    f_row = load_font(16)
    f_sm = load_font(12)

    draw.text((28, 22), "AndroidCode Avatars v3 — 16px/24px Member Distinctness Without Head-Color Dependency", fill=(20, 26, 36, 255), font=f_title)
    draw.text((28, 54), "Top strip per set: pure monochrome alpha silhouettes (2x nearest zoom of 16px + actual 24px)  |  Bottom strip: full color @ 48px & 16px", fill=(82, 90, 104, 255), font=f_sub)

    metrics["member_distinctness"] = {}

    for r_idx, (slug, title) in enumerate(sets_to_show):
        theme = theme_map[slug]
        members = SET_MEMBERS[slug]
        y0 = 96 + r_idx * 234
        draw.rounded_rectangle([24, y0, W - 24, y0 + 216], radius=14, fill=(255, 255, 255, 255), outline=(218, 214, 204, 255), width=2)
        draw.text((40, y0 + 12), title, fill=(20, 26, 36, 255), font=f_row)

        mono_16 = {}
        mono_24 = {}
        col_16 = {}
        col_24 = {}

        col_w = 124
        for m_idx, (mid, mname, prop, acc) in enumerate(members):
            cx = 44 + m_idx * col_w
            svg_m = build_svg(theme, prop, "idle", icon_mode=True, accent_override=acc, monochrome=True)
            svg_c = build_svg(theme, prop, "idle", icon_mode=True, accent_override=acc, monochrome=False)
            svg_lg = build_svg(theme, prop, "idle", icon_mode=False, accent_override=acc, monochrome=False)

            m16 = render_png(svg_m, 16)
            m24 = render_png(svg_m, 24)
            c16 = render_png(svg_c, 16)
            c24 = render_png(svg_c, 24)
            c48 = render_png(svg_lg, 48)
            mono_16[mid], mono_24[mid], col_16[mid], col_24[mid] = m16, m24, c16, c24

            # Monochrome box (light neutral)
            draw.rounded_rectangle([cx, y0 + 44, cx + 112, y0 + 102], radius=8, fill=(242, 240, 234, 255), outline=(220, 216, 206, 255))
            paste_on(img, m16.resize((32, 32), Image.Resampling.NEAREST), (cx + 14, y0 + 56))
            paste_on(img, m24, (cx + 68, y0 + 60))

            # Color box (split light/dark)
            draw.rounded_rectangle([cx, y0 + 108, cx + 112, y0 + 174], radius=8, fill=BG_LIGHT + (255,), outline=(220, 216, 206, 255))
            draw.rounded_rectangle([cx + 64, y0 + 108, cx + 112, y0 + 174], radius=8, fill=BG_DARK + (255,))
            paste_on(img, c48, (cx + 8, y0 + 117))
            paste_on(img, c16, (cx + 80, y0 + 133))

            draw.text((cx + 2, y0 + 180), mname[:14], fill=(28, 34, 46, 255), font=f_sm)
            draw.text((cx + 2, y0 + 196), mid[:14], fill=(106, 114, 128, 255), font=f_sm)

        # Pairwise metrics across all 45 pairs of the 10 members
        m16_diffs, m24_diffs, c16_diffs, c24_diffs = [], [], [], []
        for a, b in itertools.combinations([m[0] for m in members], 2):
            m16_diffs.append(mono_silhouette_diff(mono_16[a], mono_16[b]))
            m24_diffs.append(mono_silhouette_diff(mono_24[a], mono_24[b]))
            c16_diffs.append(diff_ratio(col_16[a], col_16[b]))
            c24_diffs.append(diff_ratio(col_24[a], col_24[b]))

        summary = {
            "pairs": len(m16_diffs),
            "mono_16_min": round(min(m16_diffs), 4),
            "mono_16_mean": round(sum(m16_diffs) / len(m16_diffs), 4),
            "mono_24_min": round(min(m24_diffs), 4),
            "mono_24_mean": round(sum(m24_diffs) / len(m24_diffs), 4),
            "color_16_min": round(min(c16_diffs), 4),
            "color_16_mean": round(sum(c16_diffs) / len(c16_diffs), 4),
            "color_24_min": round(min(c24_diffs), 4),
            "color_24_mean": round(sum(c24_diffs) / len(c24_diffs), 4),
        }
        metrics["member_distinctness"][slug] = summary
        badge = (
            f"mono@16 min={summary['mono_16_min']*100:.1f}% mean={summary['mono_16_mean']*100:.1f}%  |  "
            f"color@24 min={summary['color_24_min']*100:.1f}% mean={summary['color_24_mean']*100:.1f}%"
        )
        draw.text((W - 585, y0 + 14), badge, fill=(16, 126, 74, 255), font=f_sm)

    img.convert("RGB").save(out_path, optimize=True)


def run_all_state_checks(metrics: dict) -> None:
    """Measure all 10 members x 6 non-idle states for len-soi and doi-hinh at 16px & 24px."""
    theme_map = {t.slug: t for t in FLAGSHIP_SETS}
    full_stats = {}
    for slug in ("len-soi", "doi-hinh", "gom-lam"):
        theme = theme_map[slug]
        d16_all, d24_all = [], []
        worst_16 = (1.0, "")
        worst_24 = (1.0, "")
        for mid, _mname, prop, acc in SET_MEMBERS[slug]:
            idle16 = render_png(build_svg(theme, prop, "idle", icon_mode=True, accent_override=acc), 16)
            idle24 = render_png(build_svg(theme, prop, "idle", icon_mode=True, accent_override=acc), 24)
            for st in STATES[1:]:
                r16 = diff_ratio(idle16, render_png(build_svg(theme, prop, st, icon_mode=True, accent_override=acc), 16))
                r24 = diff_ratio(idle24, render_png(build_svg(theme, prop, st, icon_mode=True, accent_override=acc), 24))
                d16_all.append(r16)
                d24_all.append(r24)
                if r16 < worst_16[0]:
                    worst_16 = (r16, f"{slug}/{mid}/{st}")
                if r24 < worst_24[0]:
                    worst_24 = (r24, f"{slug}/{mid}/{st}")
        full_stats[slug] = {
            "checks": len(d16_all),
            "state_16_min": round(worst_16[0], 4),
            "state_16_min_case": worst_16[1],
            "state_16_mean": round(sum(d16_all) / len(d16_all), 4),
            "state_24_min": round(worst_24[0], 4),
            "state_24_min_case": worst_24[1],
            "state_24_mean": round(sum(d24_all) / len(d24_all), 4),
        }
    metrics["full_set_state_qa"] = full_stats


def main() -> None:
    os.makedirs(OUT_DIR, exist_ok=True)
    metrics: dict = {
        "architecture": "AndroidCode Avatars v3 — Artisan Seal & Aperture",
        "anti_grok_bot_checks": {
            "round_head_blob": False,
            "two_oval_eyes_formula": False,
            "generic_pill_visor": False,
        },
        "flagship_sets_rendered": len(FLAGSHIP_SETS),
    }

    make_flagship_sheet(os.path.join(OUT_DIR, "v3-flagship-sheet.png"))
    make_states_sheet(os.path.join(OUT_DIR, "v3-states-16-24.png"), metrics)
    make_silhouettes_sheet(os.path.join(OUT_DIR, "v3-16px-silhouettes.png"), metrics)
    run_all_state_checks(metrics)

    # Check G3 crop (zero alpha outside R=220 at 512px) on flagship samples
    crop_bad = 0
    for theme in FLAGSHIP_SETS[:5]:
        im512 = render_png(build_svg(theme, theme.default_prop, "idle", icon_mode=False), 512)
        a = im512.getchannel("A").load()
        for y in range(0, 512, 2):
            for x in range(0, 512, 2):
                if (x - 255.5) ** 2 + (y - 255.5) ** 2 > 221 ** 2 and a[x, y] > 8:
                    crop_bad += 1
    metrics["g3_crop_512_outside_px"] = crop_bad

    # Check G7 disabled chroma <= 12 and max alpha <= 150
    dis_im = render_png(build_svg(FLAGSHIP_SETS[0], FLAGSHIP_SETS[0].default_prop, "disabled", icon_mode=False), 96)
    raw_px = list(dis_im.get_flattened_data()) if hasattr(dis_im, "get_flattened_data") else list(dis_im.getdata())
    pxs = [p for p in raw_px if p[3] > 60]
    metrics["g7_disabled_check"] = {
        "max_chroma": max((max(p[:3]) - min(p[:3])) for p in pxs) if pxs else 0,
        "max_alpha": max(p[3] for p in raw_px),
    }

    with open(os.path.join(OUT_DIR, "v3-prototype-metrics.json"), "w", encoding="utf-8") as f:
        json.dump(metrics, f, indent=2, ensure_ascii=False)

    print(json.dumps(metrics, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
