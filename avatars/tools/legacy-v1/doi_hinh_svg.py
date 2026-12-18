#!/usr/bin/env python3
"""
Pure-vector SVG generator for AndroidCode Core Avatar System: Đội Hình (Table Football XI).

Strict compliance with AndroidCode-Avatar-Production-Bible.md:
- Master canvas: 512x512, safe margin 48px ([48..464]), crop circle diameter 440px (R=220 around 256,256).
- Base placed at y ~ 432..448 (fits strictly inside safe margin and crop circle).
- Pure vector SVG only: NO <image>, NO <text>, NO <filter> or CSS filter.
- Standard layer IDs: base, body, jersey, pattern, number, accessory, detail, evo-placeholder.
- Zero external fonts, zero logos/crests/flags/real people.
"""

from __future__ import annotations
import json
import math
from pathlib import Path
from typing import Dict, List, Optional, Tuple
from svg_animator import inject_svg_animation

# ---------------------------------------------------------------------------
# Color tokens & palettes (loaded verbatim from Bible / tokens)
# ---------------------------------------------------------------------------

PALETTES: List[Tuple[str, str, str]] = [
    ("san-ho-kem",      "#FF7F6E", "#FFF1D6"),  # 0
    ("teal-den",        "#1F9EA8", "#161A1D"),  # 1
    ("tim-nhat-trang",  "#B9A3E3", "#FFFFFF"),  # 2
    ("mu-tat-navy",     "#D9B54A", "#1C2A4A"),  # 3
    ("do-trang",        "#D7263D", "#FFFFFF"),  # 4
    ("xanh-la-trang",   "#2E9E5B", "#FFFFFF"),  # 5
    ("cam-than",        "#F28C28", "#2B2B2B"),  # 6
    ("hong-xam",        "#F06CA8", "#3A3F47"),  # 7
    ("lam-vang",        "#2F6FD6", "#F2C94C"),  # 8
    ("den-vang",        "#1B1B1B", "#E0B84C"),  # 9
    ("bac-ha-navy",     "#7FD3B0", "#1C2A4A"),  # 10
    ("do-ruou-kem",     "#8E2F45", "#F3E9D2"),  # 11
    ("xanh-troi-trang", "#5AB0F2", "#FFFFFF"),  # 12
    ("tim-dam-vang",    "#5B3FA6", "#F2C94C"),  # 13
    ("xam-cam",         "#6C757D", "#FF8A3D"),  # 14
    ("nau-kem",         "#8B5E3C", "#F3E9D2"),  # 15
]

BASES: List[Tuple[str, str]] = [
    ("xanh-ni", "#2E7D32"),  # 0
    ("xam",     "#6C757D"),  # 1
    ("than",    "#2B2B2B"),  # 2
    ("cat",     "#D8C6A0"),  # 3
    ("navy",    "#1C2A4A"),  # 4
    ("do-sam",  "#7A1F2B"),  # 5
    ("trang",   "#F5F5F0"),  # 6
    ("tim",     "#5B3FA6"),  # 7
]

STATE_RING_LIGHT: Dict[str, str] = {
    "idle":     "#9AA0A6",
    "thinking": "#F2B53C",
    "working":  "#2F6FD6",
    "success":  "#2E9E5B",
    "error":    "#D7263D",
    "sleeping": "#B8BCC2",
}

STATE_RING_DARK: Dict[str, str] = {
    "idle":     "#8B949E",
    "thinking": "#FFD166",
    "working":  "#58A6FF",
    "success":  "#3FB950",
    "error":    "#FF6B6B",
    "sleeping": "#6E7681",
}

OUTLINE = "#1A1D24"
RIM_LIGHT = "#D8DFE8"
SKIN_BASE = "#F4E5D2"
SKIN_SHADE = "#DEC4A4"
SKIN_LEG = "#EAD4BA"
GLOVE_NEON = "#39FF88"
GLOVE_DARK = "#17B85A"
GOLD = "#FFD54A"
GOLD_DARK = "#C9961A"
BOOT_DARK = "#22262E"
BOOT_MID = "#3B4250"

# Canonical lineup showcase specs for the 10 GĐ1 core members (vibrant, distinct palettes & patterns)
CORE_MEMBERS: List[Dict] = [
    {
        "variant": "thu-mon",
        "name_vi": "Thủ Môn",
        "role": "security",
        "palette": 9,          # den-vang (dark keeper kit with neon gloves!)
        "pattern": "plain",
        "number": 1,
        "accessory": "gang-thu-mon",
        "base": 0,             # xanh-ni
        "shorts": "#1E2228",
        "socks": "#2E9E5B",
    },
    {
        "variant": "trung-ve",
        "name_vi": "Trung Vệ",
        "role": "guardrail",
        "palette": 4,          # do-trang
        "pattern": "pinstripes",
        "number": 5,
        "accessory": "khong",
        "base": 4,             # navy
        "shorts": "#1E2228",
        "socks": "#D7263D",
    },
    {
        "variant": "hau-ve-canh",
        "name_vi": "Hậu Vệ Cánh",
        "role": "qa",
        "palette": 12,         # xanh-troi-trang
        "pattern": "plain",
        "number": 2,
        "accessory": "tat-soc",
        "base": 3,             # cat
        "shorts": "#1C2A4A",
        "socks": "#5AB0F2",
    },
    {
        "variant": "tien-ve-kien-thiet",
        "name_vi": "Tiền Vệ Kiến Thiết",
        "role": "planner",
        "palette": 1,          # teal-den
        "pattern": "hoops",
        "number": 8,
        "accessory": "bong-duoi-chan",
        "base": 7,             # tim
        "shorts": "#161A1D",
        "socks": "#1F9EA8",
    },
    {
        "variant": "tien-ve-canh",
        "name_vi": "Tiền Vệ Cánh",
        "role": "frontend",
        "palette": 2,          # tim-nhat-trang
        "pattern": "sash",
        "number": 7,
        "accessory": "bang-deo-tay",
        "base": 1,             # xam
        "shorts": "#5B3FA6",
        "socks": "#B9A3E3",
    },
    {
        "variant": "tien-dao",
        "name_vi": "Tiền Đạo",
        "role": "deployer",
        "palette": 3,          # mu-tat-navy
        "pattern": "halves",
        "number": 9,
        "accessory": "bong-duoi-chan",
        "base": 5,             # do-sam
        "shorts": "#1C2A4A",
        "socks": "#D9B54A",
    },
    {
        "variant": "doi-truong",
        "name_vi": "Đội Trưởng",
        "role": "lead",
        "palette": 5,          # xanh-la-trang
        "pattern": "chevron",
        "number": 6,
        "accessory": "bang-doi-truong",
        "base": 5,             # do-sam
        "shorts": "#1B5E37",
        "socks": "#2E9E5B",
    },
    {
        "variant": "du-bi",
        "name_vi": "Dự Bị",
        "role": "subagent",
        "palette": 0,          # san-ho-kem
        "pattern": "plain",
        "number": 12,
        "accessory": "khong",
        "base": 1,             # xam
        "shorts": "#FFF1D6",
        "socks": "#FF7F6E",
    },
    {
        "variant": "trong-tai",
        "name_vi": "Trọng Tài",
        "role": "reviewer",
        "palette": 9,          # special ref kit
        "pattern": "plain",
        "number": None,
        "accessory": "coi",
        "base": 2,             # than
        "shorts": "#1B1F26",
        "socks": "#1B1F26",
        "special": "referee",
    },
    {
        "variant": "huan-luyen-vien",
        "name_vi": "Huấn Luyện Viên",
        "role": "pm",
        "palette": 14,         # special coach coat
        "pattern": "plain",
        "number": None,
        "accessory": "khong",
        "base": 3,             # cat
        "shorts": "#262C36",
        "socks": "#262C36",
        "special": "coach",
    },
]

# Extra 4 figures from the 14-figure grammar (component library completeness)
EXTRA_FIGURES: List[Dict] = [
    {
        "variant": "tien-ve-phong-ngu",
        "name_vi": "Tiền Vệ Phòng Ngự",
        "role": "coder",
        "palette": 8,          # lam-vang
        "pattern": "pinstripes",
        "number": 4,
        "accessory": "bong-duoi-chan",
        "base": 4,
        "shorts": "#1C2A4A",
        "socks": "#2F6FD6",
    },
    {
        "variant": "tien-ve-tan-cong",
        "name_vi": "Tiền Vệ Tấn Công",
        "role": "architect",
        "palette": 13,         # tim-dam-vang
        "pattern": "chevron",
        "number": 10,
        "accessory": "bong-duoi-chan",
        "base": 7,
        "shorts": "#3C2775",
        "socks": "#5B3FA6",
    },
    {
        "variant": "tro-ly-trong-tai",
        "name_vi": "Trợ Lý Trọng Tài",
        "role": "monitor",
        "palette": 9,
        "pattern": "plain",
        "number": None,
        "accessory": "khong",
        "base": 0,
        "shorts": "#1E2228",
        "socks": "#1E2228",
        "special": "assistant-ref",
    },
    {
        "variant": "tro-ly-hlv",
        "name_vi": "Trợ Lý HLV",
        "role": "researcher",
        "palette": 14,
        "pattern": "plain",
        "number": None,
        "accessory": "khong",
        "base": 4,
        "shorts": "#262C36",
        "socks": "#262C36",
        "special": "assistant-coach",
    },
]

