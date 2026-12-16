#!/usr/bin/env python3
"""
100% Original AndroidCode Living 3D-Shaded Bot, Spherical Eye-Morpher,
Secondary-Physics Prop Rig, and Seamless 14-Morph Indicator Engine.

Zero flat cardboard PNG stretching: every one of the 56 AndroidCode sets
renders as a tactile, studio-lit 2.5D/3D procedural character with:
- Real-time shifting 3D specular highlight, rim light & floor contact shadow
- 10 smoothly morphing 3D-projected eye moods + natural random blinking + cursor gaze
- Articulated independent body / head / limbs / secondary spring props (bouncing
  teapot lid + steam, sloshing potion + bubbles, flickering thruster, swinging
  lantern tassel, flapping origami wings, rippling water puppet waves, depressing
  RGB mechanical keycap, full articulated Đội Hình footballer, etc.)
- 14 seamless body-to-indicator morphs where the body smoothly compacts into a
  lustrous 3D glowing core orb and blossoms into fluid vector indicators.
"""

from __future__ import annotations
import json
from typing import Any, Dict, List

# 10 Original Eye Moods (Section 5 of Studio, smoothly morphable in real time)
EYE_MOODS: List[Dict[str, Any]] = [
    {"id": "neutral",    "vn": "Trung tính",  "desc": "Hai viên thuốc sáng mượt có chấm phản sáng 3D (mặc định)."},
    {"id": "happy",      "vn": "Vui",         "desc": "Hai vòng cung ∩ cong lên rạng rỡ kèm ửng má ấm."},
    {"id": "surprised",  "vn": "Ngạc nhiên",  "desc": "Mở tròn cao đầy bất ngờ với điểm sáng nổi bật."},
    {"id": "sad",        "vn": "Buồn",        "desc": "Nghiêng nhẹ hướng xuống 26° đầy biểu cảm đồng cảm."},
    {"id": "sleepy",     "vn": "Buồn ngủ",    "desc": "Hai nét cong ︶ lim dim dịu nhẹ."},
    {"id": "squinted",   "vn": "Nheo mắt",    "desc": "Thu hẹp nằm ngang tập trung khi viết code hoặc nghi ngờ."},
    {"id": "calm",       "vn": "Bình thản",   "desc": "Hai khối oval ngang êm dịu khi lắng nghe hoặc tự hào."},
    {"id": "inspecting", "vn": "Quan sát",    "desc": "Một mắt mở to tò mò, một mắt nheo nhẹ — tự đảo theo hướng quay!"},
    {"id": "confused",   "vn": "Bối rối",     "desc": "Hai mắt lệch độ cao và nghiêng ngược đầy thắc mắc."},
    {"id": "angry",      "vn": "Bực",         "desc": "Cắt góc chân mày sắc vào trong kèm ánh đỏ nóng."},
]

# Expression slug -> eye mood + body mood tint
EXPR_EYE_MAP: Dict[str, str] = {
    "idle": "neutral", "listening": "calm", "thinking": "sad", "streaming": "happy",
    "searching": "inspecting", "reading": "inspecting", "working": "squinted",
    "coding": "squinted", "running": "squinted", "computing": "inspecting",
    "controlling": "calm", "waiting": "neutral", "blocked": "confused",
    "finished": "happy", "failed": "sad", "sleeping": "sleepy", "waking": "surprised",
    "happy": "happy", "excited": "happy", "laughing": "happy", "proud": "calm",
    "curious": "inspecting", "playful": "happy", "shy": "calm", "surprised": "surprised",
    "suspicious": "squinted", "angry": "angry", "confused": "confused", "sad": "sad",
    "drowsy": "sleepy", "bored": "sleepy", "scared": "surprised", "celebrate": "happy",
    "approving": "happy", "humming": "happy", "notifying": "surprised",
    "dragging": "surprised", "logo": "calm", "showcase": "happy", "turntable": "neutral",
}

# Rich 3D Material & Rig Archetypes for ALL 56 Sets!
# Every set gets bespoke 3D gradient colors, eye style, body silhouette, and live animated props.
SET_THEMES: Dict[str, Dict[str, Any]] = {
    # CORE
    "doi-hinh":     {"arch": "footballer", "c0": "#FDE047", "c1": "#D97706", "c2": "#1E3A8A", "eye": "dark",   "base": "#881337", "prop": "ball",      "shiny": 0.92},
    # 9 FREE
    "gom-lam":      {"arch": "teapot",     "c0": "#FFFFFF", "c1": "#DCE7F5", "c2": "#1E4B9A", "eye": "cobalt", "base": "#1E4B9A", "prop": "lid_steam", "shiny": 0.95},
    "giay-xep":     {"arch": "origami",    "c0": "#FFF7ED", "c1": "#FDBA74", "c2": "#EA580C", "eye": "dark",   "base": "#EA580C", "prop": "wings",     "shiny": 0.35},
    "den-long":     {"arch": "lantern",    "c0": "#FB7185", "c1": "#B91C1C", "c2": "#FACC15", "eye": "gold",   "base": "#FACC15", "prop": "tassel",    "shiny": 0.78},
    "mach-sang":    {"arch": "cyberpet",   "c0": "#1E293B", "c1": "#090D16", "c2": "#22D3EE", "eye": "cyan",   "base": "#06B6D4", "prop": "pcb_ears",  "shiny": 0.88},
    "the-thao":     {"arch": "sporty",     "c0": "#38BDF8", "c1": "#0284C7", "c2": "#FACC15", "eye": "white",  "base": "#0369A1", "prop": "headband",  "shiny": 0.82},
    "thoi-tiet":    {"arch": "cloud",      "c0": "#FFFFFF", "c1": "#BAE6FD", "c2": "#FBBF24", "eye": "dark",   "base": "#38BDF8", "prop": "weather",   "shiny": 0.72},
    "thi-nghiem":   {"arch": "flask",      "c0": "#E0F2FE", "c1": "#7DD3FC", "c2": "#A855F7", "eye": "white",  "base": "#7C3AED", "prop": "potion",    "shiny": 0.96},
    "ban-ve":       {"arch": "drafting",   "c0": "#FEF3C7", "c1": "#F59E0B", "c2": "#1D4ED8", "eye": "dark",   "base": "#1E3A8A", "prop": "pencil_tip","shiny": 0.65},
    "h-ascii":      {"arch": "ghost",      "c0": "#14532D", "c1": "#052E16", "c2": "#4ADE80", "eye": "neon",   "base": "#22C55E", "prop": "scanlines", "shiny": 0.80},
    # 14 PREMIUM
    "son-mai":      {"arch": "lacquer",    "c0": "#DC2626", "c1": "#450A0A", "c2": "#FACC15", "eye": "gold",   "base": "#7F1D1D", "prop": "cat_ears",  "shiny": 0.98},
    "khoi-voxel":   {"arch": "voxel",      "c0": "#4ADE80", "c1": "#15803D", "c2": "#FEF08A", "eye": "dark",   "base": "#166534", "prop": "voxel_ears","shiny": 0.55},
    "tem-thu":      {"arch": "stamp",      "c0": "#FFFBEB", "c1": "#FDE68A", "c2": "#B91C1C", "eye": "dark",   "base": "#991B1B", "prop": "seal",      "shiny": 0.45},
    "vu-tru":       {"arch": "astronaut",  "c0": "#F8FAFC", "c1": "#CBD5E1", "c2": "#F59E0B", "eye": "hud",    "base": "#1D4ED8", "prop": "thruster",  "shiny": 0.95},
    "vo-thuat":     {"arch": "martial",    "c0": "#F8FAFC", "c1": "#E2E8F0", "c2": "#DC2626", "eye": "dark",   "base": "#1E293B", "prop": "ribbons",   "shiny": 0.65},
    "co":           {"arch": "chess",      "c0": "#FEF3C7", "c1": "#B45309", "c2": "#FACC15", "eye": "dark",   "base": "#78350F", "prop": "crown",     "shiny": 0.90},
    "tham-tu":      {"arch": "detective",  "c0": "#D6C29F", "c1": "#786248", "c2": "#F59E0B", "eye": "gold",   "base": "#44403C", "prop": "fedora",    "shiny": 0.58},
    "roi-nuoc":     {"arch": "puppet",     "c0": "#FDE68A", "c1": "#D97706", "c2": "#DC2626", "eye": "dark",   "base": "#0D9488", "prop": "water_arms","shiny": 0.88},
    "xuc-xac":      {"arch": "gem",        "c0": "#C084FC", "c1": "#6D28D9", "c2": "#FDE047", "eye": "white",  "base": "#581C87", "prop": "runes",     "shiny": 0.96},
    "via-he":       {"arch": "streetfood", "c0": "#FED7AA", "c1": "#EA580C", "c2": "#22C55E", "eye": "dark",   "base": "#9A3412", "prop": "steam",     "shiny": 0.72},
    "h-mask":       {"arch": "neonmask",   "c0": "#1E1B4B", "c1": "#09090B", "c2": "#F43F5E", "eye": "pink",   "base": "#E11D48", "prop": "visor_arc", "shiny": 0.94},
    "h-keycap":     {"arch": "keycap",     "c0": "#F1F5F9", "c1": "#94A3B8", "c2": "#38BDF8", "eye": "dark",   "base": "#0EA5E9", "prop": "rgb_glow",  "shiny": 0.85},
    "a-patch":      {"arch": "shield",     "c0": "#3F6212", "c1": "#1A2E05", "c2": "#FACC15", "eye": "gold",   "base": "#365314", "prop": "stitch",    "shiny": 0.48},
    "a-nvg":        {"arch": "nvg",        "c0": "#334155", "c1": "#0F172A", "c2": "#4ADE80", "eye": "nvg",    "base": "#1E293B", "prop": "nvg_quad",  "shiny": 0.76},
    # 23 SEASONAL
    "len-soi":      {"arch": "plush",      "c0": "#FDA4AF", "c1": "#E11D48", "c2": "#FEF08A", "eye": "dark",   "base": "#BE123C", "prop": "pompom",    "shiny": 0.30},
    "quan-su":      {"arch": "helmet",     "c0": "#65A30D", "c1": "#365314", "c2": "#FACC15", "eye": "white",  "base": "#3F6212", "prop": "antenna",   "shiny": 0.52},
    "dua-xe":       {"arch": "astronaut",  "c0": "#EF4444", "c1": "#991B1B", "c2": "#FFFFFF", "eye": "hud",    "base": "#18181B", "prop": "spoiler",   "shiny": 0.96},
    "cuu-ho":       {"arch": "helmet",     "c0": "#F97316", "c1": "#B91C1C", "c2": "#FDE047", "eye": "white",  "base": "#991B1B", "prop": "beacon",    "shiny": 0.86},
    "bep":          {"arch": "chef",       "c0": "#FFFFFF", "c1": "#E2E8F0", "c2": "#F97316", "eye": "dark",   "base": "#EA580C", "prop": "toque",     "shiny": 0.70},
    "dan-nhac":     {"arch": "instrument", "c0": "#F59E0B", "c1": "#92400E", "c2": "#FEF08A", "eye": "dark",   "base": "#78350F", "prop": "music_halo","shiny": 0.92},
    "phim":         {"arch": "cinema",     "c0": "#334155", "c1": "#0F172A", "c2": "#FACC15", "eye": "gold",   "base": "#1E293B", "prop": "clapper",   "shiny": 0.80},
    "cong-truong":  {"arch": "helmet",     "c0": "#FACC15", "c1": "#CA8A04", "c2": "#1E293B", "eye": "dark",   "base": "#854D0E", "prop": "beacon",    "shiny": 0.84},
    "tau-ngam":     {"arch": "diver",      "c0": "#FBBF24", "c1": "#B45309", "c2": "#38BDF8", "eye": "cyan",   "base": "#0369A1", "prop": "bubbles",   "shiny": 0.90},
    "hang-khong":   {"arch": "aviator",    "c0": "#60A5FA", "c1": "#1D4ED8", "c2": "#FDE047", "eye": "white",  "base": "#1E3A8A", "prop": "propeller", "shiny": 0.88},
    "tarot":        {"arch": "gem",        "c0": "#312E81", "c1": "#0F172A", "c2": "#FDE047", "eye": "gold",   "base": "#4338CA", "prop": "halo_stars","shiny": 0.94},
    "than-thoai":   {"arch": "lacquer",    "c0": "#34D399", "c1": "#065F46", "c2": "#FACC15", "eye": "gold",   "base": "#047857", "prop": "lotus_halo","shiny": 0.90},
    "rap-xiec":     {"arch": "circus",     "c0": "#F43F5E", "c1": "#BE123C", "c2": "#FDE047", "eye": "white",  "base": "#9F1239", "prop": "pompom",    "shiny": 0.72},
    "vuon":         {"arch": "terrarium",  "c0": "#DCFCE7", "c1": "#86EFAC", "c2": "#16A34A", "eye": "dark",   "base": "#15803D", "prop": "sprout",    "shiny": 0.92},
    "kien-truc":    {"arch": "tower",      "c0": "#E2E8F0", "c1": "#64748B", "c2": "#F59E0B", "eye": "gold",   "base": "#334155", "prop": "spire",     "shiny": 0.76},
    "mecha":        {"arch": "mecha",      "c0": "#F8FAFC", "c1": "#94A3B8", "c2": "#2563EB", "eye": "cyan",   "base": "#1D4ED8", "prop": "vfin",      "shiny": 0.95},
    "h-glitch":     {"arch": "gem",        "c0": "#22D3EE", "c1": "#7C3AED", "c2": "#F43F5E", "eye": "white",  "base": "#6D28D9", "prop": "glitch",    "shiny": 0.96},
    "h-heist":      {"arch": "neonmask",   "c0": "#27272A", "c1": "#09090B", "c2": "#F59E0B", "eye": "gold",   "base": "#D97706", "prop": "laser",     "shiny": 0.90},
    "h-bbs":        {"arch": "crt",        "c0": "#F5F0E1", "c1": "#C2B8A3", "c2": "#22C55E", "eye": "neon",   "base": "#57534E", "prop": "antenna",   "shiny": 0.68},
    "a-poster":     {"arch": "shield",     "c0": "#D97706", "c1": "#78350F", "c2": "#FEF3C7", "eye": "dark",   "base": "#92400E", "prop": "stitch",    "shiny": 0.60},
    "a-dogtag":     {"arch": "tag",        "c0": "#CBD5E1", "c1": "#475569", "c2": "#38BDF8", "eye": "dark",   "base": "#334155", "prop": "chain",     "shiny": 0.94},
    "a-convoy":     {"arch": "vehicle",    "c0": "#4D7C0F", "c1": "#1A2E05", "c2": "#FACC15", "eye": "gold",   "base": "#365314", "prop": "wheels",    "shiny": 0.68},
    "a-kit":        {"arch": "pack",       "c0": "#A16207", "c1": "#422006", "c2": "#84CC16", "eye": "white",  "base": "#713F12", "prop": "straps",    "shiny": 0.45},
    # 9 INTERNAL-ONLY (clearly badged, never shipped in release)
    "mu-quy-do":    {"arch": "footballer", "c0": "#EF4444", "c1": "#991B1B", "c2": "#FFFFFF", "eye": "white",  "base": "#18181B", "prop": "horns",     "shiny": 0.90},
    "mu-tinh-cau":  {"arch": "astronaut",  "c0": "#DC2626", "c1": "#7F1D1D", "c2": "#FACC15", "eye": "gold",   "base": "#18181B", "prop": "orbit_ring","shiny": 0.94},
    "mu-tuong-chibi":{"arch": "footballer","c0": "#DC2626", "c1": "#7F1D1D", "c2": "#18181B", "eye": "white",  "base": "#991B1B", "prop": "ball",      "shiny": 0.90},
    "s-vinyl":      {"arch": "hero",       "c0": "#3B82F6", "c1": "#1E3A8A", "c2": "#EF4444", "eye": "white",  "base": "#1E3A8A", "prop": "cape",      "shiny": 0.95},
    "s-emblem":     {"arch": "shield",     "c0": "#DC2626", "c1": "#7F1D1D", "c2": "#FACC15", "eye": "gold",   "base": "#991B1B", "prop": "star_glow", "shiny": 0.92},
    "s-helmet":     {"arch": "mecha",      "c0": "#EF4444", "c1": "#991B1B", "c2": "#FACC15", "eye": "cyan",   "base": "#7F1D1D", "prop": "visor_arc", "shiny": 0.97},
    "w-chibi":      {"arch": "wizard",     "c0": "#312E81", "c1": "#1E1B4B", "c2": "#FACC15", "eye": "gold",   "base": "#4338CA", "prop": "wiz_hat",   "shiny": 0.78},
    "w-objects":    {"arch": "flask",      "c0": "#FDE68A", "c1": "#B45309", "c2": "#A855F7", "eye": "gold",   "base": "#78350F", "prop": "potion",    "shiny": 0.94},
    "w-creatures":  {"arch": "cyberpet",   "c0": "#F59E0B", "c1": "#9A3412", "c2": "#FEF08A", "eye": "gold",   "base": "#B45309", "prop": "wings",     "shiny": 0.85},
}

