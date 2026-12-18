#!/usr/bin/env python3
"""
GĐ2 Generator: 12 Evolution Overlay SVGs (core-doi-hinh/evolution/)
+ 2 Glance Home-Screen Widget Visual Specs/Assets (widgets/widget-small, widgets/widget-medium)
+ 36 WebP exports (48/96/192) + Evolution & Widget QA contact sheets.

Strict Bible compliance:
- 512x512 master canvas, pure vector (NO <image>, NO <text>, NO <filter>).
- Standard layers including `evo-*` layers.
- Never obscures the jersey chest number box (x=218..294, y=234..302).
- Glow/aura stays within 16px edge allowance (R <= 240px); non-glow stays inside 48px safe margin & 440px crop circle.
"""

from __future__ import annotations
import io
import json
import math
from pathlib import Path
from typing import Dict, List, Tuple

from PIL import Image, ImageDraw, ImageFont
import resvg_py

import doi_hinh_svg as dh
from svg_animator import inject_svg_animation

OUTLINE = "#1A1D24"
GOLD = "#FFD54A"
GOLD_MEDAL = "#D4A73A"
GOLD_DARK = "#9E7416"
DUST_COL = "#A89F91"


def _evo_wrapper(evo_id: str, inner: str, defs: str = "") -> str:
    defs_block = f"  <defs>\n    {defs}\n  </defs>\n" if defs else ""
    raw = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
{defs_block}  <g id="base"/>
  <g id="body"/>
  <g id="jersey"/>
  <g id="pattern"/>
  <g id="number"/>
  <g id="accessory"/>
  <g id="detail"/>
  <g id="{evo_id}">
    {inner}
  </g>