STATES = ["idle", "thinking", "working", "success", "error", "sleeping"]


# ---------------------------------------------------------------------------
# Color utilities
# ---------------------------------------------------------------------------

def hex_to_rgb(h: str) -> Tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def rgb_to_hex(r: int, g: int, b: int) -> str:
    return f"#{max(0, min(255, r)):02X}{max(0, min(255, g)):02X}{max(0, min(255, b)):02X}"


def shade(h: str, factor: float) -> str:
    """Multiply RGB by factor (<1 darkens, >1 lightens toward white)."""
    r, g, b = hex_to_rgb(h)
    if factor >= 1.0:
        t = factor - 1.0
        r = int(r + (255 - r) * t)
        g = int(g + (255 - g) * t)
        b = int(b + (255 - b) * t)
    else:
        r = int(r * factor)
        g = int(g * factor)
        b = int(b * factor)
    return rgb_to_hex(r, g, b)


def desaturate(h: str, amount: float) -> str:
    """Blend hex toward neutral luminance gray (amount in 0..1)."""
    r, g, b = hex_to_rgb(h)
    lum = int(0.299 * r + 0.587 * g + 0.114 * b)
    r = int(r * (1 - amount) + lum * amount)
    g = int(g * (1 - amount) + lum * amount)
    b = int(b * (1 - amount) + lum * amount)
    return rgb_to_hex(r, g, b)


def rel_luminance(h: str) -> float:
    def lin(c: int) -> float:
        s = c / 255.0
        return s / 12.92 if s <= 0.03928 else ((s + 0.055) / 1.055) ** 2.4
    r, g, b = hex_to_rgb(h)
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def contrast_ratio(h1: str, h2: str) -> float:
    l1, l2 = rel_luminance(h1), rel_luminance(h2)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def best_number_colors(jersey_hex: str) -> Tuple[str, str]:
    """Return (fill, outline) for shirt number achieving >= 4.5:1 contrast."""
    c_white = contrast_ratio(jersey_hex, "#FFFFFF")
    c_dark = contrast_ratio(jersey_hex, "#14171F")
    if c_white >= c_dark:
        return "#FFFFFF", "#14171F"
    return "#14171F", "#FFFFFF"


# ---------------------------------------------------------------------------
# Pure-vector athletic block jersey digits 0..9 (100x140 unit box, NO <text>!)
# Thick geometric sports-jersey strokes designed for crystal readability at 24dp.
# ---------------------------------------------------------------------------

DIGIT_PATHS: Dict[str, str] = {
    # Each path defined in [0..100] x [0..140], evenodd-safe closed paths
    "0": (
        "M 20 0 H 80 L 100 20 V 120 L 80 140 H 20 L 0 120 V 20 Z "
        "M 32 28 V 112 H 68 V 28 Z"
    ),
    "1": (
        "M 36 0 H 72 V 112 H 94 V 140 H 12 V 112 H 38 V 34 L 14 48 V 18 Z"
    ),
    "2": (
        "M 8 22 L 24 0 H 78 L 96 20 V 56 L 78 78 L 40 112 H 96 V 140 H 6 V 110 "
        "L 64 56 V 28 H 36 V 44 H 8 Z"
    ),
    "3": (
        "M 8 0 H 80 L 98 18 V 54 L 82 68 L 98 84 V 122 L 80 140 H 8 V 112 H 66 "
        "V 82 H 34 V 56 H 66 V 28 H 8 Z"
    ),
    "4": (
        "M 56 0 H 86 V 82 H 100 V 108 H 86 V 140 H 56 V 108 H 2 V 82 L 48 0 Z "
        "M 56 34 L 30 82 H 56 Z"
    ),
    "5": (
        "M 8 0 H 94 V 28 H 36 V 54 H 78 L 96 72 V 122 L 78 140 H 8 V 112 H 66 "
        "V 82 H 8 Z"
    ),
    "6": (
        "M 22 0 H 92 V 28 H 34 V 56 H 78 L 96 74 V 122 L 78 140 H 22 L 4 122 V 18 Z "
        "M 34 82 V 112 H 66 V 82 Z"
    ),
    "7": (
        "M 6 0 H 96 V 28 L 54 140 H 20 L 62 28 H 6 Z"
    ),
    "8": (
        "M 20 0 H 80 L 96 16 V 54 L 82 68 L 96 84 V 124 L 80 140 H 20 L 4 124 "
        "V 84 L 18 68 L 4 54 V 16 Z "
        "M 34 26 V 54 H 66 V 26 Z "
        "M 34 82 V 114 H 66 V 82 Z"
    ),
    "9": (
        "M 22 0 H 78 L 96 18 V 122 L 78 140 H 8 V 112 H 66 V 84 H 22 L 4 66 V 18 Z "
        "M 34 28 V 58 H 66 V 28 Z"
    ),
}


def render_number_vector(
    number: Optional[int],
    cx: float,
    cy: float,
    height: float,
    fill: str,
    stroke: str,
    stroke_width: float = 10.0,
) -> str:
    """Render 1- or 2-digit number using pure vector paths (drawn twice for rock-solid outline)."""
    if number is None:
        return ""
    s = str(number)
    scale = height / 140.0
    digit_w = 100.0 * scale
    gap = 14.0 * scale if len(s) > 1 else 0.0
    # Slightly tighten 2-digit numbers so they stay cleanly inside the jersey chest
    if len(s) == 2:
        scale_x = scale * 0.86
        digit_w = 100.0 * scale_x
        gap = 10.0 * scale
    else:
        scale_x = scale
    total_w = len(s) * digit_w + (len(s) - 1) * gap
    start_x = cx - total_w / 2.0
    top_y = cy - height / 2.0

    # Outline pass first, then clean fill pass (no paint-order dependency!)
    sw_local = stroke_width / scale_x
    out_parts = []
    fill_parts = []
    for idx, ch in enumerate(s):
        d = DIGIT_PATHS[ch]
        tx = start_x + idx * (digit_w + gap)
        tf = f"translate({tx:.2f},{top_y:.2f}) scale({scale_x:.4f},{scale:.4f})"
        out_parts.append(
            f'<path d="{d}" transform="{tf}" fill="{stroke}" fill-rule="evenodd" '
            f'stroke="{stroke}" stroke-width="{sw_local:.2f}" stroke-linejoin="round"/>'
        )
        fill_parts.append(
            f'<path d="{d}" transform="{tf}" fill="{fill}" fill-rule="evenodd"/>'
        )
    return "\n    ".join(out_parts + fill_parts)


# ---------------------------------------------------------------------------
# Modular building blocks (Base, Head, Soccer Ball, Patterns, Accessories, States)
# ---------------------------------------------------------------------------

def svg_base(base_hex: str, y_top: float = 428.0, rx: float = 92.0, ry: float = 17.0) -> str:
    """Chunky beveled tabletop figurine base, guaranteed inside safe box & 440px crop circle."""
    dark_rim = shade(base_hex, 0.68)
    light_top = shade(base_hex, 1.14)
    y_bot = y_top + 13.0
    # Bevel skirt path from left edge down around bottom arc to right edge
    skirt = (
        f"M {256 - rx:.1f} {y_top:.1f} "
        f"L {256 - rx:.1f} {y_bot:.1f} "
        f"A {rx:.1f} {ry:.1f} 0 0 0 {256 + rx:.1f} {y_bot:.1f} "
        f"L {256 + rx:.1f} {y_top:.1f} Z"
    )
    # Highlight crescent on top deck
    sheen = (
        f"M {256 - rx * 0.72:.1f} {y_top - ry * 0.25:.1f} "
        f"Q 256 {y_top - ry * 0.85:.1f} {256 + rx * 0.55:.1f} {y_top - ry * 0.35:.1f}"
    )
    # Subtle outer bright rim for dark-mode separation on dark bases
    need_rim = rel_luminance(base_hex) < 0.08
    rim_el = (
        f'<ellipse cx="256" cy="{y_bot:.1f}" rx="{rx + 3:.1f}" ry="{ry + 3:.1f}" '
        f'fill="none" stroke="{RIM_LIGHT}" stroke-width="2.5" opacity="0.55"/>'
        if need_rim else ""
    )
    return f"""  <g id="base">
    <ellipse cx="256" cy="{y_bot + 5:.1f}" rx="{rx + 4:.1f}" ry="{ry - 3:.1f}" fill="#000000" opacity="0.22"/>
    {rim_el}
    <path d="{skirt}" fill="{dark_rim}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>
    <ellipse cx="256" cy="{y_top:.1f}" rx="{rx:.1f}" ry="{ry:.1f}" fill="{base_hex}" stroke="{OUTLINE}" stroke-width="6.5"/>
    <ellipse cx="256" cy="{y_top - 2:.1f}" rx="{rx * 0.76:.1f}" ry="{ry * 0.58:.1f}" fill="{light_top}" opacity="0.32"/>
    <path d="{sheen}" fill="none" stroke="#FFFFFF" stroke-width="4" stroke-linecap="round" opacity="0.50"/>
  </g>"""


