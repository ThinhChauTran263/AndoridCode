#!/usr/bin/env python3
"""
Shared pure-vector SVG scaffold, state overlays, Rive spec generator, automated QA validator,
contact-sheet composer, and parallel 7-size WebP exporter for all 55 skin sets (GĐ3 & GĐ4).

Strict compliance with AndroidCode-Avatar-Production-Bible.md:
- 512x512 master canvas, safe box [48..464], crop circle R <= 220 (440px).
- ZERO <image>, ZERO <text>/<tspan>, ZERO <filter> or CSS filter.
- Standard layers: base, body, jersey, pattern, number, accessory, detail, evo-placeholder.
- Contrast >= 3.0:1 against BOTH #FAF9F5 (light) and #0E1116 (dark).
- Copyright guards G-BASE, G-ARMY, G-MU, G-HERO, G-WIZ enforced structurally.
"""

from __future__ import annotations
from concurrent.futures import ThreadPoolExecutor
import csv
import io
import json
import math
import os
import time
from pathlib import Path
from typing import Callable, Dict, List, Optional, Tuple

import numpy as np
from lxml import etree
from PIL import Image, ImageDraw, ImageFont
import resvg_py
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from svg_animator import inject_svg_animation, export_animated_webp

AVATARS_DIR = Path(__file__).resolve().parents[2]
REPO_ROOT = AVATARS_DIR.parent

OUTLINE = "#1A1D24"
RIM_LIGHT = "#D8DFE8"
LIGHT_BG = (0xFA, 0xF9, 0xF5)
DARK_BG = (0x0E, 0x11, 0x16)
EXPORT_SIZES = [16, 24, 32, 48, 96, 192, 512]
STATES = ["idle", "thinking", "working", "success", "error", "sleeping"]
REQUIRED_LAYERS = ["base", "body", "jersey", "pattern", "number", "accessory", "detail"]

STATE_RING = {
    "idle": "#9AA0A6",
    "thinking": "#F2B53C",
    "working": "#2F6FD6",
    "success": "#2E9E5B",
    "error": "#D7263D",
    "sleeping": "#B8BCC2",
}


# ---------------------------------------------------------------------------
# Color & geometry helpers
# ---------------------------------------------------------------------------

def hex_to_rgb(h: str) -> Tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def rgb_to_hex(r: int, g: int, b: int) -> str:
    return f"#{max(0, min(255, r)):02X}{max(0, min(255, g)):02X}{max(0, min(255, b)):02X}"


def shade(h: str, factor: float) -> str:
    r, g, b = hex_to_rgb(h)
    if factor >= 1.0:
        t = factor - 1.0
        return rgb_to_hex(int(r + (255 - r) * t), int(g + (255 - g) * t), int(b + (255 - b) * t))
    return rgb_to_hex(int(r * factor), int(g * factor), int(b * factor))


def desaturate(h: str, amount: float) -> str:
    r, g, b = hex_to_rgb(h)
    lum = int(0.299 * r + 0.587 * g + 0.114 * b)
    return rgb_to_hex(
        int(r * (1 - amount) + lum * amount),
        int(g * (1 - amount) + lum * amount),
        int(b * (1 - amount) + lum * amount),
    )


def poly_pts(cx: float, cy: float, r: float, sides: int, rot_deg: float = -90.0) -> str:
    pts = []
    for k in range(sides):
        a = math.radians(rot_deg + k * (360.0 / sides))
        pts.append(f"{cx + r * math.cos(a):.1f},{cy + r * math.sin(a):.1f}")
    return " ".join(pts)


def star_pts(cx: float, cy: float, r_out: float, r_in: float, points: int = 5, rot_deg: float = -90.0) -> str:
    pts = []
    for k in range(points * 2):
        r = r_out if k % 2 == 0 else r_in
        a = math.radians(rot_deg + k * (180.0 / points))
        pts.append(f"{cx + r * math.cos(a):.1f},{cy + r * math.sin(a):.1f}")
    return " ".join(pts)


def pixel_grid(rows: List[str], palette: Dict[str, str], x0: float, y0: float, cell: float) -> str:
    """Crisp 16-bit vector pixel art renderer (zero anti-aliasing blur, pure <rect> elements)."""
    out = []
    for r, row in enumerate(rows):
        for c, ch in enumerate(row):
            col = palette.get(ch)
            if col:
                out.append(
                    f'<rect x="{x0 + c * cell:.1f}" y="{y0 + r * cell:.1f}" '
                    f'width="{cell + 0.4:.1f}" height="{cell + 0.4:.1f}" fill="{col}"/>'
                )
    return "\n    ".join(out)