</svg>
"""
    return inject_svg_animation(raw, state="evo", pivot_y=256.0)


def _medal_disc(cx: float, cy: float, r: float, bg: str, icon_svg: str) -> str:
    """Reusable crisp circular medal with gold bezel and ribbon stub (pure vector)."""
    return f"""<g>
      <path d="M {cx - r * 0.42:.1f} {cy - r * 0.85:.1f} L {cx - r * 0.58:.1f} {cy - r * 1.42:.1f} H {cx + r * 0.58:.1f} L {cx + r * 0.42:.1f} {cy - r * 0.85:.1f} Z" fill="{bg}" stroke="{OUTLINE}" stroke-width="{max(3.5, r * 0.14):.1f}" stroke-linejoin="round"/>
      <circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{GOLD_MEDAL}" stroke="{OUTLINE}" stroke-width="{max(4.0, r * 0.15):.1f}"/>
      <circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r * 0.78:.1f}" fill="{bg}" stroke="{GOLD}" stroke-width="{max(2.5, r * 0.08):.1f}"/>
      {icon_svg}
      <ellipse cx="{cx - r * 0.28:.1f}" cy="{cy - r * 0.30:.1f}" rx="{r * 0.22:.1f}" ry="{r * 0.13:.1f}" transform="rotate(-28 {cx - r * 0.28:.1f} {cy - r * 0.30:.1f})" fill="#FFFFFF" opacity="0.45"/>
    </g>"""


def build_evolution_svgs() -> Dict[str, str]:
    """Generate all 12 GĐ2 evolution overlay SVGs (keys match manifest variant slugs)."""
    svgs: Dict[str, str] = {}

    # 1. evo-l1-tap-su: Collar & sleeve accent trim (leaves chest number 100% clear)
    svgs["evo-l1-tap-su"] = _evo_wrapper(
        "evo-l1-tap-su",
        f"""<path d="M 220 195 Q 256 226 292 195" fill="none" stroke="{OUTLINE}" stroke-width="14" stroke-linecap="round"/>
    <path d="M 220 195 Q 256 226 292 195" fill="none" stroke="{GOLD}" stroke-width="8" stroke-linecap="round"/>
    <path d="M 182 232 L 194 246 M 330 232 L 318 246" fill="none" stroke="{OUTLINE}" stroke-width="12" stroke-linecap="round"/>
    <path d="M 182 232 L 194 246 M 330 232 L 318 246" fill="none" stroke="{GOLD}" stroke-width="6.5" stroke-linecap="round"/>""",
    )

    # 2. evo-l2-chinh-thuc: Protective sleeve badges + metallic gold rim around tabletop base
    svgs["evo-l2-chinh-thuc"] = _evo_wrapper(
        "evo-l2-chinh-thuc",
        f"""<g>
      <rect x="174" y="226" width="22" height="12" rx="4" transform="rotate(-18 185 232)" fill="{GOLD_MEDAL}" stroke="{OUTLINE}" stroke-width="4"/>
      <rect x="316" y="226" width="22" height="12" rx="4" transform="rotate(18 327 232)" fill="{GOLD_MEDAL}" stroke="{OUTLINE}" stroke-width="4"/>
      <ellipse cx="256" cy="434" rx="95" ry="19" fill="none" stroke="{OUTLINE}" stroke-width="9"/>
      <ellipse cx="256" cy="434" rx="95" ry="19" fill="none" stroke="{GOLD}" stroke-width="4.5"/>
      <path d="M 182 426 Q 256 414 330 426" fill="none" stroke="#FFFFFF" stroke-width="3" stroke-linecap="round" opacity="0.7"/>
    </g>""",
    )

    # 3. evo-l3-ky-cuu: 3 mini achievement medal slots on upper right chest (y=218, strictly above shirt number!)
    svgs["evo-l3-ky-cuu"] = _evo_wrapper(
        "evo-l3-ky-cuu",
        f"""<g>
      <circle cx="280" cy="218" r="8.5" fill="#D7263D" stroke="{GOLD}" stroke-width="3"/>
      <circle cx="297" cy="218" r="8.5" fill="#2E9E5B" stroke="{GOLD}" stroke-width="3"/>
      <circle cx="314" cy="218" r="8.5" fill="#2F6FD6" stroke="{GOLD}" stroke-width="3"/>
      <circle cx="280" cy="218" r="10.2" fill="none" stroke="{OUTLINE}" stroke-width="2.2"/>
      <circle cx="297" cy="218" r="10.2" fill="none" stroke="{OUTLINE}" stroke-width="2.2"/>
      <circle cx="314" cy="218" r="10.2" fill="none" stroke="{OUTLINE}" stroke-width="2.2"/>
    </g>""",
    )

    # 4. evo-l4-huyen-thoai: Luminous golden ground glow around base + radiant outer avatar frame (R <= 232)
    svgs["evo-l4-huyen-thoai"] = _evo_wrapper(
        "evo-l4-huyen-thoai",
        f"""<g>
      <ellipse cx="256" cy="436" rx="122" ry="26" fill="none" stroke="{GOLD}" stroke-width="10" opacity="0.45"/>
      <ellipse cx="256" cy="436" rx="112" ry="22" fill="none" stroke="{GOLD}" stroke-width="5.5" opacity="0.90"/>
      <circle cx="256" cy="256" r="214" fill="none" stroke="{GOLD}" stroke-width="7" opacity="0.88"/>
      <circle cx="256" cy="256" r="222" fill="none" stroke="#FFE082" stroke-width="4" opacity="0.45"/>
    </g>""",
    )

    # 5. evo-l5-huyen-thoai-vang: Golden aura halo + star sparkles + golden crown accent (R <= 238, never hides number)
    def sparkle(x: float, y: float, r: float) -> str:
        r2 = r * 0.32
        pts = [
            (x, y - r), (x + r2, y - r2), (x + r, y), (x + r2, y + r2),
            (x, y + r), (x - r2, y + r2), (x - r, y), (x - r2, y - r2),
        ]
        p = " ".join(f"{px:.1f},{py:.1f}" for px, py in pts)
        return f'<polygon points="{p}" fill="#FFF7C2" stroke="{GOLD_DARK}" stroke-width="2.5" stroke-linejoin="round"/>'

    svgs["evo-l5-huyen-thoai-vang"] = _evo_wrapper(
        "evo-l5-huyen-thoai-vang",
        f"""<g>
      <circle cx="256" cy="256" r="230" fill="url(#l5Aura)"/>
      <circle cx="256" cy="256" r="214" fill="none" stroke="{GOLD}" stroke-width="10" opacity="0.95"/>
      <circle cx="256" cy="256" r="224" fill="none" stroke="#FFF3B0" stroke-width="4" stroke-dasharray="18 12" opacity="0.85"/>
      <ellipse cx="256" cy="436" rx="126" ry="28" fill="none" stroke="{GOLD}" stroke-width="12" opacity="0.55"/>
      <ellipse cx="256" cy="436" rx="112" ry="22" fill="none" stroke="#FFF7C2" stroke-width="5" opacity="0.95"/>
      {sparkle(116, 134, 18)}
      {sparkle(398, 132, 16)}
      {sparkle(96, 264, 12)}
      {sparkle(414, 248, 14)}
      {sparkle(154, 88, 11)}
      {sparkle(358, 86, 11)}
    </g>""",
        defs=(
            '<radialGradient id="l5Aura" cx="50%" cy="50%" r="50%">'
            '<stop offset="68%" stop-color="#FFD54A" stop-opacity="0"/>'
            '<stop offset="92%" stop-color="#FFD54A" stop-opacity="0.34"/>'
            '<stop offset="100%" stop-color="#FFE082" stop-opacity="0"/>'
            "</radialGradient>"
        ),
    )

    # 6. evo-dust: Soft dust haze + base dust motes (3-7 days inactive)
    svgs["evo-dust"] = _evo_wrapper(
        "evo-dust",
        f"""<g>
      <circle cx="256" cy="256" r="204" fill="{DUST_COL}" opacity="0.14"/>
      <g fill="{DUST_COL}" stroke="#6E665C" stroke-width="2">
        <circle cx="164" cy="430" r="6.5" opacity="0.88"/>
        <circle cx="184" cy="442" r="4.5" opacity="0.82"/>
        <circle cx="332" cy="434" r="7" opacity="0.88"/>
        <circle cx="350" cy="422" r="4" opacity="0.78"/>
        <circle cx="212" cy="446" r="3.8" opacity="0.76"/>
        <circle cx="298" cy="445" r="4.5" opacity="0.80"/>
        <circle cx="156" cy="186" r="4" opacity="0.55"/>
        <circle cx="356" cy="176" r="3.5" opacity="0.55"/>
      </g>
      <path d="M 152 436 Q 170 426 192 434 M 316 436 Q 338 424 358 434" fill="none" stroke="{DUST_COL}" stroke-width="5" stroke-linecap="round" opacity="0.72"/>
    </g>""",
    )

    # 7. evo-faded: Stronger washed-out veil (>7 days inactive, -45% saturation feel + patina)
    svgs["evo-faded"] = _evo_wrapper(
        "evo-faded",
        f"""<g>
      <circle cx="256" cy="256" r="204" fill="#9CA3AF" opacity="0.28"/>
      <path d="M 118 164 H 394 M 96 248 H 416 M 118 334 H 394" stroke="#E5E7EB" stroke-width="3" stroke-dasharray="16 24" opacity="0.35"/>
      <g fill="#7D766B" stroke="#524C44" stroke-width="2">
        <circle cx="160" cy="430" r="8" opacity="0.85"/>
        <circle cx="182" cy="444" r="5" opacity="0.80"/>
        <circle cx="336" cy="432" r="8.5" opacity="0.85"/>
        <circle cx="356" cy="420" r="5" opacity="0.75"/>
        <circle cx="222" cy="448" r="5" opacity="0.75"/>
        <circle cx="288" cy="446" r="5.5" opacity="0.78"/>
      </g>
    </g>""",
    )

    # 8..12. 5 Hero Medals (designed both as crisp standalone emblems centered at 256,256 for 48/96/192 badge export!)
    # 8. evo-medal-bug: Crimson medal + stylized geometric beetle icon
    bug_icon = f"""<g fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="5" stroke-linejoin="round" stroke-linecap="round">
      <ellipse cx="256" cy="272" rx="36" ry="44"/>
      <circle cx="256" cy="222" r="20"/>
      <line x1="256" y1="234" x2="256" y2="314" stroke="{OUTLINE}" stroke-width="6"/>
      <path d="M 220 256 L 194 244 M 218 278 L 192 278 M 222 298 L 198 312 M 292 256 L 318 244 M 294 278 L 320 278 M 290 298 L 314 312" fill="none" stroke="#FFFFFF" stroke-width="8"/>
      <path d="M 244 206 L 230 186 M 268 206 L 282 186" fill="none" stroke="#FFFFFF" stroke-width="7"/>
    </g>"""
    svgs["evo-medal-bug"] = _evo_wrapper("evo-medal-bug", _medal_disc(256, 272, 118, "#D7263D", bug_icon))

    # 9. evo-medal-release: Emerald medal + upward launch arrow
    rel_icon = f"""<g>
      <path d="M 256 196 L 312 262 H 276 V 336 H 236 V 262 H 200 Z" fill="#FFFFFF" stroke="{OUTLINE}" stroke-width="7" stroke-linejoin="round"/>
      <rect x="236" y="346" width="40" height="14" rx="5" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4"/>
    </g>"""
    svgs["evo-medal-release"] = _evo_wrapper("evo-medal-release", _medal_disc(256, 272, 118, "#2E9E5B", rel_icon))

    # 10. evo-medal-review: Cobalt medal + crisp magnifying glass
    rev_icon = f"""<g>
      <circle cx="242" cy="256" r="44" fill="#93C5FD" stroke="#FFFFFF" stroke-width="14"/>
      <circle cx="242" cy="256" r="51" fill="none" stroke="{OUTLINE}" stroke-width="6"/>
      <line x1="278" y1="292" x2="316" y2="330" stroke="{OUTLINE}" stroke-width="24" stroke-linecap="round"/>
      <line x1="278" y1="292" x2="316" y2="330" stroke="#FFFFFF" stroke-width="13" stroke-linecap="round"/>
      <path d="M 222 242 Q 232 228 248 232" fill="none" stroke="#FFFFFF" stroke-width="7" stroke-linecap="round"/>
    </g>"""
    svgs["evo-medal-review"] = _evo_wrapper("evo-medal-review", _medal_disc(256, 272, 118, "#2F6FD6", rev_icon))

    # 11. evo-medal-night: Violet medal + crescent moon & twin stars
    night_icon = f"""<g>
      <path d="M 278 214 A 56 56 0 1 0 296 318 A 44 44 0 1 1 278 214 Z" fill="#FFF7C2" stroke="{OUTLINE}" stroke-width="6" stroke-linejoin="round"/>
      <polygon points="292,232 297,246 312,248 300,258 304,272 292,264 280,272 284,258 272,248 287,246" fill="{GOLD}" stroke="{OUTLINE}" stroke-width="4" stroke-linejoin="round"/>
    </g>"""
    svgs["evo-medal-night"] = _evo_wrapper("evo-medal-night", _medal_disc(256, 272, 118, "#6D3FD6", night_icon))

    # 12. evo-medal-streak: Golden medal + bold flame icon
    streak_icon = f"""<g>
      <path d="M 258 194 C 288 228 310 256 306 292 C 302 326 278 344 256 344 C 228 344 206 322 206 290 C 206 266 220 246 232 232 C 232 248 240 256 246 254 C 242 230 248 210 258 194 Z" fill="#FF6B35" stroke="{OUTLINE}" stroke-width="6.5" stroke-linejoin="round"/>
      <path d="M 256 248 C 272 268 282 284 278 306 C 276 322 266 330 256 330 C 242 330 232 318 232 302 C 232 286 244 268 256 248 Z" fill="#FFF3B0"/>
    </g>"""
    svgs["evo-medal-streak"] = _evo_wrapper("evo-medal-streak", _medal_disc(256, 272, 118, "#D4A73A", streak_icon))

    return svgs


def _load_font(size: int) -> ImageFont.ImageFont:
    for cand in ["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf"]:
        if Path(cand).exists():
            try:
                return ImageFont.truetype(cand, size)
            except Exception:
                pass
    return ImageFont.load_default()


def generate_phase2_assets(avatars_dir: Path) -> Dict:
    """Generate all GĐ2 SVGs, 36 evolution WebPs, widget previews, and GĐ2 QA contact sheets."""
    core_dir = avatars_dir / "core-doi-hinh"
    evo_dir = core_dir / "evolution"
    webp_dir = core_dir / "export" / "webp"
    set_dir = core_dir / "src" / "doi-hinh"
    qa_dir = avatars_dir / "qa"
    w_small_dir = avatars_dir / "widgets" / "widget-small"
    w_med_dir = avatars_dir / "widgets" / "widget-medium"

    for d in (evo_dir, webp_dir, qa_dir, w_small_dir, w_med_dir):
        d.mkdir(parents=True, exist_ok=True)

    # 1. Write 12 evolution SVGs & export 36 WebPs (48, 96, 192)
    evo_svgs = build_evolution_svgs()
    webp_count = 0
    webp_bytes = 0
    for slug, text in evo_svgs.items():
        (evo_dir / f"{slug}.svg").write_text(text, encoding="utf-8")
        for sz in (48, 96, 192):
            png = resvg_py.svg_to_bytes(svg_string=text, width=sz, height=sz)
            im = Image.open(io.BytesIO(png)).convert("RGBA")
            out = webp_dir / f"avatar_doi-hinh_{slug}_overlay_{sz}.webp"
            if sz <= 48:
                im.save(out, format="WEBP", lossless=True, method=4)
            else:
                im.save(out, format="WEBP", quality=90, method=4)
            webp_count += 1
            webp_bytes += out.stat().st_size

    # 2. Build Evolution Overlay Contact Sheet (proving overlays stack cleanly over all 6 states without hiding shirt number!)
    f_title = _load_font(24)
    f_sub = _load_font(15)
    f_lbl = _load_font(13)

    base_variant = "tien-dao"
    overlay_rows = [
        ("evo-l1-tap-su", "Cấp 1 · Tập Sự (Trim)"),
        ("evo-l2-chinh-thuc", "Cấp 2 · Chính Thức (Phù hiệu + Đế)"),
        ("evo-l3-ky-cuu", "Cấp 3 · Kỳ Cựu (3 Huy chương)"),
        ("evo-l4-huyen-thoai", "Cấp 4 · Huyền Thoại (Glow)"),
        ("evo-l5-huyen-thoai-vang", "Cấp 5 · Huyền Thoại Vàng (Aura)"),
        ("evo-dust", "Lớp Bụi (3–7 ngày)"),
        ("evo-faded", "Lớp Phai (>7 ngày)"),
    ]
    cell = 136
    W = 240 + 6 * (cell + 12) + 20
    H = 82 + len(overlay_rows) * (cell + 18) + 220
    sheet = Image.new("RGB", (W, H), (250, 249, 245))
    draw = ImageDraw.Draw(sheet)
    draw.rectangle([0, 0, W, 68], fill=(20, 24, 31))
    draw.text((20, 12), "GĐ2 QA — Evolution Overlays × 6 States (Số áo #9 không bị che) + 5 Huy Chương", fill=(248, 250, 252), font=f_title)
    for ci, st in enumerate(dh.STATES):
        draw.text((240 + ci * (cell + 12) + 42, 46), st.upper(), fill=(160, 175, 195), font=f_lbl)

    y = 80
    for idx, (slug, label) in enumerate(overlay_rows):
        bg_rgb = (250, 249, 245) if idx % 2 == 0 else (14, 17, 22)
        txt_rgb = (24, 24, 24) if idx % 2 == 0 else (230, 237, 243)
        draw.rectangle([0, y, W, y + cell + 14], fill=bg_rgb)
        draw.text((16, y + 48), label, fill=txt_rgb, font=f_sub)
        draw.text((16, y + 70), slug, fill=(130, 140, 155), font=f_lbl)
        ov_png = resvg_py.svg_to_bytes(svg_string=evo_svgs[slug], width=cell, height=cell)
        ov_im = Image.open(io.BytesIO(ov_png)).convert("RGBA")

        for ci, st in enumerate(dh.STATES):
            base_svg = (set_dir / f"doi-hinh_{base_variant}_{st}.svg").read_text(encoding="utf-8")
            b_png = resvg_py.svg_to_bytes(svg_string=base_svg, width=cell, height=cell)
            b_im = Image.open(io.BytesIO(b_png)).convert("RGBA")
            comp = Image.new("RGBA", (cell, cell), bg_rgb + (255,))
            # Glow/aura goes behind body visually; trim/medals/dust on top
            if slug in ("evo-l4-huyen-thoai", "evo-l5-huyen-thoai-vang"):
                comp.alpha_composite(ov_im)
                comp.alpha_composite(b_im)
            else:
                comp.alpha_composite(b_im)
                comp.alpha_composite(ov_im)
            sheet.paste(comp.convert("RGB"), (240 + ci * (cell + 12), y + 7))
        y += cell + 18

    # Bottom row: 5 standalone Medals on Light & Dark
    draw.rectangle([0, y, W, H], fill=(22, 27, 34))
    draw.text((20, y + 12), "5 HUY CHƯƠNG (48 / 96 / 192px) — DARK & LIGHT", fill=(248, 250, 252), font=f_sub)
    medals = [
        ("evo-medal-bug", "Sửa Lỗi"),
        ("evo-medal-release", "Release"),
        ("evo-medal-review", "Review"),
        ("evo-medal-night", "Cú Đêm"),
        ("evo-medal-streak", "Chuỗi"),
    ]
    for mi, (mslug, mname) in enumerate(medals):
        mx = 24 + mi * 212
        # Light pill + Dark pill side by side
        draw.rounded_rectangle([mx, y + 42, mx + 96, y + 148], radius=14, fill=(250, 249, 245))
        draw.rounded_rectangle([mx + 102, y + 42, mx + 198, y + 148], radius=14, fill=(14, 17, 22))
        m_im = Image.open(io.BytesIO(resvg_py.svg_to_bytes(svg_string=evo_svgs[mslug], width=84, height=84))).convert("RGBA")
        c_l = Image.new("RGBA", (84, 84), (250, 249, 245, 255)); c_l.alpha_composite(m_im)
        c_d = Image.new("RGBA", (84, 84), (14, 17, 22, 255)); c_d.alpha_composite(m_im)
        sheet.paste(c_l.convert("RGB"), (mx + 6, y + 52))
        sheet.paste(c_d.convert("RGB"), (mx + 108, y + 52))
        draw.text((mx + 8, y + 158), f"{mname} ({mslug})", fill=(210, 220, 232), font=f_lbl)

    sheet.save(qa_dir / "doi-hinh-evolution-contact.png", format="PNG")

    # 3. Render Glance Widget visual cards (Small 2x2 across all 6 states + Medium 4x2 squad)
    state_labels = {
        "idle": ("Rảnh", (139, 148, 158)),
        "thinking": ("Đang nghĩ", (255, 209, 102)),
        "working": ("Đang làm", (88, 166, 255)),
        "success": ("Xong", (63, 185, 80)),
        "error": ("Lỗi", (255, 107, 107)),
        "sleeping": ("Ngủ", (110, 118, 129)),
    }
    small_cards: List[Image.Image] = []
    for st in dh.STATES:
        card = Image.new("RGBA", (220, 220), (0, 0, 0, 0))
        cd = ImageDraw.Draw(card)
        cd.rounded_rectangle([6, 6, 214, 214], radius=28, fill=(22, 27, 34, 255), outline=(48, 54, 61, 255), width=2)
        av = Image.open(webp_dir / f"avatar_doi-hinh_tien-dao_{st}_192.webp").convert("RGBA").resize((124, 124), Image.LANCZOS)
        card.alpha_composite(av, (48, 16))
        vi_lbl, st_col = state_labels[st]
        cd.text((54, 148), "Tiền Đạo #9", fill=(230, 237, 243, 255), font=f_sub)
        cd.text((66, 174), f"Lv.3 · {vi_lbl}", fill=st_col + (255,), font=f_lbl)
        card.save(w_small_dir / f"widget_small_tien-dao_{st}.webp", format="WEBP", quality=92, method=4)
        small_cards.append(card)

    # Medium 4x2 widget showing 4-bot squad formation
    med = Image.new("RGBA", (468, 220), (0, 0, 0, 0))
    md = ImageDraw.Draw(med)
    md.rounded_rectangle([6, 6, 462, 214], radius=28, fill=(22, 27, 34, 255), outline=(48, 54, 61, 255), width=2)
    md.text((26, 20), "Đội Hình AndroidCode · 4-3-3", fill=(230, 237, 243, 255), font=f_sub)
    squad = [
        ("thu-mon", "Thủ Môn", "idle", 1),
        ("tien-ve-kien-thiet", "Kiến Thiết", "thinking", 2),
        ("tien-dao", "Tiền Đạo", "working", 4),
        ("trong-tai", "Trọng Tài", "success", 3),
    ]
    for i, (v, name, st, lv) in enumerate(squad):
        x0 = 20 + i * 108
        av = Image.open(webp_dir / f"avatar_doi-hinh_{v}_{st}_96.webp").convert("RGBA").resize((86, 86), Image.LANCZOS)
        med.alpha_composite(av, (x0 + 8, 52))
        vi_lbl, st_col = state_labels[st]
        md.text((x0 + 14, 146), name, fill=(230, 237, 243, 255), font=f_lbl)
        md.text((x0 + 12, 168), f"Lv.{lv} · {vi_lbl}", fill=st_col + (255,), font=f_lbl)
    med.save(w_med_dir / "widget_medium_squad.webp", format="WEBP", quality=92, method=4)

    # Widget QA contact sheet
    ws_w = 1420
    ws_h = 560
    ws = Image.new("RGB", (ws_w, ws_h), (242, 244, 248))
    wd = ImageDraw.Draw(ws)
    wd.rectangle([0, 0, ws_w, 60], fill=(20, 24, 31))
    wd.text((22, 16), "GĐ2 QA — Jetpack Glance Widgets (Small 2×2 × 6 States + Medium 4×2 Squad — Static WebP)", fill=(248, 250, 252), font=f_title)
    for i, card in enumerate(small_cards):
        ws.paste(card, (22 + i * 228, 76), card)
    ws.paste(med, (22, 318), med)
    # Dark wallpaper preview beside medium widget
    wd.rounded_rectangle([520, 314, 1020, 544], radius=20, fill=(14, 17, 22))
    ws.paste(med, (536, 320), med)
    ws.save(qa_dir / "widgets-contact.png", format="PNG")

    return {
        "evo_svgs": len(evo_svgs),
        "evo_webps": webp_count,
        "evo_webp_bytes": webp_bytes,
        "widget_small_files": len(small_cards),
        "widget_medium_files": 1,
    }


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1]
    res = generate_phase2_assets(root)
    print(json.dumps(res, indent=2))