def svg_egg_head(
    cx: float = 256.0,
    cy: float = 148.0,
    tilt_deg: float = 0.0,
    scale: float = 1.0,
    sleeping: bool = False,
    grad_id: str = "headGrad",
) -> str:
    """Signature glossy hand-painted faceless egg-shaped head."""
    # Egg outline relative to (0,0): width ~84, height ~98 (top=-52, bottom=+46)
    egg_d = (
        "M 0 -52 "
        "C 28 -52 43 -28 42 2 "
        "C 41 28 24 46 0 46 "
        "C -24 46 -41 28 -42 2 "
        "C -43 -28 -28 -52 0 -52 Z"
    )
    # Subtle lower-right shading crescent inside egg
    shade_d = (
        "M 26 -30 C 40 -10 40 24 14 40 C -4 46 -22 39 -28 30 "
        "C -6 36 18 26 26 0 C 30 -12 28 -22 26 -30 Z"
    )
    sleep_arcs = ""
    if sleeping:
        # Peaceful minimal curved closed-eye sleep marks (pure path, no text)
        sleep_arcs = (
            '<path d="M -22 8 Q -12 18 -2 8 M 6 8 Q 16 18 26 8" '
            'fill="none" stroke="#7A6A58" stroke-width="4.5" stroke-linecap="round"/>'
        )
    tf = f"translate({cx:.1f},{cy:.1f}) rotate({tilt_deg:.1f}) scale({scale:.3f})"
    return f"""    <g data-rig="head" data-px="{cx:.1f}" data-py="{cy + 40:.1f}">
      <g transform="{tf}">
        <rect x="-12" y="36" width="24" height="22" rx="8" fill="{SKIN_SHADE}" stroke="{OUTLINE}" stroke-width="6"/>
        <path d="{egg_d}" fill="url(#{grad_id})" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
        <path d="{shade_d}" fill="{SKIN_SHADE}" opacity="0.55"/>
        <ellipse cx="-16" cy="-22" rx="12" ry="18" transform="rotate(-22 -16 -22)" fill="#FFFFFF" opacity="0.72"/>
        <circle cx="-22" cy="-3" r="4.5" fill="#FFFFFF" opacity="0.55"/>
        {sleep_arcs}
      </g>
    </g>"""


def svg_football(cx: float, cy: float, r: float = 21.0) -> str:
    """Crisp miniature painted tabletop soccer ball."""
    # Central pentagon + 5 connecting spoke lines
    pts = []
    for k in range(5):
        ang = math.radians(-90 + k * 72)
        pts.append((cx + r * 0.42 * math.cos(ang), cy + r * 0.42 * math.sin(ang)))
    poly = " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)
    spokes = []
    for x, y in pts:
        vx, vy = x - cx, y - cy
        ex, ey = cx + vx * 2.15, cy + vy * 2.15
        spokes.append(f"M {x:.1f} {y:.1f} L {ex:.1f} {ey:.1f}")
    spoke_d = " ".join(spokes)
    return f"""    <g data-rig="ball" data-px="{cx:.1f}" data-py="{cy:.1f}">
      <circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5.5"/>
      <path d="{spoke_d}" stroke="{OUTLINE}" stroke-width="3.2" stroke-linecap="round"/>
      <polygon points="{poly}" fill="{OUTLINE}"/>
      <ellipse cx="{cx - r * 0.30:.1f}" cy="{cy - r * 0.32:.1f}" rx="{r * 0.24:.1f}" ry="{r * 0.15:.1f}" transform="rotate(-28 {cx - r * 0.30:.1f} {cy - r * 0.32:.1f})" fill="#FFFFFF" opacity="0.70"/>
    </g>"""


def svg_pattern_shapes(pattern: str, c2: str, x0: float = 160, y0: float = 185, w: float = 192, h: float = 155) -> str:
    """Generate geometric jersey pattern shapes to be clipped to the jersey path."""
    cx = x0 + w / 2.0
    if pattern == "plain":
        return ""
    if pattern == "pinstripes":
        bars = []
        step = 22.0
        x = x0 + 10
        while x < x0 + w:
            bars.append(f'<rect x="{x:.1f}" y="{y0 - 20:.1f}" width="10" height="{h + 40:.1f}" fill="{c2}"/>')
            x += step
        return "\n      ".join(bars)
    if pattern == "hoops":
        bars = []
        y = y0 + 18
        while y < y0 + h:
            bars.append(f'<rect x="{x0 - 30:.1f}" y="{y:.1f}" width="{w + 60:.1f}" height="15" fill="{c2}"/>')
            y += 30.0
        return "\n      ".join(bars)
    if pattern == "sash":
        return (
            f'<polygon points="{x0 + 8:.1f},{y0 - 10:.1f} {x0 + 48:.1f},{y0 - 10:.1f} '
            f'{x0 + w + 8:.1f},{y0 + h + 10:.1f} {x0 + w - 34:.1f},{y0 + h + 10:.1f}" fill="{c2}"/>'
        )
    if pattern == "halves":
        return f'<rect x="{cx:.1f}" y="{y0 - 20:.1f}" width="{w:.1f}" height="{h + 40:.1f}" fill="{c2}"/>'
    if pattern == "chevron":
        return (
            f'<polygon points="{x0 - 20:.1f},{y0 + 16:.1f} {cx:.1f},{y0 + 68:.1f} {x0 + w + 20:.1f},{y0 + 16:.1f} '
            f'{x0 + w + 20:.1f},{y0 + 44:.1f} {cx:.1f},{y0 + 96:.1f} {x0 - 20:.1f},{y0 + 44:.1f}" fill="{c2}"/>'
            f'<polygon points="{x0 - 20:.1f},{y0 + 64:.1f} {cx:.1f},{y0 + 116:.1f} {x0 + w + 20:.1f},{y0 + 64:.1f} '
            f'{x0 + w + 20:.1f},{y0 + 88:.1f} {cx:.1f},{y0 + 140:.1f} {x0 - 20:.1f},{y0 + 88:.1f}" fill="{c2}"/>'
        )
    return ""


# ---------------------------------------------------------------------------
# Role Pose Definitions — 14 distinct tabletop figurine poses
# ---------------------------------------------------------------------------

def _limb_segment(x1: float, y1: float, x2: float, y2: float, width: float, fill: str) -> str:
    """Rounded toy limb capsule drawn cleanly with outer ink border + inner fill."""
    return (
        f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
        f'stroke="{OUTLINE}" stroke-width="{width + 13:.1f}" stroke-linecap="round"/>\n'
        f'    <line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" '
        f'stroke="{fill}" stroke-width="{width:.1f}" stroke-linecap="round"/>'
    )


def _boot(cx: float, cy: float, angle: float = 0.0, rx: float = 20.0, ry: float = 11.0) -> str:
    return (
        f'<g transform="translate({cx:.1f},{cy:.1f}) rotate({angle:.1f})">'
        f'<ellipse cx="0" cy="0" rx="{rx:.1f}" ry="{ry:.1f}" fill="{BOOT_DARK}" stroke="{OUTLINE}" stroke-width="6"/>'
        f'<ellipse cx="-4" cy="-3" rx="{rx * 0.45:.1f}" ry="{ry * 0.35:.1f}" fill="{BOOT_MID}" opacity="0.65"/>'
        f'</g>'
    )


def _hand(cx: float, cy: float, r: float = 12.5, fill: str = SKIN_BASE) -> str:
    return f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{fill}" stroke="{OUTLINE}" stroke-width="6"/>'


def _gloves_keeper(lx: float, ly: float, rx: float, ry: float) -> str:
    """Oversized neon-green padded goalkeeper gloves."""
    def one_glove(x: float, y: float, rot: float) -> str:
        return (
            f'<g transform="translate({x:.1f},{y:.1f}) rotate({rot:.1f})">'
            f'<rect x="-20" y="-23" width="40" height="46" rx="16" fill="{GLOVE_NEON}" stroke="{OUTLINE}" stroke-width="6.5"/>'
            f'<rect x="-15" y="10" width="30" height="12" rx="4" fill="{GLOVE_DARK}" stroke="{OUTLINE}" stroke-width="4"/>'
            f'<path d="M -9 -14 V -2 M 0 -16 V -2 M 9 -14 V -2" stroke="{OUTLINE}" stroke-width="3.5" stroke-linecap="round" opacity="0.45"/>'
            f'<ellipse cx="-7" cy="-10" rx="6" ry="9" fill="#FFFFFF" opacity="0.55"/>'
            f'</g>'
        )
    return one_glove(lx, ly, -22) + "\n    " + one_glove(rx, ry, 22)