# Member accent variations so all 10 members inside ANY set look genuinely distinct!
MEMBER_VARIANTS: List[Dict[str, Any]] = [
    {"hueShift":   0, "crest": "none",    "scale": 1.00, "accent": "#FACC15", "num": 1},
    {"hueShift":  22, "crest": "badge",   "scale": 1.02, "accent": "#38BDF8", "num": 4},
    {"hueShift": -18, "crest": "stripe",  "scale": 0.98, "accent": "#4ADE80", "num": 2},
    {"hueShift":  40, "crest": "halo",    "scale": 1.00, "accent": "#FB7185", "num": 8},
    {"hueShift": -36, "crest": "wings",   "scale": 0.97, "accent": "#C084FC", "num": 11},
    {"hueShift":  12, "crest": "star",    "scale": 1.03, "accent": "#FB923C", "num": 9},
    {"hueShift": -10, "crest": "crown",   "scale": 1.04, "accent": "#FDE047", "num": 10},
    {"hueShift":  55, "crest": "bib",     "scale": 0.96, "accent": "#2DD4BF", "num": 14},
    {"hueShift": -50, "crest": "card",    "scale": 1.00, "accent": "#F43F5E", "num": 0},
    {"hueShift":  30, "crest": "glasses", "scale": 1.02, "accent": "#60A5FA", "num": 0},
]


