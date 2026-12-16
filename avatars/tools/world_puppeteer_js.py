#!/usr/bin/env python3
"""
100% Original AndroidCode Multi-Layer SVG Puppeteer & World-Native Physics Engine.

Preserves 100% of every set's authentic original vector artwork across ALL 56 worlds
(560 unique characters/objects) while bringing them vividly to life at 60fps by:
1. Rigging each SVG's real semantic layers independently:
   - `rig-base`   (#base): firmly grounded on plinth with subtle 0.25x depth parallax
   - `rig-torso`  (#body, #jersey, #pattern, #number): animates from each world's
     authentic physical pivot (top-hook pendulum for Lanterns/Dogtags, Z-axis tactile
     key press for Keycaps, buoyant pond bob for Water Puppets, weightless hover for
     Space/Mecha/Neon/Clouds, grounded elastic squash-stretch for Đội Hình & Porcelain!)
   - `rig-acc`    (#accessory): secondary spring follow-through lag + 1.65x 3D parallax
   - `rig-detail` (#detail): foreground motion accents + 2.1x 3D parallax
2. NEVER squashing or flipping 2D vector art into flat cardboard (zero scaleX collapse!).
3. Running bespoke World-Native Ambient Particle & Studio-Lighting simulations behind
   and around each bot (tea/food steam, lantern embers, neon circuit sparks, pond ripples,
   tactile RGB waves, plasma thrusters, rising bubbles, sumi-e ink, gold leaf, confetti).
4. Rendering 14 AndroidCode Compact Status HUD Badges that KEEP the real bot visible
   and unmistakable instead of replacing it with a generic ball.
"""

from __future__ import annotations
import json
from typing import Any, Dict