def _state_overlay_elements(state: str, dark_mode: bool = False) -> Tuple[str, str]:
    """Return (behind_figure_svg, front_detail_svg) for the 6 mandatory states."""
    ring_col = (STATE_RING_DARK if dark_mode else STATE_RING_LIGHT)[state]
    behind = ""
    front = ""

    # Status ring strictly inside [48..464] safe box (r=202, sw=10 -> outer=207 < 208)
    if state == "idle":
        behind += (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" '
            f'stroke-width="8" opacity="0.38"/>'
        )
    elif state == "thinking":
        behind += (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" '
            f'stroke-width="10" stroke-dasharray="28 14" stroke-linecap="round" opacity="0.92"/>'
        )
        # Curved chalk tactics arrow curving up-right (inspired by state-bong-da.jpg)
        front += f"""    <g id="state-thinking">
      <path d="M 332 198 Q 372 170 374 126" fill="none" stroke="{ring_col}" stroke-width="8.5" stroke-dasharray="14 11" stroke-linecap="round"/>
      <path d="M 358 134 L 376 112 L 392 138" fill="none" stroke="{ring_col}" stroke-width="8.5" stroke-linecap="round" stroke-linejoin="round"/>
      <circle cx="320" cy="116" r="7" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="3.5"/>
      <circle cx="338" cy="96" r="10" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="3.5"/>
    </g>"""
    elif state == "working":
        behind += (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" '
            f'stroke-width="8" opacity="0.25"/>'
            f'<path d="M 256 54 A 202 202 0 1 1 82 358" fill="none" stroke="{ring_col}" '
            f'stroke-width="11" stroke-linecap="round"/>'
        )
        # Dynamic speed motion streaks on left
        front += f"""    <g id="state-working" stroke="{ring_col}" stroke-linecap="round">
      <line x1="84" y1="216" x2="144" y2="216" stroke-width="9" opacity="0.92"/>
      <line x1="72" y1="252" x2="138" y2="252" stroke-width="10" opacity="0.96"/>
      <line x1="90" y1="288" x2="144" y2="288" stroke-width="8" opacity="0.82"/>
      <line x1="104" y1="322" x2="146" y2="322" stroke-width="7" opacity="0.65"/>
    </g>"""
    elif state == "success":
        # Mini crisp white tabletop goal net behind celebrating figurine!
        net_lines = []
        for x in range(132, 384, 24):
            net_lines.append(f'<line x1="{x}" y1="166" x2="{x}" y2="386"/>')
        for y in range(186, 386, 24):
            net_lines.append(f'<line x1="118" y1="{y}" x2="394" y2="{y}"/>')
        behind += f"""    <circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="10" opacity="0.95"/>
    <g id="goal-net">
      <rect x="118" y="164" width="276" height="222" rx="14" fill="#FFFFFF" opacity="0.18"/>
      <g stroke="#CBD5E1" stroke-width="3" opacity="0.72">
        {"".join(net_lines)}
      </g>
      <path d="M 118 386 V 172 Q 118 160 130 160 H 382 Q 394 160 394 172 V 386" fill="none" stroke="{OUTLINE}" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M 118 386 V 172 Q 118 160 130 160 H 382 Q 394 160 394 172 V 386" fill="none" stroke="#F8FAFC" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>
    </g>"""
        # Golden confetti + crisp green checkmark badge bottom-right (inside crop circle!)
        front += f"""    <g id="state-success">
      <polygon points="118,108 130,96 138,110 124,118" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="3"/>
      <polygon points="384,104 396,112 386,124 374,116" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="3"/>
      <circle cx="152" cy="84" r="7" fill="#39FF88" stroke="{OUTLINE}" stroke-width="3"/>
      <circle cx="356" cy="88" r="6" fill="#FF7F6E" stroke="{OUTLINE}" stroke-width="3"/>
      <circle cx="378" cy="378" r="30" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="6"/>
      <path d="M 364 378 L 374 389 L 394 366" fill="none" stroke="#FFFFFF" stroke-width="7.5" stroke-linecap="round" stroke-linejoin="round"/>
    </g>"""
    elif state == "error":
        behind += (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" '
            f'stroke-width="10" opacity="0.95"/>'
        )
        # Floating tilted bright red referee card upper-right (strictly inside R<=220) + warning badge
        front += f"""    <g id="state-error">
      <g transform="translate(358,132) rotate(13)">
        <rect x="-20" y="-29" width="40" height="58" rx="6" fill="#D7263D" stroke="{OUTLINE}" stroke-width="6"/>
        <rect x="-12" y="-21" width="10" height="38" rx="3" fill="#FF6B7D" opacity="0.45"/>
      </g>
      <circle cx="372" cy="372" r="28" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="6"/>
      <path d="M 372 357 V 375" stroke="#FFFFFF" stroke-width="7.5" stroke-linecap="round"/>
      <circle cx="372" cy="387" r="4.5" fill="#FFFFFF"/>
    </g>"""
    elif state == "sleeping":
        behind += (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" '
            f'stroke-width="7" stroke-dasharray="14 14" opacity="0.55"/>'
        )
        # Stylized non-text sleep Z-zigzags as pure vector <path> (strictly inside R<=220, NO <text>!)
        front += f"""    <g id="state-sleeping" fill="none" stroke="{ring_col}" stroke-linecap="round" stroke-linejoin="round">
      <path d="M 314 146 H 330 L 314 162 H 330" stroke-width="5.5"/>
      <path d="M 332 120 H 352 L 332 140 H 352" stroke-width="6.5"/>
      <path d="M 352 94 H 374 L 352 118 H 374" stroke-width="7.5"/>
    </g>"""
    return behind, front


# ---------------------------------------------------------------------------
# Master Figurine Composer (10 core + 4 extra figures × 6 states)
# ---------------------------------------------------------------------------