def get_living_engine_js() -> str:
    """Return the complete, clean, 100% original AndroidCode Living 3D Bot JS engine."""
    return f"""
/* ============================================================================
 * AndroidCode Living 3D-Shaded Bot, Spherical Eye-Morpher & Seamless Morph Engine
 * 100% original procedural 2.5D/3D vector rendering + critically-damped springs
 * ============================================================================ */
const EYE_MOODS = {json.dumps(EYE_MOODS, ensure_ascii=False)};
const EXPR_EYE_MAP = {json.dumps(EXPR_EYE_MAP, ensure_ascii=False)};
const SET_THEMES = {json.dumps(SET_THEMES, ensure_ascii=False)};
const MEMBER_VARIANTS = {json.dumps(MEMBER_VARIANTS, ensure_ascii=False)};

const TAU = Math.PI * 2;
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const lerp = (a, b, t) => a + (b - a) * t;
const smooth01 = x => {{ x = clamp(x, 0, 1); return x * x * (3 - 2 * x); }};
const smoothBump = (u, a, b) => (u <= a || u >= b) ? 0 : Math.sin(Math.PI * (u - a) / (b - a)) ** 2;

/* Color helper: subtly shift hex hue/lightness per member so 10 members feel rich & unique */
function hexToRgb(h) {{
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}}
function rgbToHex(r, g, b) {{
  const c = v => clamp(Math.round(v), 0, 255).toString(16).padStart(2, '0');
  return '#' + c(r) + c(g) + c(b);
}}
function shiftHex(hex, deg) {{
  if (!deg) return hex;
  let [r, g, b] = hexToRgb(hex).map(v => v / 255);
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
  if (d < 0.04) return hex;
  let h = mx === r ? ((g - b) / d + (g < b ? 6 : 0)) : mx === g ? ((b - r) / d + 2) : ((r - g) / d + 4);
  h = ((h * 60 + deg) % 360 + 360) % 360;
  const l = (mx + mn) / 2, s = d / (1 - Math.abs(2 * l - 1));
  const c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs((h / 60) % 2 - 1)), m = l - c / 2;
  let o = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
  return rgbToHex((o[0] + m) * 255, (o[1] + m) * 255, (o[2] + m) * 255);
}}
function mixHex(a, b, t) {{
  const [r1, g1, b1] = hexToRgb(a), [r2, g2, b2] = hexToRgb(b);
  return rgbToHex(lerp(r1, r2, t), lerp(g1, g2, t), lerp(b1, b2, t));
}}

/* Critically-damped 1D spring (zeta = 1.0) */
class Spring {{
  constructor(v = 0, omega = 14) {{ this.v = v; this.vel = 0; this.t = v; this.omega = omega; }}
  snap(v) {{ this.v = v; this.t = v; this.vel = 0; }}
  step(dt) {{
    const n = Math.max(1, Math.ceil(dt * 120));
    const h = dt / n, w2 = this.omega * this.omega;
    for (let i = 0; i < n; i++) {{
      const acc = -2 * this.omega * this.vel - w2 * (this.v - this.t);
      this.vel += acc * h;
      this.v += this.vel * h;
    }}
    if (!Number.isFinite(this.v) || !Number.isFinite(this.vel)) this.snap(this.t);
  }}
}}

/* Parametric Eye Descriptor (smoothly interpolated between all 10 eye moods!)
 * Each eye: {{ w: halfWidth, h: halfHeight, curve: arcBend (-1 sad/sleepy .. +1 happy),
 *              tilt: rad, oy: vertOffset, lid: topLidCut (0..1), angry: browSlant }} */
const EYE_DEFS = {{
  neutral:    [{{ w: 0.105, h: 0.215, curve:  0.00, tilt:  0.00, oy:  0.00, lid: 0.00, angry: 0.00 }},
               {{ w: 0.105, h: 0.215, curve:  0.00, tilt:  0.00, oy:  0.00, lid: 0.00, angry: 0.00 }}],
  happy:      [{{ w: 0.155, h: 0.090, curve:  1.00, tilt:  0.00, oy: -0.02, lid: 0.00, angry: 0.00 }},
               {{ w: 0.155, h: 0.090, curve:  1.00, tilt:  0.00, oy: -0.02, lid: 0.00, angry: 0.00 }}],
  surprised:  [{{ w: 0.145, h: 0.285, curve:  0.00, tilt:  0.00, oy: -0.03, lid: 0.00, angry: 0.00 }},
               {{ w: 0.145, h: 0.285, curve:  0.00, tilt:  0.00, oy: -0.03, lid: 0.00, angry: 0.00 }}],
  sad:        [{{ w: 0.105, h: 0.175, curve: -0.15, tilt: -0.44, oy:  0.04, lid: 0.15, angry: 0.00 }},
               {{ w: 0.105, h: 0.175, curve: -0.15, tilt:  0.44, oy:  0.04, lid: 0.15, angry: 0.00 }}],
  sleepy:     [{{ w: 0.150, h: 0.055, curve: -0.90, tilt:  0.00, oy:  0.04, lid: 0.00, angry: 0.00 }},
               {{ w: 0.150, h: 0.055, curve: -0.90, tilt:  0.00, oy:  0.04, lid: 0.00, angry: 0.00 }}],
  squinted:   [{{ w: 0.165, h: 0.070, curve:  0.00, tilt:  0.00, oy:  0.01, lid: 0.00, angry: 0.00 }},
               {{ w: 0.165, h: 0.070, curve:  0.00, tilt:  0.00, oy:  0.01, lid: 0.00, angry: 0.00 }}],
  calm:       [{{ w: 0.145, h: 0.135, curve:  0.12, tilt:  0.00, oy:  0.00, lid: 0.10, angry: 0.00 }},
               {{ w: 0.145, h: 0.135, curve:  0.12, tilt:  0.00, oy:  0.00, lid: 0.10, angry: 0.00 }}],
  inspecting: [{{ w: 0.155, h: 0.235, curve:  0.00, tilt:  0.00, oy: -0.02, lid: 0.00, angry: 0.00 }},
               {{ w: 0.125, h: 0.110, curve:  0.00, tilt:  0.00, oy:  0.02, lid: 0.18, angry: 0.00 }}],
  confused:   [{{ w: 0.135, h: 0.210, curve:  0.30, tilt: -0.22, oy: -0.05, lid: 0.00, angry: 0.00 }},
               {{ w: 0.130, h: 0.120, curve: -0.30, tilt:  0.25, oy:  0.05, lid: 0.12, angry: 0.00 }}],
  angry:      [{{ w: 0.135, h: 0.175, curve:  0.00, tilt:  0.36, oy:  0.02, lid: 0.28, angry: 1.00 }},
               {{ w: 0.135, h: 0.175, curve:  0.00, tilt: -0.36, oy:  0.02, lid: 0.28, angry: 1.00 }}],
}};

function lerpEye(a, b, t) {{
  return {{
    w: lerp(a.w, b.w, t), h: lerp(a.h, b.h, t), curve: lerp(a.curve, b.curve, t),
    tilt: lerp(a.tilt, b.tilt, t), oy: lerp(a.oy, b.oy, t),
    lid: lerp(a.lid, b.lid, t), angry: lerp(a.angry, b.angry, t),
  }};
}}

/* Clip target evaluator with rich organic choreography + anticipation + follow-through */
function evaluateLivingClip(slug, t) {{
  switch (slug) {{
    case 'idle': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
      const look = Math.sin(TAU * t / 5.8) * Math.pow(Math.abs(Math.sin(TAU * t / 11.6)), 0.6);
      const nod = Math.sin(TAU * t / 4.4) * 3.5;
      return {{ ox: look * 12, oy: -7 * b, sx: 1 - 0.018 * b, sy: 1 + 0.036 * b, rot: look * 4, yaw: look * 24, pitch: nod, eyeX: look * 0.45, eyeY: nod * 0.04, armL: b * 0.2, armR: -b * 0.2 }};
    }}
    case 'listening': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 2.2);
      const s = Math.sin(TAU * t / 3.4);
      return {{ ox: s * 5, oy: -6 * p, sx: 1.02 + 0.02 * p, sy: 1.03 + 0.02 * p, rot: 4 + s * 3, yaw: s * 10, pitch: -9 - 4 * p, eyeX: 0.12 * s, eyeY: -0.18, armL: 0.3, armR: 0.3 }};
    }}
    case 'thinking':
    case 'dots': {{
      const s = Math.sin(TAU * t / 2.1);
      return {{ ox: s * 6, oy: -6 * Math.abs(s), sx: 1, sy: 1 + 0.025 * Math.abs(s), rot: s * 6, yaw: s * 18, pitch: -10, eyeX: s * 0.55, eyeY: -0.35, armL: 0.6, armR: -0.2 }};
    }}
    case 'streaming': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.72);
      const w = Math.sin(TAU * t / 1.8);
      return {{ ox: w * 7, oy: -10 * p, sx: 1 - 0.035 * p, sy: 1 + 0.055 * p, rot: w * 5.5, yaw: w * 14, pitch: -4 * p, eyeX: w * 0.35, eyeY: -0.05, armL: 0.6 + 0.4 * p, armR: -0.3 + 0.5 * p }};
    }}
    case 'searching':
    case 'radar': {{
      const s = Math.sin(TAU * t / 2.2);
      return {{ ox: s * 10, oy: -3 * Math.abs(s), sx: 1, sy: 1, rot: s * 5, yaw: s * 28, pitch: 2, eyeX: s * 0.75, eyeY: 0, armL: 0.2, armR: 0.7 }};
    }}
    case 'reading': {{
      const u = (t % 2.2) / 2.2;
      const scan = u < 0.78 ? -1 + 2 * smooth01(u / 0.78) : 1 - 2 * smooth01((u - 0.78) / 0.22);
      return {{ ox: scan * 10, oy: 2 + Math.sin(t * 9) * 1.5, sx: 1.01, sy: 0.99, rot: scan * 4.5, yaw: scan * 22, pitch: 11, eyeX: scan * 0.85, eyeY: 0.25, armL: 0.4, armR: 0.4 }};
    }}
    case 'working': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.68);
      const sw = Math.sin(TAU * t / 1.36);
      return {{ ox: 9 * p, oy: -14 * p, sx: 1.05 - 0.08 * p, sy: 0.95 + 0.09 * p, rot: 7 * p + sw * 3, yaw: 14 * p, pitch: 5, eyeX: 0.35, eyeY: 0.08, armL: sw * 1.0, armR: -sw * 1.0 }};
    }}
    case 'coding': {{
      const tap = Math.abs(Math.sin(TAU * t / 0.44));
      const sw = Math.sin(TAU * t / 1.5);
      return {{ ox: sw * 8, oy: -9 * tap, sx: 1.05 - 0.06 * tap, sy: 0.95 + 0.07 * tap, rot: sw * 4.5, yaw: sw * 16, pitch: 10, eyeX: sw * 0.6, eyeY: 0.22, armL: 0.8 + tap * 0.5, armR: 0.8 + (1 - tap) * 0.5 }};
    }}
    case 'running': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.82);
      return {{ ox: Math.sin(TAU * t / 0.82) * 6, oy: -12 * p, sx: 1 - 0.04 * p, sy: 1 + 0.06 * p, rot: 5 * Math.sin(TAU * t / 0.82), yaw: Math.sin(TAU * t / 1.64) * 12, pitch: 4, eyeX: 0.2, eyeY: 0, armL: 0.9 * Math.sin(TAU * t / 0.82), armR: -0.9 * Math.sin(TAU * t / 0.82) }};
    }}
    case 'computing': {{
      const s = Math.sin(TAU * t / 2.0);
      return {{ ox: s * 7, oy: -5 * Math.abs(s), sx: 1.02, sy: 1.02, rot: s * 4, yaw: s * 20, pitch: 8 + 4 * Math.cos(TAU * t / 1.0), eyeX: s * 0.65, eyeY: 0.15, armL: 0.5, armR: 0.5 }};
    }}
    case 'controlling': {{
      const gx = Math.sin(TAU * t / 1.9), gy = Math.cos(TAU * t / 1.4);
      return {{ ox: gx * 14, oy: gy * 8 - 6, sx: 1, sy: 1, rot: gx * 7, yaw: gx * 24, pitch: gy * 10, eyeX: gx * 0.75, eyeY: gy * 0.4, armL: gx * 0.6, armR: -gx * 0.6 }};
    }}
    case 'waiting':
    case 'orbit': {{
      const f = Math.sin(TAU * t / 2.5);
      return {{ ox: 0, oy: -8 * f, sx: 1, sy: 1, rot: 3.5 * Math.cos(TAU * t / 2.5), yaw: Math.sin(TAU * t / 5) * 10, pitch: 0, eyeX: Math.sin(TAU * t / 2.5) * 0.5, eyeY: -0.1, armL: 0.2, armR: 0.2 }};
    }}
    case 'blocked':
    case 'confused': {{
      const u = (t % 2.0) / 2.0;
      const sh = u < 0.62 ? Math.sin(u / 0.62 * TAU * 2) * (1 - u / 0.62 * 0.6) : 0;
      return {{ ox: sh * 16, oy: 0, sx: 1, sy: 1, rot: sh * 11, yaw: sh * 28, pitch: 4, eyeX: sh * 0.65, eyeY: -0.1, armL: -0.5, armR: 0.7 }};
    }}
    case 'finished':
    case 'happy':
    case 'excited': {{
      const cyc = slug === 'excited' ? 1.15 : 1.75;
      const u = (t % cyc) / cyc;
      const hop = u < 0.36 ? Math.sin(Math.PI * u / 0.36) : (u < 0.66 ? 0.58 * Math.sin(Math.PI * (u - 0.36) / 0.30) : 0);
      const amp = slug === 'excited' ? 38 : 28;
      const sq = smoothBump(u, 0, 0.12) + smoothBump(u, 0.32, 0.42);
      return {{ ox: 0, oy: -amp * hop, sx: 1 + 0.12 * sq - 0.09 * hop, sy: 1 - 0.13 * sq + 0.12 * hop, rot: Math.sin(TAU * u) * (slug === 'excited' ? 11 : 6.5), yaw: Math.sin(TAU * u) * 14, pitch: -10 * hop, eyeX: 0, eyeY: -0.18 * hop, armL: -1.1 * hop, armR: -1.1 * hop }};
    }}
    case 'laughing': {{
      const g = Math.abs(Math.sin(TAU * t / 0.34));
      return {{ ox: 0, oy: -13 * g, sx: 1.10 - 0.12 * g, sy: 0.89 + 0.15 * g, rot: 6 * Math.sin(TAU * t / 0.68), yaw: Math.sin(TAU * t / 1.36) * 12, pitch: -8 * g, eyeX: 0, eyeY: -0.15, armL: -0.8 * g, armR: -0.8 * g }};
    }}
    case 'proud':
    case 'logo': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.4);
      return {{ ox: 0, oy: -12 - 6 * s, sx: 1.04 + 0.02 * s, sy: 1.06 + 0.03 * s, rot: 0, yaw: Math.sin(TAU * t / 4.8) * 16, pitch: -13, eyeX: Math.sin(TAU * t / 4.8) * 0.25, eyeY: -0.22, armL: 0.5, armR: 0.5 }};
    }}
    case 'curious': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.0);
      const side = Math.sin(TAU * t / 4.0);
      return {{ ox: side * 12, oy: -5 * s, sx: 1.05, sy: 1.05, rot: side * 14, yaw: side * 24, pitch: -5, eyeX: side * 0.75, eyeY: -0.05, armL: 0.3, armR: 0.6 }};
    }}
    case 'playful':
    case 'showcase': {{
      const u = (t % 3.6) / 3.6;
      if (u < 0.22) {{ const a = Math.sin(Math.PI * u / 0.22); return {{ ox: -18 * a, oy: -4 * a, sx: 1, sy: 1.03, rot: -12 * a, yaw: -24 * a, pitch: 0, eyeX: -0.7 * a, eyeY: 0, armL: -0.9 * a, armR: 0.4 * a }}; }}
      if (u < 0.44) {{ const a = Math.sin(Math.PI * (u - 0.22) / 0.22); return {{ ox: 18 * a, oy: -4 * a, sx: 1, sy: 1.03, rot: 12 * a, yaw: 24 * a, pitch: 0, eyeX: 0.7 * a, eyeY: 0, armL: 0.4 * a, armR: -0.9 * a }}; }}
      if (u < 0.62) {{ const a = Math.sin(Math.PI * (u - 0.44) / 0.18); return {{ ox: 0, oy: -30 * a, sx: 1 - 0.08 * a, sy: 1 + 0.12 * a, rot: 0, yaw: 0, pitch: -12 * a, eyeX: 0, eyeY: -0.3 * a, armL: -1.1 * a, armR: -1.1 * a }}; }}
      const sp = (u - 0.62) / 0.38;
      return {{ ox: 0, oy: -18 * Math.sin(Math.PI * sp), sx: 1, sy: 1, rot: 8 * Math.sin(TAU * sp), yaw: 360 * sp, pitch: 0, eyeX: 0, eyeY: 0, armL: -0.8, armR: -0.8 }};
    }}
    case 'shy': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.8);
      return {{ ox: -10 * s, oy: 6 * s, sx: 0.95, sy: 0.95, rot: -9 * s, yaw: -24 * s, pitch: 8 * s, eyeX: 0.45 * s, eyeY: 0.18, armL: 0.7, armR: 0.7 }};
    }}
    case 'surprised': {{
      const u = (t % 1.7) / 1.7;
      const pop = u < 0.32 ? Math.sin(Math.PI * u / 0.32) : 0.12 * Math.sin(TAU * u);
      return {{ ox: 0, oy: -32 * pop, sx: 1 - 0.10 * pop, sy: 1 + 0.16 * pop, rot: 0, yaw: 0, pitch: -9 * pop, eyeX: 0, eyeY: -0.15 * pop, armL: -1.2 * pop, armR: -1.2 * pop }};
    }}
    case 'suspicious': {{
      const s = Math.sin(TAU * t / 2.8);
      return {{ ox: s * 9, oy: 8, sx: 1.07, sy: 0.92, rot: -4 * s, yaw: s * 24, pitch: 6, eyeX: -s * 0.65, eyeY: 0.05, armL: 0.5, armR: 0.5 }};
    }}
    case 'angry':
    case 'alerting': {{
      const v = Math.sin(TAU * t * 11);
      return {{ ox: v * 7, oy: 4, sx: 1.08, sy: 0.93, rot: v * 4.5, yaw: v * 10, pitch: 9, eyeX: 0, eyeY: 0.1, armL: 0.8 + v * 0.2, armR: 0.8 - v * 0.2 }};
    }}
    case 'failed': {{
      const u = (t % 2.2) / 2.2;
      if (u < 0.34) {{
        const sh = Math.sin(u / 0.34 * TAU * 2.5) * (1 - u / 0.34);
        return {{ ox: sh * 18, oy: 0, sx: 1, sy: 1, rot: sh * 9, yaw: sh * 20, pitch: 0, eyeX: sh * 0.5, eyeY: 0, armL: 0.5, armR: 0.5 }};
      }}
      return {{ ox: 0, oy: 16, sx: 1.05, sy: 0.92, rot: -6, yaw: 0, pitch: 18, eyeX: 0, eyeY: 0.32, armL: 0.9, armR: 0.9 }};
    }}
    case 'sad': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
      return {{ ox: 0, oy: 16 + 5 * s, sx: 1.03, sy: 0.92, rot: -7, yaw: 0, pitch: 18, eyeX: 0, eyeY: 0.36, armL: 0.95, armR: 0.95 }};
    }}
    case 'sleeping':
    case 'powering-down': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 4.6);
      return {{ ox: 0, oy: 12 + 4 * b, sx: 1.03 + 0.025 * b, sy: 0.94 - 0.03 * b, rot: 6, yaw: 6, pitch: 14, eyeX: 0, eyeY: 0.22, armL: 0.9, armR: 0.9 }};
    }}
    case 'drowsy': {{
      const n = 0.5 - 0.5 * Math.cos(TAU * t / 2.4);
      return {{ ox: 0, oy: 8 + 12 * n, sx: 1.03, sy: 0.95, rot: 9 * Math.sin(TAU * t / 3.0), yaw: 0, pitch: 18 * n, eyeX: 0, eyeY: 0.25 * n, armL: 0.8, armR: 0.8 }};
    }}
    case 'bored': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 4.0);
      return {{ ox: -8, oy: 9 + 4 * s, sx: 1.04, sy: 0.94, rot: -10, yaw: -14, pitch: 10, eyeX: 0.55, eyeY: -0.25, armL: 0.8, armR: 0.8 }};
    }}
    case 'scared': {{
      const sh = Math.sin(TAU * t * 13);
      return {{ ox: -10 + sh * 4.5, oy: 10, sx: 0.88, sy: 0.88, rot: -6 + sh * 2.5, yaw: -16, pitch: 8, eyeX: 0.35, eyeY: -0.1, armL: -0.5, armR: -0.5 }};
    }}
    case 'celebrate': {{
      const u = (t % 2.4) / 2.4;
      const hop = Math.abs(Math.sin(TAU * u));
      return {{ ox: 0, oy: -28 * hop, sx: 0.93 + 0.11 * (1 - hop), sy: 1.11 * hop + 0.92 * (1 - hop), rot: 9 * Math.sin(TAU * u), yaw: 360 * u, pitch: -8 * hop, eyeX: 0, eyeY: -0.1, armL: -1.25, armR: -1.25 }};
    }}
    case 'approving': {{
      const u = (t % 1.35) / 1.35;
      const nod = u < 0.72 ? Math.sin(u / 0.72 * TAU * 2) : 0;
      return {{ ox: 0, oy: 10 * nod, sx: 1 + 0.04 * Math.abs(nod), sy: 1 - 0.04 * Math.abs(nod), rot: 0, yaw: 0, pitch: 20 * nod, eyeX: 0, eyeY: 0.15 * nod, armL: -0.4, armR: -0.4 }};
    }}
    case 'waking': {{
      const u = (t % 1.6) / 1.6;
      const st = Math.sin(Math.PI * Math.min(1, u / 0.65));
      return {{ ox: 0, oy: -24 * st, sx: 1 - 0.09 * st, sy: 1 + 0.17 * st, rot: 0, yaw: 0, pitch: -10 * st, eyeX: 0, eyeY: -0.1, armL: -1.1 * st, armR: -1.1 * st }};
    }}
    case 'humming': {{
      const s = Math.sin(TAU * t / 1.7);
      return {{ ox: s * 11, oy: -8 * Math.abs(s), sx: 1, sy: 1 + 0.04 * Math.abs(s), rot: s * 9, yaw: s * 15, pitch: -3, eyeX: s * 0.35, eyeY: -0.15, armL: s * 0.6, armR: -s * 0.6 }};
    }}
    case 'notifying': {{
      const u = (t % 1.5) / 1.5;
      const pop = u < 0.45 ? Math.sin(Math.PI * u / 0.45) : 0;
      const ring = u < 0.45 ? Math.sin(u * 38) * 10 * pop : 0;
      return {{ ox: 0, oy: -25 * pop, sx: 1 - 0.06 * pop, sy: 1 + 0.11 * pop, rot: ring, yaw: 0, pitch: -6 * pop, eyeX: 0, eyeY: -0.1, armL: -0.9 * pop, armR: -0.9 * pop }};
    }}
    case 'dragging': {{
      const s = Math.sin(TAU * t / 1.8);
      return {{ ox: s * 15, oy: -26 + Math.cos(TAU * t / 1.8) * 6, sx: 0.95, sy: 1.06, rot: -s * 14, yaw: -s * 18, pitch: -8, eyeX: s * 0.6, eyeY: 0.25, armL: 0.7, armR: 0.7 }};
    }}
    case 'turntable': {{
      const u = (t % 4.4) / 4.4;
      return {{ ox: 0, oy: -7 * Math.sin(TAU * u), sx: 1, sy: 1, rot: 0, yaw: 360 * u, pitch: 0, eyeX: 0, eyeY: 0, armL: 0.1, armR: 0.1 }};
    }}
    default: {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 2.6);
      return {{ ox: 0, oy: -5 * b, sx: 1 - 0.015 * b, sy: 1 + 0.028 * b, rot: 0, yaw: 0, pitch: 0, eyeX: 0, eyeY: 0, armL: 0, armR: 0 }};
    }}
  }}
}}

/* Living Bot Instance with Independent Body/Head/Prop Springs + Natural Blinking + Eye Morphing */
class LivingBot {{
  constructor(slug, phaseOffset = 0, holdEye = null) {{
    this.slug = slug;
    this.holdEye = holdEye;
    this.t = phaseOffset;
    this.stT = phaseOffset;
    this.vis = true;
    this.acc = 0;
    this.pokes = [];
    this.gx = 0; this.gy = 0; this.gHeld = false;

    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    this.spX = new Spring(0, 14);
    this.spY = new Spring(0, 14);
    this.spSx = new Spring(1, 16);
    this.spSy = new Spring(1, 16);
    this.spRot = new Spring(0, 13);
    this.spYaw = new Spring(0, 13);
    this.spPitch = new Spring(0, 13);
    this.spMorph = new Spring(ex.morph ? 1 : 0, 12);
    this.spGray = new Spring(ex.gray ? 1 : 0, 9);
    this.spGx = new Spring(0, 11);
    this.spGy = new Spring(0, 11);
    this.spEyeX = new Spring(0, 16);
    this.spEyeY = new Spring(0, 16);
    // Secondary physics lag for ears, lids, tassels, arms, capes!
    this.spProp = new Spring(0, 8.5);
    this.spArmL = new Spring(0, 11);
    this.spArmR = new Spring(0, 11);
    this.activeMorph = ex.morph || null;

    // Eye morpher + natural random blink scheduler
    const initMood = holdEye || EXPR_EYE_MAP[slug] || 'neutral';
    this.eyeFrom = EYE_DEFS[initMood] || EYE_DEFS.neutral;
    this.eyeTo = this.eyeFrom;
    this.eyeMood = initMood;
    this.eyeMorphT = 1;
    this.blinkT = -1;
    this.nextBlink = 1.6 + ((phaseOffset * 7.3) % 2.8);
  }}

  setExpression(slug, holdEye = null) {{
    this.holdEye = holdEye;
    if (this.slug === slug && !holdEye) return;
    this.slug = slug;
    this.stT = 0;
    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    if (ex.morph) this.activeMorph = ex.morph;
    const nextMood = holdEye || EXPR_EYE_MAP[slug] || 'neutral';
    if (nextMood !== this.eyeMood) {{
      this.eyeFrom = this.currentEyes();
      this.eyeTo = EYE_DEFS[nextMood] || EYE_DEFS.neutral;
      this.eyeMood = nextMood;
      this.eyeMorphT = curReduceMotion ? 1 : 0;
    }}
    if (curReduceMotion) {{
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      if (!ex.morph) this.activeMorph = null;
    }}
  }}

  blink() {{
    if (curReduceMotion) return;
    this.blinkT = 0;
  }}

  poke(kind) {{
    if (curReduceMotion) return;
    if (kind === 'blink') {{ this.blink(); return; }}
    const dur = kind === 'spin' ? 0.90 : kind === 'bounce' ? 0.64 : kind === 'nod' ? 0.52 : 0.48;
    this.pokes.push({{ kind, t: 0, dur }});
    if (kind === 'bounce' || kind === 'spark') this.blink();
  }}

  setGaze(x, y) {{
    if (x == null) {{ this.gHeld = false; this.gx = 0; this.gy = 0; return; }}
    this.gHeld = true; this.gx = clamp(x, -1, 1); this.gy = clamp(y, -1, 1);
  }}

  currentEyes() {{
    const u = smooth01(this.eyeMorphT);
    return [lerpEye(this.eyeFrom[0], this.eyeTo[0], u), lerpEye(this.eyeFrom[1], this.eyeTo[1], u)];
  }}

  step(dt) {{
    dt = Math.min(dt, 0.05);
    this.t += dt; this.stT += dt;
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    if (curReduceMotion) {{
      this.pokes.length = 0;
      this.eyeMorphT = 1;
      this.blinkT = -1;
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      this.activeMorph = ex.morph || null;
      return;
    }}

    // Smooth eye morph (0.26s)
    if (this.eyeMorphT < 1) this.eyeMorphT = Math.min(1, this.eyeMorphT + dt / 0.26);

    // Natural organic blinking (disabled during sleepy/closed)
    if (this.blinkT >= 0) {{
      this.blinkT += dt;
      if (this.blinkT >= 0.24) this.blinkT = -1;
    }} else if (this.eyeMood !== 'sleepy' && !ex.morph) {{
      this.nextBlink -= dt;
      if (this.nextBlink <= 0) {{
        this.blinkT = 0;
        this.nextBlink = 2.4 + Math.random() * 3.4;
      }}
    }}

    for (let i = this.pokes.length - 1; i >= 0; i--) {{
      this.pokes[i].t += dt;
      if (this.pokes[i].t >= this.pokes[i].dur) this.pokes.splice(i, 1);
    }}

    const p = evaluateLivingClip(this.holdEye ? 'idle' : this.slug, this.stT);
    this.spX.t = p.ox; this.spY.t = p.oy; this.spSx.t = p.sx; this.spSy.t = p.sy;
    this.spRot.t = p.rot; this.spYaw.t = p.yaw; this.spPitch.t = p.pitch;
    this.spMorph.t = (this.holdEye ? 0 : (ex.morph ? 1 : 0));
    this.spGray.t = (this.holdEye ? 0 : (ex.gray ? 1 : 0));
    this.spGx.t = this.gHeld ? this.gx : 0;
    this.spGy.t = this.gHeld ? this.gy : 0;
    this.spEyeX.t = p.eyeX; this.spEyeY.t = p.eyeY;
    this.spArmL.t = p.armL; this.spArmR.t = p.armR;
    // Secondary pendulum lag driven by horizontal motion & jump velocity!
    this.spProp.t = clamp(-this.spX.vel * 0.015 + p.rot * 0.04, -1.2, 1.2);

    this.spX.step(dt); this.spY.step(dt); this.spSx.step(dt); this.spSy.step(dt);
    this.spRot.step(dt); this.spYaw.step(dt); this.spPitch.step(dt);
    this.spMorph.step(dt); this.spGray.step(dt); this.spGx.step(dt); this.spGy.step(dt);
    this.spEyeX.step(dt); this.spEyeY.step(dt);
    this.spProp.step(dt); this.spArmL.step(dt); this.spArmR.step(dt);

    if (!ex.morph && this.spMorph.v < 0.01) this.activeMorph = null;
    else if (ex.morph && !this.holdEye) this.activeMorph = ex.morph;
  }}

  frame(disabled = false) {{
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    let eyes = this.currentEyes();
    // Dynamically flip inspecting asymmetry based on look direction!
    if (this.eyeMood === 'inspecting' && (this.spYaw.v + this.spGx.v * 20) < -4) {{
      eyes = [eyes[1], eyes[0]];
    }}
    let blinkAmt = 0;
    if (this.blinkT >= 0) {{
      const u = this.blinkT / 0.24;
      blinkAmt = u < 0.42 ? smooth01(u / 0.42) : (u < 0.56 ? 1 : 1 - smooth01((u - 0.56) / 0.44));
    }}
    if (curReduceMotion) {{
      const alpha = disabled ? 0.40 : (ex.gray ? 0.72 : 1);
      return {{ ex, t: this.t, ox: 0, oy: 0, sx: 1, sy: 1, rot: 0, yaw: 0, pitch: 0, m: (this.holdEye ? 0 : (ex.morph ? 1 : 0)), morph: (this.holdEye ? null : ex.morph), spark: 0, alpha, gray: ex.gray ? 1 : 0, gx: 0, gy: 0, shadow: 1, eyes, blinkAmt: 0, eyeX: 0, eyeY: 0, propLag: 0, armL: 0, armR: 0 }};
    }}

    let pyaw = 0, ppitch = 0, plift = 0, psx = 1, psy = 1, spark = 0;
    for (const pk of this.pokes) {{
      const u = clamp(pk.t / pk.dur, 0, 1);
      if (pk.kind === 'spin') {{
        pyaw += 180 * (1 - Math.cos(Math.PI * u));
        plift -= 16 * Math.sin(Math.PI * u);
      }} else if (pk.kind === 'bounce') {{
        const sq = smoothBump(u, 0, 0.20) + smoothBump(u, 0.80, 1);
        const st = smoothBump(u, 0.20, 0.80);
        plift -= 46 * Math.sin(Math.PI * clamp((u - 0.14) / 0.72, 0, 1));
        psx *= 1 + 0.15 * sq - 0.08 * st;
        psy *= 1 - 0.16 * sq + 0.12 * st;
      }} else if (pk.kind === 'nod') {{
        ppitch += 22 * Math.sin(Math.PI * 2 * u) * (1 - 0.25 * u);
        plift += 7 * Math.sin(Math.PI * 2 * u);
      }} else if (pk.kind === 'spark') {{
        const pl = Math.sin(Math.PI * u);
        spark = Math.max(spark, pl);
        psx *= 1 + 0.07 * pl; psy *= 1 + 0.07 * pl;
      }}
    }}

    const m = clamp(this.spMorph.v, 0, 1);
    const blend = 1 - 0.7 * m;
    const gx = this.spGx.v, gy = this.spGy.v;
    const ox = (this.spX.v + gx * 14) * blend;
    const oy = (this.spY.v + plift + gy * 10) * blend;
    const sx = clamp(this.spSx.v * psx, 0.68, 1.35);
    const sy = clamp(this.spSy.v * psy, 0.68, 1.35);
    const rot = (this.spRot.v + gx * 5) * blend;
    const yaw = this.spYaw.v + pyaw + gx * 26 * (1 - m);
    const pitch = this.spPitch.v + ppitch - gy * 18 * (1 - m);
    const eyeX = clamp(this.spEyeX.v * 0.5 + gx * 0.85, -1, 1);
    const eyeY = clamp(this.spEyeY.v * 0.5 + gy * 0.72, -1, 1);
    const alpha = disabled ? 0.40 : (this.slug === 'powering-down' ? 0.50 + 0.22 * Math.cos(this.stT * 2.2) : (this.slug === 'sleeping' ? 0.82 : 1));
    const shadow = clamp(1 + oy / 160, 0.50, 1.24) * (1 - 0.55 * m);

    return {{
      ex, t: this.t, ox, oy, sx, sy, rot, yaw, pitch, m,
      morph: this.activeMorph, spark, alpha, gray: clamp(this.spGray.v, 0, 1),
      gx, gy, shadow, eyes, blinkAmt, eyeX, eyeY,
      propLag: this.spProp.v, armL: this.spArmL.v, armR: this.spArmR.v,
    }};
  }}
}}

/* ============================================================================
 * 3D-Shaded Procedural Eye Projection & Tactile Archetype Renderer
 * ============================================================================ */
function draw3DEyes(ctx, R, f, eyeCol, glowCol, isVisor) {{
  const yawRad = ((f.yaw % 360) + 540) % 360 - 180;
  // Hide eyes naturally when turned around the back during 360 spin!
  const faceVis = clamp(1 - (Math.abs(yawRad) - 68) / 22, 0, 1);
  if (faceVis <= 0.01) return;

  // Spherical gaze offset so eyes lead the 3D surface rotation!
  const lookX = clamp(f.eyeX * 0.24 + (yawRad / 90) * 0.34, -0.44, 0.44) * R;
  const lookY = clamp(f.eyeY * 0.20 + (f.pitch / 90) * 0.24, -0.34, 0.34) * R;
  const eyeSep = R * 0.33 * Math.cos(clamp(yawRad, -75, 75) * Math.PI / 180 * 0.65);

  ctx.save();
  ctx.globalAlpha *= faceVis;

  // Soft warm blush for happy / shy / playful / celebrate
  if (f.ex.slug === 'shy' || f.ex.slug === 'happy' || f.ex.slug === 'laughing' || f.ex.slug === 'celebrate') {{
    const ba = f.ex.slug === 'shy' ? 0.34 : 0.18;
    ctx.fillStyle = '#FB7185';
    ctx.globalAlpha *= ba;
    ctx.beginPath(); ctx.ellipse(lookX - eyeSep * 1.25, lookY + R * 0.24, R * 0.14, R * 0.085, 0, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.ellipse(lookX + eyeSep * 1.25, lookY + R * 0.24, R * 0.14, R * 0.085, 0, 0, TAU); ctx.fill();
    ctx.globalAlpha /= ba;
  }}

  for (let i = 0; i < 2; i++) {{
    const e = f.eyes[i];
    const side = i === 0 ? -1 : 1;
    // Perspective foreshortening on the far eye as the sphere rotates!
    const eyeAngle = (yawRad * Math.PI / 180) + side * 0.28;
    const perspW = clamp(Math.cos(eyeAngle * 0.72), 0.35, 1.0);
    const ex = lookX + side * eyeSep;
    const ey = lookY + e.oy * R;
    const ew = e.w * R * perspW;
    const eh = Math.max(R * 0.022, e.h * R * (1 - f.blinkAmt * 0.90));

    ctx.save();
    ctx.translate(ex, ey);
    ctx.rotate(e.tilt);

    if (glowCol) {{
      ctx.shadowColor = glowCol;
      ctx.shadowBlur = R * 0.18;
    }}

    if (Math.abs(e.curve) > 0.45 && f.blinkAmt < 0.7) {{
      // Joyful upward arc (∩) or sleepy downward arc (︶)
      const dir = e.curve > 0 ? -1 : 1;
      const thick = R * (e.curve > 0 ? 0.092 : 0.072) * (1 - f.blinkAmt * 0.5);
      ctx.strokeStyle = eyeCol;
      ctx.lineWidth = thick;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(-ew * 1.08, -dir * eh * 0.45);
      ctx.quadraticCurveTo(0, dir * eh * 1.55, ew * 1.08, -dir * eh * 0.45);
      ctx.stroke();
    }} else {{
      // Tactile capsule / oval eye with optional sharp angry brow cut!
      ctx.save();
      if (e.angry > 0.15) {{
        // Clip top-inner diagonal slice so angry eyes look unmistakably fierce!
        ctx.beginPath();
        ctx.moveTo(-ew * 1.6, -eh * (1.2 - e.angry * 0.35 * (side === -1 ? 0 : 1.7)));
        ctx.lineTo(ew * 1.6, -eh * (1.2 - e.angry * 0.35 * (side === 1 ? 0 : 1.7)));
        ctx.lineTo(ew * 1.6, eh * 1.6);
        ctx.lineTo(-ew * 1.6, eh * 1.6);
        ctx.closePath();
        ctx.clip();
      }}
      ctx.fillStyle = eyeCol;
      ctx.beginPath();
      const rx = ew, ry = eh;
      const rr = Math.min(rx, ry);
      ctx.roundRect(-rx, -ry, rx * 2, ry * 2, rr);
      ctx.fill();

      // Specular living catchlight inside open dark/colored eyes!
      if (!isVisor && eh > R * 0.10 && f.blinkAmt < 0.35) {{
        ctx.shadowBlur = 0;
        ctx.fillStyle = 'rgba(255,255,255,0.88)';
        ctx.beginPath();
        ctx.arc(-rx * 0.28, -ry * 0.32, Math.max(1.2, Math.min(rx, ry) * 0.34), 0, TAU);
        ctx.fill();
        if (f.ex.slug === 'excited' || f.ex.slug === 'surprised' || f.ex.slug === 'happy') {{
          ctx.beginPath();
          ctx.arc(rx * 0.28, ry * 0.30, Math.max(0.9, Math.min(rx, ry) * 0.17), 0, TAU);
          ctx.fill();
        }}
      }}
      ctx.restore();
    }}
    ctx.restore();
  }}
  ctx.restore();
}}

function resolveSetColors(setSlug, memberIdx, grayAmt) {{
  const th = SET_THEMES[setSlug] || SET_THEMES['doi-hinh'];
  const mv = MEMBER_VARIANTS[memberIdx % MEMBER_VARIANTS.length];
  let c0 = shiftHex(th.c0, mv.hueShift * 0.65);
  let c1 = shiftHex(th.c1, mv.hueShift * 0.65);
  // Ensure even white/ceramic sets get vibrant per-member accent variation!
  let c2 = memberIdx === 0 ? th.c2 : mixHex(shiftHex(th.c2, mv.hueShift * 1.4), mv.accent, 0.48);
  if (grayAmt > 0.02) {{
    c0 = mixHex(c0, '#CBD5E1', grayAmt * 0.85);
    c1 = mixHex(c1, '#64748B', grayAmt * 0.88);
    c2 = mixHex(c2, '#94A3B8', grayAmt * 0.85);
  }}
  const eyeMap = {{
    dark:   ['#111827', null],
    white:  ['#FFFFFF', 'rgba(255,255,255,0.45)'],
    cobalt: ['#1E3A8A', null],
    gold:   ['#FEF08A', '#FACC15'],
    cyan:   ['#67E8F9', '#06B6D4'],
    neon:   ['#86EFAC', '#22C55E'],
    pink:   ['#FDA4AF', '#F43F5E'],
    hud:    ['#67E8F9', '#38BDF8'],
    nvg:    ['#86EFAC', '#4ADE80'],
  }};
  const [eyeCol, eyeGlow] = eyeMap[th.eye] || eyeMap.dark;
  return {{ th, mv, c0, c1, c2, eyeCol: grayAmt > 0.6 ? '#475569' : eyeCol, eyeGlow: grayAmt > 0.6 ? null : eyeGlow }};
}}

/* Draw crisp 3D glossy studio sphere/squircle/archetype body with live shifting lighting */
function make3DGrad(ctx, R, c0, c1, yawDeg, pitchDeg) {{
  const lx = -R * 0.34 - clamp(yawDeg, -45, 45) / 45 * R * 0.16;
  const ly = -R * 0.38 - clamp(pitchDeg, -30, 30) / 30 * R * 0.14;
  const g = ctx.createRadialGradient(lx, ly, R * 0.08, 0, 0, R * 1.18);
  g.addColorStop(0, mixHex(c0, '#FFFFFF', 0.32));
  g.addColorStop(0.55, c0);
  g.addColorStop(1, c1);
  return g;
}}

function drawStudioHighlight(ctx, R, shiny, yawDeg) {{
  if (shiny <= 0.1) return;
  const sx = -R * 0.34 - clamp(yawDeg, -45, 45) / 45 * R * 0.12;
  ctx.save();
  ctx.fillStyle = '#FFFFFF';
  ctx.globalAlpha = shiny * 0.34;
  ctx.beginPath();
  ctx.ellipse(sx, -R * 0.42, R * 0.28, R * 0.15, -0.45, 0, TAU);
  ctx.fill();
  // Subtle lower bounce rim light
  ctx.strokeStyle = '#FFFFFF';
  ctx.lineWidth = R * 0.045;
  ctx.globalAlpha = shiny * 0.22;
  ctx.beginPath();
  ctx.arc(0, 0, R * 0.88, 0.35, Math.PI - 0.35);
  ctx.stroke();
  ctx.restore();
}}

function drawLivingArchetype(ctx, S, f, setSlug, memberIdx, isHero) {{
  const {{ th, mv, c0, c1, c2, eyeCol, eyeGlow }} = resolveSetColors(setSlug, memberIdx, f.gray);
  const R = S * 0.275;
  const arch = th.arch;
  const lag = f.propLag;
  const t = f.t;
  const yawNorm = ((f.yaw % 360) + 540) % 360 - 180;
  const isBack = Math.abs(yawNorm) > 90;
  const bodyGrad = make3DGrad(ctx, R, c0, c1, yawNorm, f.pitch);

  // ---- SPECIAL FULL-BODY ARTICULATED FIGURINE: CORE ĐỘI HÌNH & MU ----
  if (arch === 'footballer') {{
    const jC1 = setSlug === 'doi-hinh' ? c0 : c0;
    const jC2 = c2;
    const baseC = th.base;
    // Articulated boots + legs
    ctx.save();
    const legSwing = Math.sin(t * (f.ex.coreState === 'working' ? 11 : 3)) * (f.ex.coreState === 'working' ? 0.28 : 0.04);
    for (const s of [-1, 1]) {{
      ctx.save();
      ctx.translate(s * R * 0.28, R * 0.62);
      ctx.rotate(s * legSwing);
      ctx.fillStyle = jC1;
      ctx.beginPath(); ctx.roundRect(-R * 0.13, 0, R * 0.26, R * 0.46, R * 0.12); ctx.fill();
      ctx.fillStyle = '#1E293B';
      ctx.beginPath(); ctx.ellipse(s * R * 0.05, R * 0.46, R * 0.19, R * 0.11, 0, 0, TAU); ctx.fill();
      ctx.restore();
    }}
    // Articulated swinging arms
    for (const s of [-1, 1]) {{
      const armA = s === -1 ? f.armL : f.armR;
      ctx.save();
      ctx.translate(s * R * 0.56, R * 0.12);
      ctx.rotate(s * (0.45 + armA * 0.55));
      ctx.fillStyle = jC1;
      ctx.beginPath(); ctx.roundRect(-R * 0.12, 0, R * 0.24, R * 0.46, R * 0.12); ctx.fill();
      ctx.fillStyle = '#FDE6D2';
      ctx.beginPath(); ctx.arc(0, R * 0.47, R * 0.12, 0, TAU); ctx.fill();
      ctx.restore();
    }}
    // Sculpted 3D jersey torso
    ctx.save();
    const tg = ctx.createLinearGradient(-R * 0.6, -R * 0.1, R * 0.6, R * 0.8);
    tg.addColorStop(0, mixHex(jC1, '#FFFFFF', 0.18));
    tg.addColorStop(1, c1);
    ctx.fillStyle = tg;
    ctx.beginPath();
    ctx.roundRect(-R * 0.54, -R * 0.02, R * 1.08, R * 0.78, [R * 0.26, R * 0.26, R * 0.16, R * 0.16]);
    ctx.fill();
    // Jersey pattern stripe/sash
    ctx.save();
    ctx.clip();
    ctx.fillStyle = jC2;
    ctx.globalAlpha = 0.85;
    if (memberIdx % 3 === 0) {{ ctx.fillRect(0, -R * 0.05, R * 0.6, R * 0.9); }}
    else if (memberIdx % 3 === 1) {{ ctx.fillRect(-R * 0.6, R * 0.24, R * 1.2, R * 0.18); }}
    else {{ ctx.beginPath(); ctx.moveTo(-R * 0.5, -R * 0.05); ctx.lineTo(-R * 0.15, -R * 0.05); ctx.lineTo(R * 0.55, R * 0.82); ctx.lineTo(R * 0.20, R * 0.82); ctx.fill(); }}
    ctx.restore();
    // Crisp shirt number on chest (always legible!)
    if (!isBack && mv.num > 0) {{
      ctx.fillStyle = '#FFFFFF';
      ctx.strokeStyle = '#0F172A';
      ctx.lineWidth = R * 0.09;
      ctx.font = `900 ${{Math.round(R * 0.46)}}px system-ui,-apple-system,sans-serif`;
      ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.strokeText(String(mv.num), 0, R * 0.39);
      ctx.fillText(String(mv.num), 0, R * 0.39);
    }}
    ctx.restore();

    // Independent Articulated Glossy 3D Egg Head (leads gaze & tilt!)
    ctx.save();
    const headR = R * 0.56;
    ctx.translate(f.eyeX * R * 0.08, -R * 0.52 + f.pitch * 0.004 * R);
    ctx.rotate((f.rot * 0.45 + lag * 8) * Math.PI / 180);
    const hg = make3DGrad(ctx, headR, '#FFF3E4', '#DDB892', yawNorm, f.pitch);
    ctx.fillStyle = hg;
    ctx.beginPath(); ctx.ellipse(0, 0, headR * 0.94, headR * 1.06, 0, 0, TAU); ctx.fill();
    drawStudioHighlight(ctx, headR, 0.88, yawNorm);
    // Optional MU horns for internal-only mu-quy-do
    if (th.prop === 'horns') {{
      ctx.fillStyle = '#DC2626';
      for (const s of [-1, 1]) {{
        ctx.beginPath(); ctx.moveTo(s * headR * 0.55, -headR * 0.65); ctx.quadraticCurveTo(s * headR * 0.95, -headR * 1.25, s * headR * 0.72, -headR * 0.45); ctx.fill();
      }}
    }}
    // Expressive eyes ON by default (toggleable to classic faceless egg-head!)
    if (!curFacelessCore || setSlug !== 'doi-hinh') {{
      draw3DEyes(ctx, headR * 0.96, f, '#1E293B', null, false);
    }}
    ctx.restore();

    // Bouncing mini football beside feet!
    if (th.prop === 'ball' && f.ex.slug !== 'sleeping') {{
      const bx = R * 0.84, by = R * 0.88 - Math.abs(Math.sin(t * 4.5)) * R * 0.16;
      const br = R * 0.21;
      const bg = make3DGrad(ctx, br, '#FFFFFF', '#CBD5E1', 0, 0);
      ctx.fillStyle = bg; ctx.beginPath(); ctx.arc(bx, by, br, 0, TAU); ctx.fill();
      ctx.fillStyle = '#1E293B'; ctx.beginPath(); ctx.arc(bx, by, br * 0.34, 0, TAU); ctx.fill();
    }}
    ctx.restore();
    return;
  }}

  // ---- BACK PROPS (behind 3D body: wings, cape, spout/handle, halo, tassel) ----
  if (th.prop === 'wings') {{
    const flap = Math.sin(t * (f.ex.coreState === 'working' ? 14 : 4.5)) * 0.28 + lag * 0.3;
    for (const s of [-1, 1]) {{
      ctx.save();
      ctx.translate(s * R * 0.75, -R * 0.05);
      ctx.rotate(s * (0.25 + flap));
      ctx.fillStyle = make3DGrad(ctx, R * 0.7, c2, c1, yawNorm, 0);
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(s * R * 0.68, -R * 0.48); ctx.lineTo(s * R * 0.42, R * 0.34); ctx.closePath(); ctx.fill();
      ctx.restore();
    }}
  }} else if (th.prop === 'cape') {{
    ctx.save();
    ctx.fillStyle = c2;
    ctx.beginPath();
    ctx.moveTo(-R * 0.6, -R * 0.2);
    ctx.quadraticCurveTo(-R * 1.15 + lag * R * 0.28, R * 0.65, -R * 0.75 + lag * R * 0.35, R * 1.05);
    ctx.lineTo(R * 0.75 + lag * R * 0.35, R * 1.05);
    ctx.quadraticCurveTo(R * 1.15 + lag * R * 0.28, R * 0.65, R * 0.6, -R * 0.2);
    ctx.closePath(); ctx.fill();
    ctx.restore();
  }} else if (th.prop === 'lid_steam') {{
    // Teapot spout & handle
    ctx.save();
    ctx.fillStyle = bodyGrad;
    ctx.beginPath(); ctx.moveTo(-R * 0.85, R * 0.1); ctx.quadraticCurveTo(-R * 1.38, -R * 0.15, -R * 1.25, -R * 0.55); ctx.quadraticCurveTo(-R * 1.05, -R * 0.35, -R * 0.75, -R * 0.2); ctx.fill();
    ctx.strokeStyle = c0; ctx.lineWidth = R * 0.17; ctx.lineCap = 'round';
    ctx.beginPath(); ctx.arc(R * 0.92, 0, R * 0.38, -1.2, 1.2); ctx.stroke();
    // Rising soft steam wisps from spout
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.65 + i * 0.5) % 1;
      ctx.fillStyle = 'rgba(255,255,255,0.75)'; ctx.globalAlpha = Math.sin(Math.PI * p) * 0.65;
      ctx.beginPath(); ctx.arc(-R * 1.25 + Math.sin(p * 6) * R * 0.08, -R * 0.62 - p * R * 0.55, R * (0.08 + 0.08 * p), 0, TAU); ctx.fill();
    }}
    ctx.restore();
  }} else if (th.prop === 'tassel') {{
    // Swinging silk gold tassel pendulum under lantern!
    ctx.save();
    ctx.translate(0, R * 0.92);
    ctx.rotate(lag * 0.65 + Math.sin(t * 2.8) * 0.12);
    ctx.fillStyle = c2;
    ctx.beginPath(); ctx.arc(0, R * 0.06, R * 0.12, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.moveTo(-R * 0.08, R * 0.14); ctx.lineTo(-R * 0.16, R * 0.52); ctx.lineTo(R * 0.16, R * 0.52); ctx.lineTo(R * 0.08, R * 0.14); ctx.closePath(); ctx.fill();
    ctx.restore();
  }} else if (th.prop === 'thruster') {{
    // Flickering blue-amber rocket plasma flame underneath!
    const fl = 0.8 + 0.35 * Math.sin(t * 28) + (f.ex.coreState === 'working' ? 0.35 : 0);
    ctx.save();
    ctx.translate(0, R * 0.92);
    const fg = ctx.createLinearGradient(0, 0, 0, R * 0.65 * fl);
    fg.addColorStop(0, '#38BDF8'); fg.addColorStop(0.5, '#F59E0B'); fg.addColorStop(1, 'rgba(239,68,68,0)');
    ctx.fillStyle = fg;
    ctx.beginPath(); ctx.moveTo(-R * 0.30, 0); ctx.quadraticCurveTo(0, R * 0.78 * fl, R * 0.30, 0); ctx.fill();
    ctx.restore();
  }} else if (th.prop === 'water_arms') {{
    // Jade water ripples under Thủy Đình puppet + waving articulated wooden arms!
    ctx.save();
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.55 + i * 0.5) % 1;
      ctx.strokeStyle = '#14B8A6'; ctx.lineWidth = R * 0.055; ctx.globalAlpha = (1 - p) * 0.7;
      ctx.beginPath(); ctx.ellipse(0, R * 0.92, R * (0.75 + 0.55 * p), R * (0.16 + 0.12 * p), 0, 0, TAU); ctx.stroke();
    }}
    ctx.restore();
    for (const s of [-1, 1]) {{
      const a = s === -1 ? f.armL : f.armR;
      ctx.save();
      ctx.translate(s * R * 0.78, R * 0.20);
      ctx.rotate(s * (0.5 + a * 0.6));
      ctx.fillStyle = c0;
      ctx.beginPath(); ctx.roundRect(-R * 0.13, -R * 0.08, R * 0.26, R * 0.52, R * 0.13); ctx.fill();
      ctx.restore();
    }}
  }} else if (th.prop === 'ribbons') {{
    // Fluttering martial headband ribbons!
    ctx.save();
    ctx.strokeStyle = c2; ctx.lineWidth = R * 0.14; ctx.lineCap = 'round';
    for (let k = 0; k < 2; k++) {{
      const wv = Math.sin(t * 7 + k * 1.4) * R * 0.16;
      ctx.beginPath();
      ctx.moveTo(R * 0.65, -R * 0.55);
      ctx.quadraticCurveTo(R * 1.05, -R * 0.50 + wv, R * 1.28, -R * (0.28 - k * 0.26) - wv);
      ctx.stroke();
    }}
    ctx.restore();
  }} else if (th.prop === 'pcb_ears' || th.prop === 'cat_ears' || th.prop === 'voxel_ears') {{
    // Bouncy articulated cat/cyber/voxel ears with secondary lag!
    for (const s of [-1, 1]) {{
      ctx.save();
      ctx.translate(s * R * 0.58, -R * 0.68);
      ctx.rotate(s * 0.35 + lag * 0.32);
      ctx.fillStyle = bodyGrad;
      if (th.prop === 'voxel_ears') {{
        ctx.fillRect(-R * 0.20, -R * 0.36, R * 0.40, R * 0.40);
      }} else {{
        ctx.beginPath(); ctx.moveTo(-R * 0.24, R * 0.12); ctx.quadraticCurveTo(0, -R * 0.52, R * 0.24, R * 0.12); ctx.closePath(); ctx.fill();
        ctx.fillStyle = c2; ctx.globalAlpha = 0.8;
        ctx.beginPath(); ctx.moveTo(-R * 0.11, R * 0.04); ctx.quadraticCurveTo(0, -R * 0.26, R * 0.11, R * 0.04); ctx.closePath(); ctx.fill();
      }}
      ctx.restore();
    }}
  }} else if (th.prop === 'rgb_glow') {{
    // Mechanical keycap soft RGB rainbow underglow!
    const hue = (t * 90) % 360;
    ctx.save();
    ctx.fillStyle = `hsla(${{hue}}, 90%, 60%, 0.42)`;
    ctx.beginPath(); ctx.roundRect(-R * 1.02, R * 0.25, R * 2.04, R * 0.72, R * 0.24); ctx.fill();
    ctx.restore();
  }}

  // ---- MAIN SCULPTED 3D BODY SILHOUETTE PER ARCHETYPE ----
  ctx.save();
  ctx.fillStyle = bodyGrad;

  if (arch === 'origami') {{
    // Faceted 3D diamond/origami polyhedron with light/shadow planes
    ctx.beginPath();
    ctx.moveTo(0, -R * 1.05); ctx.lineTo(R * 0.96, -R * 0.12); ctx.lineTo(R * 0.64, R * 0.88);
    ctx.lineTo(-R * 0.64, R * 0.88); ctx.lineTo(-R * 0.96, -R * 0.12); ctx.closePath(); ctx.fill();
    // Crisp folded paper facet shadow shifting with yaw
    ctx.fillStyle = 'rgba(0,0,0,0.09)';
    ctx.beginPath(); ctx.moveTo(0, -R * 1.05); ctx.lineTo(R * 0.96, -R * 0.12); ctx.lineTo(0, R * 0.88); ctx.closePath(); ctx.fill();
    ctx.fillStyle = 'rgba(255,255,255,0.28)';
    ctx.beginPath(); ctx.moveTo(0, -R * 1.05); ctx.lineTo(-R * 0.96, -R * 0.12); ctx.lineTo(0, R * 0.15); ctx.closePath(); ctx.fill();
  }} else if (arch === 'cloud') {{
    // Fluffy sculpted 3D cumulus cloud
    ctx.beginPath();
    ctx.arc(0, -R * 0.18, R * 0.70, 0, TAU);
    ctx.arc(-R * 0.56, R * 0.15, R * 0.54, 0, TAU);
    ctx.arc(R * 0.56, R * 0.15, R * 0.54, 0, TAU);
    ctx.arc(0, R * 0.28, R * 0.60, 0, TAU);
    ctx.fill();
  }} else if (arch === 'ghost') {{
    // Floating CRT Phosphor Ghost with waving hem!
    ctx.beginPath();
    ctx.arc(0, -R * 0.12, R * 0.86, Math.PI, 0);
    ctx.lineTo(R * 0.86, R * 0.78);
    for (let i = 3; i >= -3; i--) {{
      const wx = i * R * 0.28, wy = R * 0.78 + Math.sin(t * 7 + i * 1.5) * R * 0.12 + (i % 2 ? R * 0.10 : -R * 0.04);
      ctx.lineTo(wx, wy);
    }}
    ctx.closePath(); ctx.fill();
    ctx.strokeStyle = c2; ctx.lineWidth = R * 0.05; ctx.globalAlpha = 0.75; ctx.stroke();
  }} else if (arch === 'voxel' || arch === 'keycap' || arch === 'crt') {{
    // Sculpted 3D squircle / beveled keycap / retro CRT cube
    const rad = arch === 'voxel' ? R * 0.18 : R * 0.34;
    ctx.beginPath(); ctx.roundRect(-R * 0.90, -R * 0.86, R * 1.80, R * 1.72, rad); ctx.fill();
    // Top sculpted bevel face
    ctx.fillStyle = mixHex(c0, '#FFFFFF', 0.25);
    ctx.beginPath(); ctx.roundRect(-R * 0.72, -R * 0.70, R * 1.44, R * 1.24, rad * 0.75); ctx.fill();
    if (arch === 'crt') {{
      ctx.fillStyle = '#052E16';
      ctx.beginPath(); ctx.roundRect(-R * 0.62, -R * 0.58, R * 1.24, R * 0.96, R * 0.18); ctx.fill();
    }}
  }} else if (arch === 'gem') {{
    // Faceted glowing hexagonal crystal / d20
    ctx.beginPath();
    for (let i = 0; i < 6; i++) {{
      const a = -Math.PI / 2 + i * Math.PI / 3;
      const px = Math.cos(a) * R * 0.96, py = Math.sin(a) * R * 1.02;
      if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
    }}
    ctx.closePath(); ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.45)'; ctx.lineWidth = R * 0.04; ctx.stroke();
  }} else if (arch === 'shield' || arch === 'tag') {{
    ctx.beginPath();
    ctx.moveTo(0, -R * 0.96); ctx.quadraticCurveTo(R * 0.95, -R * 0.82, R * 0.86, 0);
    ctx.quadraticCurveTo(R * 0.72, R * 0.76, 0, R * 1.04);
    ctx.quadraticCurveTo(-R * 0.72, R * 0.76, -R * 0.86, 0);
    ctx.quadraticCurveTo(-R * 0.95, -R * 0.82, 0, -R * 0.96);
    ctx.fill();
    ctx.strokeStyle = c2; ctx.lineWidth = R * 0.07; ctx.stroke();
  }} else if (arch === 'flask' || arch === 'terrarium') {{
    // Translucent glass sphere with LIVE SLOSHING POTION or SWAYING BONSAI inside!
    ctx.beginPath(); ctx.arc(0, 0, R * 0.94, 0, TAU); ctx.fill();
    ctx.save();
    ctx.clip();
    if (arch === 'flask') {{
      // Sloshing animated magical liquid responding to tilt & lag!
      const slosh = lag * 0.45 + Math.sin(t * 3.8) * 0.12;
      ctx.fillStyle = c2;
      ctx.beginPath();
      ctx.moveTo(-R * 1.2, R * 0.12 - slosh * R * 0.3);
      ctx.quadraticCurveTo(0, R * 0.25 + Math.sin(t * 5) * R * 0.12, R * 1.2, R * 0.12 + slosh * R * 0.3);
      ctx.lineTo(R * 1.2, R * 1.2); ctx.lineTo(-R * 1.2, R * 1.2); ctx.closePath(); ctx.fill();
      // Rising bubbles inside potion
      for (let i = 0; i < 3; i++) {{
        const p = (t * 0.8 + i / 3) % 1;
        ctx.fillStyle = 'rgba(255,255,255,0.72)';
        ctx.beginPath(); ctx.arc((i - 1) * R * 0.34, R * 0.82 - p * R * 0.78, R * (0.05 + 0.04 * (1 - p)), 0, TAU); ctx.fill();
      }}
    }} else {{
      // Terrarium moss floor + swaying cute leaf sprout inside glass!
      ctx.fillStyle = '#15803D'; ctx.fillRect(-R, R * 0.48, R * 2, R * 0.6);
      ctx.save(); ctx.translate(0, R * 0.48); ctx.rotate(lag * 0.4 + Math.sin(t * 3) * 0.08);
      ctx.strokeStyle = '#166534'; ctx.lineWidth = R * 0.08; ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, -R * 0.45); ctx.stroke();
      ctx.fillStyle = '#22C55E';
      ctx.beginPath(); ctx.ellipse(-R * 0.20, -R * 0.48, R * 0.22, R * 0.11, -0.4, 0, TAU); ctx.fill();
      ctx.beginPath(); ctx.ellipse(R * 0.20, -R * 0.48, R * 0.22, R * 0.11, 0.4, 0, TAU); ctx.fill();
      ctx.restore();
    }}
    ctx.restore();
    ctx.strokeStyle = 'rgba(255,255,255,0.75)'; ctx.lineWidth = R * 0.06; ctx.beginPath(); ctx.arc(0, 0, R * 0.92, 0, TAU); ctx.stroke();
  }} else {{
    // Sculpted tactile 3D glossy orb/capsule (Gốm Lam, Đèn Lồng, Mạch Sáng, Vũ Trụ, Mecha, Thủy Đình, Sơn Mài, Len Sợi, etc.)
    const rx = arch === 'lantern' ? R * 1.02 : (arch === 'teapot' ? R * 1.00 : R * 0.94);
    const ry = arch === 'lantern' ? R * 0.88 : (arch === 'chess' ? R * 1.02 : R * 0.94);
    ctx.beginPath(); ctx.ellipse(0, 0, rx, ry, 0, 0, TAU); ctx.fill();

    // Archetype surface details (porcelain cobalt wave, lantern ribs, PCB glowing traces, mecha visor!)
    ctx.save();
    ctx.clip();
    if (arch === 'teapot') {{
      ctx.strokeStyle = c2; ctx.lineWidth = R * 0.10; ctx.globalAlpha = 0.82;
      ctx.beginPath();
      for (let x = -R; x <= R; x += R * 0.25) {{
        const y = R * 0.48 + Math.sin(x / R * 6 + yawNorm * 0.05) * R * 0.09;
        if (x === -R) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      }}
      ctx.stroke();
    }} else if (arch === 'lantern') {{
      ctx.strokeStyle = c2; ctx.lineWidth = R * 0.045; ctx.globalAlpha = 0.45;
      for (const s of [-0.55, 0, 0.55]) {{
        ctx.beginPath(); ctx.ellipse(s * R * 0.4, 0, R * 0.48, R * 0.9, 0, 0, TAU); ctx.stroke();
      }}
    }} else if (arch === 'cyberpet' || arch === 'neonmask') {{
      ctx.strokeStyle = c2; ctx.lineWidth = R * 0.045; ctx.globalAlpha = 0.4 + 0.3 * Math.sin(t * 4);
      ctx.beginPath(); ctx.moveTo(-R * 0.85, R * 0.45); ctx.lineTo(-R * 0.35, R * 0.45); ctx.lineTo(-R * 0.15, R * 0.65); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(R * 0.85, R * 0.45); ctx.lineTo(R * 0.35, R * 0.45); ctx.lineTo(R * 0.15, R * 0.65); ctx.stroke();
    }} else if (arch === 'astronaut' || arch === 'mecha' || arch === 'diver') {{
      // Curved reflective 3D visor!
      const vx = clamp(yawNorm / 90, -0.5, 0.5) * R * 0.42;
      const vg = ctx.createLinearGradient(vx - R * 0.6, -R * 0.4, vx + R * 0.6, R * 0.4);
      if (arch === 'astronaut') {{ vg.addColorStop(0, '#1E293B'); vg.addColorStop(0.5, '#0F172A'); vg.addColorStop(1, '#334155'); }}
      else {{ vg.addColorStop(0, '#0F172A'); vg.addColorStop(1, '#1E293B'); }}
      ctx.fillStyle = vg;
      ctx.beginPath(); ctx.roundRect(vx - R * 0.68, -R * 0.40, R * 1.36, R * 0.78, R * 0.36); ctx.fill();
      ctx.strokeStyle = c2; ctx.lineWidth = R * 0.06; ctx.stroke();
    }} else if (arch === 'puppet') {{
      // Chú Tễu smiling red vest band at bottom
      ctx.fillStyle = c2; ctx.fillRect(-R, R * 0.36, R * 2, R * 0.62);
    }} else if (arch === 'martial' || arch === 'sporty') {{
      // Bold athletic/martial headband across forehead
      ctx.fillStyle = c2; ctx.fillRect(-R, -R * 0.66, R * 2, R * 0.24);
    }}
    ctx.restore();
  }}

  // Live shifting 3D specular highlight, subtle edge separation & bounce rim light!
  ctx.strokeStyle = DARK ? 'rgba(255,255,255,0.12)' : 'rgba(15,23,42,0.10)';
  ctx.lineWidth = Math.max(1.2, R * 0.028);
  ctx.stroke();
  drawStudioHighlight(ctx, R, th.shiny, yawNorm);
  ctx.restore();

  // ---- LIVE 3D-PROJECTED MORPHING EYES ----
  const isVisor = (arch === 'astronaut' || arch === 'mecha' || arch === 'crt' || arch === 'nvg' || arch === 'neonmask');
  draw3DEyes(ctx, R, f, eyeCol, eyeGlow, isVisor);

  // ---- PER-MEMBER DISTINCT SILHOUETTE CREST / ACCENT (all 10 members feel unique!) ----
  ctx.save();
  ctx.translate(0, -R * 0.90);
  ctx.rotate(lag * 0.38);
  if (mv.crest === 'halo') {{
    ctx.strokeStyle = mv.accent; ctx.lineWidth = R * 0.065; ctx.globalAlpha = 0.85;
    ctx.beginPath(); ctx.ellipse(0, -R * 0.16, R * 0.56, R * 0.14, 0, 0, TAU); ctx.stroke();
  }} else if (mv.crest === 'star') {{
    drawStar4(ctx, R * 0.52, R * 0.18, R * 0.22, mv.accent);
  }} else if (mv.crest === 'badge') {{
    ctx.fillStyle = mv.accent;
    ctx.beginPath(); ctx.arc(-R * 0.54, R * 0.22, R * 0.14, 0, TAU); ctx.fill();
  }} else if (mv.crest === 'glasses') {{
    ctx.strokeStyle = mv.accent; ctx.lineWidth = R * 0.06;
    ctx.beginPath(); ctx.arc(-R * 0.32, R * 0.90, R * 0.26, 0, TAU); ctx.arc(R * 0.32, R * 0.90, R * 0.26, 0, TAU); ctx.stroke();
  }}
  ctx.restore();

  // ---- FOREGROUND TOP PROPS WITH SECONDARY SPRING PHYSICS! ----
  ctx.save();
  ctx.translate(0, -R * 0.90);
  ctx.rotate(lag * 0.38);
  if (th.prop === 'lid_steam') {{
    // Bouncing porcelain teapot lid (pops up slightly on bounce/laugh/working!)
    const pop = Math.max(0, -f.oy * 0.008) * R + (f.ex.slug === 'laughing' ? Math.abs(Math.sin(t * 14)) * R * 0.14 : 0);
    ctx.translate(0, -pop);
    ctx.fillStyle = c2;
    ctx.beginPath(); ctx.ellipse(0, R * 0.06, R * 0.56, R * 0.16, 0, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.arc(0, -R * 0.10, R * 0.16, 0, TAU); ctx.fill();
  }} else if (th.prop === 'crown' || mv.crest === 'crown') {{
    ctx.fillStyle = '#FACC15';
    ctx.beginPath();
    ctx.moveTo(-R * 0.42, R * 0.14); ctx.lineTo(-R * 0.48, -R * 0.24); ctx.lineTo(-R * 0.16, -R * 0.04);
    ctx.lineTo(0, -R * 0.34); ctx.lineTo(R * 0.16, -R * 0.04); ctx.lineTo(R * 0.48, -R * 0.24);
    ctx.lineTo(R * 0.42, R * 0.14); ctx.closePath(); ctx.fill();
  }} else if (th.prop === 'vfin') {{
    // Iconic Mecha V-Fin antenna!
    ctx.fillStyle = '#FACC15';
    ctx.beginPath(); ctx.moveTo(0, R * 0.10); ctx.lineTo(-R * 0.72, -R * 0.32); ctx.lineTo(-R * 0.54, -R * 0.02); ctx.lineTo(0, R * 0.22); ctx.lineTo(R * 0.54, -R * 0.02); ctx.lineTo(R * 0.72, -R * 0.32); ctx.closePath(); ctx.fill();
  }} else if (th.prop === 'toque') {{
    // Puffy white chef hat!
    ctx.fillStyle = '#FFFFFF';
    ctx.beginPath(); ctx.arc(-R * 0.28, -R * 0.18, R * 0.28, 0, TAU); ctx.arc(0, -R * 0.28, R * 0.32, 0, TAU); ctx.arc(R * 0.28, -R * 0.18, R * 0.28, 0, TAU); ctx.fill();
    ctx.fillRect(-R * 0.42, -R * 0.06, R * 0.84, R * 0.22);
  }} else if (th.prop === 'fedora') {{
    ctx.fillStyle = '#44403C';
    ctx.beginPath(); ctx.ellipse(0, R * 0.12, R * 0.82, R * 0.16, -0.08, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.roundRect(-R * 0.46, -R * 0.32, R * 0.92, R * 0.44, [R * 0.18, R * 0.18, 0, 0]); ctx.fill();
    ctx.fillStyle = c2; ctx.fillRect(-R * 0.46, -R * 0.02, R * 0.92, R * 0.10);
  }} else if (th.prop === 'wiz_hat') {{
    ctx.fillStyle = '#312E81';
    ctx.beginPath(); ctx.ellipse(0, R * 0.14, R * 0.88, R * 0.18, 0, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.moveTo(-R * 0.52, R * 0.10); ctx.quadraticCurveTo(R * 0.05, -R * 0.65, R * 0.38, -R * 0.72); ctx.quadraticCurveTo(R * 0.25, -R * 0.18, R * 0.52, R * 0.10); ctx.fill();
    ctx.fillStyle = '#FACC15'; ctx.fillRect(-R * 0.46, -R * 0.02, R * 0.92, R * 0.11);
  }} else if (th.prop === 'propeller') {{
    // Spinning aviator propeller!
    ctx.fillStyle = '#FACC15';
    const pw = R * 0.72 * Math.abs(Math.cos(t * 16));
    ctx.beginPath(); ctx.ellipse(0, -R * 0.12, Math.max(R * 0.08, pw), R * 0.09, 0, 0, TAU); ctx.fill();
    ctx.fillStyle = '#DC2626'; ctx.beginPath(); ctx.arc(0, -R * 0.12, R * 0.11, 0, TAU); ctx.fill();
  }} else if (th.prop === 'beacon') {{
    const fl = 0.5 + 0.5 * Math.sin(t * 12);
    ctx.fillStyle = fl > 0.5 ? '#EF4444' : '#FACC15';
    ctx.shadowColor = ctx.fillStyle; ctx.shadowBlur = R * 0.35 * fl;
    ctx.beginPath(); ctx.arc(0, -R * 0.05, R * 0.20, 0, TAU); ctx.fill();
  }} else if (th.prop === 'pompom') {{
    ctx.fillStyle = c2;
    ctx.beginPath(); ctx.arc(0, -R * 0.10, R * 0.22, 0, TAU); ctx.fill();
  }} else if (th.prop === 'nvg_quad') {{
    // Glowing 4-lens night vision goggles on forehead!
    ctx.fillStyle = '#0F172A';
    ctx.beginPath(); ctx.roundRect(-R * 0.64, -R * 0.08, R * 1.28, R * 0.32, R * 0.12); ctx.fill();
    ctx.fillStyle = '#4ADE80'; ctx.shadowColor = '#22C55E'; ctx.shadowBlur = R * 0.2;
    for (const ox of [-0.42, -0.15, 0.15, 0.42]) {{
      ctx.beginPath(); ctx.arc(ox * R, R * 0.08, R * 0.10, 0, TAU); ctx.fill();
    }}
  }} else if (th.prop === 'antenna') {{
    ctx.strokeStyle = c2; ctx.lineWidth = R * 0.07; ctx.lineCap = 'round';
    ctx.beginPath(); ctx.moveTo(0, R * 0.10); ctx.lineTo(lag * R * 0.25, -R * 0.34); ctx.stroke();
    ctx.fillStyle = c2; ctx.beginPath(); ctx.arc(lag * R * 0.25, -R * 0.36, R * 0.11, 0, TAU); ctx.fill();
  }} else if (arch === 'puppet') {{
    // Chú Tễu cute twin hair buns!
    ctx.fillStyle = '#1E293B';
    ctx.beginPath(); ctx.arc(-R * 0.52, R * 0.08, R * 0.22, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.arc(R * 0.52, R * 0.08, R * 0.22, 0, TAU); ctx.fill();
  }} else if (th.prop === 'pencil_tip') {{
    ctx.fillStyle = '#FDE68A';
    ctx.beginPath(); ctx.moveTo(-R * 0.42, R * 0.15); ctx.lineTo(0, -R * 0.48); ctx.lineTo(R * 0.42, R * 0.15); ctx.closePath(); ctx.fill();
    ctx.fillStyle = '#1E293B';
    ctx.beginPath(); ctx.moveTo(-R * 0.15, -R * 0.24); ctx.lineTo(0, -R * 0.48); ctx.lineTo(R * 0.15, -R * 0.24); ctx.closePath(); ctx.fill();
  }}
  ctx.restore();
}}

/* ============================================================================
 * 14 Seamless Body-to-Indicator Morphs (True 3D Shaded Core + Silky Motion!)
 * ============================================================================ */
function drawSeamlessMorph(ctx, kind, t, m, S, col, g0, g1, c0, c1) {{
  const cx = S / 2, cy = S / 2, r = S * 0.36, sw = S * 0.038;
  ctx.save();
  ctx.globalAlpha = m;

  // Lustrous 3D Core Orb (bot seamlessly turns into this core during morph!)
  const drawCoreOrb = (ox, oy, rad) => {{
    const g = ctx.createRadialGradient(ox - rad * 0.32, oy - rad * 0.32, rad * 0.08, ox, oy, rad * 1.1);
    g.addColorStop(0, mixHex(g0, '#FFFFFF', 0.42));
    g.addColorStop(0.55, g0);
    g.addColorStop(1, g1);
    ctx.fillStyle = g;
    ctx.beginPath(); ctx.arc(ox, oy, rad, 0, TAU); ctx.fill();
  }};

  if (kind === 'dots') {{
    // 3 glossy 3D dots jumping smoothly in wave!
    const gap = S * 0.175;
    for (let i = -1; i <= 1; i++) {{
      const ph = Math.max(0, Math.sin(t * 5.0 - i * 0.78));
      const y = cy + S * 0.02 - ph * S * 0.11;
      const dr = S * (0.068 + 0.016 * ph);
      // Soft floor shadow under each jumping dot
      ctx.fillStyle = DARK ? 'rgba(0,0,0,0.35)' : 'rgba(15,23,42,0.12)';
      ctx.beginPath(); ctx.ellipse(cx + i * gap, cy + S * 0.16, dr * (1 - ph * 0.3), dr * 0.28, 0, 0, TAU); ctx.fill();
      drawCoreOrb(cx + i * gap, y, dr);
    }}
  }} else if (kind === 'orbit') {{
    // True 3D inclined orbit with depth-sorted back & front spheres!
    const balls = [];
    for (let i = 0; i < 5; i++) {{
      const a = t * 2.5 + i * (TAU / 5);
      const z = Math.sin(a);
      balls.push({{ x: cx + Math.cos(a) * r * 0.92, y: cy + z * r * 0.42, z, r: S * (0.044 + 0.018 * (z + 1) / 2) }});
    }}
    balls.sort((a, b) => a.z - b.z);
    for (const b of balls) {{ if (b.z < 0) drawCoreOrb(b.x, b.y, b.r); }}
    // Subtle orbit track
    ctx.strokeStyle = col; ctx.lineWidth = sw * 0.35; ctx.globalAlpha = m * 0.25;
    ctx.beginPath(); ctx.ellipse(cx, cy, r * 0.92, r * 0.42, 0, 0, TAU); ctx.stroke();
    ctx.globalAlpha = m;
    drawCoreOrb(cx, cy, S * 0.135);
    for (const b of balls) {{ if (b.z >= 0) drawCoreOrb(b.x, b.y, b.r); }}
  }} else if (kind === 'radar') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.55 + i / 3) % 1;
      ctx.strokeStyle = g0; ctx.lineWidth = sw * (1.1 - 0.65 * p);
      ctx.globalAlpha = m * (1 - p) * 0.85;
      ctx.beginPath(); ctx.arc(cx, cy, S * (0.11 + 0.33 * p), 0, TAU); ctx.stroke();
    }}
    // Soft glowing radar sweep wedge
    const swAng = (t * 2.6) % TAU;
    ctx.fillStyle = g0; ctx.globalAlpha = m * 0.16;
    ctx.beginPath(); ctx.moveTo(cx, cy); ctx.arc(cx, cy, r * 1.05, swAng, swAng + 0.95); ctx.closePath(); ctx.fill();
    ctx.globalAlpha = m;
    drawCoreOrb(cx, cy, S * 0.125);
  }} else if (kind === 'progress') {{
    const pct = smooth01((t % 2.6) / 2.6);
    ctx.strokeStyle = col; ctx.lineWidth = sw * 1.15; ctx.globalAlpha = m * 0.16;
    ctx.beginPath(); ctx.arc(cx, cy, r * 0.88, 0, TAU); ctx.stroke();
    const gr = ctx.createLinearGradient(cx - r, cy - r, cx + r, cy + r);
    gr.addColorStop(0, g0); gr.addColorStop(1, g1);
    ctx.strokeStyle = gr; ctx.lineCap = 'round'; ctx.globalAlpha = m;
    ctx.beginPath(); ctx.arc(cx, cy, r * 0.88, -Math.PI / 2, -Math.PI / 2 + TAU * pct); ctx.stroke();
    drawCoreOrb(cx, cy, S * (0.11 + 0.025 * Math.sin(t * 4)));
  }} else if (kind === 'spawning') {{
    const p = (t % 2.0) / 2.0, ease = smooth01(p);
    for (let i = 0; i < 6; i++) {{
      const a = i * (TAU / 6) + ease * 2.2;
      const dist = r * 1.05 * (1 - ease * 0.85);
      ctx.globalAlpha = m * Math.sin(Math.PI * p);
      drawCoreOrb(cx + Math.cos(a) * dist, cy + Math.sin(a) * dist, S * 0.052 * (1 - 0.35 * ease));
    }}
    ctx.globalAlpha = m;
    drawCoreOrb(cx, cy, S * (0.05 + 0.13 * ease));
  }} else if (kind === 'loading') {{
    const a = t * 3.8;
    ctx.strokeStyle = g0; ctx.lineWidth = sw; ctx.lineCap = 'round';
    ctx.beginPath(); ctx.arc(cx, cy, r * 0.88, a, a + 2.0); ctx.stroke();
    ctx.strokeStyle = g1; ctx.lineWidth = sw * 0.72; ctx.globalAlpha = m * 0.65;
    ctx.beginPath(); ctx.arc(cx, cy, r * 0.64, -a * 1.4, -a * 1.4 + 1.6); ctx.stroke();
    ctx.globalAlpha = m;
    drawCoreOrb(cx, cy, S * 0.11);
  }} else if (kind === 'dictating') {{
    // 5 silky dancing Siri-style voice equalizer bars!
    const gap = S * 0.105, bw = S * 0.062;
    const gr = ctx.createLinearGradient(cx, cy - r, cx, cy + r);
    gr.addColorStop(0, g0); gr.addColorStop(1, g1);
    ctx.fillStyle = gr;
    for (let i = -2; i <= 2; i++) {{
      const env = 1 - Math.abs(i) * 0.18;
      const h = S * (0.10 + 0.36 * env * (0.35 + 0.65 * Math.abs(Math.sin(t * 6.5 + i * 1.05))));
      ctx.beginPath(); ctx.roundRect(cx + i * gap - bw / 2, cy - h / 2, bw, h, bw / 2); ctx.fill();
    }}
  }} else if (kind === 'sending') {{
    drawCoreOrb(cx - S * 0.10, cy + S * 0.10, S * 0.13);
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.95 + i / 3) % 1;
      const px = cx - S * 0.05 + r * 1.15 * p, py = cy + S * 0.05 - r * 1.15 * p;
      ctx.globalAlpha = m * Math.sin(Math.PI * p);
      drawCoreOrb(px, py, S * (0.062 - 0.022 * p));
    }}
  }} else if (kind === 'receiving') {{
    const pulse = 0.5 + 0.5 * Math.sin(t * 6);
    drawCoreOrb(cx, cy, S * (0.135 + 0.018 * pulse));
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.95 + i / 3) % 1;
      const px = cx + r * (1.05 - 0.95 * p), py = cy - r * (1.05 - 0.95 * p);
      ctx.globalAlpha = m * Math.sin(Math.PI * p);
      drawCoreOrb(px, py, S * (0.036 + 0.025 * p));
    }}
  }} else if (kind === 'uploading') {{
    drawCoreOrb(cx, cy + S * 0.14, S * 0.125);
    for (let i = 0; i < 3; i++) {{
      const p = (t * 1.05 + i / 3) % 1;
      const px = cx + (i - 1) * S * 0.15, py = cy + S * 0.22 - S * 0.58 * p;
      ctx.globalAlpha = m * Math.sin(Math.PI * p);
      drawCoreOrb(px, py, S * 0.050);
    }}
  }} else if (kind === 'writing') {{
    // Animated glossy stylus actually sketching a smooth fluid ink ribbon!
    const p = (t * 0.55) % 1, x0 = cx - r * 0.78, x1 = cx + r * 0.78;
    const curX = x0 + (x1 - x0) * p;
    const wave = u => cy + S * 0.14 + Math.sin(u * 13) * S * 0.045;
    ctx.strokeStyle = g0; ctx.lineWidth = sw * 0.85; ctx.lineCap = 'round';
    ctx.beginPath();
    for (let x = x0; x <= curX; x += Math.max(2, S * 0.012)) {{
      const y = wave((x - x0) / (x1 - x0));
      if (x === x0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }}
    ctx.stroke();
    const ty = wave(p);
    ctx.save(); ctx.translate(curX, ty); ctx.rotate(-0.72 + Math.sin(t * 12) * 0.06);
    const pg = ctx.createLinearGradient(0, -S * 0.04, S * 0.24, S * 0.04);
    pg.addColorStop(0, g0); pg.addColorStop(1, g1);
    ctx.fillStyle = pg;
    ctx.beginPath(); ctx.roundRect(0, -S * 0.038, S * 0.26, S * 0.076, S * 0.038); ctx.fill();
    ctx.restore();
  }} else if (kind === 'alerting') {{
    const pl = 0.5 + 0.5 * Math.sin(t * 10);
    ctx.strokeStyle = '#EF4444'; ctx.lineWidth = sw * (0.9 + 0.3 * pl); ctx.globalAlpha = m * (0.35 + 0.65 * pl);
    ctx.beginPath(); ctx.arc(cx, cy, r * (0.86 + 0.08 * pl), 0, TAU); ctx.stroke();
    ctx.globalAlpha = m;
    ctx.fillStyle = '#EF4444';
    const sh = Math.sin(t * 28) * S * 0.015;
    ctx.beginPath(); ctx.roundRect(cx - S * 0.045 + sh, cy - S * 0.22, S * 0.09, S * 0.27, S * 0.045); ctx.fill();
    ctx.beginPath(); ctx.arc(cx + sh, cy + S * 0.16, S * 0.052, 0, TAU); ctx.fill();
  }} else if (kind === 'bouncing') {{
    const u = (t * 1.45) % 1;
    const h = Math.abs(Math.sin(Math.PI * u));
    const sq = smoothBump(u, 0, 0.14) + smoothBump(u, 0.86, 1);
    const by = cy + S * 0.18 - h * S * 0.36;
    ctx.fillStyle = DARK ? 'rgba(0,0,0,0.36)' : 'rgba(15,23,42,0.14)';
    ctx.beginPath(); ctx.ellipse(cx, cy + S * 0.28, S * (0.14 - 0.05 * h), S * 0.032, 0, 0, TAU); ctx.fill();
    ctx.save(); ctx.translate(cx, by); ctx.scale(1 + 0.22 * sq - 0.08 * h, 1 - 0.22 * sq + 0.12 * h);
    drawCoreOrb(0, 0, S * 0.145);
    ctx.restore();
  }} else if (kind === 'powering-down') {{
    const p = 0.5 + 0.5 * Math.cos(t * 2.2);
    ctx.strokeStyle = '#94A3B8'; ctx.lineWidth = sw * 0.85; ctx.globalAlpha = m * (0.25 + 0.5 * p);
    ctx.beginPath(); ctx.arc(cx, cy, r * (0.85 + 0.06 * p), -0.9, TAU - 2.2); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(cx, cy - r * 0.98); ctx.lineTo(cx, cy - r * 0.52); ctx.lineCap = 'round'; ctx.stroke();
    ctx.globalAlpha = m * (0.45 + 0.4 * p);
    drawCoreOrb(cx, cy, S * 0.12);
  }}
  ctx.restore();
}}

function drawStar4(ctx, x, y, r, col) {{
  ctx.fillStyle = col;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {{
    const rad = i % 2 === 0 ? r : r * 0.30;
    const a = i * Math.PI / 4;
    if (i === 0) ctx.moveTo(x + Math.cos(a) * rad, y + Math.sin(a) * rad);
    else ctx.lineTo(x + Math.cos(a) * rad, y + Math.sin(a) * rad);
  }}
  ctx.closePath(); ctx.fill();
}}

function drawExpressiveCue(ctx, cue, t, S, col, g0) {{
  const cx = S / 2, cy = S / 2, r = S * 0.40;
  ctx.save();
  if (cue === 'confetti') {{
    const cols = ['#FACC15', '#22C55E', '#3B82F6', '#FB7185', '#A855F7'];
    for (let i = 0; i < 9; i++) {{
      const p = (t * 0.78 + i / 9) % 1;
      const ang = -Math.PI * 0.92 + i * 0.32;
      const dist = r * (0.55 + 0.56 * p);
      ctx.save();
      ctx.translate(cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist + p * p * S * 0.09);
      ctx.rotate(p * 7 + i);
      ctx.globalAlpha = Math.sin(Math.PI * p);
      ctx.fillStyle = cols[i % cols.length];
      ctx.fillRect(-S * 0.026, -S * 0.012, S * 0.052, S * 0.024);
      ctx.restore();
    }}
  }} else if (cue === 'sparkle' || cue === 'starburst' || cue === 'spark') {{
    const n = cue === 'starburst' ? 6 : 4;
    for (let i = 0; i < n; i++) {{
      const p = (t * 0.95 + i / n) % 1;
      const ang = -Math.PI * 0.85 + i * (TAU / n);
      const dist = r * (0.72 + 0.24 * p);
      ctx.globalAlpha = Math.sin(Math.PI * p);
      drawStar4(ctx, cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist, S * (0.044 + 0.02 * Math.sin(Math.PI * p)), i % 2 ? '#FACC15' : g0);
    }}
  }} else if (cue === 'zzz') {{
    ctx.font = `800 ${{Math.round(S * 0.10)}}px system-ui`; ctx.fillStyle = '#94A3B8'; ctx.textAlign = 'center';
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.42 + i / 3) % 1;
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.92;
      ctx.fillText(i === 2 ? 'Z' : 'z', cx + r * (0.36 + 0.48 * p), cy - r * (0.30 + 0.58 * p));
    }}
  }} else if (cue === 'question' || cue === 'dizzy') {{
    const bob = Math.sin(t * 4.5) * S * 0.032;
    ctx.font = `800 ${{Math.round(S * 0.145)}}px system-ui`; ctx.fillStyle = '#F59E0B'; ctx.textAlign = 'center';
    ctx.fillText('?', cx + r * 0.68, cy - r * 0.54 + bob);
  }} else if (cue === 'alert' || cue === 'shock') {{
    const sc = 1 + 0.14 * Math.sin(t * 10);
    ctx.save(); ctx.translate(cx + r * 0.68, cy - r * 0.58); ctx.scale(sc, sc);
    ctx.fillStyle = cue === 'alert' ? '#EF4444' : '#F59E0B';
    ctx.beginPath(); ctx.arc(0, 0, S * 0.075, 0, TAU); ctx.fill();
    ctx.fillStyle = '#fff'; ctx.font = `900 ${{Math.round(S * 0.105)}}px system-ui`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText('!', 0, 1); ctx.restore();
  }} else if (cue === 'code' || cue === 'terminal') {{
    const p = 0.5 + 0.5 * Math.sin(t * 6);
    ctx.fillStyle = col; ctx.globalAlpha = 0.72 + 0.28 * p;
    ctx.font = `800 ${{Math.round(S * 0.105)}}px ui-monospace,Menlo,monospace`; ctx.textAlign = 'center';
    ctx.fillText(cue === 'code' ? '</>' : '>_', cx + r * 0.66, cy - r * 0.58 - p * S * 0.025);
  }} else if (cue === 'listen') {{
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.85 + i * 0.5) % 1;
      ctx.strokeStyle = col; ctx.lineWidth = S * 0.024; ctx.lineCap = 'round'; ctx.globalAlpha = (1 - p) * 0.82;
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.76 + 0.26 * p), -0.45, 0.45); ctx.stroke();
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.76 + 0.26 * p), Math.PI - 0.45, Math.PI + 0.45); ctx.stroke();
    }}
  }} else if (cue === 'steam') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 1.4 + i / 3) % 1;
      ctx.fillStyle = '#EF4444'; ctx.globalAlpha = (1 - p) * 0.68;
      ctx.beginPath(); ctx.arc(cx + (i - 1) * S * 0.16, cy - r * (0.50 + 0.46 * p), S * (0.026 + 0.024 * p), 0, TAU); ctx.fill();
    }}
  }} else if (cue === 'rain' || cue === 'sweat') {{
    ctx.fillStyle = '#38BDF8';
    const n = cue === 'rain' ? 3 : 1;
    for (let i = 0; i < n; i++) {{
      const p = (t * 1.15 + i / n) % 1;
      const dx = cue === 'sweat' ? cx + r * 0.58 : cx + (i - 1) * S * 0.18;
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.90;
      ctx.beginPath(); ctx.arc(dx, cy - r * 0.56 + p * S * 0.26, S * 0.027, 0, TAU); ctx.fill();
    }}
  }} else if (cue === 'music') {{
    ctx.font = `800 ${{Math.round(S * 0.115)}}px system-ui`; ctx.fillStyle = col;
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.62 + i * 0.5) % 1;
      ctx.globalAlpha = Math.sin(Math.PI * p);
      ctx.fillText(i ? '♫' : '♪', cx + r * (0.48 + 0.24 * Math.sin(p * 4)), cy - r * (0.30 + 0.58 * p));
    }}
  }} else if (cue === 'bell') {{
    for (let i = 0; i < 2; i++) {{
      const p = (t * 1.15 + i * 0.5) % 1;
      ctx.strokeStyle = '#22C55E'; ctx.lineWidth = S * 0.026; ctx.globalAlpha = (1 - p) * 0.85;
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.72 + 0.34 * p), 0, TAU); ctx.stroke();
    }}
  }} else if (cue === 'check') {{
    ctx.strokeStyle = '#22C55E'; ctx.lineWidth = S * 0.032; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    ctx.globalAlpha = 0.92;
    ctx.beginPath(); ctx.arc(cx + r * 0.66, cy - r * 0.58, S * 0.085, 0, TAU); ctx.fillStyle = '#22C55E'; ctx.fill();
    ctx.strokeStyle = '#fff'; ctx.lineWidth = S * 0.024;
    ctx.beginPath(); ctx.moveTo(cx + r * 0.66 - S * 0.036, cy - r * 0.58); ctx.lineTo(cx + r * 0.66 - S * 0.008, cy - r * 0.58 + S * 0.030); ctx.lineTo(cx + r * 0.66 + S * 0.040, cy - r * 0.58 - S * 0.028); ctx.stroke();
  }} else if (cue === 'work') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 2.1 + i / 3) % 1;
      const sx = cx - r * 0.86 + p * S * 0.14, sy = cy - S * 0.10 + i * S * 0.10;
      ctx.strokeStyle = col; ctx.lineWidth = S * 0.024; ctx.lineCap = 'round';
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.85;
      ctx.beginPath(); ctx.moveTo(sx, sy); ctx.lineTo(sx - S * 0.09, sy); ctx.stroke();
    }}
  }} else if (cue === 'stream') {{
    const by = cy + r * 0.86;
    for (let i = 0; i < 3; i++) {{
      const w = S * (0.14 + 0.11 * Math.abs(Math.sin(t * 5.5 + i * 1.2)));
      ctx.fillStyle = col; ctx.globalAlpha = 0.5 + 0.45 * (i === 1 ? 1 : 0.65);
      ctx.beginPath(); ctx.roundRect(cx - w / 2, by + (i - 1) * S * 0.034, w, S * 0.018, S * 0.009); ctx.fill();
    }}
  }} else if (cue === 'ring3d') {{
    ctx.strokeStyle = col; ctx.lineWidth = S * 0.022; ctx.globalAlpha = 0.42;
    ctx.beginPath(); ctx.ellipse(cx, cy + S * 0.34, S * 0.34, S * 0.08, 0, 0, TAU); ctx.stroke();
  }}
  ctx.restore();
}}

function renderLivingBot(cv, bot, setSlug, memberIdx, isHero = false) {{
  const r = cv.getBoundingClientRect();
  const S = r.width || cv.clientWidth || (isHero ? 340 : 116);
  const px = Math.max(1, Math.round(S * RS));
  if (cv.width !== px || cv.height !== px) {{ cv.width = px; cv.height = px; }}
  const ctx = cv.getContext('2d');
  const k = px / S;
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, S, S);

  const f = bot.frame(isHero && curDisabled);
  const {{ c0, c1 }} = resolveSetColors(setSlug, memberIdx, f.gray);
  const col = f.gray > 0.5 ? '#94A3B8' : solidOf();
  const [g0, g1] = f.gray > 0.5 ? ['#94A3B8', '#64748B'] : gradOf();
  const cx = S / 2, cy = S / 2;
  const unit = S / 512;

  // 1. Soft studio ambient contact shadow on floor (shrinks & softens on jump!)
  if (f.m < 0.85) {{
    ctx.save();
    const shR = S * 0.24 * f.shadow;
    const sg = ctx.createRadialGradient(cx + f.ox * unit * 0.5, S * 0.84, shR * 0.1, cx + f.ox * unit * 0.5, S * 0.84, shR);
    sg.addColorStop(0, DARK ? 'rgba(0,0,0,0.48)' : 'rgba(15,23,42,0.18)');
    sg.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.globalAlpha = f.alpha * (1 - f.m);
    ctx.fillStyle = sg;
    ctx.beginPath();
    ctx.ellipse(cx + f.ox * unit * 0.5, S * 0.84, shR, shR * 0.24, 0, 0, TAU);
    ctx.fill();
    ctx.restore();
  }}

  // 2. Hero Evolution Lv.4/Lv.5 Golden Aura Glow
  if (isHero && curEvo >= 4 && !curDisabled) {{
    ctx.save();
    const pulse = 0.72 + 0.28 * Math.sin(f.t * 2.8);
    const ag = ctx.createRadialGradient(cx, cy, S * 0.12, cx, cy, S * 0.45);
    ag.addColorStop(0, curEvo >= 5 ? 'rgba(250,204,21,0.34)' : 'rgba(250,204,21,0.18)');
    ag.addColorStop(1, 'rgba(250,204,21,0)');
    ctx.fillStyle = ag; ctx.globalAlpha = pulse * (1 - f.m * 0.6);
    ctx.beginPath(); ctx.arc(cx, cy, S * 0.45, 0, TAU); ctx.fill();
    ctx.restore();
  }}

  // 3. Living Articulated 3D Bot (smoothly scales & fades into Seamless Morph Core when f.m -> 1!)
  const bodyVis = clamp(1 - f.m * 1.15, 0, 1);
  if (bodyVis > 0.01) {{
    ctx.save();
    const bodyScale = (1 - 0.52 * f.m);
    const baseY = cy + S * 0.26;
    ctx.translate(cx + f.ox * unit, baseY + f.oy * unit);
    ctx.rotate(f.rot * Math.PI / 180);
    ctx.scale(f.sx * bodyScale, f.sy * bodyScale);
    ctx.translate(0, -S * 0.26);
    ctx.globalAlpha = f.alpha * bodyVis;
    drawLivingArchetype(ctx, S, f, setSlug, memberIdx, isHero);
    ctx.restore();
  }}

  // 4. Seamless 3D Morph Indicator Overlay!
  if (f.morph && f.m > 0.02) {{
    drawSeamlessMorph(ctx, f.morph, f.t, f.m, S, col, g0, g1, c0, c1);
  }}

  // 5. Expressive Reaction / Activity Cues (confetti, sparkles, code, Zzz, steam, music!)
  if (f.ex.cue && f.m < 0.3 && !(isHero && curDisabled) && !bot.holdEye) {{
    drawExpressiveCue(ctx, f.ex.cue, f.t, S, col, g0);
  }}

  // 6. Hero Evolution Lv.1–5 Shimmering Star Medals & Dust Motes
  if (isHero && !curDisabled && f.m < 0.3) {{
    if (curEvo >= 1 && curEvo <= 5) {{
      const nMed = curEvo >= 3 ? 3 : curEvo;
      for (let i = 0; i < nMed; i++) {{
        const ang = -0.78 + i * 0.34;
        const mx = cx + Math.cos(ang) * S * 0.39;
        const my = cy + Math.sin(ang) * S * 0.39;
        const tw = 0.82 + 0.18 * Math.sin(f.t * 3.5 + i * 1.4);
        ctx.save();
        ctx.globalAlpha = tw;
        drawStar4(ctx, mx, my, S * 0.036, curEvo >= 4 ? '#FACC15' : '#F59E0B');
        ctx.restore();
      }}
    }}
    if (curDust >= 1) {{
      ctx.save();
      ctx.fillStyle = '#A8A29E'; ctx.globalAlpha = curDust === 2 ? 0.65 : 0.4;
      for (let i = 0; i < (curDust === 2 ? 7 : 4); i++) {{
        const dx = S * (0.22 + (i * 0.11) % 0.56), dy = S * 0.80 + Math.sin(f.t + i * 2) * S * 0.02;
        ctx.beginPath(); ctx.arc(dx, dy, S * 0.012, 0, TAU); ctx.fill();
      }}
      ctx.restore();
    }}
  }}

  // 7. Spark Poke Ring
  if (f.spark > 0.02) {{
    ctx.save();
    ctx.strokeStyle = g0; ctx.lineWidth = S * 0.028; ctx.globalAlpha = f.spark * 0.7;
    ctx.beginPath(); ctx.arc(cx, cy, S * (0.30 + 0.15 * f.spark), 0, TAU); ctx.stroke();
    ctx.restore();
  }}
}}
"""