# Authentic physical motion & ambient world atmosphere for EVERY ONE of the 56 sets!
WORLD_PROFILES: Dict[str, Dict[str, Any]] = {
    # CORE
    "doi-hinh":      {"phys": "tabletop", "pivotY": 418, "fx": "stadium",  "fxColor": "#22C55E", "worldVi": "Sân Bàn Bi-Lắc"},
    # 9 FREE
    "gom-lam":       {"phys": "tabletop", "pivotY": 396, "fx": "steam",    "fxColor": "#3B82F6", "worldVi": "Gốm Men Lam Bát Tràng"},
    "giay-xep":      {"phys": "hover",    "pivotY": 270, "fx": "origami",  "fxColor": "#FB923C", "worldVi": "Nghệ Thuật Gấp Giấy"},
    "den-long":      {"phys": "pendulum", "pivotY": 74,  "fx": "lantern",  "fxColor": "#F59E0B", "worldVi": "Đêm Đèn Lồng Hội An"},
    "mach-sang":     {"phys": "hover",    "pivotY": 260, "fx": "neon",     "fxColor": "#22D3EE", "worldVi": "Mạch Phát Quang"},
    "the-thao":      {"phys": "tabletop", "pivotY": 388, "fx": "stadium",  "fxColor": "#0EA5E9", "worldVi": "Sân Vận Động"},
    "thoi-tiet":     {"phys": "hover",    "pivotY": 260, "fx": "nature",   "fxColor": "#38BDF8", "worldVi": "Khí Tượng Trực Quan"},
    "thi-nghiem":    {"phys": "tabletop", "pivotY": 390, "fx": "bubbles",  "fxColor": "#A855F7", "worldVi": "Phòng Giả Kim"},
    "ban-ve":        {"phys": "hover",    "pivotY": 260, "fx": "tactical", "fxColor": "#60A5FA", "worldVi": "Bản Vẽ Blueprint"},
    "h-ascii":       {"phys": "hover",    "pivotY": 260, "fx": "neon",     "fxColor": "#4ADE80", "worldVi": "Terminal Phốt Pho CRT"},
    # 14 PREMIUM
    "son-mai":       {"phys": "tabletop", "pivotY": 380, "fx": "gold",     "fxColor": "#FACC15", "worldVi": "Sơn Mài Khảm Vàng"},
    "khoi-voxel":    {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#4ADE80", "worldVi": "Thế Giới Khối Voxel"},
    "tem-thu":       {"phys": "hover",    "pivotY": 260, "fx": "origami",  "fxColor": "#F59E0B", "worldVi": "Bộ Sưu Tập Tem Thư"},
    "vu-tru":        {"phys": "hover",    "pivotY": 264, "fx": "space",    "fxColor": "#38BDF8", "worldVi": "Quỹ Đạo Sứ Mệnh"},
    "vo-thuat":      {"phys": "tabletop", "pivotY": 396, "fx": "ink",      "fxColor": "#1E293B", "worldVi": "Võ Đường Thủy Mặc"},
    "co":            {"phys": "tabletop", "pivotY": 404, "fx": "gold",     "fxColor": "#C084FC", "worldVi": "Bàn Cờ Tinh Thể"},
    "tham-tu":       {"phys": "tabletop", "pivotY": 390, "fx": "tactical", "fxColor": "#F59E0B", "worldVi": "Văn Phòng Noir"},
    "roi-nuoc":      {"phys": "water",    "pivotY": 368, "fx": "water",    "fxColor": "#14B8A6", "worldVi": "Thủy Đình Ao Sen"},
    "xuc-xac":       {"phys": "hover",    "pivotY": 260, "fx": "gold",     "fxColor": "#A855F7", "worldVi": "Hội Phiêu Lưu D20"},
    "via-he":        {"phys": "tabletop", "pivotY": 400, "fx": "steam",    "fxColor": "#FB923C", "worldVi": "Phố Ẩm Thực Đêm"},
    "h-mask":        {"phys": "hover",    "pivotY": 256, "fx": "neon",     "fxColor": "#F43F5E", "worldVi": "Mặt Nạ Cyber Neon"},
    "h-keycap":      {"phys": "keycap",   "pivotY": 288, "fx": "rgb",      "fxColor": "#38BDF8", "worldVi": "Bàn Phím Cơ Custom"},
    "a-patch":       {"phys": "tabletop", "pivotY": 380, "fx": "tactical", "fxColor": "#84CC16", "worldVi": "Phù Hiệu Thêu Dã Chiến"},
    "a-nvg":         {"phys": "tabletop", "pivotY": 396, "fx": "neon",     "fxColor": "#4ADE80", "worldVi": "Tác Chiến Mắt Đêm"},
    # 23 SEASONAL
    "len-soi":       {"phys": "tabletop", "pivotY": 390, "fx": "nature",   "fxColor": "#FDA4AF", "worldVi": "Đan Len Thủ Công"},
    "quan-su":       {"phys": "tabletop", "pivotY": 398, "fx": "tactical", "fxColor": "#84CC16", "worldVi": "Biệt Đội Chiến Thuật"},
    "dua-xe":        {"phys": "tabletop", "pivotY": 380, "fx": "stadium",  "fxColor": "#EF4444", "worldVi": "Đường Đua Tốc Độ"},
    "cuu-ho":        {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#F97316", "worldVi": "Đội Cứu Hộ Khẩn Cấp"},
    "bep":           {"phys": "tabletop", "pivotY": 396, "fx": "steam",    "fxColor": "#F97316", "worldVi": "Lữ Đoàn Bếp Trưởng"},
    "dan-nhac":      {"phys": "hover",    "pivotY": 265, "fx": "music",    "fxColor": "#FACC15", "worldVi": "Khán Phòng Giao Hưởng"},
    "phim":          {"phys": "tabletop", "pivotY": 392, "fx": "music",    "fxColor": "#D97706", "worldVi": "Phim Trường Cổ Điển"},
    "cong-truong":   {"phys": "tabletop", "pivotY": 400, "fx": "tactical", "fxColor": "#FACC15", "worldVi": "Công Trường Thi Công"},
    "tau-ngam":      {"phys": "hover",    "pivotY": 265, "fx": "bubbles",  "fxColor": "#38BDF8", "worldVi": "Thám Hiểm Biển Sâu"},
    "hang-khong":    {"phys": "hover",    "pivotY": 260, "fx": "space",    "fxColor": "#60A5FA", "worldVi": "Phi Đội Bầu Trời"},
    "tarot":         {"phys": "hover",    "pivotY": 260, "fx": "gold",     "fxColor": "#FDE047", "worldVi": "Arcana Huyền Bí"},
    "than-thoai":    {"phys": "tabletop", "pivotY": 392, "fx": "gold",     "fxColor": "#22C55E", "worldVi": "Truyền Thuyết Việt"},
    "rap-xiec":      {"phys": "tabletop", "pivotY": 392, "fx": "origami",  "fxColor": "#F43F5E", "worldVi": "Rạp Xiếc Giấy"},
    "vuon":          {"phys": "tabletop", "pivotY": 398, "fx": "nature",   "fxColor": "#22C55E", "worldVi": "Vườn Kính Terrarium"},
    "kien-truc":     {"phys": "tabletop", "pivotY": 406, "fx": "tactical", "fxColor": "#F59E0B", "worldVi": "Phố Mô Hình Kiến Trúc"},
    "mecha":         {"phys": "hover",    "pivotY": 280, "fx": "space",    "fxColor": "#3B82F6", "worldVi": "Hangar Phi Công Mecha"},
    "h-glitch":      {"phys": "hover",    "pivotY": 256, "fx": "neon",     "fxColor": "#C084FC", "worldVi": "Hồ Ma Glitch RGB"},
    "h-heist":       {"phys": "tabletop", "pivotY": 388, "fx": "neon",     "fxColor": "#F59E0B", "worldVi": "Băng Phá Két Đêm"},
    "h-bbs":         {"phys": "keycap",   "pivotY": 300, "fx": "neon",     "fxColor": "#EC4899", "worldVi": "Phreaker Retro 1985"},
    "a-poster":      {"phys": "tabletop", "pivotY": 396, "fx": "tactical", "fxColor": "#D97706", "worldVi": "Áp Phích 1943"},
    "a-dogtag":      {"phys": "pendulum", "pivotY": 84,  "fx": "tactical", "fxColor": "#94A3B8", "worldVi": "Thẻ Bài Kim Loại"},
    "a-convoy":      {"phys": "tabletop", "pivotY": 400, "fx": "tactical", "fxColor": "#84CC16", "worldVi": "Đoàn Xe Đúc"},
    "a-kit":         {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#CA8A04", "worldVi": "Ba Lô Dã Chiến"},
    # 9 INTERNAL-ONLY
    "mu-quy-do":     {"phys": "tabletop", "pivotY": 414, "fx": "stadium",  "fxColor": "#EF4444", "worldVi": "Nội Bộ · Khán Đài Đỏ"},
    "mu-tinh-cau":   {"phys": "hover",    "pivotY": 260, "fx": "space",    "fxColor": "#EF4444", "worldVi": "Nội Bộ · Tinh Cầu"},
    "mu-tuong-chibi":{"phys": "tabletop", "pivotY": 414, "fx": "stadium",  "fxColor": "#DC2626", "worldVi": "Nội Bộ · Tượng Chibi"},
    "s-vinyl":       {"phys": "tabletop", "pivotY": 408, "fx": "space",    "fxColor": "#3B82F6", "worldVi": "Nội Bộ · Liên Minh Vinyl"},
    "s-emblem":      {"phys": "hover",    "pivotY": 256, "fx": "gold",     "fxColor": "#FACC15", "worldVi": "Nội Bộ · Huy Hiệu"},
    "s-helmet":      {"phys": "hover",    "pivotY": 265, "fx": "neon",     "fxColor": "#EF4444", "worldVi": "Nội Bộ · Mũ Giáp"},
    "w-chibi":       {"phys": "tabletop", "pivotY": 406, "fx": "gold",     "fxColor": "#A855F7", "worldVi": "Nội Bộ · Học Viện"},
    "w-objects":     {"phys": "hover",    "pivotY": 264, "fx": "bubbles",  "fxColor": "#F59E0B", "worldVi": "Nội Bộ · Cổ Vật"},
    "w-creatures":   {"phys": "hover",    "pivotY": 270, "fx": "gold",     "fxColor": "#F59E0B", "worldVi": "Nội Bộ · Linh Thú"},
}

# Authentic AndroidCode mobile coding log lines synced to the 20-step Workday Simulator!
AGENT_LOG_LINES: Dict[str, str] = {
    "idle":        "androidcode> sẵn sàng chờ lệnh trong workspace",
    "listening":   "mic> nhận prompt: 'Tối ưu render avatar 60fps trên Compose'",
    "thinking":    "planner> phân tích 3 module: core-rust · compose-ui · assets",
    "searching":   "ripgrep> quét 142 tệp tìm AvatarRenderer & EvolutionEngine",
    "reading":     "read> mở AvatarAnimations.kt (dòng 1–180) & tokens.json",
    "coding":      "edit> viết SpringRig.kt (+114 dòng, 0 cảnh báo lint)",
    "running":     "gradle> :avatars:testDebugUnitTest --console=plain",
    "computing":   "sandbox> chạy benchmark 10.000 seed tất định (23.9ms)",
    "controlling": "adb> cài bản preview lên Pixel Android 15 · kiểm 60fps",
    "waiting":     "ci> chờ phản hồi kiểm định tương phản Light/Dark",
    "writing":     "doc> cập nhật qa/report-GD4.md và ghi chú phát hành",
    "streaming":   "chat> gửi tóm tắt chi tiết thay đổi kèm đường dẫn file…",
    "sending":     "git> đẩy commit avatars: multi-layer-world-puppeteer",
    "blocked":     "gate> cần bạn duyệt hợp nhất nhánh sang main",
    "failed":      "error> AssertionError tại AvatarTest.kt:106 — đang phân tích",
    "working":     "fix> chỉnh bước thời gian 60fps và chạy lại kiểm thử…",
    "finished":    "pass> 17/17 unit test xanh · 0 lỗi · tổng gói < 3 MB!",
    "celebrate":   "level-up> đạt cấp Lv.4 Huyền Thoại · mở khóa hào quang vàng!",
    "sleeping":    "power> workspace nghỉ >15p — chuyển chế độ tiết kiệm pin",
    "waking":      "wake> khôi phục ngữ cảnh workspace trong 120ms…",
}


def get_puppeteer_engine_js() -> str:
    return f"""
/* ============================================================================
 * AndroidCode Multi-Layer Vector SVG Puppeteer & World-Native Physics Engine
 * Animates the REAL original SVG layers (#base, #body/#jersey/#pattern/#number,
 * #accessory, #detail) independently with zero cardboard deformation!
 * ============================================================================ */
const WORLD_PROFILES = {json.dumps(WORLD_PROFILES, ensure_ascii=False)};
const AGENT_LOGS = {json.dumps(AGENT_LOG_LINES, ensure_ascii=False)};

const TAU = Math.PI * 2;
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const smooth01 = x => {{ x = clamp(x, 0, 1); return x * x * (3 - 2 * x); }};
const smoothBump = (u, a, b) => (u <= a || u >= b) ? 0 : Math.sin(Math.PI * (u - a) / (b - a)) ** 2;

class Spring {{
  constructor(v = 0, omega = 14) {{ this.v = v; this.vel = 0; this.t = v; this.omega = omega; }}
  snap(v) {{ this.v = v; this.t = v; this.vel = 0; }}
  step(dt) {{
    const n = Math.max(1, Math.ceil(dt * 120));
    const h = dt / n, w2 = this.omega * this.omega;
    for (let i = 0; i < n; i++) {{
      const a = -2 * this.omega * this.vel - w2 * (this.v - this.t);
      this.vel += a * h;
      this.v += this.vel * h;
    }}
    if (!Number.isFinite(this.v) || !Number.isFinite(this.vel)) this.snap(this.t);
  }}
}}

/* Mount a clean multi-layer original SVG into a container with unique IDs & semantic rig wrappers! */
let SVG_UID = 0;
function mountRiggedSvg(hostEl, rawSvg) {{
  const uid = 'r' + (++SVG_UID) + '_';
  // Namespace internal clipPath/gradient IDs cleanly so 54+ inline SVGs never collide!
  let nsSvg = rawSvg
    .replace(/id="(jclip|hg|glz|g|grad|clip|pat|lg|rg)_([^"]+)"/g, (_, p, rest) => `id="${{uid}}${{p}}_${{rest}}"`)
    .replace(/url\\(#(jclip|hg|glz|g|grad|clip|pat|lg|rg)_([^)]+)\\)/g, (_, p, rest) => `url(#${{uid}}${{p}}_${{rest}})`);

  hostEl.innerHTML = nsSvg;
  const svg = hostEl.querySelector('svg');
  if (!svg) return null;
  svg.setAttribute('width', '100%');
  svg.setAttribute('height', '100%');
  svg.style.display = 'block';
  svg.style.overflow = 'visible';

  const ns = 'http://www.w3.org/2000/svg';
  const mkG = cls => {{ const g = document.createElementNS(ns, 'g'); g.setAttribute('class', cls); return g; }};

  const gBase = mkG('rig-base');
  const gTorso = mkG('rig-torso');
  const gAcc = mkG('rig-acc');
  const gDet = mkG('rig-detail');

  const kids = [...svg.children];
  let defsEnd = null;
  for (const ch of kids) {{
    const tag = ch.tagName.toLowerCase();
    if (tag === 'defs') {{ defsEnd = ch; continue; }}
    if (tag === 'style') {{ ch.remove(); continue; }}
    const lid = ch.getAttribute('id') || '';
    if (lid === 'state-bg' || lid === 'evo-placeholder') {{ ch.remove(); continue; }}
    if (lid === 'base') gBase.appendChild(ch);
    else if (lid === 'accessory') gAcc.appendChild(ch);
    else if (lid === 'detail') gDet.appendChild(ch);
    else gTorso.appendChild(ch); // body, jersey, pattern, number
  }}

  // Assemble clean layered rig: base (grounded) -> torso -> accessory (secondary lag) -> detail
  const frag = document.createDocumentFragment();
  frag.appendChild(gBase);
  frag.appendChild(gTorso);
  frag.appendChild(gAcc);
  frag.appendChild(gDet);
  if (defsEnd && defsEnd.nextSibling) svg.insertBefore(frag, defsEnd.nextSibling);
  else svg.appendChild(frag);

  return {{ svg, gBase, gTorso, gAcc, gDet }};
}}

/* Evaluate world-aware expression pose (ZERO scaleX flattening — pure authentic body language!) */
function evaluateWorldPose(slug, t, phys) {{
  let ox = 0, oy = 0, sx = 1, sy = 1, rot = 0, accDy = 0, accRot = 0;

  // Base world idle motion
  if (phys === 'pendulum') {{
    rot = Math.sin(TAU * t / 3.4) * 6.5;
    oy = Math.sin(TAU * t / 1.7) * 2.5;
  }} else if (phys === 'hover') {{
    oy = -9 * (0.5 - 0.5 * Math.cos(TAU * t / 2.8));
    rot = Math.sin(TAU * t / 4.2) * 3.8;
  }} else if (phys === 'water') {{
    oy = Math.sin(TAU * t / 2.2) * 6.5;
    rot = Math.sin(TAU * t / 3.3) * 4.2;
  }} else if (phys === 'keycap') {{
    const b = 0.5 - 0.5 * Math.cos(TAU * t / 3.0);
    oy = b * 4;
  }} else {{
    const b = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
    oy = -5 * b; sx = 1 - 0.015 * b; sy = 1 + 0.030 * b;
    rot = Math.sin(TAU * t / 5.4) * 2.2;
  }}

  switch (slug) {{
    case 'idle': break;
    case 'listening': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 2.1);
      oy -= 5 * p; sx = 1.02 + 0.018 * p; sy = 1.02 + 0.018 * p; rot += 3.5; accDy = -4 * p;
      break;
    }}
    case 'thinking':
    case 'dots': {{
      const s = Math.sin(TAU * t / 2.0);
      rot = s * 7.5; oy -= 5 * Math.abs(s); accRot = s * 5; accDy = -3 * Math.abs(s);
      break;
    }}
    case 'streaming': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.72);
      const w = Math.sin(TAU * t / 1.6);
      oy -= 9 * p; sx = 1 - 0.03 * p; sy = 1 + 0.048 * p; rot = w * 4.5; accDy = -5 * p;
      break;
    }}
    case 'searching':
    case 'radar': {{
      const s = Math.sin(TAU * t / 2.2);
      ox = s * 10; rot = s * 6.5; accRot = s * 6;
      break;
    }}
    case 'reading': {{
      const u = (t % 2.1) / 2.1;
      const sc = u < 0.78 ? -1 + 2 * smooth01(u / 0.78) : 1 - 2 * smooth01((u - 0.78) / 0.22);
      ox = sc * 9; rot = sc * 5.0; oy += 3 * Math.sin(t * 9); accRot = sc * 3.5;
      break;
    }}
    case 'working': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.70);
      if (phys === 'keycap') {{
        const hit = smoothBump((t % 0.55) / 0.55, 0, 0.45);
        oy = 16 * hit; sx = 1 + 0.04 * hit; sy = 1 - 0.05 * hit;
      }} else {{
        ox = 7 * p; oy -= 13 * p; sx = 1.04 - 0.07 * p; sy = 0.96 + 0.08 * p; rot = 6 * p; accDy = -7 * p;
      }}
      break;
    }}
    case 'coding': {{
      const tap = Math.abs(Math.sin(TAU * t / 0.44));
      const sw = Math.sin(TAU * t / 1.5);
      if (phys === 'keycap') {{
        oy = 15 * tap; sx = 1 + 0.03 * tap; sy = 1 - 0.04 * tap; rot = sw * 2.5;
      }} else {{
        ox = sw * 6; oy -= 9 * tap; sx = 1.04 - 0.05 * tap; sy = 0.96 + 0.06 * tap; rot = sw * 4.5; accDy = -5 * tap;
      }}
      break;
    }}
    case 'running': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.78);
      oy -= 11 * p; sx = 1 - 0.03 * p; sy = 1 + 0.05 * p; rot = Math.sin(TAU * t / 0.78) * 5; accDy = -6 * p;
      break;
    }}
    case 'computing': {{
      const s = Math.sin(TAU * t / 1.9);
      ox = s * 6; oy -= 5 * Math.abs(s); rot = s * 4.5; accRot = -s * 4;
      break;
    }}
    case 'controlling': {{
      const gx = Math.sin(TAU * t / 1.8), gy = Math.cos(TAU * t / 1.3);
      ox = gx * 12; oy = gy * 8 - 5; rot = gx * 6.5; accDy = gy * 4;
      break;
    }}
    case 'waiting':
    case 'orbit': {{
      const f = Math.sin(TAU * t / 2.4);
      oy -= 7 * f; rot = 3.5 * Math.cos(TAU * t / 2.4);
      break;
    }}
    case 'blocked':
    case 'confused': {{
      const u = (t % 2.0) / 2.0;
      const sh = u < 0.60 ? Math.sin(u / 0.60 * TAU * 2) * (1 - u / 0.60 * 0.55) : 0;
      ox = sh * 14; rot = sh * 9.5; accRot = sh * 10;
      break;
    }}
    case 'finished':
    case 'happy':
    case 'excited': {{
      const cyc = slug === 'excited' ? 1.15 : 1.75;
      const u = (t % cyc) / cyc;
      const hop = u < 0.36 ? Math.sin(Math.PI * u / 0.36) : (u < 0.66 ? 0.55 * Math.sin(Math.PI * (u - 0.36) / 0.30) : 0);
      const sq = smoothBump(u, 0, 0.12) + smoothBump(u, 0.32, 0.42);
      const amp = slug === 'excited' ? 32 : 24;
      oy = -amp * hop; sx = 1 + 0.09 * sq - 0.07 * hop; sy = 1 - 0.10 * sq + 0.09 * hop;
      rot = Math.sin(TAU * u) * (slug === 'excited' ? 9.5 : 5.5);
      accDy = -12 * hop; accRot = Math.sin(TAU * u) * 7;
      break;
    }}
    case 'laughing': {{
      const g = Math.abs(Math.sin(TAU * t / 0.34));
      oy = -11 * g; sx = 1.08 - 0.10 * g; sy = 0.92 + 0.12 * g; rot = 5.5 * Math.sin(TAU * t / 0.68);
      accDy = -10 * g; accRot = -6 * Math.sin(TAU * t / 0.68);
      break;
    }}
    case 'proud':
    case 'logo': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.3);
      oy = -10 - 5 * s; sx = 1.04 + 0.02 * s; sy = 1.06 + 0.025 * s; rot = Math.sin(TAU * t / 4.6) * 3; accDy = -6 * s;
      break;
    }}
    case 'curious': {{
      const side = Math.sin(TAU * t / 3.4);
      ox = side * 11; rot = side * 12; sx = 1.04; sy = 1.04; accRot = side * 6;
      break;
    }}
    case 'playful':
    case 'showcase': {{
      const u = (t % 3.2) / 3.2;
      if (u < 0.25) {{ const a = Math.sin(Math.PI * u / 0.25); ox = -16 * a; oy = -8 * a; rot = -11 * a; accRot = -8 * a; }}
      else if (u < 0.50) {{ const a = Math.sin(Math.PI * (u - 0.25) / 0.25); ox = 16 * a; oy = -8 * a; rot = 11 * a; accRot = 8 * a; }}
      else {{ const a = Math.sin(Math.PI * (u - 0.50) / 0.50); oy = -28 * a; sx = 1 - 0.06 * a; sy = 1 + 0.09 * a; rot = 8 * Math.sin(TAU * (u - 0.5) * 2); accDy = -12 * a; }}
      break;
    }}
    case 'shy': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.8);
      ox = -9 * s; oy = 5 * s; sx = 0.95; sy = 0.95; rot = -8 * s; accRot = -5 * s;
      break;
    }}
    case 'surprised': {{
      const u = (t % 1.7) / 1.7;
      const pop = u < 0.34 ? Math.sin(Math.PI * u / 0.34) : 0.12 * Math.sin(TAU * u);
      oy = -28 * pop; sx = 1 - 0.08 * pop; sy = 1 + 0.13 * pop; accDy = -14 * pop;
      break;
    }}
    case 'suspicious': {{
      const s = Math.sin(TAU * t / 2.8);
      ox = s * 8; oy = 6; sx = 1.06; sy = 0.93; rot = -4 * s;
      break;
    }}
    case 'angry':
    case 'alerting': {{
      const v = Math.sin(TAU * t * 11.5);
      ox = v * 6.5; oy = 4; sx = 1.06; sy = 0.94; rot = v * 4.5; accRot = -v * 6;
      break;
    }}
    case 'failed': {{
      const u = (t % 2.2) / 2.2;
      if (u < 0.34) {{
        const sh = Math.sin(u / 0.34 * TAU * 2.5) * (1 - u / 0.34);
        ox = sh * 16; rot = sh * 8.5; accRot = sh * 9;
      }} else {{
        oy = 13; sx = 1.04; sy = 0.93; rot = -6.5; accDy = 5;
      }}
      break;
    }}
    case 'sad': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
      oy = 14 + 4 * s; sx = 1.02; sy = 0.93; rot = -6.5; accDy = 6;
      break;
    }}
    case 'sleeping':
    case 'powering-down': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 4.6);
      oy = 10 + 3 * b; sx = 1.025 + 0.015 * b; sy = 0.95 - 0.02 * b; rot = 5;
      break;
    }}
    case 'drowsy': {{
      const n = 0.5 - 0.5 * Math.cos(TAU * t / 2.5);
      oy = 7 + 10 * n; rot = 8 * Math.sin(TAU * t / 3.2); accDy = 6 * n;
      break;
    }}
    case 'bored': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 4.0);
      ox = -7; oy = 8 + 3 * s; sx = 1.03; sy = 0.95; rot = -8;
      break;
    }}
    case 'scared': {{
      const sh = Math.sin(TAU * t * 13);
      ox = -9 + sh * 4; oy = 8; sx = 0.90; sy = 0.90; rot = -5 + sh * 2.5; accDy = -4;
      break;
    }}
    case 'celebrate': {{
      const u = (t % 2.2) / 2.2;
      const hop = Math.abs(Math.sin(TAU * u));
      oy = -28 * hop; sx = 0.94 + 0.09 * (1 - hop); sy = 1.09 * hop + 0.94 * (1 - hop);
      rot = 11 * Math.sin(TAU * u); accDy = -14 * hop; accRot = 12 * Math.cos(TAU * u);
      break;
    }}
    case 'approving': {{
      const u = (t % 1.35) / 1.35;
      const nod = u < 0.72 ? Math.sin(u / 0.72 * TAU * 2) : 0;
      oy = 10 * nod; sx = 1 + 0.035 * Math.abs(nod); sy = 1 - 0.035 * Math.abs(nod);
      accDy = 7 * nod;
      break;
    }}
    case 'waking': {{
      const u = (t % 1.6) / 1.6;
      const st = Math.sin(Math.PI * Math.min(1, u / 0.65));
      oy = -22 * st; sx = 1 - 0.08 * st; sy = 1 + 0.14 * st; accDy = -11 * st;
      break;
    }}
    case 'humming': {{
      const s = Math.sin(TAU * t / 1.7);
      ox = s * 10; oy = -7 * Math.abs(s); rot = s * 8; accRot = s * 6;
      break;
    }}
    case 'notifying': {{
      const u = (t % 1.5) / 1.5;
      const pop = u < 0.45 ? Math.sin(Math.PI * u / 0.45) : 0;
      const ring = u < 0.45 ? Math.sin(u * 38) * 9 * pop : 0;
      oy = -22 * pop; rot = ring; sx = 1 - 0.05 * pop; sy = 1 + 0.09 * pop; accDy = -9 * pop;
      break;
    }}
    case 'dragging': {{
      const s = Math.sin(TAU * t / 1.8);
      ox = s * 14; oy = -24 + Math.cos(TAU * t / 1.8) * 6; rot = -s * 12; accRot = -s * 8;
      break;
    }}
    case 'turntable': {{
      // Smooth orbital 3D parallax showcase (NEVER flat cardboard squishing!)
      const a = TAU * ((t % 4.2) / 4.2);
      ox = Math.sin(a) * 14; oy = Math.cos(a) * 6 - 6; rot = Math.sin(a) * 6;
      accRot = Math.cos(a) * 5; accDy = Math.sin(a) * 4;
      break;
    }}
  }}
  return {{ ox, oy, sx, sy, rot, accDy, accRot }};
}}

/* Multi-Layer Rigged Puppet Instance */
class PuppetBot {{
  constructor(slug, phase = 0) {{
    this.slug = slug;
    this.t = phase;
    this.stT = phase;
    this.vis = true;
    this.acc = 0;
    this.pokes = [];
    this.gx = 0; this.gy = 0; this.gHeld = false;
    this.bursts = [];

    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    this.spX = new Spring(0, 15);
    this.spY = new Spring(0, 15);
    this.spSx = new Spring(1, 16);
    this.spSy = new Spring(1, 16);
    this.spRot = new Spring(0, 14);
    this.spAccY = new Spring(0, 9.5);
    this.spAccR = new Spring(0, 9.0);
    this.spMorph = new Spring(ex.morph ? 1 : 0, 13);
    this.spGray = new Spring(ex.gray ? 1 : 0, 9);
    this.spGx = new Spring(0, 11);
    this.spGy = new Spring(0, 11);
    this.activeMorph = ex.morph || null;
  }}

  setExpression(slug) {{
    if (this.slug === slug) return;
    this.slug = slug;
    this.stT = 0;
    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    if (ex.morph) this.activeMorph = ex.morph;
    if (curReduceMotion) {{
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      if (!ex.morph) this.activeMorph = null;
    }}
  }}

  poke(kind) {{
    if (curReduceMotion) return;
    const dur = kind === 'sprint' ? 0.85 : kind === 'celebrate' ? 0.95 : kind === 'nod' ? 0.55 : 0.65;
    this.pokes.push({{ kind, t: 0, dur }});
    // Trigger world-native particle burst right at the bot!
    this.bursts.push({{ t: 0, dur: 0.95, kind }});
  }}

  setGaze(x, y) {{
    if (x == null) {{ this.gHeld = false; this.gx = 0; this.gy = 0; return; }}
    this.gHeld = true; this.gx = clamp(x, -1, 1); this.gy = clamp(y, -1, 1);
  }}

  step(dt, phys) {{
    dt = Math.min(dt, 0.05);
    this.t += dt; this.stT += dt;
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    if (curReduceMotion) {{
      this.pokes.length = 0; this.bursts.length = 0;
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      this.activeMorph = ex.morph || null;
      return;
    }}
    for (let i = this.pokes.length - 1; i >= 0; i--) {{
      this.pokes[i].t += dt;
      if (this.pokes[i].t >= this.pokes[i].dur) this.pokes.splice(i, 1);
    }}
    for (let i = this.bursts.length - 1; i >= 0; i--) {{
      this.bursts[i].t += dt;
      if (this.bursts[i].t >= this.bursts[i].dur) this.bursts.splice(i, 1);
    }}

    const p = evaluateWorldPose(this.slug, this.stT, phys);
    this.spX.t = p.ox; this.spY.t = p.oy; this.spSx.t = p.sx; this.spSy.t = p.sy;
    this.spRot.t = p.rot;
    this.spAccY.t = p.accDy - this.spY.vel * 0.045;
    this.spAccR.t = p.accRot - this.spX.vel * 0.055;
    this.spMorph.t = ex.morph ? 1 : 0;
    this.spGray.t = ex.gray ? 1 : 0;
    this.spGx.t = this.gHeld ? this.gx : 0;
    this.spGy.t = this.gHeld ? this.gy : 0;

    this.spX.step(dt); this.spY.step(dt); this.spSx.step(dt); this.spSy.step(dt);
    this.spRot.step(dt); this.spAccY.step(dt); this.spAccR.step(dt);
    this.spMorph.step(dt); this.spGray.step(dt); this.spGx.step(dt); this.spGy.step(dt);

    if (!ex.morph && this.spMorph.v < 0.01) this.activeMorph = null;
    else if (ex.morph) this.activeMorph = ex.morph;
  }}

  frame(phys, disabled = false) {{
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    if (curReduceMotion) {{
      return {{ ex, t: this.t, ox: 0, oy: 0, sx: 1, sy: 1, rot: 0, accDy: 0, accRot: 0, m: ex.morph ? 1 : 0, morph: ex.morph, alpha: disabled ? 0.40 : (ex.gray ? 0.72 : 1), gray: ex.gray ? 1 : 0, gx: 0, gy: 0, bursts: [] }};
    }}
    let pox = 0, poy = 0, psx = 1, psy = 1, prot = 0, paccY = 0;
    for (const pk of this.pokes) {{
      const u = clamp(pk.t / pk.dur, 0, 1);
      if (pk.kind === 'bounce') {{
        if (phys === 'keycap') {{
          // Real tactile MX keycap press down & crisp snap up!
          const press = smoothBump(u, 0, 0.35);
          const reb = smoothBump(u, 0.35, 0.78);
          poy += 26 * press - 10 * reb; psx *= 1 + 0.05 * press; psy *= 1 - 0.07 * press + 0.04 * reb;
        }} else if (phys === 'pendulum') {{
          prot += Math.sin(u * TAU * 1.5) * 20 * (1 - u * 0.5);
          paccY -= 12 * Math.sin(Math.PI * u);
        }} else {{
          const sq = smoothBump(u, 0, 0.18) + smoothBump(u, 0.80, 1);
          const st = smoothBump(u, 0.18, 0.80);
          poy -= 44 * Math.sin(Math.PI * clamp((u - 0.12) / 0.74, 0, 1));
          psx *= 1 + 0.11 * sq - 0.06 * st;
          psy *= 1 - 0.12 * sq + 0.09 * st;
          paccY -= 16 * Math.sin(Math.PI * u);
        }}
      }} else if (pk.kind === 'sprint') {{
        const s = Math.sin(Math.PI * u);
        pox += 18 * Math.sin(TAU * u); poy -= 14 * s; prot += 12 * Math.sin(TAU * u);
        psx *= 1 - 0.05 * s; psy *= 1 + 0.07 * s;
      }} else if (pk.kind === 'celebrate') {{
        const h1 = u < 0.48 ? Math.sin(Math.PI * u / 0.48) : 0.6 * Math.sin(Math.PI * (u - 0.48) / 0.52);
        poy -= 46 * h1; prot += Math.sin(TAU * u * 2) * 14;
        psx *= 1 - 0.07 * h1; psy *= 1 + 0.10 * h1; paccY -= 18 * h1;
      }} else if (pk.kind === 'nod') {{
        const nd = Math.sin(TAU * u * 2) * (1 - 0.3 * u);
        poy += 12 * nd; psy *= 1 - 0.05 * Math.abs(nd); paccY += 9 * nd;
      }}
    }}

    const m = clamp(this.spMorph.v, 0, 1);
    const blend = 1 - 0.55 * m;
    const gx = this.spGx.v, gy = this.spGy.v;
    return {{
      ex, t: this.t,
      ox: (this.spX.v + pox) * blend,
      oy: (this.spY.v + poy) * blend,
      sx: clamp(this.spSx.v * psx, 0.86, 1.16),
      sy: clamp(this.spSy.v * psy, 0.86, 1.18),
      rot: (this.spRot.v + prot) * blend,
      accDy: (this.spAccY.v + paccY) * blend,
      accRot: this.spAccR.v * blend,
      m, morph: this.activeMorph,
      alpha: disabled ? 0.40 : (this.slug === 'powering-down' ? 0.52 + 0.20 * Math.cos(this.stT * 2.2) : (this.slug === 'sleeping' ? 0.78 : 1)),
      gray: clamp(this.spGray.v, 0, 1),
      gx, gy, bursts: this.bursts,
    }};
  }}
}}

/* Apply Multi-Layer Spring Transforms to the REAL inline SVG DOM! */
function applyRigToSvg(rig, f, wp) {{
  if (!rig) return;
  const pv = wp.pivotY;
  const gx = f.gx, gy = f.gy;
  const morphShrink = 1 - 0.34 * f.m;
  const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
  const morphShiftY = bottomMorph ? -32 * f.m : 0;

  // Overall opacity & grayscale for sleeping / powering-down / disabled
  rig.svg.style.opacity = f.alpha.toFixed(3);
  rig.svg.style.filter = f.gray > 0.06 ? `grayscale(${{Math.round(f.gray * 92)}}%)` : '';

  // 1. BASE stays firmly planted on floor (only subtle 0.25x depth parallax + morph shrink!)
  const bx = gx * 3.5 * (1 - f.m), by = gy * 2.5 * (1 - f.m) + morphShiftY;
  rig.gBase.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) translate(${{bx.toFixed(2)}},${{by.toFixed(2)}})`);

  // 2. TORSO (#body, #jersey, #pattern, #number) animates organically around authentic world pivot!
  const tx = f.ox + gx * 10 * (1 - f.m);
  const ty = f.oy + gy * 8 * (1 - f.m) + morphShiftY;
  const tRot = f.rot + gx * 3.5 * (1 - f.m);
  rig.gTorso.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) ` +
    `translate(${{(256 + tx).toFixed(2)}},${{(pv + ty).toFixed(2)}}) ` +
    `rotate(${{tRot.toFixed(2)}}) scale(${{f.sx.toFixed(4)}},${{f.sy.toFixed(4)}}) translate(-256,${{(-pv).toFixed(2)}})`);

  // 3. ACCESSORY (#accessory) follows torso PLUS independent secondary spring lag & 1.65x 3D parallax!
  const ax = tx + gx * 7.5 * (1 - f.m);
  const ay = ty + f.accDy + gy * 6 * (1 - f.m);
  const aRot = tRot + f.accRot;
  rig.gAcc.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) ` +
    `translate(${{(256 + ax).toFixed(2)}},${{(pv + ay).toFixed(2)}}) ` +
    `rotate(${{aRot.toFixed(2)}}) scale(${{f.sx.toFixed(4)}},${{f.sy.toFixed(4)}}) translate(-256,${{(-pv).toFixed(2)}})`);

  // 4. DETAIL (#detail) shifts with 2.1x foreground parallax
  const dx = f.ox * 1.15 + gx * 16 * (1 - f.m);
  const dy = f.oy * 1.15 + gy * 12 * (1 - f.m) + morphShiftY;
  rig.gDet.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) translate(${{dx.toFixed(2)}},${{dy.toFixed(2)}})`);
}}

/* ============================================================================
 * World-Native Ambient Particle & AndroidCode Compact HUD Canvas Renderer
 * ============================================================================ */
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

function drawWorldAtmosphere(ctx, S, f, wp, isHero) {{
  const cx = S / 2, cy = S / 2, r = S * 0.42, t = f.t;
  const fxCol = wp.fxColor || solidOf();
  ctx.save();

  // Hero Evolution Lv.4/5 Golden Stadium Aura
  if (isHero && curEvo >= 4 && !curDisabled) {{
    const pulse = 0.72 + 0.28 * Math.sin(t * 2.6);
    const ag = ctx.createRadialGradient(cx, cy, S * 0.14, cx, cy, S * 0.47);
    ag.addColorStop(0, curEvo >= 5 ? 'rgba(250,204,21,0.28)' : 'rgba(250,204,21,0.14)');
    ag.addColorStop(1, 'rgba(250,204,21,0)');
    ctx.fillStyle = ag; ctx.globalAlpha = pulse;
    ctx.beginPath(); ctx.arc(cx, cy, S * 0.47, 0, TAU); ctx.fill();
  }}

  // World-Native Ambient Motion (only when not heavily morphed & not disabled!)
  if (f.m < 0.65 && !(isHero && curDisabled)) {{
    const amp = (1 - f.m) * (isHero ? 1.0 : 0.72);
    if (wp.fx === 'steam') {{
      for (let i = 0; i < (isHero ? 4 : 2); i++) {{
        const p = (t * 0.45 + i * 0.27) % 1;
        const sx = cx + (i % 2 ? -1 : 1) * S * 0.08 + Math.sin(p * 6 + i) * S * 0.04;
        const sy = cy - S * 0.18 - p * S * 0.28;
        ctx.fillStyle = DARK ? 'rgba(255,255,255,0.22)' : 'rgba(148,163,184,0.26)';
        ctx.globalAlpha = Math.sin(Math.PI * p) * amp;
        ctx.beginPath(); ctx.arc(sx, sy, S * (0.025 + 0.032 * p), 0, TAU); ctx.fill();
      }}
    }} else if (wp.fx === 'lantern') {{
      const fl = 0.8 + 0.2 * Math.sin(t * 8.5);
      const lg = ctx.createRadialGradient(cx, cy, S * 0.05, cx, cy, S * 0.44);
      lg.addColorStop(0, 'rgba(251,191,36,0.26)'); lg.addColorStop(1, 'rgba(251,191,36,0)');
      ctx.fillStyle = lg; ctx.globalAlpha = fl * amp;
      ctx.beginPath(); ctx.arc(cx, cy, S * 0.44, 0, TAU); ctx.fill();
      for (let i = 0; i < (isHero ? 5 : 2); i++) {{
        const p = (t * 0.42 + i / 5) % 1;
        ctx.fillStyle = '#FDE047'; ctx.globalAlpha = Math.sin(Math.PI * p) * amp;
        ctx.beginPath(); ctx.arc(cx + Math.sin(p * 7 + i * 2) * S * 0.28, cy + S * 0.20 - p * S * 0.48, S * 0.012, 0, TAU); ctx.fill();
      }}
    }} else if (wp.fx === 'water') {{
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.48 + i * 0.5) % 1;
        ctx.strokeStyle = '#14B8A6'; ctx.lineWidth = S * 0.014;
        ctx.globalAlpha = (1 - p) * 0.58 * amp;
        ctx.beginPath(); ctx.ellipse(cx, S * 0.77, S * (0.20 + 0.22 * p), S * (0.045 + 0.04 * p), 0, 0, TAU); ctx.stroke();
      }}
    }} else if (wp.fx === 'rgb') {{
      const hue = (t * 85) % 360;
      const rg = ctx.createRadialGradient(cx, S * 0.70, S * 0.04, cx, S * 0.70, S * 0.38);
      rg.addColorStop(0, `hsla(${{hue}},95%,60%,0.32)`); rg.addColorStop(1, `hsla(${{(hue + 80) % 360}},95%,60%,0)`);
      ctx.fillStyle = rg; ctx.globalAlpha = amp;
      ctx.beginPath(); ctx.ellipse(cx, S * 0.70, S * 0.36, S * 0.16, 0, 0, TAU); ctx.fill();
    }} else if (wp.fx === 'bubbles') {{
      for (let i = 0; i < (isHero ? 5 : 2); i++) {{
        const p = (t * 0.52 + i / 5) % 1;
        const bx = cx + Math.sin(p * 5 + i * 1.8) * S * 0.26, by = cy + S * 0.22 - p * S * 0.52;
        ctx.strokeStyle = fxCol; ctx.lineWidth = S * 0.010; ctx.globalAlpha = Math.sin(Math.PI * p) * 0.78 * amp;
        ctx.beginPath(); ctx.arc(bx, by, S * (0.016 + 0.016 * (1 - p)), 0, TAU); ctx.stroke();
      }}
    }} else if (wp.fx === 'neon' || wp.fx === 'space') {{
      const n = isHero ? 6 : 3;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.55 + i / n) % 1;
        const a = i * (TAU / n) + t * 0.35;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.80 * amp;
        drawStar4(ctx, cx + Math.cos(a) * r * (0.76 + 0.16 * p), cy + Math.sin(a) * r * (0.76 + 0.16 * p), S * 0.020, fxCol);
      }}
    }} else if (wp.fx === 'gold' || wp.fx === 'nature' || wp.fx === 'origami') {{
      const n = isHero ? 5 : 2;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.38 + i / n) % 1;
        const a = -Math.PI * 0.8 + i * 1.15 + t * 0.25;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.75 * amp;
        drawStar4(ctx, cx + Math.cos(a) * r * 0.84, cy + Math.sin(a) * r * 0.84 - p * S * 0.08, S * 0.022, fxCol);
      }}
    }} else if (wp.fx === 'music') {{
      ctx.font = `700 ${{Math.round(S * 0.075)}}px system-ui`; ctx.fillStyle = fxCol;
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.50 + i * 0.5) % 1;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.82 * amp;
        ctx.fillText(i ? '♫' : '♪', cx + r * (0.58 + 0.14 * Math.sin(p * 4)), cy - r * (0.20 + 0.50 * p));
      }}
    }}
  }}

  // Interactive Click/Poke World-Native Burst!
  for (const b of f.bursts) {{
    const p = clamp(b.t / b.dur, 0, 1);
    ctx.strokeStyle = fxCol; ctx.lineWidth = S * 0.022 * (1 - p);
    ctx.globalAlpha = (1 - p) * 0.85;
    ctx.beginPath(); ctx.arc(cx, cy, S * (0.20 + 0.28 * smooth01(p)), 0, TAU); ctx.stroke();
    for (let i = 0; i < 6; i++) {{
      const a = i * (TAU / 6) + p * 0.6;
      const dist = S * (0.18 + 0.27 * smooth01(p));
      ctx.globalAlpha = (1 - p) * 0.9;
      drawStar4(ctx, cx + Math.cos(a) * dist, cy + Math.sin(a) * dist, S * 0.028 * (1 - 0.5 * p), i % 2 ? '#FACC15' : fxCol);
    }}
  }}

  // AndroidCode Compact Status HUD Badges (KEEPS the REAL bot clearly visible inside!)
  if (f.morph && f.m > 0.02) {{
    const col = f.gray > 0.5 ? '#94A3B8' : solidOf();
    const [g0, g1] = f.gray > 0.5 ? ['#94A3B8', '#64748B'] : gradOf();
    const a = f.m, sw = S * 0.032;
    const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
    const medCy = bottomMorph ? S * 0.44 : cy;
    const medR = bottomMorph ? S * 0.27 : S * 0.29;

    // Clean translucent AndroidCode badge ring framing the real bot
    ctx.strokeStyle = col; ctx.lineWidth = S * 0.015; ctx.globalAlpha = a * 0.26;
    ctx.beginPath(); ctx.arc(cx, medCy, medR, 0, TAU); ctx.stroke();

    ctx.globalAlpha = a;
    if (f.morph === 'dots') {{
      const by = S * 0.82, gap = S * 0.105;
      for (let i = -1; i <= 1; i++) {{
        const ph = Math.max(0, Math.sin(t * 5.2 - i * 0.78));
        ctx.fillStyle = col; ctx.globalAlpha = a * (0.45 + 0.55 * ph);
        ctx.beginPath(); ctx.arc(cx + i * gap, by - ph * S * 0.055, S * (0.028 + 0.011 * ph), 0, TAU); ctx.fill();
      }}
    }} else if (f.morph === 'orbit') {{
      ctx.strokeStyle = col; ctx.lineWidth = sw * 0.45; ctx.globalAlpha = a * 0.22;
      ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
      for (let i = 0; i < 5; i++) {{
        const ang = t * 2.5 + i * (TAU / 5);
        ctx.fillStyle = i % 2 ? g0 : g1; ctx.globalAlpha = a * (0.45 + 0.55 * (i / 4));
        ctx.beginPath(); ctx.arc(cx + Math.cos(ang) * r, cy + Math.sin(ang) * r, S * (0.024 + 0.010 * (0.5 + 0.5 * Math.sin(ang))), 0, TAU); ctx.fill();
      }}
    }} else if (f.morph === 'radar') {{
      for (let i = 0; i < 3; i++) {{
        const p = (t * 0.55 + i / 3) % 1;
        ctx.strokeStyle = g0; ctx.lineWidth = sw * (1 - 0.55 * p); ctx.globalAlpha = a * (1 - p) * 0.85;
        ctx.beginPath(); ctx.arc(cx, cy, S * (0.26 + 0.20 * p), 0, TAU); ctx.stroke();
      }}
      const swa = (t * 2.6) % TAU;
      ctx.strokeStyle = g0; ctx.lineWidth = sw * 0.9; ctx.lineCap = 'round'; ctx.globalAlpha = a * 0.85;
      ctx.beginPath(); ctx.arc(cx, cy, r, swa, swa + 1.0); ctx.stroke();
    }} else if (f.morph === 'progress') {{
      const pct = smooth01((t % 2.5) / 2.5);
      ctx.strokeStyle = col; ctx.lineWidth = sw; ctx.globalAlpha = a * 0.16;
      ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
      ctx.strokeStyle = g0; ctx.lineCap = 'round'; ctx.globalAlpha = a;
      ctx.beginPath(); ctx.arc(cx, cy, r, -Math.PI / 2, -Math.PI / 2 + TAU * pct); ctx.stroke();
    }} else if (f.morph === 'spawning') {{
      const p = (t % 2.0) / 2.0, ease = smooth01(p);
      for (let i = 0; i < 6; i++) {{
        const ang = i * (TAU / 6) + ease * 1.8;
        const dist = r * (1.06 - 0.52 * ease);
        ctx.fillStyle = i % 2 ? g0 : g1; ctx.globalAlpha = a * Math.sin(Math.PI * p);
        ctx.beginPath(); ctx.arc(cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist, S * 0.030, 0, TAU); ctx.fill();
      }}
    }} else if (f.morph === 'loading') {{
      const d = t * 3.6;
      ctx.strokeStyle = g0; ctx.lineWidth = sw; ctx.lineCap = 'round';
      ctx.beginPath(); ctx.arc(cx, cy, r, d, d + 1.9); ctx.stroke();
      ctx.strokeStyle = g1; ctx.lineWidth = sw * 0.7; ctx.globalAlpha = a * 0.6;
      ctx.beginPath(); ctx.arc(cx, cy, r * 0.82, -d * 1.35, -d * 1.35 + 1.5); ctx.stroke();
    }} else if (f.morph === 'dictating') {{
      const by = S * 0.82, gap = S * 0.068, bw = S * 0.036;
      ctx.fillStyle = g0;
      for (let i = -2; i <= 2; i++) {{
        const h = S * (0.042 + 0.088 * Math.abs(Math.sin(t * 6.8 + i * 1.1)));
        ctx.beginPath(); ctx.roundRect(cx + i * gap - bw / 2, by - h / 2, bw, h, bw / 2); ctx.fill();
      }}
    }} else if (f.morph === 'sending' || f.morph === 'receiving') {{
      for (let i = 0; i < 3; i++) {{
        const p = (t * 0.95 + i / 3) % 1;
        const q = f.morph === 'sending' ? p : (1 - p);
        const px = cx + r * (0.45 + 0.60 * q), py = cy - r * (0.45 + 0.60 * q);
        ctx.fillStyle = g0; ctx.globalAlpha = a * Math.sin(Math.PI * p);
        ctx.beginPath(); ctx.arc(px, py, S * (0.036 - 0.012 * q), 0, TAU); ctx.fill();
      }}
    }} else if (f.morph === 'uploading') {{
      for (let i = 0; i < 3; i++) {{
        const p = (t * 1.05 + i / 3) % 1;
        ctx.fillStyle = i === 1 ? g0 : g1; ctx.globalAlpha = a * Math.sin(Math.PI * p);
        ctx.beginPath(); ctx.roundRect(cx + (i - 1) * S * 0.14 - S * 0.016, S * 0.84 - S * 0.68 * p, S * 0.032, S * 0.075, S * 0.016); ctx.fill();
      }}
    }} else if (f.morph === 'writing') {{
      const by = S * 0.82, p = (t * 0.62) % 1, x0 = cx - r * 0.66, x1 = cx + r * 0.66, curX = x0 + (x1 - x0) * p;
      ctx.strokeStyle = g0; ctx.lineWidth = sw * 0.72; ctx.lineCap = 'round';
      ctx.beginPath();
      for (let x = x0; x <= curX; x += Math.max(2, S * 0.015)) {{
        const y = by + Math.sin(((x - x0) / (x1 - x0)) * 13) * S * 0.022;
        if (x === x0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      }}
      ctx.stroke();
      ctx.save(); ctx.translate(curX, by + Math.sin(p * 13) * S * 0.022); ctx.rotate(-0.68);
      ctx.fillStyle = g1; ctx.beginPath(); ctx.roundRect(0, -S * 0.018, S * 0.13, S * 0.036, S * 0.018); ctx.fill(); ctx.restore();
    }} else if (f.morph === 'alerting') {{
      const pl = 0.5 + 0.5 * Math.sin(t * 10);
      ctx.strokeStyle = '#DC2626'; ctx.lineWidth = sw * (0.85 + 0.35 * pl); ctx.globalAlpha = a * (0.4 + 0.6 * pl);
      ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
      ctx.fillStyle = '#DC2626'; ctx.globalAlpha = a;
      ctx.beginPath(); ctx.arc(cx + r * 0.70, cy - r * 0.70, S * 0.082, 0, TAU); ctx.fill();
      ctx.fillStyle = '#fff'; ctx.font = `900 ${{Math.round(S * 0.105)}}px system-ui`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.fillText('!', cx + r * 0.70, cy - r * 0.70 + 1);
    }} else if (f.morph === 'bouncing') {{
      const u = (t * 1.45) % 1;
      const bx = cx + (u - 0.5) * r * 1.35, by = S * 0.17 - Math.abs(Math.sin(Math.PI * u * 2)) * S * 0.08;
      ctx.fillStyle = g0; ctx.beginPath(); ctx.arc(bx, by, S * 0.040, 0, TAU); ctx.fill();
    }} else if (f.morph === 'powering-down') {{
      const p = 0.5 + 0.5 * Math.cos(t * 2.1);
      ctx.strokeStyle = '#94A3B8'; ctx.lineWidth = sw * 0.8; ctx.globalAlpha = a * (0.25 + 0.45 * p);
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.94 + 0.04 * p), 0, TAU); ctx.stroke();
    }}
  }}

  // Contextual Developer & Expressive Cues (subtle, crisp, never cluttering the artwork)
  if (f.ex.cue && f.m < 0.25 && !(isHero && curDisabled)) {{
    const col = solidOf();
    const [g0] = gradOf();
    const cue = f.ex.cue;
    if (cue === 'confetti') {{
      const cols = ['#FACC15', '#22C55E', '#3B82F6', '#FB7185', '#A855F7'];
      for (let i = 0; i < 8; i++) {{
        const p = (t * 0.74 + i / 8) % 1;
        const ang = -Math.PI * 0.90 + i * 0.34;
        const dist = r * (0.62 + 0.44 * p);
        ctx.save(); ctx.translate(cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist + p * p * S * 0.07);
        ctx.rotate(p * 6 + i); ctx.globalAlpha = Math.sin(Math.PI * p);
        ctx.fillStyle = cols[i % cols.length]; ctx.fillRect(-S * 0.024, -S * 0.011, S * 0.048, S * 0.022); ctx.restore();
      }}
    }} else if (cue === 'sparkle' || cue === 'starburst' || cue === 'spark') {{
      const n = cue === 'starburst' ? 6 : 4;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.9 + i / n) % 1, ang = -Math.PI * 0.85 + i * (TAU / n);
        ctx.globalAlpha = Math.sin(Math.PI * p);
        drawStar4(ctx, cx + Math.cos(ang) * r * (0.76 + 0.18 * p), cy + Math.sin(ang) * r * (0.76 + 0.18 * p), S * 0.040, i % 2 ? '#FACC15' : g0);
      }}
    }} else if (cue === 'zzz') {{
      ctx.font = `800 ${{Math.round(S * 0.095)}}px system-ui`; ctx.fillStyle = '#94A3B8'; ctx.textAlign = 'center';
      for (let i = 0; i < 3; i++) {{
        const p = (t * 0.42 + i / 3) % 1; ctx.globalAlpha = Math.sin(Math.PI * p) * 0.9;
        ctx.fillText(i === 2 ? 'Z' : 'z', cx + r * (0.38 + 0.45 * p), cy - r * (0.32 + 0.54 * p));
      }}
    }} else if (cue === 'code' || cue === 'terminal') {{
      const p = 0.5 + 0.5 * Math.sin(t * 6);
      ctx.fillStyle = col; ctx.globalAlpha = 0.72 + 0.28 * p;
      ctx.font = `800 ${{Math.round(S * 0.10)}}px ui-monospace,Menlo,monospace`; ctx.textAlign = 'center';
      ctx.fillText(cue === 'code' ? '</>' : '>_', cx + r * 0.68, cy - r * 0.60 - p * S * 0.022);
    }} else if (cue === 'question' || cue === 'dizzy') {{
      ctx.font = `800 ${{Math.round(S * 0.14)}}px system-ui`; ctx.fillStyle = '#F59E0B'; ctx.textAlign = 'center';
      ctx.fillText('?', cx + r * 0.68, cy - r * 0.54 + Math.sin(t * 4.5) * S * 0.03);
    }} else if (cue === 'alert' || cue === 'shock') {{
      const sc = 1 + 0.12 * Math.sin(t * 9.5);
      ctx.save(); ctx.translate(cx + r * 0.68, cy - r * 0.58); ctx.scale(sc, sc);
      ctx.fillStyle = cue === 'alert' ? '#DC2626' : '#F59E0B';
      ctx.beginPath(); ctx.arc(0, 0, S * 0.074, 0, TAU); ctx.fill();
      ctx.fillStyle = '#fff'; ctx.font = `900 ${{Math.round(S * 0.10)}}px system-ui`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
      ctx.fillText('!', 0, 1); ctx.restore();
    }} else if (cue === 'listen') {{
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.85 + i * 0.5) % 1;
        ctx.strokeStyle = col; ctx.lineWidth = S * 0.022; ctx.lineCap = 'round'; ctx.globalAlpha = (1 - p) * 0.8;
        ctx.beginPath(); ctx.arc(cx, cy, r * (0.80 + 0.22 * p), -0.45, 0.45); ctx.stroke();
        ctx.beginPath(); ctx.arc(cx, cy, r * (0.80 + 0.22 * p), Math.PI - 0.45, Math.PI + 0.45); ctx.stroke();
      }}
    }} else if (cue === 'steam') {{
      for (let i = 0; i < 3; i++) {{
        const p = (t * 1.35 + i / 3) % 1;
        ctx.fillStyle = '#EF4444'; ctx.globalAlpha = (1 - p) * 0.68;
        ctx.beginPath(); ctx.arc(cx + (i - 1) * S * 0.15, cy - r * (0.54 + 0.40 * p), S * (0.024 + 0.022 * p), 0, TAU); ctx.fill();
      }}
    }} else if (cue === 'rain' || cue === 'sweat') {{
      ctx.fillStyle = '#38BDF8';
      const n = cue === 'rain' ? 3 : 1;
      for (let i = 0; i < n; i++) {{
        const p = (t * 1.1 + i / n) % 1;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.88;
        ctx.beginPath(); ctx.arc(cue === 'sweat' ? cx + r * 0.62 : cx + (i - 1) * S * 0.17, cy - r * 0.55 + p * S * 0.24, S * 0.025, 0, TAU); ctx.fill();
      }}
    }} else if (cue === 'music') {{
      ctx.font = `800 ${{Math.round(S * 0.11)}}px system-ui`; ctx.fillStyle = col;
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.6 + i * 0.5) % 1; ctx.globalAlpha = Math.sin(Math.PI * p);
        ctx.fillText(i ? '♫' : '♪', cx + r * (0.50 + 0.20 * Math.sin(p * 4)), cy - r * (0.30 + 0.52 * p));
      }}
    }} else if (cue === 'bell') {{
      for (let i = 0; i < 2; i++) {{
        const p = (t * 1.1 + i * 0.5) % 1;
        ctx.strokeStyle = '#22C55E'; ctx.lineWidth = S * 0.024; ctx.globalAlpha = (1 - p) * 0.85;
        ctx.beginPath(); ctx.arc(cx, cy, r * (0.76 + 0.28 * p), 0, TAU); ctx.stroke();
      }}
    }} else if (cue === 'check') {{
      const bx = cx + r * 0.68, by = cy - r * 0.58;
      ctx.fillStyle = '#22C55E'; ctx.beginPath(); ctx.arc(bx, by, S * 0.080, 0, TAU); ctx.fill();
      ctx.strokeStyle = '#fff'; ctx.lineWidth = S * 0.022; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      ctx.beginPath(); ctx.moveTo(bx - S * 0.034, by); ctx.lineTo(bx - S * 0.008, by + S * 0.028); ctx.lineTo(bx + S * 0.036, by - S * 0.026); ctx.stroke();
    }} else if (cue === 'work') {{
      const deg = t * 4.4;
      ctx.strokeStyle = col; ctx.lineWidth = S * 0.026; ctx.lineCap = 'round'; ctx.globalAlpha = 0.78;
      ctx.beginPath(); ctx.arc(cx, cy, r, deg, deg + 2.1); ctx.stroke();
    }} else if (cue === 'stream') {{
      const by = S * 0.88;
      for (let i = 0; i < 3; i++) {{
        const w = S * (0.14 + 0.11 * Math.abs(Math.sin(t * 5.2 + i * 1.2)));
        ctx.fillStyle = col; ctx.globalAlpha = 0.50 + 0.42 * (i === 1 ? 1 : 0.65);
        ctx.beginPath(); ctx.roundRect(cx - w / 2, by + (i - 1) * S * 0.030, w, S * 0.016, S * 0.008); ctx.fill();
      }}
    }} else if (cue === 'gleam') {{
      const p = (t * 0.55) % 1;
      ctx.save(); ctx.translate(cx, cy); ctx.rotate(-0.55);
      ctx.strokeStyle = '#FDE047'; ctx.lineWidth = S * 0.042; ctx.lineCap = 'round';
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.45;
      const x = -r + p * r * 2;
      ctx.beginPath(); ctx.moveTo(x, -r * 0.55); ctx.lineTo(x, r * 0.55); ctx.stroke(); ctx.restore();
    }} else if (cue === 'ring3d') {{
      ctx.strokeStyle = col; ctx.lineWidth = S * 0.020; ctx.globalAlpha = 0.42;
      ctx.beginPath(); ctx.ellipse(cx, S * 0.85, S * 0.34, S * 0.075, 0, 0, TAU); ctx.stroke();
    }}
  }}

  // Hero Evolution Lv.1–5 Shimmering Star Medals & Dust Motes
  if (isHero && !curDisabled && f.m < 0.3) {{
    if (curEvo >= 1 && curEvo <= 5) {{
      const nMed = curEvo >= 3 ? 3 : curEvo;
      for (let i = 0; i < nMed; i++) {{
        const ang = -0.78 + i * 0.34;
        ctx.globalAlpha = 0.82 + 0.18 * Math.sin(t * 3.5 + i * 1.4);
        drawStar4(ctx, cx + Math.cos(ang) * S * 0.41, cy + Math.sin(ang) * S * 0.41, S * 0.034, curEvo >= 4 ? '#FACC15' : '#F59E0B');
      }}
    }}
    if (curDust >= 1) {{
      ctx.fillStyle = '#A8A29E'; ctx.globalAlpha = curDust === 2 ? 0.62 : 0.38;
      for (let i = 0; i < (curDust === 2 ? 7 : 4); i++) {{
        ctx.beginPath(); ctx.arc(S * (0.20 + (i * 0.11) % 0.60), S * 0.84 + Math.sin(t + i * 2) * S * 0.018, S * 0.012, 0, TAU); ctx.fill();
      }}
    }}
  }}
  ctx.restore();
}}

function drawStageFxCanvas(cv, f, wp, isHero) {{
  const r = cv.getBoundingClientRect();
  const S = r.width || cv.clientWidth || (isHero ? 340 : 116);
  const px = Math.max(1, Math.round(S * RS));
  if (cv.width !== px || cv.height !== px) {{ cv.width = px; cv.height = px; }}
  const ctx = cv.getContext('2d');
  const k = px / S;
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, S, S);
  drawWorldAtmosphere(ctx, S, f, wp, isHero);
}}
"""