def build_figurine_svg(
    spec: Dict,
    state: str = "idle",
    dark_mode: bool = False,
    uid_prefix: str = "dh",
) -> str:
    """Compose a complete 512x512 pure-vector Đội Hình figurine SVG."""
    variant = spec["variant"]
    special = spec.get("special")
    pal_slug, c1, c2 = PALETTES[spec["palette"]]
    base_slug, base_hex = BASES[spec["base"]]
    pattern = spec["pattern"]
    number = spec["number"]
    accessory = spec.get("accessory", "khong")
    shorts_col = spec.get("shorts", c2)
    socks_col = spec.get("socks", c1)

    if special == "referee":
        c1, c2 = "#232832", "#F5F5F0"
        shorts_col = "#1B1F26"
        socks_col = "#1B1F26"
        pattern = "plain"
        number = None
    elif special == "assistant-ref":
        c1, c2 = "#232832", "#F2B53C"
        shorts_col = "#1B1F26"
        socks_col = "#1B1F26"
        pattern = "halves"
        number = None
    elif special == "coach":
        c1, c2 = "#333D4E", "#D8C6A0"
        shorts_col = "#222834"
        socks_col = "#222834"
        pattern = "plain"
        number = None
    elif special == "assistant-coach":
        c1, c2 = "#2F4159", "#58A6FF"
        shorts_col = "#222834"
        socks_col = "#222834"
        pattern = "plain"
        number = None

    # Sleeping gently desaturates & softens opacity (70% per Bible Section 5)
    body_opacity = "0.72" if state == "sleeping" else "1.0"
    if state == "sleeping":
        c1 = desaturate(c1, 0.35)
        c2 = desaturate(c2, 0.35)
        shorts_col = desaturate(shorts_col, 0.35)
        socks_col = desaturate(socks_col, 0.35)
        base_hex = desaturate(base_hex, 0.25)

    cid = f"{uid_prefix}_{variant}_{state}".replace("-", "_")
    behind_state, front_state = _state_overlay_elements(state, dark_mode=dark_mode)

    # Pose transforms & limb geometry per role and state
    is_keeper = variant == "thu-mon"
    is_defender = variant == "trung-ve"
    is_fullback = variant == "hau-ve-canh"
    is_playmaker = variant == "tien-ve-kien-thiet"
    is_winger = variant == "tien-ve-canh"
    is_striker = variant == "tien-dao"
    is_captain = variant == "doi-truong"
    is_sub = variant == "du-bi"
    is_ref = special == "referee"
    is_aref = special == "assistant-ref"
    is_coach = special == "coach"
    is_acoach = special == "assistant-coach"
    is_dm = variant == "tien-ve-phong-ngu"
    is_am = variant == "tien-ve-tan-cong"

    # Global torso tilt/offset for states (idle uses pure role signature pose)
    torso_dx = 0.0
    torso_dy = 0.0
    torso_rot = 0.0
    head_dx = 0.0
    head_dy = 0.0
    head_tilt = 0.0

    if is_keeper and state in ("idle", "working"):
        torso_dx, torso_dy, torso_rot = -10.0, 24.0, -14.0
        head_dx, head_dy, head_tilt = -24.0, 22.0, -12.0
    elif is_winger and state in ("idle", "working"):
        torso_dx, torso_dy, torso_rot = 4.0, 4.0, 10.0
        head_dx, head_dy, head_tilt = 12.0, 4.0, 8.0
    elif is_striker and state in ("idle", "working"):
        torso_dx, torso_dy, torso_rot = -4.0, 4.0, -7.0
        head_dx, head_dy, head_tilt = -8.0, 4.0, -5.0
    elif is_fullback and state == "idle":
        torso_dx, torso_dy, torso_rot = 0.0, 8.0, 5.0
        head_dx, head_dy, head_tilt = 4.0, 8.0, 4.0

    # State pose overrides
    if state == "thinking":
        torso_rot = -3.0
        head_tilt = -10.0
        head_dy = 2.0
    elif state == "working":
        torso_rot = 12.0 if not is_keeper else -16.0
        head_tilt = 9.0 if not is_keeper else -12.0
        torso_dx = 8.0 if not is_keeper else -12.0
        head_dx = 18.0 if not is_keeper else -26.0
    elif state == "success":
        torso_dx, torso_dy, torso_rot = 0.0, -4.0, 0.0
        head_dx, head_dy, head_tilt = 0.0, -6.0, 0.0
    elif state == "error":
        torso_dx, torso_dy, torso_rot = -6.0, 4.0, -8.0
        head_dx, head_dy, head_tilt = -10.0, 6.0, -11.0
    elif state == "sleeping":
        torso_dx, torso_dy, torso_rot = 0.0, 24.0, 6.0
        head_dx, head_dy, head_tilt = 10.0, 34.0, 18.0

    # --- Legs, shorts, bench (sleeping), and arms ---
    bench_svg = ""
    if state == "sleeping":
        # Compact touchline substitute bench seat behind sitting figurine
        bench_svg = (
            f'<rect x="174" y="346" width="164" height="20" rx="6" fill="#6E7681" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<rect x="188" y="366" width="14" height="58" rx="4" fill="#4B5563" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="310" y="366" width="14" height="58" rx="4" fill="#4B5563" stroke="{OUTLINE}" stroke-width="5"/>'
        )
        legs_svg = (
            _limb_segment(226, 354, 214, 412, 22, socks_col) + "\n    "
            + _limb_segment(286, 354, 298, 412, 22, socks_col) + "\n    "
            + _boot(208, 424, -6) + "\n    " + _boot(304, 424, 6)
        )
    elif is_keeper and state in ("idle", "working"):
        # Diving crouch legs
        legs_svg = (
            _limb_segment(236, 336, 206, 414, 23, socks_col) + "\n    "
            + _limb_segment(278, 330, 334, 386, 22, socks_col) + "\n    "
            + _boot(198, 422, -14) + "\n    " + _boot(346, 396, 34)
        )
    elif (is_winger and state == "idle") or state == "working":
        # Dynamic sprint stride: front planted, back lifted
        legs_svg = (
            _limb_segment(236, 334, 184, 384, 22, socks_col) + "\n    "
            + _limb_segment(278, 334, 294, 414, 23, socks_col) + "\n    "
            + _boot(172, 390, 36) + "\n    " + _boot(304, 422, 6)
        )
    elif is_striker and state == "idle":
        # Explosive volley strike: left leg planted, right leg swung high outward-right!
        legs_svg = (
            _limb_segment(232, 336, 224, 416, 23, socks_col) + "\n    "
            + _limb_segment(280, 332, 344, 376, 22, socks_col) + "\n    "
            + _boot(220, 424, -5) + "\n    " + _boot(356, 382, 16)
        )
    elif is_defender and state == "idle":
        # Wide rock-solid square fortress stance
        legs_svg = (
            _limb_segment(226, 334, 198, 416, 24, socks_col) + "\n    "
            + _limb_segment(286, 334, 314, 416, 24, socks_col) + "\n    "
            + _boot(192, 424, -8) + "\n    " + _boot(320, 424, 8)
        )
    elif is_fullback and state == "idle":
        # Wide agile intercept lunge
        legs_svg = (
            _limb_segment(228, 334, 194, 416, 23, socks_col) + "\n    "
            + _limb_segment(284, 334, 326, 408, 23, socks_col) + "\n    "
            + _boot(188, 424, -10) + "\n    " + _boot(334, 418, 18)
        )
    elif is_sub and state == "idle":
        # Warm-up high-knee jog (clear knee lift gap!)
        legs_svg = (
            _limb_segment(232, 334, 224, 416, 22, socks_col) + "\n    "
            + _limb_segment(280, 334, 316, 368, 22, socks_col) + "\n    "
            + _limb_segment(316, 368, 294, 396, 21, socks_col) + "\n    "
            + _boot(220, 424, -4) + "\n    " + _boot(292, 402, 24)
        )
    elif is_coach or is_acoach:
        # Composed standing trouser legs under long coat
        legs_svg = (
            _limb_segment(234, 344, 230, 416, 24, "#252B36") + "\n    "
            + _limb_segment(278, 344, 282, 416, 24, "#252B36") + "\n    "
            + _boot(224, 424, -4) + "\n    " + _boot(288, 424, 4)
        )
    else:
        # Balanced athletic stance
        legs_svg = (
            _limb_segment(232, 334, 222, 416, 23, socks_col) + "\n    "
            + _limb_segment(280, 334, 290, 416, 23, socks_col) + "\n    "
            + _boot(216, 424, -5) + "\n    " + _boot(296, 424, 5)
        )

    # Knee skin peek (for non-coach players, adds unmistakable football kit charm!)
    knees_svg = ""
    if not (is_coach or is_acoach):
        if state == "sleeping":
            knees_svg = (
                f'<circle cx="222" cy="364" r="11" fill="{SKIN_LEG}" stroke="{OUTLINE}" stroke-width="5"/>'
                f'<circle cx="290" cy="364" r="11" fill="{SKIN_LEG}" stroke="{OUTLINE}" stroke-width="5"/>'
            )
        elif not (is_keeper and state in ("idle", "working")):
            knees_svg = (
                f'<circle cx="228" cy="360" r="11" fill="{SKIN_LEG}" stroke="{OUTLINE}" stroke-width="5"/>'
                f'<circle cx="284" cy="360" r="11" fill="{SKIN_LEG}" stroke="{OUTLINE}" stroke-width="5"/>'
            )

    # Striped socks accessory
    socks_stripe_svg = ""
    if accessory == "tat-soc" and not (is_coach or is_acoach):
        socks_stripe_svg = (
            f'<rect x="210" y="378" width="26" height="8" rx="3" fill="{c2}" stroke="{OUTLINE}" stroke-width="2.5"/>'
            f'<rect x="276" y="378" width="26" height="8" rx="3" fill="{c2}" stroke="{OUTLINE}" stroke-width="2.5"/>'
        )

    # --- Arms per state & role ---
    sleeve_col = c1
    arm_skin = SKIN_BASE
    front_gloves_svg = ""
    if state == "success":
        # Both arms raised high celebrating!
        arms_svg = (
            _limb_segment(202, 226, 146, 140, 22, sleeve_col) + "\n    "
            + _limb_segment(310, 226, 366, 140, 22, sleeve_col) + "\n    "
            + ("" if is_keeper else _hand(142, 132) + "\n    " + _hand(370, 132))
        )
        if is_keeper:
            front_gloves_svg = _gloves_keeper(140, 128, 372, 128)
    elif state == "thinking":
        # Left arm raised toward chin/head in contemplation, right hand on hip
        arms_svg = (
            _limb_segment(204, 226, 166, 206, 21, sleeve_col) + "\n    "
            + _limb_segment(166, 206, 198, 164, 19, arm_skin) + "\n    "
            + _limb_segment(308, 226, 336, 276, 21, sleeve_col) + "\n    "
            + ("" if is_keeper else _hand(198, 160) + "\n    " + _hand(338, 282))
        )
        if is_keeper:
            front_gloves_svg = _gloves_keeper(194, 158, 340, 286)
    elif state == "error":
        # Startled hands raised near shoulders
        arms_svg = (
            _limb_segment(202, 228, 152, 246, 21, sleeve_col) + "\n    "
            + _limb_segment(308, 228, 344, 268, 21, sleeve_col) + "\n    "
            + ("" if is_keeper else _hand(146, 248) + "\n    " + _hand(346, 274))
        )
        if is_keeper:
            front_gloves_svg = _gloves_keeper(144, 250, 348, 276)
    elif state == "sleeping":
        # Slumped relaxed arms resting on lap
        arms_svg = (
            _limb_segment(206, 250, 184, 316, 20, sleeve_col) + "\n    "
            + _limb_segment(306, 250, 326, 316, 20, sleeve_col) + "\n    "
            + ("" if is_keeper else _hand(184, 322) + "\n    " + _hand(326, 322))
        )
        if is_keeper:
            front_gloves_svg = _gloves_keeper(182, 322, 328, 322)
    elif is_keeper:
        # Iconic low diving save with BOTH oversized neon gloves clearly visible in foreground!
        arms_svg = (
            _limb_segment(194, 244, 130, 278, 22, sleeve_col) + "\n    "
            + _limb_segment(308, 240, 366, 274, 22, sleeve_col)
        )
        front_gloves_svg = _gloves_keeper(118, 286, 376, 282)
    elif is_captain:
        # Commanding right fist raised high above shoulder!
        arms_svg = (
            _limb_segment(202, 226, 158, 124, 22, sleeve_col) + "\n    "
            + _limb_segment(310, 228, 342, 294, 21, sleeve_col) + "\n    "
            + _hand(154, 114, 14) + "\n    " + _hand(344, 302)
        )
    elif is_ref:
        # Referee: right arm straight up holding bright yellow card!
        arms_svg = (
            _limb_segment(202, 226, 168, 134, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 228, 336, 296, 21, sleeve_col) + "\n    "
            + _hand(166, 126, 12) + "\n    " + _hand(338, 304)
        )
    elif is_playmaker:
        # Playmaker: right arm pointing decisively sideways!
        arms_svg = (
            _limb_segment(202, 226, 124, 214, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 228, 336, 292, 21, sleeve_col) + "\n    "
            + _hand(114, 214, 12) + "\n    " + _hand(338, 300)
        )
    elif is_winger or state == "working":
        # Winger: aggressive sprint pumping arms
        arms_svg = (
            _limb_segment(202, 228, 148, 268, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 228, 366, 212, 21, sleeve_col) + "\n    "
            + _hand(142, 274) + "\n    " + _hand(374, 208)
        )
    elif is_striker or is_am:
        # Striker: wide open balance wings during dramatic volley kick!
        arms_svg = (
            _limb_segment(200, 226, 128, 236, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 226, 380, 228, 21, sleeve_col) + "\n    "
            + _hand(120, 238) + "\n    " + _hand(388, 228)
        )
    elif is_defender:
        # Defender: commanding hands-on-hips triangular fortress silhouette!
        arms_svg = (
            _limb_segment(202, 226, 144, 266, 22, sleeve_col) + "\n    "
            + _limb_segment(144, 266, 192, 302, 19, arm_skin) + "\n    "
            + _limb_segment(310, 226, 368, 266, 22, sleeve_col) + "\n    "
            + _limb_segment(368, 266, 320, 302, 19, arm_skin) + "\n    "
            + _hand(194, 304) + "\n    " + _hand(318, 304)
        )
    elif is_fullback:
        # Fullback: asymmetric low-left / high-right agile intercept pose
        arms_svg = (
            _limb_segment(202, 228, 144, 290, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 224, 362, 186, 21, sleeve_col) + "\n    "
            + _hand(138, 296) + "\n    " + _hand(370, 180)
        )
    elif is_sub:
        # Sub: bent upward jogging elbows for warm-up silhouette
        arms_svg = (
            _limb_segment(202, 228, 152, 262, 20, sleeve_col) + "\n    "
            + _limb_segment(152, 262, 166, 222, 18, arm_skin) + "\n    "
            + _limb_segment(310, 228, 358, 262, 20, sleeve_col) + "\n    "
            + _limb_segment(358, 262, 346, 222, 18, arm_skin) + "\n    "
            + _hand(168, 216) + "\n    " + _hand(344, 216)
        )
    elif is_coach:
        # Coach: composed arms, right holding clipboard at hip
        arms_svg = (
            _limb_segment(204, 230, 178, 308, 22, sleeve_col) + "\n    "
            + _limb_segment(308, 230, 334, 298, 22, sleeve_col) + "\n    "
            + _hand(176, 316) + "\n    " + _hand(332, 306)
        )
    elif is_aref:
        # Assistant referee holding side flag
        arms_svg = (
            _limb_segment(202, 228, 174, 294, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 226, 344, 262, 21, sleeve_col) + "\n    "
            + _hand(172, 302) + "\n    " + _hand(350, 266)
        )
    else:
        arms_svg = (
            _limb_segment(202, 228, 168, 294, 21, sleeve_col) + "\n    "
            + _limb_segment(310, 228, 344, 294, 21, sleeve_col) + "\n    "
            + _hand(166, 302) + "\n    " + _hand(346, 302)
        )

    # --- Torso / Jersey / Coat path ---
    if is_coach or is_acoach:
        # Long tailored touchline overcoat
        jersey_path = (
            "M 218 194 L 186 208 Q 178 214 178 228 L 176 370 Q 176 378 188 378 "
            "H 324 Q 336 378 336 370 L 334 228 Q 334 214 326 208 L 294 194 Z"
        )
        collar_svg = (
            f'<polygon points="226,194 256,256 286,194" fill="{c2}" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round"/>'
            f'<path d="M 216 196 L 236 254 L 214 246 Z M 296 196 L 276 254 L 298 246 Z" '
            f'fill="{shade(c1, 0.78)}" stroke="{OUTLINE}" stroke-width="4.5" stroke-linejoin="round"/>'
            f'<line x1="256" y1="256" x2="256" y2="376" stroke="{OUTLINE}" stroke-width="4.5"/>'
        )
        shorts_svg = ""
    else:
        # Chunky sculpted football jersey
        jersey_path = (
            "M 218 194 L 184 210 Q 174 216 176 232 L 184 252 L 194 252 "
            "L 196 318 Q 196 326 206 326 H 306 Q 316 326 316 318 "
            "L 318 252 L 328 252 L 336 232 Q 338 216 328 210 L 294 194 Z"
        )
        collar_svg = (
            f'<path d="M 226 194 Q 256 220 286 194" fill="none" stroke="{c2}" stroke-width="9" stroke-linecap="round"/>'
            f'<path d="M 224 194 Q 256 222 288 194" fill="none" stroke="{OUTLINE}" stroke-width="4.5" stroke-linecap="round"/>'
        )
        shorts_svg = (
            f'<path d="M 198 320 H 314 L 318 356 Q 318 364 308 364 H 264 L 256 346 L 248 364 H 204 Q 194 364 194 356 Z" '
            f'fill="{shorts_col}" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>'
        )

    # Dark-mode subtle contour highlight for very dark kits (referee, coach, keeper)
    dark_kit_rim = ""
    if rel_luminance(c1) < 0.08:
        dark_kit_rim = (
            f'<path d="{jersey_path}" fill="none" stroke="{RIM_LIGHT}" stroke-width="2.5" opacity="0.50"/>'
        )

    # Jersey pattern clipped inside jersey path
    pat_inner = svg_pattern_shapes(pattern, c2) if not (is_coach or is_acoach) else ""
    # Subtle 3D toy sheen & side shadow inside jersey clip
    toy_shade = (
        '<rect x="174" y="190" width="38" height="192" fill="#FFFFFF" opacity="0.16"/>'
        '<rect x="292" y="190" width="50" height="192" fill="#000000" opacity="0.14"/>'
    )

    # Substitute mesh training bib overlay (layered cleanly under number so number stays 100% readable!)
    bib_svg = ""
    if is_sub:
        bib_col = desaturate("#F28C28", 0.35) if state == "sleeping" else "#F28C28"
        bib_svg = (
            f'<path d="M 216 202 H 232 Q 256 226 280 202 H 296 L 306 236 V 322 H 206 V 236 Z" '
            f'fill="{bib_col}" stroke="{OUTLINE}" stroke-width="5.5" stroke-linejoin="round"/>'
            f'<path d="M 216 236 H 296 M 216 258 H 296 M 216 280 H 296 M 216 302 H 296" '
            f'stroke="#FFF1D6" stroke-width="2.5" stroke-dasharray="6 6" opacity="0.45"/>'
        )

    # Shirt number (pure vector paths! High contrast >= 4.5:1)
    effective_num_bg = "#F28C28" if is_sub else c1
    num_fill, num_stroke = best_number_colors(effective_num_bg)
    num_y = 268.0 if pattern != "chevron" else 264.0
    number_svg = render_number_vector(
        number,
        cx=256.0,
        cy=num_y,
        height=60.0,
        fill=num_fill,
        stroke=num_stroke,
        stroke_width=8.5,
    )

    # --- Role & parametric accessories ---
    acc_parts: List[str] = []
    if is_captain or accessory == "bang-doi-truong":
        # Bright gold captain armband on right upper sleeve
        acc_parts.append(
            f'<rect x="312" y="232" width="32" height="17" rx="5" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4.5"/>'
            f'<rect x="323" y="236" width="10" height="9" rx="2" fill="{OUTLINE}" opacity="0.45"/>'
        )
    if accessory == "khan-co-vu":
        acc_parts.append(
            f'<path d="M 216 196 Q 256 226 296 196 L 298 214 Q 256 244 214 214 Z" fill="#D7263D" stroke="{OUTLINE}" stroke-width="4.5"/>'
            f'<path d="M 278 210 L 290 274 L 268 274 L 262 214 Z" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="4.5"/>'
        )
    if accessory == "bang-deo-tay" and state not in ("success", "sleeping"):
        acc_parts.append(
            f'<rect x="160" y="256" width="22" height="11" rx="4" transform="rotate(-30 171 261)" '
            f'fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="3.5"/>'
        )
    if is_ref or accessory == "coi":
        # Silver whistle hanging on neck lanyard + bright yellow card in raised hand (idle/working/thinking)
        acc_parts.append(
            f'<path d="M 236 198 L 256 244 L 276 198" fill="none" stroke="#9AA0A6" stroke-width="4"/>'
            f'<rect x="245" y="238" width="22" height="12" rx="4" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4"/>'
            f'<circle cx="256" cy="254" r="9" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4"/>'
        )
        if is_ref and state in ("idle", "working"):
            acc_parts.append(
                f'<rect x="150" y="74" width="32" height="44" rx="5" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="5.5"/>'
                f'<rect x="157" y="81" width="9" height="28" rx="3" fill="#FFFFFF" opacity="0.45"/>'
            )
    if is_coach:
        # Tactics clipboard held slightly further outward so it reads cleanly in silhouette too!
        acc_parts.append(
            f'<g transform="translate(344,284) rotate(-16)">'
            f'<rect x="-24" y="-32" width="48" height="64" rx="6" fill="#2B313C" stroke="{OUTLINE}" stroke-width="5.5"/>'
            f'<rect x="-12" y="-38" width="24" height="11" rx="3" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4"/>'
            f'<circle cx="-8" cy="-8" r="5" fill="none" stroke="#F5F5F0" stroke-width="3"/>'
            f'<circle cx="9" cy="10" r="5" fill="none" stroke="#F5F5F0" stroke-width="3"/>'
            f'<path d="M -6 14 Q 6 2 10 -12" fill="none" stroke="{GOLD}" stroke-width="3.5" stroke-linecap="round"/>'
            f'<path d="M 4 -10 L 11 -15 L 13 -6" fill="none" stroke="{GOLD}" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/>'
            f'</g>'
        )
    if is_aref:
        # Checkered assistant referee side flag
        acc_parts.append(
            f'<g transform="translate(352,188)">'
            f'<line x1="0" y1="0" x2="0" y2="96" stroke="{OUTLINE}" stroke-width="9" stroke-linecap="round"/>'
            f'<line x1="0" y1="0" x2="0" y2="96" stroke="#CBD5E1" stroke-width="4" stroke-linecap="round"/>'
            f'<rect x="4" y="4" width="52" height="38" rx="3" fill="#FFD54A" stroke="{OUTLINE}" stroke-width="5"/>'
            f'<rect x="4" y="4" width="26" height="19" fill="#F28C28"/>'
            f'<rect x="30" y="23" width="26" height="19" fill="#F28C28"/>'
            f'</g>'
        )
    if is_acoach:
        # Binoculars hanging on chest
        acc_parts.append(
            f'<g transform="translate(256,246)">'
            f'<rect x="-24" y="-10" width="48" height="22" rx="7" fill="#1E2228" stroke="{OUTLINE}" stroke-width="4.5"/>'
            f'<circle cx="-13" cy="1" r="8" fill="#58A6FF" stroke="{OUTLINE}" stroke-width="3.5"/>'
            f'<circle cx="13" cy="1" r="8" fill="#58A6FF" stroke="{OUTLINE}" stroke-width="3.5"/>'
            f'</g>'
        )

    # Soccer ball placement on base (or striking mid-volley for striker!)
    ball_svg = ""
    if (accessory == "bong-duoi-chan" or is_striker or is_playmaker or is_dm or is_am or state == "working") and not (
        is_keeper or is_ref or is_aref or is_coach or is_acoach or state == "sleeping"
    ):
        if is_striker and state == "idle":
            bx, by = 382.0, 356.0
        elif is_playmaker:
            bx, by = 186.0, 414.0
        else:
            bx, by = 322.0, 410.0 if state == "working" else 416.0
        ball_svg = svg_football(bx, by, r=19.5)

    # Combined torso group transform
    torso_tf = f"translate({torso_dx:.1f},{torso_dy:.1f}) rotate({torso_rot:.1f} 256 290)"
    head_svg = svg_egg_head(
        cx=256.0 + head_dx,
        cy=146.0 + head_dy,
        tilt_deg=head_tilt,
        sleeping=(state == "sleeping"),
        grad_id=f"hg_{cid}",
    )

    if front_gloves_svg:
        acc_parts.append(front_gloves_svg)
    torso_acc_joined = "\n      ".join(acc_parts)
    acc_block = ""
    if torso_acc_joined:
        acc_block += f'    <g transform="{torso_tf}">\n      {torso_acc_joined}\n    </g>'
    if ball_svg:
        acc_block += ("\n" if acc_block else "") + ball_svg

    raw = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>
    <clipPath id="jclip_{cid}">
      <path d="{jersey_path}"/>
    </clipPath>
    <radialGradient id="hg_{cid}" cx="36%" cy="32%" r="68%">
      <stop offset="0%" stop-color="#FFF7EC"/>
      <stop offset="55%" stop-color="{SKIN_BASE}"/>
      <stop offset="100%" stop-color="{SKIN_SHADE}"/>
    </radialGradient>
  </defs>
  <g id="state-bg">
    {behind_state}
  </g>
{svg_base(base_hex)}
  <g id="body" opacity="{body_opacity}">
    {bench_svg}
    <g data-rig="legs" data-px="256" data-py="336">
      {legs_svg}
      {knees_svg}
      {socks_stripe_svg}
    </g>
    <g transform="{torso_tf}">
      <g data-rig="arms" data-px="256" data-py="228">
        {arms_svg}
      </g>
      {shorts_svg}
    </g>
{head_svg}
  </g>
  <g id="jersey" opacity="{body_opacity}" transform="{torso_tf}">
    <path d="{jersey_path}" fill="{c1}" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
    {dark_kit_rim}
  </g>
  <g id="pattern" opacity="{body_opacity}" transform="{torso_tf}">
    <g clip-path="url(#jclip_{cid})">
      {pat_inner}
      {toy_shade}
    </g>
    <path d="{jersey_path}" fill="none" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
    {collar_svg}
    {bib_svg}
  </g>
  <g id="number" opacity="{body_opacity}" transform="{torso_tf}">
    {number_svg}
  </g>
  <g id="accessory" opacity="{body_opacity}">
{acc_block}
  </g>
  <g id="detail">
    {front_state}
  </g>
  <g id="evo-placeholder"/>