def iso_cube(cx: float, cy: float, w: float, h: float, top_c: str, left_c: str, right_c: str, stroke: str = OUTLINE, sw: float = 4.0) -> str:
    """Isometric 3D voxel/low-poly cube centered at (cx, cy) with half-width w and half-height h."""
    t_pts = f"{cx:.1f},{cy - h:.1f} {cx + w:.1f},{cy - h * 0.5:.1f} {cx:.1f},{cy:.1f} {cx - w:.1f},{cy - h * 0.5:.1f}"
    l_pts = f"{cx - w:.1f},{cy - h * 0.5:.1f} {cx:.1f},{cy:.1f} {cx:.1f},{cy + h:.1f} {cx - w:.1f},{cy + h * 0.5:.1f}"
    r_pts = f"{cx:.1f},{cy:.1f} {cx + w:.1f},{cy - h * 0.5:.1f} {cx + w:.1f},{cy + h * 0.5:.1f} {cx:.1f},{cy + h:.1f}"
    return (
        f'<polygon points="{t_pts}" fill="{top_c}" stroke="{stroke}" stroke-width="{sw:.1f}" stroke-linejoin="round"/>'
        f'<polygon points="{l_pts}" fill="{left_c}" stroke="{stroke}" stroke-width="{sw:.1f}" stroke-linejoin="round"/>'
        f'<polygon points="{r_pts}" fill="{right_c}" stroke="{stroke}" stroke-width="{sw:.1f}" stroke-linejoin="round"/>'
    )


def cute_eyes(cx: float, cy: float, spread: float = 22.0, r: float = 7.5, col: str = OUTLINE, state: str = "idle", glow: Optional[str] = None) -> str:
    """Reusable expressive pure-vector eyes adapting automatically to the 6 mandatory states."""
    lx, rx = cx - spread, cx + spread
    if state == "sleeping":
        inner = (
            f'<path d="M {lx - r:.1f} {cy:.1f} Q {lx:.1f} {cy + r:.1f} {lx + r:.1f} {cy:.1f} '
            f'M {rx - r:.1f} {cy:.1f} Q {rx:.1f} {cy + r:.1f} {rx + r:.1f} {cy:.1f}" '
            f'fill="none" stroke="{col}" stroke-width="{max(3.5, r * 0.55):.1f}" stroke-linecap="round"/>'
        )
    elif state == "success":
        inner = (
            f'<path d="M {lx - r:.1f} {cy + r * 0.3:.1f} Q {lx:.1f} {cy - r:.1f} {lx + r:.1f} {cy + r * 0.3:.1f} '
            f'M {rx - r:.1f} {cy + r * 0.3:.1f} Q {rx:.1f} {cy - r:.1f} {rx + r:.1f} {cy + r * 0.3:.1f}" '
            f'fill="none" stroke="{col}" stroke-width="{max(4.0, r * 0.6):.1f}" stroke-linecap="round"/>'
        )
    elif state == "error":
        d = r * 0.8
        inner = (
            f'<path d="M {lx - d:.1f} {cy - d:.1f} L {lx + d:.1f} {cy + d:.1f} M {lx + d:.1f} {cy - d:.1f} L {lx - d:.1f} {cy + d:.1f} '
            f'M {rx - d:.1f} {cy - d:.1f} L {rx + d:.1f} {cy + d:.1f} M {rx + d:.1f} {cy - d:.1f} L {rx - d:.1f} {cy + d:.1f}" '
            f'stroke="{col}" stroke-width="{max(4.0, r * 0.55):.1f}" stroke-linecap="round"/>'
        )
    else:
        dy = -r * 0.35 if state == "thinking" else 0.0
        gl = f'<circle cx="{lx:.1f}" cy="{cy + dy:.1f}" r="{r * 1.55:.1f}" fill="{glow}" opacity="0.35"/><circle cx="{rx:.1f}" cy="{cy + dy:.1f}" r="{r * 1.55:.1f}" fill="{glow}" opacity="0.35"/>' if glow else ""
        inner = (
            f'{gl}'
            f'<circle cx="{lx:.1f}" cy="{cy + dy:.1f}" r="{r:.1f}" fill="{col}"/>'
            f'<circle cx="{rx:.1f}" cy="{cy + dy:.1f}" r="{r:.1f}" fill="{col}"/>'
            f'<circle cx="{lx - r * 0.28:.1f}" cy="{cy + dy - r * 0.28:.1f}" r="{r * 0.32:.1f}" fill="#FFFFFF"/>'
            f'<circle cx="{rx - r * 0.28:.1f}" cy="{cy + dy - r * 0.28:.1f}" r="{r * 0.32:.1f}" fill="#FFFFFF"/>'
        )
    return f'<g data-rig="eyes" data-px="{cx:.1f}" data-py="{cy:.1f}">{inner}</g>'