</svg>
"""
    return inject_svg_animation(raw, state=state, pivot_y=424.0)


# ---------------------------------------------------------------------------
# Simplified 16dp / 24dp Flat Jersey Glyphs (Bible Section 6.2 & 6.3)
# ---------------------------------------------------------------------------

def build_glyph24_svg(spec: Dict, uid_prefix: str = "gl") -> str:
    """
    Ultra-legible 16/24dp flat jersey glyph on 512x512 master canvas.
    - Bold strokes >= 24..32px on 512 master (~1.5dp at 24dp)
    - Giant vector shirt numeral >= 52% of jersey height, contrast >= 4.5:1
    - Distinct role signifiers for all 10 core members even at 16dp!
    """
    variant = spec["variant"]
    special = spec.get("special")
    _, c1, c2 = PALETTES[spec["palette"]]
    pattern = spec["pattern"]
    number = spec["number"]
    base_hex = BASES[spec["base"]][1]
    cid = f"{uid_prefix}_{variant}".replace("-", "_")

    is_keeper = variant == "thu-mon"
    is_captain = variant == "doi-truong"
    is_sub = variant == "du-bi"
    is_ref = special == "referee"
    is_coach = special == "coach"

    if is_ref:
        c1, c2 = "#232832", "#F5F5F0"
        pattern = "plain"
        number = None
    elif is_coach:
        c1, c2 = "#333D4E", "#D8C6A0"
        pattern = "plain"
        number = None

    # Bold iconic flat football shirt silhouette fitting strictly inside safe margin & 440px crop circle
    if is_coach:
        shirt_d = (
            "M 190 92 L 106 136 Q 86 148 94 176 L 116 232 L 154 216 "
            "L 150 412 Q 150 424 166 424 H 346 Q 362 424 362 412 "
            "L 358 216 L 396 232 L 418 176 Q 426 148 406 136 L 322 92 "
            "Q 256 126 190 92 Z"
        )
    else:
        shirt_d = (
            "M 188 96 L 102 142 Q 82 154 90 184 L 114 242 L 156 222 "
            "L 156 410 Q 156 424 174 424 H 338 Q 356 424 356 410 "
            "L 356 222 L 398 242 L 422 184 Q 430 154 410 142 L 324 96 "
            "Q 256 134 188 96 Z"
        )

    # Outer subtle light halo on dark shirts so contrast on dark #0E1116 stays >= 3:1
    dark_halo = ""
    if rel_luminance(c1) < 0.12:
        dark_halo = f'<path d="{shirt_d}" fill="none" stroke="#E2E8F0" stroke-width="26" stroke-linejoin="round"/>'

    # Bold high-scale pattern (thick stripes >= 32px for 16/24dp clarity)
    pat_el = ""
    if pattern == "pinstripes":
        pat_el = "".join(
            f'<rect x="{x}" y="80" width="32" height="370" fill="{c2}"/>'
            for x in (170, 240, 310)
        )
    elif pattern == "hoops":
        pat_el = "".join(
            f'<rect x="70" y="{y}" width="372" height="36" fill="{c2}"/>'
            for y in (168, 252, 336)
        )
    elif pattern == "sash":
        pat_el = f'<polygon points="104,88 188,88 408,438 324,438" fill="{c2}"/>'
    elif pattern == "halves":
        pat_el = f'<rect x="256" y="80" width="200" height="370" fill="{c2}"/>'
    elif pattern == "chevron":
        pat_el = (
            f'<polygon points="74,154 256,262 438,154 438,214 256,322 74,214" fill="{c2}"/>'
        )

    collar = f'<path d="M 186 96 Q 256 154 326 96" fill="none" stroke="{c2}" stroke-width="22" stroke-linecap="round"/>'
    bib = ""
    if is_sub:
        bib = (
            f'<path d="M 186 110 H 214 Q 256 164 298 110 H 326 L 346 184 V 426 H 166 V 184 Z" '
            f'fill="#F28C28" stroke="{OUTLINE}" stroke-width="14" stroke-linejoin="round"/>'
        )

    # Extra distinctive role badge on glyph so EVERY role reads clearly at 16–24dp (strictly inside R<=220!)
    acc = ""
    if is_keeper:
        # Pair of neon-green keeper gloves tucked neatly inside the 440px crop circle
        acc = (
            f'<rect x="92" y="256" width="76" height="114" rx="30" fill="{GLOVE_NEON}" stroke="{OUTLINE}" stroke-width="15"/>'
            f'<rect x="344" y="256" width="76" height="114" rx="30" fill="{GLOVE_NEON}" stroke="{OUTLINE}" stroke-width="15"/>'
        )
    elif is_captain:
        # Bold golden armband on right sleeve
        acc = f'<rect x="342" y="160" width="72" height="42" rx="12" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="12"/>'
    elif is_ref:
        # Crisp bright yellow card + bold silver whistle (strictly inside R<=220)
        acc = (
            f'<rect x="308" y="98" width="76" height="106" rx="14" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="14"/>'
            f'<circle cx="238" cy="294" r="52" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="15"/>'
            f'<rect x="238" y="242" width="68" height="34" rx="11" fill="#E2E8F0" stroke="{OUTLINE}" stroke-width="13"/>'
        )
    elif is_coach:
        # Bright tan V-collar + golden tactical clipboard icon on chest
        acc = (
            f'<polygon points="198,98 256,210 314,98" fill="{c2}" stroke="{OUTLINE}" stroke-width="14" stroke-linejoin="round"/>'
            f'<rect x="208" y="240" width="96" height="126" rx="14" fill="#F5F5F0" stroke="{OUTLINE}" stroke-width="14"/>'
            f'<rect x="232" y="226" width="48" height="22" rx="8" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="10"/>'
            f'<path d="M 232 330 L 278 284 M 258 284 H 278 V 304" fill="none" stroke="#D7263D" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/>'
        )

    effective_bg = "#F28C28" if is_sub else c1
    num_fill, num_stroke = best_number_colors(effective_bg)
    num_svg = render_number_vector(
        number,
        cx=256.0,
        cy=290.0,
        height=168.0,
        fill=num_fill,
        stroke=num_stroke,
        stroke_width=21.0,
    )

    raw = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>
    <clipPath id="gclip_{cid}">
      <path d="{shirt_d}"/>
    </clipPath>
  </defs>
  <g id="base">
    <ellipse cx="256" cy="436" rx="96" ry="14" fill="{base_hex}" opacity="0.90"/>
  </g>
  <g id="body">
    {dark_halo}
  </g>
  <g id="jersey">
    <path d="{shirt_d}" fill="{c1}" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round"/>
  </g>
  <g id="pattern">
    <g clip-path="url(#gclip_{cid})">
      {pat_el}
    </g>
    <path d="{shirt_d}" fill="none" stroke="{OUTLINE}" stroke-width="18" stroke-linejoin="round"/>
    {collar}
    {bib}
  </g>
  <g id="number">
    {num_svg}
  </g>
  <g id="accessory">
    {acc}
  </g>
  <g id="detail"/>
  <g id="evo-placeholder"/>
</svg>
"""
    return inject_svg_animation(raw, state="glyph24", pivot_y=256.0)


# ---------------------------------------------------------------------------
# Standalone Modular Component SVGs (Bible Section 6.7: core-doi-hinh/src/)
# ---------------------------------------------------------------------------

def build_component_base_svg() -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
{svg_base("#2E7D32")}
  <g id="body"/>
  <g id="jersey"/>
  <g id="pattern"/>
  <g id="number"/>
  <g id="accessory"/>
  <g id="detail"/>
  <g id="evo-placeholder"/>
</svg>
"""


def build_component_pattern_svg(pattern: str) -> str:
    jersey_path = (
        "M 218 194 L 184 210 Q 174 216 176 232 L 184 252 L 194 252 "
        "L 196 318 Q 196 326 206 326 H 306 Q 316 326 316 318 "
        "L 318 252 L 328 252 L 336 232 Q 338 216 328 210 L 294 194 Z"
    )
    pat_inner = svg_pattern_shapes(pattern, "#FFFFFF")
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>
    <clipPath id="jpat_{pattern}">
      <path d="{jersey_path}"/>
    </clipPath>
  </defs>
  <g id="base"/>
  <g id="body"/>
  <g id="jersey">
    <path d="{jersey_path}" fill="#2F6FD6" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
  </g>
  <g id="pattern">
    <g clip-path="url(#jpat_{pattern})">
      {pat_inner}
    </g>
    <path d="{jersey_path}" fill="none" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
  </g>
  <g id="number"/>
  <g id="accessory"/>
  <g id="detail"/>
  <g id="evo-placeholder"/>
</svg>
"""