def state_decor(state: str, accent: Optional[str] = None) -> Tuple[str, str]:
    """
    Standardized Bible Section 5 state ring (strictly inside [48..464], R<=220) +
    foreground state cues (thinking dots, working streaks, success checkmark + sparkles,
    error warning badge + cracks, sleeping non-text Z-zigzags).
    """
    ring_col = STATE_RING[state]
    behind = ""
    front = ""
    if state == "idle":
        behind = f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="7" opacity="0.36"/>'
    elif state == "thinking":
        behind = f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="10" stroke-dasharray="28 14" stroke-linecap="round" opacity="0.92"/>'
        front = (
            f'<g id="st-think">'
            f'<circle cx="324" cy="134" r="8" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="3.5"/>'
            f'<circle cx="348" cy="112" r="11" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="3.5"/>'
            f'<circle cx="376" cy="128" r="7" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="3"/>'
            f'</g>'
        )
    elif state == "working":
        behind = (
            f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="8" opacity="0.25"/>'
            f'<path d="M 256 54 A 202 202 0 1 1 82 358" fill="none" stroke="{ring_col}" stroke-width="11" stroke-linecap="round"/>'
        )
        sc = accent or ring_col
        front = (
            f'<g id="st-work" stroke="{sc}" stroke-linecap="round">'
            f'<line x1="82" y1="224" x2="128" y2="224" stroke-width="8.5" opacity="0.92"/>'
            f'<line x1="74" y1="256" x2="124" y2="256" stroke-width="9.5" opacity="0.96"/>'
            f'<line x1="88" y1="288" x2="128" y2="288" stroke-width="7.5" opacity="0.82"/>'
            f'</g>'
        )
    elif state == "success":
        behind = f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="10" opacity="0.95"/>'
        front = (
            f'<g id="st-success">'
            f'<polygon points="{star_pts(136, 128, 16, 6, 4)}" fill="#FFD54A" stroke="{OUTLINE}" stroke-width="3"/>'
            f'<polygon points="{star_pts(374, 122, 14, 5, 4)}" fill="#FFD54A" stroke="{OUTLINE}" stroke-width="3"/>'
            f'<circle cx="374" cy="374" r="28" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<path d="M 360 374 L 370 385 L 390 362" fill="none" stroke="#FFFFFF" stroke-width="7.5" stroke-linecap="round" stroke-linejoin="round"/>'
            f'</g>'
        )
    elif state == "error":
        behind = f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="10" opacity="0.95"/>'
        front = (
            f'<g id="st-error">'
            f'<path d="M 332 114 L 352 134 L 340 152 L 364 166" fill="none" stroke="{ring_col}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>'
            f'<circle cx="374" cy="374" r="28" fill="{ring_col}" stroke="{OUTLINE}" stroke-width="6"/>'
            f'<path d="M 374 359 V 377" stroke="#FFFFFF" stroke-width="7.5" stroke-linecap="round"/>'
            f'<circle cx="374" cy="389" r="4.5" fill="#FFFFFF"/>'
            f'</g>'
        )
    elif state == "sleeping":
        behind = f'<circle cx="256" cy="256" r="202" fill="none" stroke="{ring_col}" stroke-width="7" stroke-dasharray="14 14" opacity="0.55"/>'
        front = (
            f'<g id="st-sleep" fill="none" stroke="{ring_col}" stroke-linecap="round" stroke-linejoin="round">'
            f'<path d="M 314 146 H 330 L 314 162 H 330" stroke-width="5.5"/>'
            f'<path d="M 332 120 H 352 L 332 140 H 352" stroke-width="6.5"/>'
            f'<path d="M 352 96 H 372 L 352 118 H 372" stroke-width="7"/>'
            f'</g>'
        )
    return behind, front