def build_component_accessory_svg(acc_slug: str) -> str:
    acc_map = {
        "bang-doi-truong": (
            f'<rect x="312" y="232" width="32" height="17" rx="5" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4.5"/>'
            f'<rect x="323" y="236" width="10" height="9" rx="2" fill="{OUTLINE}" opacity="0.45"/>'
        ),
        "khan-co-vu": (
            f'<path d="M 216 196 Q 256 226 296 196 L 298 214 Q 256 244 214 214 Z" fill="#D7263D" stroke="{OUTLINE}" stroke-width="4.5"/>'
            f'<path d="M 278 210 L 290 274 L 268 274 L 262 214 Z" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="4.5"/>'
        ),
        "bang-deo-tay": (
            f'<rect x="156" y="256" width="34" height="14" rx="5" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="4.5"/>'
        ),
        "tat-soc": (
            f'<rect x="210" y="378" width="28" height="10" rx="3" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="3.5"/>'
            f'<rect x="274" y="378" width="28" height="10" rx="3" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="3.5"/>'
        ),
        "bong-duoi-chan": svg_football(322.0, 416.0, r=22.0),
        "gang-thu-mon": _gloves_keeper(152.0, 266.0, 360.0, 266.0),
        "coi": (
            f'<path d="M 236 198 L 256 244 L 276 198" fill="none" stroke="#9AA0A6" stroke-width="4"/>'
            f'<rect x="245" y="238" width="22" height="12" rx="4" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4"/>'
            f'<circle cx="256" cy="254" r="9" fill="#CBD5E1" stroke="{OUTLINE}" stroke-width="4"/>'
        ),
    }
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <g id="base"/>
  <g id="body"/>
  <g id="jersey"/>
  <g id="pattern"/>
  <g id="number"/>
  <g id="accessory">
    {acc_map[acc_slug]}
  </g>
  <g id="detail"/>
  <g id="evo-placeholder"/>
</svg>
"""


def generate_all_phase1_svgs(core_dir: Path) -> Dict[str, List[Path]]:
    """Write all modular components + 60 state SVGs + 10 canonical + 10 glyph24 SVGs."""
    src_dir = core_dir / "src"
    set_dir = src_dir / "doi-hinh"
    src_dir.mkdir(parents=True, exist_ok=True)
    set_dir.mkdir(parents=True, exist_ok=True)

    written: Dict[str, List[Path]] = {"components": [], "states": [], "glyphs": []}

    # 1. Modular components in core-doi-hinh/src/
    p_base = src_dir / "base.svg"
    p_base.write_text(build_component_base_svg(), encoding="utf-8")
    written["components"].append(p_base)

    for pat in ["plain", "pinstripes", "hoops", "sash", "halves", "chevron"]:
        p = src_dir / f"jersey_pattern_{pat}.svg"
        p.write_text(build_component_pattern_svg(pat), encoding="utf-8")
        written["components"].append(p)

    for acc in ["bang-doi-truong", "khan-co-vu", "bang-deo-tay", "tat-soc", "bong-duoi-chan", "gang-thu-mon", "coi"]:
        p = src_dir / f"accessory_{acc}.svg"
        p.write_text(build_component_accessory_svg(acc), encoding="utf-8")
        written["components"].append(p)

    for spec in CORE_MEMBERS + EXTRA_FIGURES:
        p = src_dir / f"figure_{spec['variant']}.svg"
        p.write_text(build_figurine_svg(spec, state="idle", uid_prefix="fig"), encoding="utf-8")
        written["components"].append(p)

    # 2. Core 10 members: canonical master + 6 states + glyph24 in core-doi-hinh/src/doi-hinh/
    for spec in CORE_MEMBERS:
        v = spec["variant"]
        # Canonical master idle file per Bible 6.6: src/<set>/<set>_<variant>.svg
        p_master = set_dir / f"doi-hinh_{v}.svg"
        p_master.write_text(build_figurine_svg(spec, state="idle", uid_prefix="m"), encoding="utf-8")

        for st in STATES:
            p_st = set_dir / f"doi-hinh_{v}_{st}.svg"
            p_st.write_text(build_figurine_svg(spec, state=st, uid_prefix="s"), encoding="utf-8")
            written["states"].append(p_st)

        p_gl = set_dir / f"doi-hinh_{v}_glyph24.svg"
        p_gl.write_text(build_glyph24_svg(spec, uid_prefix="g"), encoding="utf-8")
        written["glyphs"].append(p_gl)

    return written


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1] / "core-doi-hinh"
    res = generate_all_phase1_svgs(root)
    print(f"Generated components={len(res['components'])}, states={len(res['states'])}, glyphs={len(res['glyphs'])}")