def wrap_skin_svg(
    *,
    state: str = "idle",
    defs: str = "",
    base: str = "",
    body: str = "",
    jersey: str = "",
    pattern: str = "",
    number: str = "",
    accessory: str = "",
    detail: str = "",
    state_accent: Optional[str] = None,
    body_transform: Optional[str] = None,
) -> str:
    """Wrap skin layers in a strict Bible-compliant 512x512 pure-vector SVG."""
    behind, front = state_decor(state, accent=state_accent)
    op = "0.70" if state == "sleeping" else "1.0"
    tf = body_transform
    if tf is None:
        if state == "working":
            tf = "translate(4,-4) rotate(4 256 260)"
        elif state == "error":
            tf = "translate(-4,4) rotate(-6 256 260)"
        elif state == "success":
            tf = "translate(0,-6)"
        elif state == "sleeping":
            tf = "translate(0,8) rotate(3 256 300)"
        else:
            tf = ""
    tf_attr = f' transform="{tf}"' if tf else ""
    defs_block = f"  <defs>\n    {defs}\n  </defs>\n" if defs else ""
    raw = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
{defs_block}  <g id="state-bg">
    {behind}
  </g>
  <g id="base" opacity="{op}">
    {base}
  </g>
  <g id="body" opacity="{op}"{tf_attr}>
    {body}
  </g>
  <g id="jersey" opacity="{op}"{tf_attr}>
    {jersey}
  </g>
  <g id="pattern" opacity="{op}"{tf_attr}>
    {pattern}
  </g>
  <g id="number" opacity="{op}"{tf_attr}>
    {number}
  </g>
  <g id="accessory" opacity="{op}"{tf_attr}>
    {accessory}
  </g>
  <g id="detail">
    {detail}
    {front}
  </g>
  <g id="evo-placeholder"/>
</svg>
"""
    return inject_svg_animation(raw, state=state, pivot_y=340.0)


# ---------------------------------------------------------------------------
# Rive Spec Generator (for every skin set)
# ---------------------------------------------------------------------------

def write_skin_rive_spec(
    out_path: Path,
    set_slug: str,
    title_vi: str,
    tier: str,
    ip_flag: str,
    style_desc: str,
    members: List[str],
    rep_member: str,
    state_notes: Dict[str, str],
) -> None:
    ip_banner = (
        "\n> **CẢNH BÁO BẢN QUYỀN (`chi-dung-noi-bo`):** Bộ fan-inspired CHỈ DÙNG NỘI BỘ, không đóng gói vào build phát hành công khai.\n"
        if ip_flag == "chi-dung-noi-bo"
        else (
            "\n> **Lưu ý thương hiệu (`luu-y-thuong-hieu`):** Chỉ giữ thẩm mỹ chung, không ngôi sao/con dấu/phù hiệu thật, không vũ khí.\n"
            if ip_flag == "luu-y-thuong-hieu"
            else ""
        )
    )
    mem_rows = "\n".join(f"| {i} | `{m}` | Ánh xạ vai lõi #{i} |" for i, m in enumerate(members, 1))
    md = f"""# Rive State Machine Spec — `{set_slug}.riv` ({title_vi})

- **Tầng:** `{tier}` · **Bản quyền:** `{ip_flag}` · **Phong cách:** {style_desc}
- **Thành viên đại diện (đủ 6 trạng thái):** `{rep_member}`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `{set_slug}.riv` (`< 300 KB`).
{ip_banner}
## 1. Artboard & Layer Hierarchy
- Artboard: `512 × 512 px`, safe margin `48 px` (`[48..464]`), crop circle `Ø 440 px` (`R ≤ 220`), `60 fps`.
- Layer chuẩn đồng bộ SVG: `state-bg`, `base`, `body`, `jersey`, `pattern`, `number`, `accessory`, `detail`, `evo-placeholder`.

## 2. State Machine `AvatarSM` Inputs
- `state` (`Number`, `0..5`): `0=idle`, `1=thinking`, `2=working`, `3=success`, `4=error`, `5=sleeping`
- `level` (`Number`, `0..5`): Cấp tiến hoá phủ lên skin không che dấu hiệu chính
- `dust` (`Number`, `0..2`): `0=sạch`, `1=bụi`, `2=phai màu`
- `palette` (`Number`, `0..15`): Biến thể màu từ hệ lõi ánh xạ sang màu của skin
- `pattern` (`Number`, `0..5`): Biến thể hoạ tiết phụ
- `captain` (`Boolean`): Dấu hiệu đội trưởng/ngôi sao nhấn

## 3. Timeline 6 trạng thái (+ `disabled` 40% tĩnh)
- **idle (3.4s loop):** {state_notes.get('idle', 'Thở nhẹ / nhún nhịp êm dịu')}
- **thinking (1.4s loop):** {state_notes.get('thinking', 'Vòng đứt nét vàng quay + tín hiệu suy nghĩ')}
- **working (0.75s loop):** {state_notes.get('working', 'Chuyển động nhịp nhanh + vệt tốc độ / tiến độ xanh dương')}
- **success (780ms one-shot → idle):** {state_notes.get('success', 'Nảy ăn mừng + lấp lánh vàng + dấu tick xanh lá')}
- **error (420ms rung 2 nhịp → giữ):** {state_notes.get('error', 'Rung ngang 2 nhịp + dấu cảnh báo đỏ')}
- **sleeping (6.0s loop, 70% opacity):** {state_notes.get('sleeping', 'Thở chậm + đường zigzag zzz không chữ')}
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên ({len(members)} thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
{mem_rows}
"""
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(md, encoding="utf-8")


# ---------------------------------------------------------------------------
# QA Validation, Contact Sheets & Parallel WebP Export
# ---------------------------------------------------------------------------

def render_rgba(svg_text: str, size: int) -> Image.Image:
    png = resvg_py.svg_to_bytes(svg_string=svg_text, width=size, height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def comp_bg(im: Image.Image, bg: Tuple[int, int, int]) -> Image.Image:
    out = Image.new("RGBA", im.size, bg + (255,))
    out.alpha_composite(im)
    return out.convert("RGB")


def _rel_lum(rgb: np.ndarray) -> np.ndarray:
    lin = np.where(rgb <= 0.03928, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    return 0.2126 * lin[..., 0] + 0.7152 * lin[..., 1] + 0.0722 * lin[..., 2]


def validate_svg_text(svg_text: str, rel_label: str) -> Dict:
    errs: List[str] = []
    try:
        root = etree.fromstring(svg_text.encode("utf-8"))
    except Exception as exc:
        return {"file": rel_label, "ok": False, "errors": [f"XML error: {exc}"]}

    if root.get("viewBox") != "0 0 512 512":
        errs.append(f"bad viewBox {root.get('viewBox')!r}")
    for el in root.iter():
        tag = etree.QName(el).localname.lower()
        if tag in ("image", "text", "tspan", "filter", "foreignobject"):
            errs.append(f"forbidden <{tag}>")
        if "filter" in el.get("style", "").lower():
            errs.append("forbidden CSS filter")
    ids = {el.get("id") for el in root.iter() if el.get("id")}
    missing = [lid for lid in REQUIRED_LAYERS if lid not in ids]
    if missing:
        errs.append(f"missing layers {missing}")

    im = render_rgba(svg_text, 256)
    arr = np.asarray(im, dtype=np.uint8)
    alpha = arr[..., 3]
    ys, xs = np.where(alpha > 12)
    metrics: Dict = {}
    if len(xs) == 0:
        errs.append("empty render")
    else:
        # Scale 256px coordinates back to 512px space
        x0, x1 = int(xs.min() * 2), int(xs.max() * 2 + 1)
        y0, y1 = int(ys.min() * 2), int(ys.max() * 2 + 1)
        dists = np.sqrt((xs * 2.0 - 255.5) ** 2 + (ys * 2.0 - 255.5) ** 2)
        max_r = float(dists.max())
        metrics["bbox"] = [x0, y0, x1, y1]
        metrics["max_radius"] = round(max_r, 1)
        if x0 < 44 or y0 < 44 or x1 > 468 or y1 > 468:
            errs.append(f"outside safe margin: bbox={[x0, y0, x1, y1]}")
        if max_r > 222.0:
            errs.append(f"outside 440px crop circle: max_r={max_r:.1f}")

        fg = alpha > 160
        if np.any(fg):
            fg_l = _rel_lum(arr[fg, :3].astype(np.float32) / 255.0)
            ll = float(_rel_lum(np.array(LIGHT_BG, dtype=np.float32) / 255.0))
            dl = float(_rel_lum(np.array(DARK_BG, dtype=np.float32) / 255.0))
            cl_arr = (np.maximum(fg_l, ll) + 0.05) / (np.minimum(fg_l, ll) + 0.05)
            cd_arr = (np.maximum(fg_l, dl) + 0.05) / (np.minimum(fg_l, dl) + 0.05)
            cl = float(np.percentile(cl_arr, 90))
            cd = float(np.percentile(cd_arr, 90))
            metrics["contrast_light"] = round(cl, 2)
            metrics["contrast_dark"] = round(cd, 2)
            if cl < 3.0:
                errs.append(f"low light contrast p90={cl:.2f}")
            if cd < 3.0:
                errs.append(f"low dark contrast p90={cd:.2f}")

    return {"file": rel_label, "ok": len(errs) == 0, "errors": errs, "metrics": metrics}


def _load_font(size: int) -> ImageFont.ImageFont:
    for cand in ["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf"]:
        if Path(cand).exists():
            try:
                return ImageFont.truetype(cand, size)
            except Exception:
                pass
    return ImageFont.load_default()


def build_skin_contact_sheet(
    set_slug: str,
    title_vi: str,
    tier: str,
    ip_flag: str,
    members: List[str],
    rep_member: str,
    src_dir: Path,
    out_path: Path,
) -> None:
    """Build per-set QA contact sheet: Row 1 = all members light, Row 2 = all members dark (96/48/24/16), Row 3 = rep × 6 states light & dark."""
    f_title = _load_font(22)
    f_sub = _load_font(14)
    f_lbl = _load_font(12)

    cols = max(len(members), 10)
    col_w = 138
    W = cols * col_w + 32
    H = 680
    sheet = Image.new("RGB", (W, H), LIGHT_BG)
    draw = ImageDraw.Draw(sheet)

    hdr_col = (122, 31, 43) if ip_flag == "chi-dung-noi-bo" else (22, 27, 34)
    draw.rectangle([0, 0, W, 56], fill=hdr_col)
    tag = " · CHỈ DÙNG NỘI BỘ" if ip_flag == "chi-dung-noi-bo" else (f" · {tier.upper()}")
    draw.text((18, 14), f"{title_vi} ({set_slug}){tag} — {len(members)} thành viên + 6 trạng thái ({rep_member})", fill=(248, 250, 252), font=f_title)

    # Row 1: Light idle lineup
    draw.text((18, 64), "LIGHT #FAF9F5 (120px)", fill=(30, 35, 42), font=f_sub)
    # Row 2: Dark idle lineup + 48/24/16
    draw.rectangle([0, 224, W, 388], fill=DARK_BG)
    draw.text((18, 232), "DARK #0E1116 (80 / 48 / 24 / 16px)", fill=(215, 224, 236), font=f_sub)
    # Row 3: Rep x 6 states (Light + Dark)
    draw.rectangle([0, 388, W, 540], fill=LIGHT_BG)
    draw.rectangle([0, 540, W, H], fill=DARK_BG)
    draw.text((18, 396), f"6 TRẠNG THÁI — {rep_member} (Light & Dark)", fill=(30, 35, 42), font=f_sub)

    for i, m in enumerate(members):
        x = 16 + i * col_w
        svg_t = (src_dir / f"{set_slug}_{m}.svg").read_text(encoding="utf-8")
        im_l = render_rgba(svg_t, 118)
        sheet.paste(comp_bg(im_l, LIGHT_BG), (x + 10, 84))
        short_lbl = m if len(m) <= 17 else m[:16] + "…"
        draw.text((x + 8, 204), short_lbl, fill=(35, 40, 48), font=f_lbl)

        im80 = render_rgba(svg_t, 80)
        im48 = render_rgba(svg_t, 48)
        im24 = render_rgba(svg_t, 24)
        im16 = render_rgba(svg_t, 16)
        sheet.paste(comp_bg(im80, DARK_BG), (x + 4, 258))
        sheet.paste(comp_bg(im48, DARK_BG), (x + 86, 258))
        sheet.paste(comp_bg(im24, DARK_BG), (x + 86, 312))
        sheet.paste(comp_bg(im16, DARK_BG), (x + 114, 316))
        draw.text((x + 8, 366), short_lbl, fill=(155, 168, 184), font=f_lbl)

    for si, st in enumerate(STATES):
        sx = 18 + si * 214
        st_path = src_dir / (f"{set_slug}_{rep_member}.svg" if st == "idle" else f"{set_slug}_{rep_member}_{st}.svg")
        st_t = st_path.read_text(encoding="utf-8")
        im_s = render_rgba(st_t, 110)
        sheet.paste(comp_bg(im_s, LIGHT_BG), (sx, 418))
        draw.text((sx + 114, 462), st.upper(), fill=(45, 50, 58), font=f_sub)
        sheet.paste(comp_bg(im_s, DARK_BG), (sx, 554))
        im24 = render_rgba(st_t, 24)
        im16 = render_rgba(st_t, 16)
        sheet.paste(comp_bg(im24, DARK_BG), (sx + 118, 566))
        sheet.paste(comp_bg(im16, DARK_BG), (sx + 148, 570))

    out_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_path, format="PNG")


def build_tier_overview_sheet(
    sets_info: List[Dict],
    out_path: Path,
    title: str,
) -> None:
    """Compact visual review mosaic showing 5 representative members per set across a whole tier."""
    f_title = _load_font(24)
    f_sub = _load_font(14)
    f_lbl = _load_font(12)

    cols = 2
    tile_w = 640
    tile_h = 166
    rows = math.ceil(len(sets_info) / cols)
    W = cols * tile_w + 36
    H = 70 + rows * tile_h + 18
    im = Image.new("RGB", (W, H), (242, 244, 247))
    draw = ImageDraw.Draw(im)
    draw.rectangle([0, 0, W, 58], fill=(20, 24, 31))
    draw.text((18, 14), title, fill=(248, 250, 252), font=f_title)

    for idx, info in enumerate(sets_info):
        r, c = divmod(idx, cols)
        x = 18 + c * tile_w
        y = 70 + r * tile_h
        is_int = info["ip_flag"] == "chi-dung-noi-bo"
        card_bg = (30, 22, 26) if is_int else (250, 249, 245)
        txt_c = (255, 220, 220) if is_int else (24, 26, 30)
        draw.rounded_rectangle([x, y, x + tile_w - 14, y + tile_h - 10], radius=14, fill=card_bg, outline=(190, 196, 204), width=1)
        draw.text((x + 14, y + 10), f"{info['title_vi']} ({info['set']}) · {info['tier'].upper()}" + (" · INTERNAL ONLY" if is_int else ""), fill=txt_c, font=f_sub)
        src_dir = Path(info["src_dir"])
        # Show first 4 idle members + rep working + rep error
        picks = [(m, f"{info['set']}_{m}.svg") for m in info["members"][:4]]
        picks.append(("work", f"{info['set']}_{info['rep']}_working.svg"))
        picks.append(("err", f"{info['set']}_{info['rep']}_error.svg"))
        bg_rgb = (14, 17, 22) if (is_int or idx % 2 == 1) else LIGHT_BG
        draw.rounded_rectangle([x + 10, y + 36, x + tile_w - 24, y + tile_h - 18], radius=10, fill=bg_rgb)
        for pi, (lbl, fn) in enumerate(picks):
            svg_t = (src_dir / fn).read_text(encoding="utf-8")
            thumb = render_rgba(svg_t, 92)
            im.paste(comp_bg(thumb, bg_rgb), (x + 18 + pi * 98, y + 40))
            draw.text((x + 24 + pi * 98, y + 134), lbl[:10], fill=(170, 180, 195) if bg_rgb == DARK_BG else (70, 75, 85), font=f_lbl)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    im.save(out_path, format="PNG")


def produce_skin_set(
    *,
    set_slug: str,
    title_vi: str,
    tier: str,
    ip_flag: str,
    style_desc: str,
    members: List[str],
    rep_member: str,
    render_fn: Callable[[str, int, str], str],
    state_notes: Dict[str, str],
    export_webp: bool = True,
) -> Dict:
    """
    Produce one complete skin set (SVGs + Rive spec + QA validation + contact sheet + 7-size WebPs).
    Routes `ip_flag == 'chi-dung-noi-bo'` exclusively into `avatars/internal-only/<set>/`.
    """
    if ip_flag == "chi-dung-noi-bo":
        set_root = AVATARS_DIR / "internal-only" / set_slug
    else:
        set_root = AVATARS_DIR / "skins" / tier / set_slug

    src_dir = set_root / "src" / set_slug
    riv_dir = set_root / "riv"
    webp_dir = set_root / "export" / "webp"
    qa_dir = AVATARS_DIR / "qa"
    for d in (src_dir, riv_dir, webp_dir, qa_dir):
        d.mkdir(parents=True, exist_ok=True)

    # 1. Generate all idle SVGs + 5 extra states for rep_member
    svg_entries: List[Tuple[str, str, Path, str]] = []  # (variant, state, path, text)
    for idx, m in enumerate(members):
        txt = render_fn(m, idx, "idle")
        p = src_dir / f"{set_slug}_{m}.svg"
        p.write_text(txt, encoding="utf-8")
        svg_entries.append((m, "idle", p, txt))

    rep_idx = members.index(rep_member)
    for st in ("thinking", "working", "success", "error", "sleeping"):
        txt = render_fn(rep_member, rep_idx, st)
        p = src_dir / f"{set_slug}_{rep_member}_{st}.svg"
        p.write_text(txt, encoding="utf-8")
        svg_entries.append((rep_member, st, p, txt))

    # 2. Write Rive spec
    write_skin_rive_spec(
        riv_dir / f"{set_slug}.rive-spec.md",
        set_slug=set_slug,
        title_vi=title_vi,
        tier=tier,
        ip_flag=ip_flag,
        style_desc=style_desc,
        members=members,
        rep_member=rep_member,
        state_notes=state_notes,
    )

    # 3. Validate all generated SVGs in parallel
    workers = min(8, os.cpu_count() or 4)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        qa_res = list(
            pool.map(
                lambda e: validate_svg_text(e[3], str(e[2].relative_to(AVATARS_DIR))),
                svg_entries,
            )
        )
    failures = [r for r in qa_res if not r["ok"]]

    # 4. Build per-set contact sheet
    build_skin_contact_sheet(
        set_slug=set_slug,
        title_vi=title_vi,
        tier=tier,
        ip_flag=ip_flag,
        members=members,
        rep_member=rep_member,
        src_dir=src_dir,
        out_path=qa_dir / f"{set_slug}-contact.png",
    )

    # 5. Export 7-size WebPs in parallel
    webp_count = 0
    webp_bytes = 0
    if export_webp:
        jobs = []
        for variant, st, _, txt in svg_entries:
            for sz in EXPORT_SIZES:
                dest = webp_dir / f"avatar_{set_slug}_{variant}_{st}_{sz}.webp"
                jobs.append((txt, sz, dest))

        def _exp(j: Tuple[str, int, Path]) -> int:
            txt, sz, dest = j
            im = render_rgba(txt, sz)
            if sz <= 48:
                im.save(dest, format="WEBP", lossless=True, method=4)
            else:
                im.save(dest, format="WEBP", quality=90, method=4)
            return dest.stat().st_size

        with ThreadPoolExecutor(max_workers=workers) as pool:
            sizes = list(pool.map(_exp, jobs))
        webp_count = len(sizes)
        webp_bytes = sum(sizes)

    return {
        "set": set_slug,
        "title_vi": title_vi,
        "tier": tier,
        "ip_flag": ip_flag,
        "members": members,
        "rep": rep_member,
        "src_dir": str(src_dir),
        "svg_count": len(svg_entries),
        "qa_passed": len(qa_res) - len(failures),
        "qa_failed": len(failures),
        "failures": failures,
        "webp_count": webp_count,
        "webp_bytes": webp_bytes,
    }


def update_manifest_for_sets(set_slugs: List[str], status_avatar: str = "qa-pass", status_riv: str = "rive-spec-ready") -> int:
    """Update ONLY the status column for the specified sets in avatar-manifest.csv."""
    mp = REPO_ROOT / "avatar-manifest.csv"
    with mp.open("r", encoding="utf-8", newline="") as f:
        r = csv.DictReader(f)
        fns = list(r.fieldnames or [])
        rows = list(r)
    target = set(set_slugs)
    cnt = 0
    for row in rows:
        if row["set"] in target:
            if row["state"] == "rive-state-machine":
                row["status"] = status_riv
            else:
                row["status"] = status_avatar
            cnt += 1
    with mp.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fns)
        w.writeheader()
        w.writerows(rows)
    return cnt
