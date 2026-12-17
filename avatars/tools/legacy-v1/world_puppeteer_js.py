#!/usr/bin/env python3
"""
10/10 Flagship AndroidCode Articulated Sub-Part SVG Puppeteer, Dynamic Material
Specular Lighting, True Grab/Fling/Press-Hold Tactile Physics & World-SFX Engine.

Preserves 100% of every set's authentic original vector artwork across all 56 worlds:
- Dynamic silhouette-clipped Material Specular Sheen (porcelain glaze, 24k lacquer gold,
  glossy vinyl, cyber neon, brushed metal, warm wood, matte paper) reacting in real time
  to cursor/tilt light and body angle.
- True Tactile Direct Manipulation:
  * Pendulum worlds (`den-long`, `a-dogtag`): grab & pull sideways, fling into natural
    damped harmonic swing with trailing double-pendulum silk tassel + flickering inner flame!
  * Mechanical Keycap worlds (`h-keycap`, `h-bbs`): press-and-hold physically sinks the
    sculpted keycap top face into its 3D bevel skirt with dual-phase click-down / clack-up SFX
    and reactive RGB flare!
  * Tabletop / Hover / Water worlds: elastic soft-body grab, stretch & fling rebound with
    world-native bursts (sumi-e ink slash, water splashes, curved steam, origami shards).
- Full Sub-Part Articulation (`head`, `arms` L/R, `legs` L/R, `ball`, `lid`, `tassel`,
  `flame`, `wing-l`/`wing-r`, `visor`, blinking/tracking `eyes`, live neon circuit pulses).
"""

from __future__ import annotations
import json
from typing import Any, Dict

WORLD_PROFILES: Dict[str, Dict[str, Any]] = {
    # CORE
    "doi-hinh":      {"phys": "tabletop", "pivotY": 418, "fx": "stadium",  "fxColor": "#22C55E", "sfx": "whistle", "mat": "vinyl",   "worldVi": "Sân Bàn Bi-Lắc"},
    # 9 FREE
    "gom-lam":       {"phys": "tabletop", "pivotY": 396, "fx": "steam",    "fxColor": "#3B82F6", "sfx": "ceramic", "mat": "ceramic", "worldVi": "Gốm Men Lam Bát Tràng"},
    "giay-xep":      {"phys": "hover",    "pivotY": 270, "fx": "origami",  "fxColor": "#FB923C", "sfx": "paper",   "mat": "paper",   "worldVi": "Nghệ Thuật Gấp Giấy"},
    "den-long":      {"phys": "pendulum", "pivotY": 74,  "fx": "lantern",  "fxColor": "#F59E0B", "sfx": "chime",   "mat": "silk",    "worldVi": "Đêm Đèn Lồng Hội An"},
    "mach-sang":     {"phys": "hover",    "pivotY": 260, "fx": "neon",     "fxColor": "#22D3EE", "sfx": "cyber",   "mat": "neon",    "worldVi": "Mạch Phát Quang", "pulse": True},
    "the-thao":      {"phys": "tabletop", "pivotY": 388, "fx": "stadium",  "fxColor": "#0EA5E9", "sfx": "whistle", "mat": "vinyl",   "worldVi": "Sân Vận Động"},
    "thoi-tiet":     {"phys": "hover",    "pivotY": 260, "fx": "nature",   "fxColor": "#38BDF8", "sfx": "chime",   "mat": "ceramic", "worldVi": "Khí Tượng Trực Quan"},
    "thi-nghiem":    {"phys": "tabletop", "pivotY": 390, "fx": "bubbles",  "fxColor": "#A855F7", "sfx": "water",   "mat": "ceramic", "worldVi": "Phòng Giả Kim"},
    "ban-ve":        {"phys": "hover",    "pivotY": 260, "fx": "tactical", "fxColor": "#60A5FA", "sfx": "paper",   "mat": "paper",   "worldVi": "Bản Vẽ Blueprint", "pulse": True},
    "h-ascii":       {"phys": "hover",    "pivotY": 260, "fx": "neon",     "fxColor": "#4ADE80", "sfx": "cyber",   "mat": "neon",    "worldVi": "Terminal Phốt Pho CRT", "pulse": True},
    # 14 PREMIUM
    "son-mai":       {"phys": "tabletop", "pivotY": 380, "fx": "gold",     "fxColor": "#FACC15", "sfx": "ceramic", "mat": "gold",    "worldVi": "Sơn Mài Khảm Vàng"},
    "khoi-voxel":    {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#4ADE80", "sfx": "keycap",  "mat": "vinyl",   "worldVi": "Thế Giới Khối Voxel"},
    "tem-thu":       {"phys": "hover",    "pivotY": 260, "fx": "origami",  "fxColor": "#F59E0B", "sfx": "paper",   "mat": "paper",   "worldVi": "Bộ Sưu Tập Tem Thư"},
    "vu-tru":        {"phys": "hover",    "pivotY": 264, "fx": "space",    "fxColor": "#38BDF8", "sfx": "cyber",   "mat": "metal",   "worldVi": "Quỹ Đạo Sứ Mệnh", "thruster": True},
    "vo-thuat":      {"phys": "tabletop", "pivotY": 396, "fx": "ink",      "fxColor": "#1E293B", "sfx": "paper",   "mat": "ink",     "worldVi": "Võ Đường Thủy Mặc"},
    "co":            {"phys": "tabletop", "pivotY": 404, "fx": "gold",     "fxColor": "#C084FC", "sfx": "ceramic", "mat": "ceramic", "worldVi": "Bàn Cờ Tinh Thể"},
    "tham-tu":       {"phys": "tabletop", "pivotY": 390, "fx": "tactical", "fxColor": "#F59E0B", "sfx": "keycap",  "mat": "ink",     "worldVi": "Văn Phòng Noir"},
    "roi-nuoc":      {"phys": "water",    "pivotY": 368, "fx": "water",    "fxColor": "#14B8A6", "sfx": "water",   "mat": "wood",    "worldVi": "Thủy Đình Ao Sen"},
    "xuc-xac":       {"phys": "hover",    "pivotY": 260, "fx": "gold",     "fxColor": "#A855F7", "sfx": "chime",   "mat": "gold",    "worldVi": "Hội Phiêu Lưu D20"},
    "via-he":        {"phys": "tabletop", "pivotY": 400, "fx": "steam",    "fxColor": "#FB923C", "sfx": "ceramic", "mat": "wood",    "worldVi": "Phố Ẩm Thực Đêm"},
    "h-mask":        {"phys": "hover",    "pivotY": 256, "fx": "neon",     "fxColor": "#F43F5E", "sfx": "cyber",   "mat": "neon",    "worldVi": "Mặt Nạ Cyber Neon", "pulse": True},
    "h-keycap":      {"phys": "keycap",   "pivotY": 256, "fx": "rgb",      "fxColor": "#38BDF8", "sfx": "keycap",  "mat": "keycap",  "worldVi": "Bàn Phím Cơ Custom"},
    "a-patch":       {"phys": "tabletop", "pivotY": 380, "fx": "tactical", "fxColor": "#84CC16", "sfx": "paper",   "mat": "paper",   "worldVi": "Phù Hiệu Thêu Dã Chiến"},
    "a-nvg":         {"phys": "tabletop", "pivotY": 396, "fx": "neon",     "fxColor": "#4ADE80", "sfx": "cyber",   "mat": "neon",    "worldVi": "Tác Chiến Mắt Đêm"},
    # 23 SEASONAL
    "len-soi":       {"phys": "tabletop", "pivotY": 390, "fx": "nature",   "fxColor": "#FDA4AF", "sfx": "chime",   "mat": "yarn",    "worldVi": "Đan Len Thủ Công"},
    "quan-su":       {"phys": "tabletop", "pivotY": 398, "fx": "tactical", "fxColor": "#84CC16", "sfx": "keycap",  "mat": "vinyl",   "worldVi": "Biệt Đội Chiến Thuật"},
    "dua-xe":        {"phys": "tabletop", "pivotY": 380, "fx": "stadium",  "fxColor": "#EF4444", "sfx": "cyber",   "mat": "metal",   "worldVi": "Đường Đua Tốc Độ"},
    "cuu-ho":        {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#F97316", "sfx": "whistle", "mat": "vinyl",   "worldVi": "Đội Cứu Hộ Khẩn Cấp"},
    "bep":           {"phys": "tabletop", "pivotY": 396, "fx": "steam",    "fxColor": "#F97316", "sfx": "ceramic", "mat": "wood",    "worldVi": "Lữ Đoàn Bếp Trưởng"},
    "dan-nhac":      {"phys": "hover",    "pivotY": 265, "fx": "music",    "fxColor": "#FACC15", "sfx": "chime",   "mat": "gold",    "worldVi": "Khán Phòng Giao Hưởng"},
    "phim":          {"phys": "tabletop", "pivotY": 392, "fx": "music",    "fxColor": "#D97706", "sfx": "keycap",  "mat": "ink",     "worldVi": "Phim Trường Cổ Điển"},
    "cong-truong":   {"phys": "tabletop", "pivotY": 400, "fx": "tactical", "fxColor": "#FACC15", "sfx": "keycap",  "mat": "vinyl",   "worldVi": "Công Trường Thi Công"},
    "tau-ngam":      {"phys": "hover",    "pivotY": 265, "fx": "bubbles",  "fxColor": "#38BDF8", "sfx": "water",   "mat": "gold",    "worldVi": "Thám Hiểm Biển Sâu"},
    "hang-khong":    {"phys": "hover",    "pivotY": 260, "fx": "space",    "fxColor": "#60A5FA", "sfx": "cyber",   "mat": "metal",   "worldVi": "Phi Đội Bầu Trời", "thruster": True},
    "tarot":         {"phys": "hover",    "pivotY": 260, "fx": "gold",     "fxColor": "#FDE047", "sfx": "chime",   "mat": "gold",    "worldVi": "Arcana Huyền Bí"},
    "than-thoai":    {"phys": "tabletop", "pivotY": 392, "fx": "gold",     "fxColor": "#22C55E", "sfx": "chime",   "mat": "gold",    "worldVi": "Truyền Thuyết Việt"},
    "rap-xiec":      {"phys": "tabletop", "pivotY": 392, "fx": "origami",  "fxColor": "#F43F5E", "sfx": "chime",   "mat": "paper",   "worldVi": "Rạp Xiếc Giấy"},
    "vuon":          {"phys": "tabletop", "pivotY": 398, "fx": "nature",   "fxColor": "#22C55E", "sfx": "water",   "mat": "ceramic", "worldVi": "Vườn Kính Terrarium"},
    "kien-truc":     {"phys": "tabletop", "pivotY": 406, "fx": "tactical", "fxColor": "#F59E0B", "sfx": "ceramic", "mat": "paper",   "worldVi": "Phố Mô Hình Kiến Trúc"},
    "mecha":         {"phys": "hover",    "pivotY": 280, "fx": "space",    "fxColor": "#3B82F6", "sfx": "cyber",   "mat": "metal",   "worldVi": "Hangar Phi Công Mecha", "thruster": True},
    "h-glitch":      {"phys": "hover",    "pivotY": 256, "fx": "neon",     "fxColor": "#C084FC", "sfx": "cyber",   "mat": "neon",    "worldVi": "Hồ Ma Glitch RGB", "pulse": True},
    "h-heist":       {"phys": "tabletop", "pivotY": 388, "fx": "neon",     "fxColor": "#F59E0B", "sfx": "cyber",   "mat": "vinyl",   "worldVi": "Băng Phá Két Đêm"},
    "h-bbs":         {"phys": "keycap",   "pivotY": 300, "fx": "neon",     "fxColor": "#EC4899", "sfx": "keycap",  "mat": "keycap",  "worldVi": "Phreaker Retro 1985"},
    "a-poster":      {"phys": "tabletop", "pivotY": 396, "fx": "tactical", "fxColor": "#D97706", "sfx": "paper",   "mat": "paper",   "worldVi": "Áp Phích 1943"},
    "a-dogtag":      {"phys": "pendulum", "pivotY": 84,  "fx": "tactical", "fxColor": "#94A3B8", "sfx": "ceramic", "mat": "metal",   "worldVi": "Thẻ Bài Kim Loại"},
    "a-convoy":      {"phys": "tabletop", "pivotY": 400, "fx": "tactical", "fxColor": "#84CC16", "sfx": "keycap",  "mat": "metal",   "worldVi": "Đoàn Xe Đúc"},
    "a-kit":         {"phys": "tabletop", "pivotY": 392, "fx": "tactical", "fxColor": "#CA8A04", "sfx": "paper",   "mat": "paper",   "worldVi": "Ba Lô Dã Chiến"},
    # 9 INTERNAL-ONLY
    "mu-quy-do":     {"phys": "tabletop", "pivotY": 414, "fx": "stadium",  "fxColor": "#EF4444", "sfx": "whistle", "mat": "vinyl",   "worldVi": "Nội Bộ · Khán Đài Đỏ"},
    "mu-tinh-cau":   {"phys": "hover",    "pivotY": 260, "fx": "space",    "fxColor": "#EF4444", "sfx": "cyber",   "mat": "metal",   "worldVi": "Nội Bộ · Tinh Cầu"},
    "mu-tuong-chibi":{"phys": "tabletop", "pivotY": 414, "fx": "stadium",  "fxColor": "#DC2626", "sfx": "whistle", "mat": "vinyl",   "worldVi": "Nội Bộ · Tượng Chibi"},
    "s-vinyl":       {"phys": "tabletop", "pivotY": 408, "fx": "space",    "fxColor": "#3B82F6", "sfx": "cyber",   "mat": "vinyl",   "worldVi": "Nội Bộ · Liên Minh Vinyl"},
    "s-emblem":      {"phys": "hover",    "pivotY": 256, "fx": "gold",     "fxColor": "#FACC15", "sfx": "chime",   "mat": "gold",    "worldVi": "Nội Bộ · Huy Hiệu"},
    "s-helmet":      {"phys": "hover",    "pivotY": 265, "fx": "neon",     "fxColor": "#EF4444", "sfx": "cyber",   "mat": "metal",   "worldVi": "Nội Bộ · Mũ Giáp"},
    "w-chibi":       {"phys": "tabletop", "pivotY": 406, "fx": "gold",     "fxColor": "#A855F7", "sfx": "chime",   "mat": "vinyl",   "worldVi": "Nội Bộ · Học Viện"},
    "w-objects":     {"phys": "hover",    "pivotY": 264, "fx": "bubbles",  "fxColor": "#F59E0B", "sfx": "chime",   "mat": "gold",    "worldVi": "Nội Bộ · Cổ Vật"},
    "w-creatures":   {"phys": "hover",    "pivotY": 270, "fx": "gold",     "fxColor": "#F59E0B", "sfx": "chime",   "mat": "vinyl",   "worldVi": "Nội Bộ · Linh Thú"},
}

AGENT_LOG_LINES: Dict[str, str] = {
    "idle":        "androidcode> sẵn sàng chờ lệnh trong workspace",
    "listening":   "mic> nhận prompt: 'Tối ưu render avatar 60fps trên Compose'",
    "thinking":    "planner> phân tích 3 module: core-rust · compose-ui · assets",
    "searching":   "ripgrep> quét 142 tệp tìm AvatarRenderer & EvolutionEngine",
    "reading":     "read> mở AvatarAnimations.kt (dòng 1–180) & tokens.json",
    "coding":      "edit> viết ArticulatedRig.kt (+148 dòng, 0 cảnh báo lint)",
    "running":     "gradle> :avatars:testDebugUnitTest --console=plain",
    "computing":   "sandbox> chạy benchmark 10.000 seed tất định (23.9ms)",
    "controlling": "adb> cài bản preview lên Pixel Android 15 · kiểm 60fps",
    "waiting":     "ci> chờ phản hồi kiểm định tương phản Light/Dark",
    "writing":     "doc> cập nhật qa/report-GD4.md và ghi chú phát hành",
    "streaming":   "chat> gửi tóm tắt chi tiết thay đổi kèm đường dẫn file…",
    "sending":     "git> đẩy commit avatars: flagship-material-sheen-and-tactile-physics",
    "blocked":     "gate> cần bạn duyệt hợp nhất nhánh sang main",
    "failed":      "error> AssertionError tại AvatarTest.kt:106 — đang phân tích",
    "working":     "fix> tinh chỉnh khớp lò xo 60fps và chạy lại kiểm thử…",
    "finished":    "pass> 20/20 unit test xanh · 0 lỗi · tổng gói < 3 MB!",
    "celebrate":   "level-up> đạt cấp Lv.4 Huyền Thoại · mở khóa hào quang vàng!",
    "sleeping":    "power> workspace nghỉ >15p — chuyển chế độ tiết kiệm pin",
    "waking":      "wake> khôi phục ngữ cảnh workspace trong 120ms…",
}


def get_puppeteer_engine_js() -> str:
    return f"""
/* ============================================================================
 * AndroidCode 10/10 Flagship Articulated Rig, Specular Material & Tactile Engine
 * ============================================================================ */
const WORLD_PROFILES = {json.dumps(WORLD_PROFILES, ensure_ascii=False)};
const AGENT_LOGS = {json.dumps(AGENT_LOG_LINES, ensure_ascii=False)};

const TAU = Math.PI * 2;
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const smooth01 = x => {{ x = clamp(x, 0, 1); return x * x * (3 - 2 * x); }};
const smoothBump = (u, a, b) => (u <= a || u >= b) ? 0 : Math.sin(Math.PI * (u - a) / (b - a)) ** 2;

const MAT_SHEEN = {{
  ceramic: {{ color: '#FFFFFF', edge: '#BAE6FD', alpha: 0.44, width: 0.24 }},
  gold:    {{ color: '#FFFBEB', edge: '#FDE047', alpha: 0.46, width: 0.26 }},
  vinyl:   {{ color: '#FFFFFF', edge: '#E2E8F0', alpha: 0.34, width: 0.24 }},
  metal:   {{ color: '#F0F9FF', edge: '#7DD3FC', alpha: 0.46, width: 0.22 }},
  neon:    {{ color: '#E0F2FE', edge: '#38BDF8', alpha: 0.32, width: 0.20 }},
  keycap:  {{ color: '#FFFFFF', edge: '#BAE6FD', alpha: 0.36, width: 0.28 }},
  wood:    {{ color: '#FFFBEB', edge: '#FDE68A', alpha: 0.32, width: 0.26 }},
  silk:    {{ color: '#FFFBEB', edge: '#FBBF24', alpha: 0.30, width: 0.32 }},
  paper:   {{ color: '#FFFFFF', edge: '#FEF3C7', alpha: 0.18, width: 0.36 }},
  ink:     {{ color: '#FFFBEB', edge: '#E5E7EB', alpha: 0.14, width: 0.32 }},
  yarn:    {{ color: '#FFF7ED', edge: '#FED7AA', alpha: 0.16, width: 0.36 }},
}};

/* Dual-Phase Pure Web Audio Synthesized World Micro-SFX (zero external files!) */
let SFX_ON = false;
let _actx = null;
function playWorldSfx(kind, action = 'poke') {{
  if (!SFX_ON) return;
  try {{
    _actx = _actx || new (window.AudioContext || window.webkitAudioContext)();
    if (_actx.state === 'suspended') _actx.resume();
    const now = _actx.currentTime;
    const osc = _actx.createOscillator();
    const gain = _actx.createGain();
    osc.connect(gain); gain.connect(_actx.destination);

    if (kind === 'keycap') {{
      osc.type = 'triangle';
      if (action === 'down') {{
        // Tactile mechanical switch thock down
        osc.frequency.setValueAtTime(280, now);
        osc.frequency.exponentialRampToValueAtTime(82, now + 0.048);
        gain.gain.setValueAtTime(0.22, now);
        gain.gain.exponentialRampToValueAtTime(0.001, now + 0.055);
        osc.start(now); osc.stop(now + 0.06);
      }} else if (action === 'up') {{
        // Crisp higher-pitched keycap clack up!
        osc.frequency.setValueAtTime(560, now);
        osc.frequency.exponentialRampToValueAtTime(210, now + 0.042);
        gain.gain.setValueAtTime(0.16, now);
        gain.gain.exponentialRampToValueAtTime(0.001, now + 0.05);
        osc.start(now); osc.stop(now + 0.055);
      }} else {{
        osc.frequency.setValueAtTime(action === 'celebrate' ? 680 : 340, now);
        osc.frequency.exponentialRampToValueAtTime(98, now + 0.055);
        gain.gain.setValueAtTime(0.18, now);
        gain.gain.exponentialRampToValueAtTime(0.001, now + 0.06);
        osc.start(now); osc.stop(now + 0.065);
      }}
    }} else if (kind === 'water') {{
      osc.type = 'sine';
      osc.frequency.setValueAtTime(action === 'fling' ? 220 : 290, now);
      osc.frequency.exponentialRampToValueAtTime(action === 'fling' ? 760 : 640, now + 0.12);
      gain.gain.setValueAtTime(0.15, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.14);
      osc.start(now); osc.stop(now + 0.15);
    }} else if (kind === 'ceramic' || kind === 'chime') {{
      osc.type = 'sine';
      const base = action === 'celebrate' ? 880 : (action === 'fling' ? 740 : 660);
      osc.frequency.setValueAtTime(base, now);
      osc.frequency.exponentialRampToValueAtTime(base * 1.18, now + 0.17);
      gain.gain.setValueAtTime(0.11, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.24);
      osc.start(now); osc.stop(now + 0.25);
    }} else if (kind === 'paper') {{
      osc.type = 'sawtooth';
      osc.frequency.setValueAtTime(420, now);
      osc.frequency.exponentialRampToValueAtTime(140, now + 0.08);
      gain.gain.setValueAtTime(0.05, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.09);
      osc.start(now); osc.stop(now + 0.095);
    }} else if (kind === 'cyber') {{
      osc.type = 'square';
      osc.frequency.setValueAtTime(480, now);
      osc.frequency.setValueAtTime(action === 'fling' ? 840 : 720, now + 0.045);
      gain.gain.setValueAtTime(0.06, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
      osc.start(now); osc.stop(now + 0.13);
    }} else {{
      osc.type = 'sine';
      osc.frequency.setValueAtTime(action === 'celebrate' ? 520 : 410, now);
      osc.frequency.exponentialRampToValueAtTime(action === 'celebrate' ? 860 : 560, now + 0.11);
      gain.gain.setValueAtTime(0.11, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.13);
      osc.start(now); osc.stop(now + 0.14);
    }}
  }} catch (e) {{}}
}}

class Spring {{
  constructor(v = 0, omega = 14, zeta = 1.0) {{
    this.v = v; this.vel = 0; this.t = v; this.omega = omega; this.zeta = zeta;
  }}
  snap(v) {{ this.v = v; this.t = v; this.vel = 0; }}
  step(dt) {{
    const n = Math.max(1, Math.ceil(dt * 120));
    const h = dt / n, w2 = this.omega * this.omega;
    for (let i = 0; i < n; i++) {{
      const a = -2 * this.zeta * this.omega * this.vel - w2 * (this.v - this.t);
      this.vel += a * h;
      this.v += this.vel * h;
    }}
    if (!Number.isFinite(this.v) || !Number.isFinite(this.vel)) this.snap(this.t);
  }}
}}

function estimateElPos(el) {{
  const tag = el.tagName.toLowerCase();
  if (tag === 'line') return {{ x: (+el.getAttribute('x1') + +el.getAttribute('x2')) / 2, y: (+el.getAttribute('y1') + +el.getAttribute('y2')) / 2 }};
  if (tag === 'circle' || tag === 'ellipse') return {{ x: +el.getAttribute('cx') || 256, y: +el.getAttribute('cy') || 256 }};
  if (tag === 'rect') return {{ x: (+el.getAttribute('x') || 0) + (+el.getAttribute('width') || 0) / 2, y: (+el.getAttribute('y') || 0) + (+el.getAttribute('height') || 0) / 2 }};
  const tf = el.getAttribute('transform') || '';
  const tm = tf.match(/translate\\(([-0-9.]+)[,\\s]+([-0-9.]+)/);
  if (tm) return {{ x: +tm[1], y: +tm[2] }};
  const d = el.getAttribute('d') || '';
  const dm = d.match(/M\\s*([-0-9.]+)[,\\s]+([-0-9.]+)/);
  if (dm) return {{ x: +dm[1], y: +dm[2] }};
  return {{ x: 256, y: 256 }};
}}

/* Mount a clean multi-layer original SVG, wire ALL sub-part joints & attach dynamic Material Specular Mask! */
let SVG_UID = 0;
function mountRiggedSvg(hostEl, rawSvg, setSlug, wp, isHero = false) {{
  const uid = 'r' + (++SVG_UID) + '_';
  let nsSvg = rawSvg
    .replace(/id="(jclip|hg|glz|g|grad|clip|pat|lg|rg|ln|cg|hm)_([^"]+)"/g, (_, p, rest) => `id="${{uid}}${{p}}_${{rest}}"`)
    .replace(/url\\(#(jclip|hg|glz|g|grad|clip|pat|lg|rg|ln|cg|hm)_([^)]+)\\)/g, (_, p, rest) => `url(#${{uid}}${{p}}_${{rest}})`);

  hostEl.innerHTML = nsSvg;
  const svg = hostEl.querySelector('svg');
  if (!svg) return null;
  svg.setAttribute('width', '100%');
  svg.setAttribute('height', '100%');
  svg.style.display = 'block';
  svg.style.overflow = 'visible';

  const ns = 'http://www.w3.org/2000/svg';
  const mk = (tag, attrs = {{}}) => {{
    const el = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
    return el;
  }};
  const mkG = cls => mk('g', {{ class: cls }});

  let defs = svg.querySelector('defs');
  if (!defs) {{
    defs = mk('defs');
    svg.insertBefore(defs, svg.firstChild);
  }}

  const gBase = mkG('rig-base');
  const gTorso = mkG('rig-torso');
  const gAcc = mkG('rig-acc');
  const gDet = mkG('rig-detail');

  for (const ch of [...svg.children]) {{
    const tag = ch.tagName.toLowerCase();
    if (tag === 'defs') continue;
    if (tag === 'style') {{ ch.remove(); continue; }}
    const lid = ch.getAttribute('id') || '';
    if (lid === 'state-bg' || lid === 'evo-placeholder') {{ ch.remove(); continue; }}
    if (lid === 'base') gBase.appendChild(ch);
    else if (lid === 'accessory') gAcc.appendChild(ch);
    else if (lid === 'detail') gDet.appendChild(ch);
    else gTorso.appendChild(ch);
  }}

  const frag = document.createDocumentFragment();
  frag.appendChild(gBase);
  frag.appendChild(gTorso);
  frag.appendChild(gAcc);
  frag.appendChild(gDet);
  svg.appendChild(frag);

  // --- Wire ALL explicit semantic sub-part joints! ---
  const headEl = svg.querySelector('[data-rig="head"]');
  const ballEl = svg.querySelector('[data-rig="ball"]');
  const lidG = svg.querySelector('[data-rig="lid"]');
  const tasselG = svg.querySelector('[data-rig="tassel"]');
  const flameEl = svg.querySelector('[data-rig="flame"]');
  const wingL = svg.querySelector('[data-rig="wing-l"]');
  const wingR = svg.querySelector('[data-rig="wing-r"]');
  const visorEl = svg.querySelector('[data-rig="visor"]');
  const eyesEls = [...svg.querySelectorAll('[data-rig="eyes"]')];

  let armL = null, armR = null, legL = null, legR = null;
  const armsWrap = svg.querySelector('[data-rig="arms"]');
  if (armsWrap) {{
    armL = mkG('rig-arm-l'); armR = mkG('rig-arm-r');
    for (const ch of [...armsWrap.children]) {{
      (estimateElPos(ch).x < 256 ? armL : armR).appendChild(ch);
    }}
    armsWrap.appendChild(armL); armsWrap.appendChild(armR);
  }}
  const legsWrap = svg.querySelector('[data-rig="legs"]');
  if (legsWrap) {{
    legL = mkG('rig-leg-l'); legR = mkG('rig-leg-r');
    for (const ch of [...legsWrap.children]) {{
      (estimateElPos(ch).x < 256 ? legL : legR).appendChild(ch);
    }}
    legsWrap.appendChild(legL); legsWrap.appendChild(legR);
  }}

  // --- Live Electric Circuit Pulse Overlay on Neon / Cyber / Blueprint sets! ---
  let pulseEls = [];
  if (wp && wp.pulse) {{
    const gPulse = mkG('rig-pulse');
    const srcStrokes = [...gTorso.querySelectorAll('path,line,polyline,polygon,rect,circle')].filter(el => {{
      const st = el.getAttribute('stroke');
      const op = parseFloat(el.getAttribute('opacity') || '1');
      if (!st || st === 'none' || st === '#1A1D24' || st === '#0E1116') return false;
      if (setSlug === 'mach-sang' && (st === '#FFFFFF' || op < 0.5)) return false;
      return true;
    }});
    srcStrokes.slice(0, 14).forEach((el, idx) => {{
      const cl = el.cloneNode(false);
      cl.setAttribute('fill', 'none');
      cl.setAttribute('stroke', '#FFFFFF');
      cl.setAttribute('stroke-opacity', '0.92');
      const sw = parseFloat(el.getAttribute('stroke-width') || '5');
      cl.setAttribute('stroke-width', (Math.max(3.2, Math.min(7.5, sw * 0.65))).toFixed(1));
      cl.setAttribute('stroke-linecap', 'round');
      cl.setAttribute('stroke-dasharray', '26 170');
      cl.dataset.phase = String(idx * 41);
      gPulse.appendChild(cl);
      pulseEls.push(cl);
    }});
    if (pulseEls.length) gTorso.appendChild(gPulse);
  }}

  // --- 10/10 Dynamic Silhouette-Clipped Material Specular Sheen (Hero Stage!) ---
  let sheenGrad = null, sheenRect = null;
  if (isHero && wp) {{
    const mat = MAT_SHEEN[wp.mat] || MAT_SHEEN.vinyl;
    const maskId = uid + 'sheen_mask';
    const gradId = uid + 'sheen_grad';

    // Clone torso shapes cleanly into a pure-white silhouette mask (zero ID duplication!)
    const maskEl = mk('mask', {{ id: maskId, maskUnits: 'userSpaceOnUse', x: 0, y: 0, width: 512, height: 512 }});
    const cloneGroup = gTorso.cloneNode(true);
    cloneGroup.removeAttribute('class');
    cloneGroup.querySelectorAll('[id]').forEach(n => n.removeAttribute('id'));
    cloneGroup.querySelectorAll('[data-rig]').forEach(n => n.removeAttribute('data-rig'));
    cloneGroup.querySelectorAll('.rig-pulse').forEach(n => n.remove());
    cloneGroup.querySelectorAll('path,rect,circle,ellipse,polygon,polyline,line').forEach(n => {{
      const f = n.getAttribute('fill');
      if (f && f !== 'none') n.setAttribute('fill', '#FFFFFF');
      const st = n.getAttribute('stroke');
      if (st && st !== 'none') n.setAttribute('stroke', '#FFFFFF');
      n.setAttribute('opacity', '1');
    }});
    maskEl.appendChild(cloneGroup);
    defs.appendChild(maskEl);

    sheenGrad = mk('linearGradient', {{ id: gradId, gradientUnits: 'userSpaceOnUse', x1: 60, y1: 60, x2: 452, y2: 452 }});
    const w = mat.width;
    sheenGrad.appendChild(mk('stop', {{ offset: `${{Math.round((0.5 - w) * 100)}}%`, 'stop-color': mat.edge, 'stop-opacity': '0' }}));
    sheenGrad.appendChild(mk('stop', {{ offset: `${{Math.round((0.5 - w * 0.38) * 100)}}%`, 'stop-color': mat.edge, 'stop-opacity': (mat.alpha * 0.55).toFixed(2) }}));
    sheenGrad.appendChild(mk('stop', {{ offset: '50%', 'stop-color': mat.color, 'stop-opacity': mat.alpha.toFixed(2) }}));
    sheenGrad.appendChild(mk('stop', {{ offset: `${{Math.round((0.5 + w * 0.38) * 100)}}%`, 'stop-color': mat.edge, 'stop-opacity': (mat.alpha * 0.55).toFixed(2) }}));
    sheenGrad.appendChild(mk('stop', {{ offset: `${{Math.round((0.5 + w) * 100)}}%`, 'stop-color': mat.edge, 'stop-opacity': '0' }}));
    defs.appendChild(sheenGrad);

    sheenRect = mk('rect', {{
      class: 'rig-sheen', x: 32, y: 32, width: 448, height: 448,
      fill: `url(#${{gradId}})`, mask: `url(#${{maskId}})`,
    }});
    sheenRect.style.pointerEvents = 'none';
    sheenRect.style.mixBlendMode = 'screen';
    gTorso.appendChild(sheenRect);
  }}

  return {{
    svg, gBase, gTorso, gAcc, gDet,
    headEl, headPx: headEl ? +headEl.dataset.px : 256, headPy: headEl ? +headEl.dataset.py : 186,
    ballEl, ballPx: ballEl ? +ballEl.dataset.px : 322, ballPy: ballEl ? +ballEl.dataset.py : 410,
    eyesEls: eyesEls.map(el => ({{ el, px: +el.dataset.px || 256, py: +el.dataset.py || 256 }})),
    armL, armR, legL, legR,
    lidG, lidPx: lidG ? (+lidG.dataset.px || 256) : 256, lidPy: lidG ? (+lidG.dataset.py || 205) : 205,
    tasselG, tasselPx: tasselG ? (+tasselG.dataset.px || 256) : 256, tasselPy: tasselG ? (+tasselG.dataset.py || 366) : 366,
    flameEl,
    wingL, wingLPx: wingL ? (+wingL.dataset.px || 200) : 200, wingLPy: wingL ? (+wingL.dataset.py || 256) : 256,
    wingR, wingRPx: wingR ? (+wingR.dataset.px || 312) : 312, wingRPy: wingR ? (+wingR.dataset.py || 256) : 256,
    visorEl, visorPx: visorEl ? (+visorEl.dataset.px || 256) : 256, visorPy: visorEl ? (+visorEl.dataset.py || 210) : 210,
    pulseEls, sheenGrad, sheenRect,
  }};
}}

/* Evaluate rich multi-joint pose (torso + head + arms + legs + ball + lid + tassel + wings!) */
function evaluateArticulatedPose(slug, t, phys, microGlance) {{
  let ox = 0, oy = 0, sx = 1, sy = 1, rot = 0, accDy = 0, accRot = 0;
  let headRot = microGlance * 9, headDy = 0;
  let armL = 0, armR = 0, legL = 0, legR = 0;
  let ballDy = 0, ballSpin = 0, lidPop = 0, tasselRot = 0, wingFlap = 0;

  if (phys === 'pendulum') {{
    rot = Math.sin(TAU * t / 3.4) * 7.2;
    tasselRot = Math.sin(TAU * t / 3.4 - 0.85) * 14.0;
    oy = Math.sin(TAU * t / 1.7) * 2.5;
  }} else if (phys === 'hover') {{
    oy = -10 * (0.5 - 0.5 * Math.cos(TAU * t / 2.7));
    rot = Math.sin(TAU * t / 4.0) * 4.2;
    wingFlap = Math.sin(TAU * t / 1.6) * 11.0;
  }} else if (phys === 'water') {{
    oy = Math.sin(TAU * t / 2.1) * 7.8;
    rot = Math.sin(TAU * t / 3.2) * 5.2;
    headRot += Math.sin(TAU * t / 2.8) * 6.5;
  }} else if (phys === 'keycap') {{
    const b = 0.5 - 0.5 * Math.cos(TAU * t / 2.8);
    oy = b * 4.5;
  }} else {{
    const b = 0.5 - 0.5 * Math.cos(TAU * t / 3.1);
    oy = -5.5 * b; sx = 1 - 0.016 * b; sy = 1 + 0.032 * b;
    rot = Math.sin(TAU * t / 5.2) * 2.4;
    armL = Math.sin(TAU * t / 3.1) * 4.5;
    armR = -Math.sin(TAU * t / 3.1) * 4.5;
    wingFlap = Math.sin(TAU * t / 2.2) * 7.5;
    ballDy = -Math.abs(Math.sin(TAU * t / 2.2)) * 7;
    ballSpin = t * 40;
  }}

  switch (slug) {{
    case 'idle': break;
    case 'listening': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 2.0);
      oy -= 5 * p; sx = 1.02 + 0.02 * p; sy = 1.02 + 0.02 * p; rot += 3.5;
      headRot = 9 + Math.sin(TAU * t / 2.8) * 4; headDy = -3 * p; accDy = -4 * p; wingFlap = 8 * p;
      break;
    }}
    case 'thinking':
    case 'dots': {{
      const s = Math.sin(TAU * t / 2.0);
      rot = s * 6.5; oy -= 5 * Math.abs(s);
      headRot = -12 + s * 8; headDy = -2; armL = -10 + s * 6; armR = 6; accRot = s * 6; wingFlap = s * 9;
      break;
    }}
    case 'streaming': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.68);
      const w = Math.sin(TAU * t / 1.5);
      oy -= 9 * p; sx = 1 - 0.03 * p; sy = 1 + 0.05 * p; rot = w * 4.5;
      headRot = w * 8; headDy = -5 * p; armL = -12 * p; armR = 12 * p; lidPop = 8 * p; wingFlap = 16 * p;
      break;
    }}
    case 'searching':
    case 'radar': {{
      const s = Math.sin(TAU * t / 2.1);
      ox = s * 10; rot = s * 6; headRot = s * 14; armR = -12 * Math.abs(s); accRot = s * 7; wingFlap = s * 12;
      break;
    }}
    case 'reading': {{
      const u = (t % 2.1) / 2.1;
      const sc = u < 0.78 ? -1 + 2 * smooth01(u / 0.78) : 1 - 2 * smooth01((u - 0.78) / 0.22);
      ox = sc * 9; rot = sc * 4.5; headRot = sc * 12; headDy = 5; oy += 2.5 * Math.sin(t * 9);
      break;
    }}
    case 'working': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.65);
      const sw = Math.sin(TAU * t / 0.65);
      if (phys === 'keycap') {{
        const hit = smoothBump((t % 0.50) / 0.50, 0, 0.45);
        oy = 20 * hit; sx = 1 + 0.04 * hit; sy = 1 - 0.05 * hit;
      }} else {{
        ox = 8 * p; oy -= 14 * p; sx = 1.04 - 0.07 * p; sy = 0.96 + 0.08 * p; rot = 6.5 * p;
        headRot = 7 + sw * 5; headDy = -4 * p;
        armL = sw * 22; armR = -sw * 22; legL = -sw * 14; legR = sw * 14;
        ballDy = -Math.abs(sw) * 24; ballSpin = t * 320; lidPop = 13 * p; wingFlap = sw * 22;
      }}
      break;
    }}
    case 'coding': {{
      const tap = Math.abs(Math.sin(TAU * t / 0.42));
      const sw = Math.sin(TAU * t / 1.4);
      if (phys === 'keycap') {{
        oy = 18 * tap; sx = 1 + 0.03 * tap; sy = 1 - 0.04 * tap; rot = sw * 2.5;
      }} else {{
        ox = sw * 6; oy -= 9 * tap; sx = 1.04 - 0.05 * tap; sy = 0.96 + 0.06 * tap; rot = sw * 4.5;
        headRot = sw * 7; headDy = 4 - 4 * tap;
        armL = 12 * Math.sin(TAU * t / 0.42); armR = -12 * Math.sin(TAU * t / 0.42);
        lidPop = 10 * tap; wingFlap = 15 * tap;
      }}
      break;
    }}
    case 'running': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.72);
      const sw = Math.sin(TAU * t / 0.72);
      oy -= 12 * p; sx = 1 - 0.035 * p; sy = 1 + 0.055 * p; rot = sw * 5.5;
      armL = sw * 24; armR = -sw * 24; legL = -sw * 16; legR = sw * 16;
      ballDy = -Math.abs(sw) * 20; ballSpin = t * 280; lidPop = 11 * p; wingFlap = sw * 24;
      break;
    }}
    case 'computing': {{
      const s = Math.sin(TAU * t / 1.8);
      ox = s * 6; oy -= 5 * Math.abs(s); rot = s * 4.5; headRot = -s * 9; accRot = -s * 5;
      break;
    }}
    case 'controlling': {{
      const gx = Math.sin(TAU * t / 1.8), gy = Math.cos(TAU * t / 1.3);
      ox = gx * 12; oy = gy * 8 - 5; rot = gx * 6.5; headRot = gx * 10; armL = gx * 14; armR = -gx * 14;
      break;
    }}
    case 'waiting':
    case 'orbit': {{
      const f = Math.sin(TAU * t / 2.3);
      oy -= 7 * f; rot = 3.5 * Math.cos(TAU * t / 2.3); headRot = Math.sin(TAU * t / 3.4) * 8;
      break;
    }}
    case 'blocked':
    case 'confused': {{
      const u = (t % 1.9) / 1.9;
      const sh = u < 0.60 ? Math.sin(u / 0.60 * TAU * 2) * (1 - u / 0.60 * 0.55) : 0;
      ox = sh * 14; rot = sh * 9; headRot = sh * 18; armL = -10; armR = 14 * sh; accRot = sh * 11;
      break;
    }}
    case 'finished':
    case 'happy':
    case 'excited': {{
      const cyc = slug === 'excited' ? 1.12 : 1.70;
      const u = (t % cyc) / cyc;
      const hop = u < 0.36 ? Math.sin(Math.PI * u / 0.36) : (u < 0.66 ? 0.56 * Math.sin(Math.PI * (u - 0.36) / 0.30) : 0);
      const sq = smoothBump(u, 0, 0.12) + smoothBump(u, 0.32, 0.42);
      const amp = slug === 'excited' ? 34 : 25;
      oy = -amp * hop; sx = 1 + 0.095 * sq - 0.07 * hop; sy = 1 - 0.105 * sq + 0.095 * hop;
      rot = Math.sin(TAU * u) * (slug === 'excited' ? 9.5 : 5.5);
      headRot = -Math.sin(TAU * u) * 10; headDy = -10 * hop;
      armL = 24 * hop; armR = -24 * hop; wingFlap = 24 * hop;
      ballDy = -36 * hop; ballSpin = t * 240; lidPop = 22 * hop; accDy = -12 * hop;
      break;
    }}
    case 'laughing': {{
      const g = Math.abs(Math.sin(TAU * t / 0.32));
      oy = -11 * g; sx = 1.08 - 0.10 * g; sy = 0.92 + 0.12 * g; rot = 5.5 * Math.sin(TAU * t / 0.64);
      headRot = -9 * Math.sin(TAU * t / 0.64); headDy = -7 * g;
      armL = 16 * g; armR = -16 * g; lidPop = 20 * g; wingFlap = 18 * g; accDy = -10 * g;
      break;
    }}
    case 'proud':
    case 'logo': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.2);
      oy = -11 - 5 * s; sx = 1.04 + 0.02 * s; sy = 1.06 + 0.03 * s;
      headRot = Math.sin(TAU * t / 4.4) * 6; headDy = -6 * s; armL = -8; armR = 8; wingFlap = 12 * s;
      break;
    }}
    case 'curious': {{
      const side = Math.sin(TAU * t / 3.2);
      ox = side * 11; rot = side * 11; sx = 1.04; sy = 1.04; headRot = side * 16; accRot = side * 8;
      break;
    }}
    case 'playful':
    case 'showcase': {{
      const u = (t % 3.1) / 3.1;
      if (u < 0.25) {{ const a = Math.sin(Math.PI * u / 0.25); ox = -16 * a; oy = -8 * a; rot = -11 * a; headRot = -14 * a; armL = 18 * a; wingFlap = 20 * a; }}
      else if (u < 0.50) {{ const a = Math.sin(Math.PI * (u - 0.25) / 0.25); ox = 16 * a; oy = -8 * a; rot = 11 * a; headRot = 14 * a; armR = -18 * a; wingFlap = -20 * a; }}
      else {{ const a = Math.sin(Math.PI * (u - 0.50) / 0.50); oy = -30 * a; sx = 1 - 0.06 * a; sy = 1 + 0.09 * a; rot = 9 * Math.sin(TAU * (u - 0.5) * 2); headDy = -10 * a; lidPop = 20 * a; ballDy = -34 * a; wingFlap = 26 * a; }}
      break;
    }}
    case 'shy': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.7);
      ox = -9 * s; oy = 5 * s; sx = 0.95; sy = 0.95; rot = -8 * s; headRot = -12 * s; headDy = 5 * s; armL = -10 * s; armR = 10 * s;
      break;
    }}
    case 'surprised': {{
      const u = (t % 1.65) / 1.65;
      const pop = u < 0.34 ? Math.sin(Math.PI * u / 0.34) : 0.12 * Math.sin(TAU * u);
      oy = -28 * pop; sx = 1 - 0.08 * pop; sy = 1 + 0.13 * pop; headDy = -11 * pop; armL = 22 * pop; armR = -22 * pop; lidPop = 26 * pop; wingFlap = 28 * pop;
      break;
    }}
    case 'suspicious': {{
      const s = Math.sin(TAU * t / 2.7);
      ox = s * 8; oy = 6; sx = 1.06; sy = 0.93; rot = -4 * s; headRot = s * 10; headDy = 4;
      break;
    }}
    case 'angry':
    case 'alerting': {{
      const v = Math.sin(TAU * t * 12);
      ox = v * 6.5; oy = 4; sx = 1.06; sy = 0.94; rot = v * 4.5; headRot = -v * 8; lidPop = 12 * Math.abs(v); accRot = -v * 7;
      break;
    }}
    case 'failed': {{
      const u = (t % 2.1) / 2.1;
      if (u < 0.34) {{
        const sh = Math.sin(u / 0.34 * TAU * 2.5) * (1 - u / 0.34);
        ox = sh * 16; rot = sh * 8.5; headRot = sh * 16; armL = sh * 16; armR = sh * 16;
      }} else {{
        oy = 13; sx = 1.04; sy = 0.93; rot = -6.5; headRot = -16; headDy = 10; armL = -14; armR = 14;
      }}
      break;
    }}
    case 'sad': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
      oy = 14 + 4 * s; sx = 1.02; sy = 0.93; rot = -6.5; headRot = -14; headDy = 10 + 3 * s; armL = -12; armR = 12;
      break;
    }}
    case 'sleeping':
    case 'powering-down': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 4.6);
      oy = 10 + 3 * b; sx = 1.025 + 0.015 * b; sy = 0.95 - 0.02 * b; rot = 5; headRot = 12 + 4 * b; headDy = 7 + 3 * b; wingFlap = -6;
      break;
    }}
    case 'drowsy': {{
      const n = 0.5 - 0.5 * Math.cos(TAU * t / 2.4);
      oy = 7 + 10 * n; rot = 8 * Math.sin(TAU * t / 3.0); headRot = 14 * n; headDy = 9 * n;
      break;
    }}
    case 'bored': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 4.0);
      ox = -7; oy = 8 + 3 * s; sx = 1.03; sy = 0.95; rot = -8; headRot = -10;
      break;
    }}
    case 'scared': {{
      const sh = Math.sin(TAU * t * 13);
      ox = -9 + sh * 4; oy = 8; sx = 0.90; sy = 0.90; rot = -5 + sh * 2.5; headRot = -8 + sh * 6; armL = 12; armR = -12;
      break;
    }}
    case 'celebrate': {{
      const u = (t % 2.1) / 2.1;
      const hop = Math.abs(Math.sin(TAU * u));
      oy = -30 * hop; sx = 0.94 + 0.09 * (1 - hop); sy = 1.09 * hop + 0.94 * (1 - hop);
      rot = 11 * Math.sin(TAU * u); headRot = -12 * Math.sin(TAU * u); headDy = -12 * hop;
      armL = 26 * hop; armR = -26 * hop; wingFlap = 28 * hop;
      ballDy = -40 * hop; ballSpin = t * 340; lidPop = 24 * hop; accDy = -14 * hop;
      break;
    }}
    case 'approving': {{
      const u = (t % 1.35) / 1.35;
      const nod = u < 0.72 ? Math.sin(u / 0.72 * TAU * 2) : 0;
      oy = 9 * nod; sx = 1 + 0.035 * Math.abs(nod); sy = 1 - 0.035 * Math.abs(nod);
      headDy = 12 * nod; headRot = 6 * nod; accDy = 7 * nod;
      break;
    }}
    case 'waking': {{
      const u = (t % 1.6) / 1.6;
      const st = Math.sin(Math.PI * Math.min(1, u / 0.65));
      oy = -22 * st; sx = 1 - 0.08 * st; sy = 1 + 0.14 * st; headDy = -10 * st; armL = 20 * st; armR = -20 * st; lidPop = 18 * st; wingFlap = 24 * st;
      break;
    }}
    case 'humming': {{
      const s = Math.sin(TAU * t / 1.7);
      ox = s * 10; oy = -7 * Math.abs(s); rot = s * 8; headRot = s * 12; armL = s * 10; armR = s * 10; wingFlap = s * 14;
      break;
    }}
    case 'notifying': {{
      const u = (t % 1.5) / 1.5;
      const pop = u < 0.45 ? Math.sin(Math.PI * u / 0.45) : 0;
      const ring = u < 0.45 ? Math.sin(u * 38) * 9 * pop : 0;
      oy = -22 * pop; rot = ring; headRot = -ring * 1.2; lidPop = 18 * pop; wingFlap = 22 * pop;
      break;
    }}
    case 'dragging': {{
      const s = Math.sin(TAU * t / 1.8);
      ox = s * 14; oy = -24 + Math.cos(TAU * t / 1.8) * 6; rot = -s * 12; headRot = s * 9; legL = s * 14; legR = s * 14;
      break;
    }}
    case 'turntable': {{
      const a = TAU * ((t % 4.0) / 4.0);
      ox = Math.sin(a) * 14; oy = Math.cos(a) * 6 - 6; rot = Math.sin(a) * 6;
      headRot = Math.cos(a) * 8; accRot = Math.cos(a) * 6;
      break;
    }}
  }}
  return {{ ox, oy, sx, sy, rot, accDy, accRot, headRot, headDy, armL, armR, legL, legR, ballDy, ballSpin, lidPop, tasselRot, wingFlap }};
}}

/* Multi-Joint Tactile Spring Puppet with Grab/Fling, Press-Hold Keycap, Organic Blinks & Micro-Life */
class PuppetBot {{
  constructor(slug, phase = 0) {{
    this.slug = slug;
    this.t = phase;
    this.stT = phase;
    this.vis = true;
    this.acc = 0;
    this.pokes = [];
    this.bursts = [];
    this.gx = 0; this.gy = 0; this.gHeld = false;

    // Tactile direct manipulation state (grab, stretch, pendulum swing, keycap press-hold!)
    this.dragging = false;
    this.dragX = 0;
    this.dragY = 0;
    this.keyHeld = false;

    // Organic idle micro-life
    this.blinkT = -1;
    this.nextBlink = 1.4 + ((phase * 7.1) % 3.0);
    this.doubleBlink = false;
    this.microGlanceTarget = 0;
    this.nextMicro = 2.6 + ((phase * 5.3) % 3.2);

    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    // Slightly underdamped (zeta=0.68..0.78) on primary body & pendulum for organic bouncy fling!
    this.spX = new Spring(0, 14, 0.72);
    this.spY = new Spring(0, 14, 0.72);
    this.spSx = new Spring(1, 16, 0.80);
    this.spSy = new Spring(1, 16, 0.80);
    this.spRot = new Spring(0, 12, 0.56);
    this.spAccY = new Spring(0, 9.5, 0.72);
    this.spAccR = new Spring(0, 9.0, 0.65);
    this.spHeadR = new Spring(0, 11.5, 0.78);
    this.spHeadY = new Spring(0, 12.5, 0.82);
    this.spArmL = new Spring(0, 12, 0.80);
    this.spArmR = new Spring(0, 12, 0.80);
    this.spLegL = new Spring(0, 13, 0.85);
    this.spLegR = new Spring(0, 13, 0.85);
    this.spBallY = new Spring(0, 11, 0.72);
    this.spLid = new Spring(0, 10, 0.68);
    this.spTassel = new Spring(0, 7.2, 0.44);
    this.spWing = new Spring(0, 13, 0.75);
    this.spKey = new Spring(0, 26, 0.78);
    this.spGlance = new Spring(0, 6.5, 0.95);
    this.spMorph = new Spring(ex.morph ? 1 : 0, 13, 1.0);
    this.spGray = new Spring(ex.gray ? 1 : 0, 9, 1.0);
    this.spGx = new Spring(0, 11, 0.92);
    this.spGy = new Spring(0, 11, 0.92);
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

  blink() {{
    if (curReduceMotion) return;
    this.blinkT = 0;
  }}

  poke(kind, wp) {{
    if (curReduceMotion) return;
    if (kind === 'blink') {{ this.blink(); return; }}
    const dur = kind === 'sprint' ? 0.85 : kind === 'celebrate' ? 0.95 : kind === 'nod' ? 0.55 : 0.65;
    this.pokes.push({{ kind, t: 0, dur }});
    this.bursts.push({{ t: 0, dur: 0.95, kind }});
    this.blink();
    if (wp) playWorldSfx(wp.sfx, kind);
  }}

  startGrab(wp) {{
    if (curReduceMotion) return;
    this.dragging = true;
    this.dragX = 0; this.dragY = 0;
    if (wp && wp.phys === 'keycap') {{
      this.keyHeld = true;
      this.bursts.push({{ t: 0, dur: 0.65, kind: 'press' }});
      playWorldSfx('keycap', 'down');
    }}
  }}

  moveGrab(dx, dy) {{
    if (!this.dragging || curReduceMotion) return;
    this.dragX = clamp(dx, -1.25, 1.25);
    this.dragY = clamp(dy, -1.25, 1.25);
  }}

  releaseGrab(vx, vy, wp, wasTap) {{
    const wasKey = this.keyHeld;
    this.dragging = false;
    this.dragX = 0; this.dragY = 0;
    this.keyHeld = false;
    if (curReduceMotion) return;

    if (wasKey) {{
      this.spKey.vel = -9.5;
      this.bursts.push({{ t: 0, dur: 0.85, kind: 'bounce' }});
      playWorldSfx('keycap', 'up');
      return;
    }}
    if (wasTap) {{
      this.poke('bounce', wp);
      return;
    }}
    // Real physical fling impulse!
    if (wp && wp.phys === 'pendulum') {{
      this.spRot.vel += clamp(-vx * 0.42, -260, 260);
      this.spTassel.vel += clamp(vx * 0.36, -210, 210);
    }} else {{
      this.spX.vel += clamp(vx * 0.34, -220, 220);
      this.spY.vel += clamp(vy * 0.34, -220, 220);
      this.spRot.vel += clamp(vx * 0.14, -100, 100);
      this.spLid.vel += 95;
      this.spBallY.vel -= 140;
      this.spWing.vel += 140;
    }}
    this.bursts.push({{ t: 0, dur: 0.95, kind: 'fling' }});
    this.blink();
    if (wp) playWorldSfx(wp.sfx, 'fling');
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
      this.pokes.length = 0; this.bursts.length = 0; this.blinkT = -1; this.dragging = false; this.keyHeld = false;
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      this.activeMorph = ex.morph || null;
      return;
    }}

    // Natural blinking with occasional realistic double-blink
    if (this.blinkT >= 0) {{
      this.blinkT += dt;
      if (this.blinkT >= 0.22) {{
        if (this.doubleBlink) {{ this.doubleBlink = false; this.blinkT = 0; }}
        else this.blinkT = -1;
      }}
    }} else if (this.slug !== 'sleeping' && this.slug !== 'drowsy') {{
      this.nextBlink -= dt;
      if (this.nextBlink <= 0) {{
        this.blinkT = 0;
        this.doubleBlink = Math.random() < 0.22;
        this.nextBlink = 2.4 + Math.random() * 3.4;
      }}
    }}

    // Autonomous organic micro-glances in idle
    this.nextMicro -= dt;
    if (this.nextMicro <= 0) {{
      this.microGlanceTarget = (this.slug === 'idle') ? ((Math.random() - 0.5) * 2.0) : 0;
      this.nextMicro = 2.6 + Math.random() * 3.0;
    }}
    this.spGlance.t = this.gHeld ? 0 : this.microGlanceTarget;
    this.spGlance.step(dt);

    for (let i = this.pokes.length - 1; i >= 0; i--) {{
      this.pokes[i].t += dt;
      if (this.pokes[i].t >= this.pokes[i].dur) this.pokes.splice(i, 1);
    }}
    for (let i = this.bursts.length - 1; i >= 0; i--) {{
      this.bursts[i].t += dt;
      if (this.bursts[i].t >= this.bursts[i].dur) this.bursts.splice(i, 1);
    }}

    const p = evaluateArticulatedPose(this.slug, this.stT, phys, this.spGlance.v);
    let tx = p.ox, ty = p.oy, tsx = p.sx, tsy = p.sy, trot = p.rot;
    let theadR = p.headRot, twing = p.wingFlap;

    // Live tactile grab deformation!
    if (this.dragging) {{
      if (phys === 'pendulum') {{
        trot = -this.dragX * 38;
        ty = Math.abs(this.dragX) * 8 + this.dragY * 14;
      }} else if (phys === 'keycap') {{
        trot = this.dragX * 4;
      }} else {{
        tx = this.dragX * 46;
        ty = this.dragY * 40;
        trot = this.dragX * 16;
        const stretch = clamp(-this.dragY * 0.14, -0.11, 0.14);
        tsx = clamp(1 - stretch * 0.65, 0.87, 1.15);
        tsy = clamp(1 + stretch, 0.87, 1.16);
        theadR = this.dragX * 18;
        twing = -this.dragY * 26;
      }}
    }}

    this.spKey.t = this.keyHeld ? 1.0 : 0.0;
    this.spX.t = tx; this.spY.t = ty; this.spSx.t = tsx; this.spSy.t = tsy;
    this.spRot.t = trot;
    this.spAccY.t = p.accDy - this.spY.vel * 0.045;
    this.spAccR.t = p.accRot - this.spX.vel * 0.055;
    this.spHeadR.t = theadR + (this.gHeld && !this.dragging ? this.gx * 13 : 0);
    this.spHeadY.t = p.headDy + (this.gHeld && !this.dragging ? this.gy * 6 : 0);
    this.spArmL.t = p.armL; this.spArmR.t = p.armR;
    this.spLegL.t = p.legL; this.spLegR.t = p.legR;
    this.spBallY.t = p.ballDy;
    this.spLid.t = p.lidPop + Math.max(0, -this.spY.vel * 0.09);
    this.spTassel.t = p.tasselRot - this.spRot.vel * 0.16;
    this.spWing.t = twing;
    this.spMorph.t = ex.morph ? 1 : 0;
    this.spGray.t = ex.gray ? 1 : 0;
    this.spGx.t = this.gHeld ? this.gx : this.spGlance.v * 0.35;
    this.spGy.t = this.gHeld ? this.gy : 0;

    // Lower pendulum angular damping slightly for natural multi-swing arc
    this.spRot.zeta = (phys === 'pendulum' && !this.dragging) ? 0.24 : 0.64;

    this.spX.step(dt); this.spY.step(dt); this.spSx.step(dt); this.spSy.step(dt);
    this.spRot.step(dt); this.spAccY.step(dt); this.spAccR.step(dt);
    this.spHeadR.step(dt); this.spHeadY.step(dt);
    this.spArmL.step(dt); this.spArmR.step(dt);
    this.spLegL.step(dt); this.spLegR.step(dt);
    this.spBallY.step(dt); this.spLid.step(dt); this.spTassel.step(dt);
    this.spWing.step(dt); this.spKey.step(dt);
    this.spMorph.step(dt); this.spGray.step(dt); this.spGx.step(dt); this.spGy.step(dt);

    if (!ex.morph && this.spMorph.v < 0.01) this.activeMorph = null;
    else if (ex.morph) this.activeMorph = ex.morph;
  }}

  frame(phys, disabled = false) {{
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    let blinkAmt = 0;
    if (this.blinkT >= 0) {{
      const u = this.blinkT / 0.22;
      blinkAmt = u < 0.42 ? smooth01(u / 0.42) : (u < 0.56 ? 1 : 1 - smooth01((u - 0.56) / 0.44));
    }}
    if (curReduceMotion) {{
      return {{ ex, t: this.t, ox: 0, oy: 0, sx: 1, sy: 1, rot: 0, accDy: 0, accRot: 0, headRot: 0, headDy: 0, armL: 0, armR: 0, legL: 0, legR: 0, ballDy: 0, ballSpin: 0, lidPop: 0, tasselRot: 0, wingFlap: 0, keyPress: 0, blinkAmt: 0, m: ex.morph ? 1 : 0, morph: ex.morph, alpha: disabled ? 0.40 : (ex.gray ? 0.72 : 1), gray: ex.gray ? 1 : 0, gx: 0, gy: 0, bursts: [] }};
    }}
    let pox = 0, poy = 0, psx = 1, psy = 1, prot = 0, paccY = 0, pHeadR = 0, pArm = 0, pBall = 0, pLid = 0, pWing = 0;
    for (const pk of this.pokes) {{
      const u = clamp(pk.t / pk.dur, 0, 1);
      if (pk.kind === 'bounce') {{
        if (phys === 'keycap') {{
          const press = smoothBump(u, 0, 0.35), reb = smoothBump(u, 0.35, 0.78);
          poy += 26 * press - 10 * reb; psx *= 1 + 0.04 * press; psy *= 1 - 0.06 * press + 0.04 * reb;
        }} else if (phys === 'pendulum') {{
          prot += Math.sin(u * TAU * 1.5) * 24 * (1 - u * 0.45); paccY -= 12 * Math.sin(Math.PI * u);
        }} else {{
          const sq = smoothBump(u, 0, 0.18) + smoothBump(u, 0.80, 1);
          const st = smoothBump(u, 0.18, 0.80);
          const hop = Math.sin(Math.PI * clamp((u - 0.12) / 0.74, 0, 1));
          poy -= 46 * hop; psx *= 1 + 0.11 * sq - 0.06 * st; psy *= 1 - 0.12 * sq + 0.09 * st;
          paccY -= 16 * hop; pArm += 24 * hop; pBall -= 48 * hop; pLid += 28 * hop; pWing += 30 * hop;
        }}
      }} else if (pk.kind === 'sprint') {{
        const s = Math.sin(Math.PI * u);
        pox += 18 * Math.sin(TAU * u); poy -= 14 * s; prot += 12 * Math.sin(TAU * u);
        pArm += 26 * Math.sin(TAU * u * 2); pBall -= 24 * s; pWing += 28 * Math.sin(TAU * u * 2);
      }} else if (pk.kind === 'celebrate') {{
        const h1 = u < 0.48 ? Math.sin(Math.PI * u / 0.48) : 0.6 * Math.sin(Math.PI * (u - 0.48) / 0.52);
        poy -= 48 * h1; prot += Math.sin(TAU * u * 2) * 14; pHeadR -= Math.sin(TAU * u * 2) * 12;
        psx *= 1 - 0.07 * h1; psy *= 1 + 0.10 * h1; paccY -= 18 * h1; pArm += 32 * h1; pBall -= 54 * h1; pLid += 30 * h1; pWing += 34 * h1;
      }} else if (pk.kind === 'nod') {{
        const nd = Math.sin(TAU * u * 2) * (1 - 0.3 * u);
        poy += 10 * nd; paccY += 10 * nd; pHeadR += 9 * nd;
      }}
    }}

    const m = clamp(this.spMorph.v, 0, 1);
    const blend = 1 - 0.55 * m;
    const gx = this.spGx.v, gy = this.spGy.v;
    const keyPress = clamp(this.spKey.v, -0.25, 1.15);
    const keySinkY = phys === 'keycap' ? keyPress * 26 : 0;

    return {{
      ex, t: this.t,
      ox: (this.spX.v + pox) * blend,
      oy: (this.spY.v + poy + keySinkY) * blend,
      sx: clamp(this.spSx.v * psx * (1 + (phys === 'keycap' ? -0.025 * keyPress : 0)), 0.86, 1.16),
      sy: clamp(this.spSy.v * psy * (1 + (phys === 'keycap' ? -0.045 * keyPress : 0)), 0.86, 1.18),
      rot: (this.spRot.v + prot) * blend,
      accDy: (this.spAccY.v + paccY) * blend,
      accRot: this.spAccR.v * blend,
      headRot: (this.spHeadR.v + pHeadR) * blend,
      headDy: this.spHeadY.v * blend,
      armL: (this.spArmL.v + pArm) * blend,
      armR: (this.spArmR.v - pArm) * blend,
      legL: this.spLegL.v * blend,
      legR: this.spLegR.v * blend,
      ballDy: (this.spBallY.v + pBall) * blend,
      ballSpin: this.t * (this.slug === 'working' || this.slug === 'running' ? 320 : 55),
      lidPop: Math.max(0, (this.spLid.v + pLid) * blend),
      tasselRot: this.spTassel.v * blend,
      wingFlap: (this.spWing.v + pWing) * blend,
      keyPress, blinkAmt, m, morph: this.activeMorph,
      alpha: disabled ? 0.40 : (this.slug === 'powering-down' ? 0.52 + 0.20 * Math.cos(this.stT * 2.2) : (this.slug === 'sleeping' ? 0.78 : 1)),
      gray: clamp(this.spGray.v, 0, 1),
      gx, gy, bursts: this.bursts,
    }};
  }}
}}

/* Apply Independent Multi-Joint Spring Transforms + Dynamic Material Specular Sheen to REAL inline SVG! */
function applyRigToSvg(rig, f, wp, isHero) {{
  if (!rig) return;
  const pv = wp.pivotY;
  const gx = f.gx, gy = f.gy;
  const morphShrink = 1 - 0.34 * f.m;
  const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
  const morphShiftY = bottomMorph ? -32 * f.m : 0;

  // Dynamic directional 3D studio drop-shadow shifting opposite cursor light!
  rig.svg.style.opacity = f.alpha.toFixed(3);
  const filt = [];
  if (f.gray > 0.06) filt.push(`grayscale(${{Math.round(f.gray * 92)}}%)`);
  if (isHero && f.m < 0.7) {{
    const shX = (-gx * 9).toFixed(1);
    const shY = (10 - gy * 4 - f.oy * 0.12).toFixed(1);
    const shCol = wp.fx === 'neon' ? `${{wp.fxColor}}66` : (DARK ? 'rgba(0,0,0,0.54)' : 'rgba(15,23,42,0.22)');
    filt.push(`drop-shadow(${{shX}}px ${{shY}}px ${{wp.fx === 'neon' ? 15 : 11}}px ${{shCol}})`);
  }}
  rig.svg.style.filter = filt.join(' ');

  // 1. BASE grounded firmly on floor (keycap outer bevel stays firmly planted!)
  const bx = gx * 3.5 * (1 - f.m), by = gy * 2.5 * (1 - f.m) + morphShiftY;
  rig.gBase.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) translate(${{bx.toFixed(2)}},${{by.toFixed(2)}})`);

  // 2. TORSO (#body, #jersey, #pattern, #number)
  const tx = f.ox + gx * 10 * (1 - f.m);
  const ty = f.oy + gy * 8 * (1 - f.m) + morphShiftY;
  const tRot = f.rot + gx * 3.5 * (1 - f.m);
  rig.gTorso.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) ` +
    `translate(${{(256 + tx).toFixed(2)}},${{(pv + ty).toFixed(2)}}) ` +
    `rotate(${{tRot.toFixed(2)}}) scale(${{f.sx.toFixed(4)}},${{f.sy.toFixed(4)}}) translate(-256,${{(-pv).toFixed(2)}})`);

  // 3. ACCESSORY (#accessory) with secondary spring lag
  const ax = tx + gx * 7.5 * (1 - f.m);
  const ay = ty + f.accDy + gy * 6 * (1 - f.m);
  const aRot = tRot + f.accRot;
  rig.gAcc.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) ` +
    `translate(${{(256 + ax).toFixed(2)}},${{(pv + ay).toFixed(2)}}) ` +
    `rotate(${{aRot.toFixed(2)}}) scale(${{f.sx.toFixed(4)}},${{f.sy.toFixed(4)}}) translate(-256,${{(-pv).toFixed(2)}})`);

  // 4. DETAIL (#detail)
  const dx = f.ox * 1.15 + gx * 16 * (1 - f.m);
  const dy = f.oy * 1.15 + gy * 12 * (1 - f.m) + morphShiftY;
  rig.gDet.setAttribute('transform',
    `translate(256,256) scale(${{morphShrink.toFixed(4)}}) translate(-256,-256) translate(${{dx.toFixed(2)}},${{dy.toFixed(2)}})`);

  // 5. INDEPENDENT ARTICULATED SUB-JOINTS!
  if (rig.headEl) {{
    rig.headEl.setAttribute('transform',
      `translate(${{(gx * 4.5).toFixed(2)}},${{f.headDy.toFixed(2)}}) rotate(${{f.headRot.toFixed(2)}} ${{rig.headPx}} ${{rig.headPy}})`);
  }}
  if (rig.armL) rig.armL.setAttribute('transform', `rotate(${{f.armL.toFixed(2)}} 202 226)`);
  if (rig.armR) rig.armR.setAttribute('transform', `rotate(${{f.armR.toFixed(2)}} 310 226)`);
  if (rig.legL) rig.legL.setAttribute('transform', `rotate(${{f.legL.toFixed(2)}} 232 336)`);
  if (rig.legR) rig.legR.setAttribute('transform', `rotate(${{f.legR.toFixed(2)}} 280 336)`);
  if (rig.ballEl) {{
    rig.ballEl.setAttribute('transform',
      `translate(0,${{f.ballDy.toFixed(2)}}) rotate(${{(f.ballSpin % 360).toFixed(1)}} ${{rig.ballPx}} ${{rig.ballPy}})`);
  }}
  if (rig.lidG) {{
    const lr = Math.sin(f.t * 14) * Math.min(11, f.lidPop * 0.48);
    rig.lidG.setAttribute('transform', `translate(0,${{(-f.lidPop).toFixed(2)}}) rotate(${{lr.toFixed(2)}} ${{rig.lidPx}} ${{rig.lidPy}})`);
  }}
  if (rig.tasselG) {{
    rig.tasselG.setAttribute('transform', `rotate(${{f.tasselRot.toFixed(2)}} ${{rig.tasselPx}} ${{rig.tasselPy}})`);
  }}
  if (rig.flameEl) {{
    const fl = 0.86 + 0.18 * Math.sin(f.t * 11.5) + 0.08 * Math.cos(f.t * 23);
    rig.flameEl.setAttribute('transform', `translate(256,242) scale(${{(0.94 + 0.08 * fl).toFixed(3)}},${{fl.toFixed(3)}}) translate(-256,-242)`);
    rig.flameEl.setAttribute('opacity', (0.65 + 0.35 * Math.sin(f.t * 13)).toFixed(2));
  }}
  if (rig.wingL) {{
    rig.wingL.setAttribute('transform', `rotate(${{(-f.wingFlap).toFixed(2)}} ${{rig.wingLPx}} ${{rig.wingLPy}})`);
  }}
  if (rig.wingR) {{
    rig.wingR.setAttribute('transform', `rotate(${{f.wingFlap.toFixed(2)}} ${{rig.wingRPx}} ${{rig.wingRPy}})`);
  }}
  if (rig.visorEl) {{
    const vx = gx * 7.0, vy = gy * 4.5;
    rig.visorEl.setAttribute('transform', `translate(${{vx.toFixed(2)}},${{vy.toFixed(2)}})`);
  }}
  // Real original drawn eyes blink & track cursor!
  for (const ey of rig.eyesEls) {{
    const scY = Math.max(0.08, 1 - f.blinkAmt * 0.92);
    const ex = gx * 5.2, eyOff = gy * 3.8;
    ey.el.setAttribute('transform',
      `translate(${{(ey.px + ex).toFixed(2)}},${{(ey.py + eyOff).toFixed(2)}}) scale(1,${{scY.toFixed(3)}}) translate(${{(-ey.px).toFixed(2)}},${{(-ey.py).toFixed(2)}})`);
  }}
  // Live electric circuit pulses on neon/cyber/blueprint strokes!
  if (rig.pulseEls.length) {{
    const speed = (f.ex.coreState === 'working' ? 155 : 72);
    for (const pel of rig.pulseEls) {{
      const ph = +pel.dataset.phase || 0;
      pel.setAttribute('stroke-dashoffset', (-(f.t * speed + ph)).toFixed(1));
    }}
  }}
  // 6. DYNAMIC SILHOUETTE-CLIPPED MATERIAL SPECULAR SHEEN!
  if (rig.sheenGrad && rig.sheenRect) {{
    const autoSweep = (f.ex.slug === 'proud' || f.ex.slug === 'celebrate' || f.ex.slug === 'logo' || wp.mat === 'gold')
      ? Math.sin(f.t * 1.45) * 145 : Math.sin(f.t * 0.72) * 48;
    const shiftX = gx * 135 + f.rot * 3.5 + autoSweep;
    const shiftY = gy * 95;
    rig.sheenGrad.setAttribute('x1', (60 + shiftX).toFixed(1));
    rig.sheenGrad.setAttribute('y1', (60 + shiftY).toFixed(1));
    rig.sheenGrad.setAttribute('x2', (452 + shiftX).toFixed(1));
    rig.sheenGrad.setAttribute('y2', (452 + shiftY).toFixed(1));
    rig.sheenRect.style.opacity = (1 - f.m * 0.85).toFixed(2);
  }}
}}

/* ============================================================================
 * Back Studio Environment + Ground Shadow + Front World Craft FX & HUD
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

function drawBackStageCanvas(cv, f, wp, isHero) {{
  if (!cv) return;
  const r = cv.getBoundingClientRect();
  const S = r.width || cv.clientWidth || 340;
  const px = Math.max(1, Math.round(S * RS));
  if (cv.width !== px || cv.height !== px) {{ cv.width = px; cv.height = px; }}
  const ctx = cv.getContext('2d');
  const k = px / S;
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, S, S);

  const cx = S / 2, cy = S / 2, t = f.t;
  const fxCol = wp.fxColor || solidOf();

  // 1. Interactive studio spotlight + soft rim-light halo
  if (isHero) {{
    const lx = cx + f.gx * S * 0.16, ly = S * 0.24 + f.gy * S * 0.10;
    const lg = ctx.createRadialGradient(lx, ly, S * 0.04, cx, cy, S * 0.56);
    lg.addColorStop(0, DARK ? `${{fxCol}}28` : `${{fxCol}}1A`);
    lg.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = lg;
    ctx.fillRect(0, 0, S, S);
  }}

  // 2. Dynamic Ground Contact Shadow aligned to each world's real floor plane!
  if (f.m < 0.75 && wp.phys !== 'pendulum' && wp.phys !== 'water') {{
    const jumpFactor = clamp(1 + f.oy / 140, 0.52, 1.18);
    const shW = S * (wp.phys === 'keycap' ? 0.31 : 0.26) * jumpFactor * (1 - f.m * 0.6);
    const shH = S * (wp.phys === 'keycap' ? 0.095 : 0.052) * jumpFactor;
    const shX = cx + f.ox * (S / 512) * 0.5 - f.gx * S * 0.03;
    const floorNorm = wp.phys === 'keycap' ? 0.74 : (wp.phys === 'hover' ? 0.86 : clamp(0.03 + ((wp.pivotY + 18) / 512) * 0.94, 0.74, 0.87));
    const shY = S * floorNorm;
    const sg = ctx.createRadialGradient(shX, shY, shW * 0.1, shX, shY, shW);
    sg.addColorStop(0, DARK ? 'rgba(0,0,0,0.58)' : 'rgba(15,23,42,0.20)');
    sg.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.save();
    ctx.fillStyle = sg;
    ctx.globalAlpha = f.alpha * (1 - f.m * 0.7);
    ctx.beginPath(); ctx.ellipse(shX, shY, shW, shH, 0, 0, TAU); ctx.fill();
    ctx.restore();
  }}

  // 3. World-Specific Back Stage Props!
  if (f.m < 0.65 && !(isHero && curDisabled)) {{
    const amp = 1 - f.m;
    if (wp.phys === 'keycap') {{
      // Reactive Mechanical Keyboard RGB Underglow Wave (flares when pressed!)
      const hue = (t * 95 + f.keyPress * 80) % 360;
      const boost = 0.38 + Math.max(0, f.keyPress) * 0.34;
      const rg = ctx.createRadialGradient(cx, S * 0.62, S * 0.04, cx, S * 0.62, S * (0.42 + Math.max(0, f.keyPress) * 0.08));
      rg.addColorStop(0, `hsla(${{hue}},95%,62%,${{boost.toFixed(2)}})`); rg.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = rg; ctx.globalAlpha = amp;
      ctx.beginPath(); ctx.ellipse(cx, S * 0.62, S * 0.44, S * 0.30, 0, 0, TAU); ctx.fill();
    }} else if (wp.thruster) {{
      const fl = 0.85 + 0.35 * Math.sin(t * 28) + (f.ex.coreState === 'working' ? 0.45 : 0);
      const tx = cx + f.ox * (S / 512), ty = S * 0.78 + f.oy * (S / 512);
      const fg = ctx.createLinearGradient(tx, ty, tx, ty + S * 0.20 * fl);
      fg.addColorStop(0, '#38BDF8'); fg.addColorStop(0.45, '#F59E0B'); fg.addColorStop(1, 'rgba(239,68,68,0)');
      ctx.save(); ctx.fillStyle = fg; ctx.globalAlpha = 0.90 * amp;
      ctx.beginPath(); ctx.moveTo(tx - S * 0.085, ty); ctx.quadraticCurveTo(tx, ty + S * 0.22 * fl, tx + S * 0.085, ty); ctx.fill();
      ctx.restore();
    }} else if (wp.fx === 'water') {{
      const wg = ctx.createRadialGradient(cx, S * 0.76, S * 0.04, cx, S * 0.76, S * 0.42);
      wg.addColorStop(0, 'rgba(20,184,166,0.34)'); wg.addColorStop(1, 'rgba(20,184,166,0)');
      ctx.fillStyle = wg; ctx.globalAlpha = amp;
      ctx.beginPath(); ctx.ellipse(cx, S * 0.76, S * 0.42, S * 0.12, 0, 0, TAU); ctx.fill();
    }} else if (wp.fx === 'stadium' && isHero) {{
      ctx.strokeStyle = DARK ? 'rgba(34,197,94,0.24)' : 'rgba(22,163,74,0.20)';
      ctx.lineWidth = S * 0.008; ctx.globalAlpha = amp;
      ctx.beginPath(); ctx.ellipse(cx, S * 0.85, S * 0.37, S * 0.075, 0, 0, TAU); ctx.stroke();
    }} else if (wp.fx === 'lantern') {{
      const fl = 0.82 + 0.18 * Math.sin(t * 9.5);
      const lg = ctx.createRadialGradient(cx, cy, S * 0.04, cx, cy, S * 0.48);
      lg.addColorStop(0, 'rgba(251,191,36,0.38)'); lg.addColorStop(1, 'rgba(251,191,36,0)');
      ctx.fillStyle = lg; ctx.globalAlpha = fl * amp;
      ctx.beginPath(); ctx.arc(cx, cy, S * 0.48, 0, TAU); ctx.fill();
    }}
  }}

  // 4. Evolution Lv.4/5 Golden Aura
  if (isHero && curEvo >= 4 && !curDisabled) {{
    const pulse = 0.72 + 0.28 * Math.sin(t * 2.6);
    const ag = ctx.createRadialGradient(cx, cy, S * 0.14, cx, cy, S * 0.48);
    ag.addColorStop(0, curEvo >= 5 ? 'rgba(250,204,21,0.34)' : 'rgba(250,204,21,0.18)');
    ag.addColorStop(1, 'rgba(250,204,21,0)');
    ctx.fillStyle = ag; ctx.globalAlpha = pulse;
    ctx.beginPath(); ctx.arc(cx, cy, S * 0.48, 0, TAU); ctx.fill();
  }}
}}

/* FRONT CANVAS: Organic Steam Ribbons, Translucent Foreground Lotus Pond Wave, Sumi Ink Slash, Gold Leaf & HUD */
function drawWorldAtmosphere(ctx, S, f, wp, isHero) {{
  const cx = S / 2, cy = S / 2, r = S * 0.42, t = f.t;
  const fxCol = wp.fxColor || solidOf();
  ctx.save();

  if (f.m < 0.65 && !(isHero && curDisabled)) {{
    const amp = (1 - f.m) * (isHero ? 1.0 : 0.72);
    if (wp.fx === 'steam') {{
      // Graceful organic S-curve curling steam ribbons!
      const nRib = isHero ? (f.lidPop > 6 ? 4 : 3) : 2;
      ctx.lineCap = 'round';
      for (let i = 0; i < nRib; i++) {{
        const p = (t * 0.44 + i / nRib) % 1;
        const bx = cx + (i - (nRib - 1) / 2) * S * 0.085;
        const by = cy - S * 0.18 - p * S * 0.22;
        const h = S * (0.14 + 0.06 * p);
        const sway = Math.sin(t * 3.0 + i * 1.9) * S * 0.042;
        ctx.strokeStyle = DARK ? 'rgba(241,245,249,0.42)' : 'rgba(100,116,139,0.32)';
        ctx.lineWidth = S * (0.022 - 0.010 * p);
        ctx.globalAlpha = Math.sin(Math.PI * p) * amp;
        ctx.beginPath();
        ctx.moveTo(bx, by);
        ctx.bezierCurveTo(bx - sway, by - h * 0.35, bx + sway * 1.2, by - h * 0.70, bx + sway * 0.4, by - h);
        ctx.stroke();
      }}
    }} else if (wp.fx === 'lantern') {{
      for (let i = 0; i < (isHero ? 7 : 2); i++) {{
        const p = (t * 0.44 + i / 7) % 1;
        ctx.fillStyle = i % 2 ? '#FEF08A' : '#F59E0B';
        ctx.globalAlpha = Math.sin(Math.PI * p) * amp;
        ctx.beginPath();
        ctx.arc(cx + Math.sin(p * 7 + i * 2) * S * 0.30, cy + S * 0.24 - p * S * 0.54, S * (0.011 + 0.005 * Math.sin(t * 6 + i)), 0, TAU);
        ctx.fill();
      }}
    }} else if (wp.fx === 'water') {{
      // REAL Translucent Foreground Lotus Pond Wave lapping in front of the water puppet!
      const wy = S * 0.735;
      const wg = ctx.createLinearGradient(0, wy - S * 0.02, 0, wy + S * 0.12);
      wg.addColorStop(0, 'rgba(45,212,191,0.44)');
      wg.addColorStop(0.55, 'rgba(15,118,110,0.36)');
      wg.addColorStop(1, 'rgba(15,118,110,0)');
      ctx.fillStyle = wg;
      ctx.globalAlpha = amp;
      ctx.beginPath();
      ctx.moveTo(S * 0.14, wy + S * 0.05);
      for (let x = S * 0.14; x <= S * 0.86; x += S * 0.03) {{
        const u = (x - S * 0.14) / (S * 0.72);
        const crest = Math.sin(u * TAU * 2.2 - t * 3.4) * S * 0.014 * Math.sin(Math.PI * u);
        ctx.lineTo(x, wy + crest);
      }}
      ctx.quadraticCurveTo(cx, wy + S * 0.12, S * 0.14, wy + S * 0.05);
      ctx.closePath();
      ctx.fill();

      // Sparkling white foam crest line
      ctx.strokeStyle = 'rgba(204,251,241,0.78)';
      ctx.lineWidth = S * 0.010;
      ctx.lineCap = 'round';
      ctx.beginPath();
      for (let x = S * 0.18; x <= S * 0.82; x += S * 0.03) {{
        const u = (x - S * 0.18) / (S * 0.64);
        const y = wy + Math.sin(u * TAU * 2.2 - t * 3.4) * S * 0.014 * Math.sin(Math.PI * u);
        if (x === S * 0.18) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      }}
      ctx.stroke();

      // Concentric ripples + floating pink lotus petal + reactive splash droplets
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.50 + i * 0.5) % 1;
        ctx.strokeStyle = '#5EEAD4'; ctx.lineWidth = S * 0.012;
        ctx.globalAlpha = (1 - p) * 0.62 * amp;
        ctx.beginPath(); ctx.ellipse(cx, S * 0.77, S * (0.18 + 0.24 * p), S * (0.035 + 0.038 * p), 0, 0, TAU); ctx.stroke();
      }}
      if (isHero) {{
        // Floating lotus petal
        const lx = cx + S * 0.24 + Math.sin(t * 1.4) * S * 0.04;
        const ly = S * 0.75 + Math.cos(t * 2.1) * S * 0.012;
        ctx.save(); ctx.translate(lx, ly); ctx.rotate(Math.sin(t * 1.8) * 0.25);
        ctx.fillStyle = '#F472B6'; ctx.globalAlpha = 0.85 * amp;
        ctx.beginPath(); ctx.ellipse(0, 0, S * 0.026, S * 0.012, 0, 0, TAU); ctx.fill(); ctx.restore();
      }}
      if (isHero && (f.oy < -4 || Math.abs(f.ox) > 8)) {{
        for (let i = 0; i < 5; i++) {{
          const p = (t * 1.7 + i / 5) % 1;
          ctx.fillStyle = '#CCFBF1'; ctx.globalAlpha = Math.sin(Math.PI * p) * amp;
          ctx.beginPath(); ctx.arc(cx + (i - 2) * S * 0.11, S * 0.72 - Math.sin(Math.PI * p) * S * 0.13, S * 0.013, 0, TAU); ctx.fill();
        }}
      }}
    }} else if (wp.fx === 'origami') {{
      // Crisp drifting folded paper triangles!
      const n = isHero ? 5 : 2;
      const cols = ['#FB923C', '#FACC15', '#38BDF8', '#F472B6', '#4ADE80'];
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.38 + i / n) % 1;
        const a = -Math.PI * 0.8 + i * 1.25 + t * 0.25;
        ctx.save();
        ctx.translate(cx + Math.cos(a) * r * 0.86, cy + Math.sin(a) * r * 0.86 - p * S * 0.06);
        ctx.rotate(t * 1.6 + i);
        ctx.fillStyle = cols[i % cols.length];
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.82 * amp;
        const sz = S * 0.026;
        ctx.beginPath(); ctx.moveTo(0, -sz); ctx.lineTo(sz * 0.9, sz * 0.7); ctx.lineTo(-sz * 0.9, sz * 0.7); ctx.closePath(); ctx.fill();
        ctx.restore();
      }}
    }} else if (wp.fx === 'ink') {{
      // Subtle floating calligraphic ink droplets
      const n = isHero ? 4 : 2;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.42 + i / n) % 1;
        const a = i * (TAU / n) + t * 0.45;
        ctx.fillStyle = DARK ? '#F1F5F9' : '#18181B';
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.55 * amp;
        ctx.beginPath(); ctx.arc(cx + Math.cos(a) * r * 0.84, cy + Math.sin(a) * r * 0.84, S * (0.012 + 0.008 * (i % 2)), 0, TAU); ctx.fill();
      }}
    }} else if (wp.fx === 'bubbles') {{
      for (let i = 0; i < (isHero ? 6 : 2); i++) {{
        const p = (t * 0.55 + i / 6) % 1;
        const bx = cx + Math.sin(p * 5 + i * 1.8) * S * 0.26, by = cy + S * 0.22 - p * S * 0.54;
        ctx.strokeStyle = fxCol; ctx.lineWidth = S * 0.011; ctx.globalAlpha = Math.sin(Math.PI * p) * 0.82 * amp;
        ctx.beginPath(); ctx.arc(bx, by, S * (0.016 + 0.016 * (1 - p)), 0, TAU); ctx.stroke();
      }}
    }} else if (wp.fx === 'neon' || wp.fx === 'space') {{
      const n = isHero ? 6 : 3;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.55 + i / n) % 1;
        const a = i * (TAU / n) + t * 0.35;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.85 * amp;
        drawStar4(ctx, cx + Math.cos(a) * r * (0.76 + 0.16 * p), cy + Math.sin(a) * r * (0.76 + 0.16 * p), S * 0.022, fxCol);
      }}
    }} else if (wp.fx === 'gold' || wp.fx === 'nature') {{
      const n = isHero ? 6 : 2;
      for (let i = 0; i < n; i++) {{
        const p = (t * 0.40 + i / n) % 1;
        const a = -Math.PI * 0.8 + i * 1.15 + t * 0.25;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.82 * amp;
        drawStar4(ctx, cx + Math.cos(a) * r * 0.84, cy + Math.sin(a) * r * 0.84 - p * S * 0.08, S * 0.024, i % 2 ? '#FEF08A' : fxCol);
      }}
    }} else if (wp.fx === 'music') {{
      ctx.font = `700 ${{Math.round(S * 0.078)}}px system-ui`; ctx.fillStyle = fxCol;
      for (let i = 0; i < 2; i++) {{
        const p = (t * 0.50 + i * 0.5) % 1;
        ctx.globalAlpha = Math.sin(Math.PI * p) * 0.85 * amp;
        ctx.fillText(i ? '♫' : '♪', cx + r * (0.58 + 0.14 * Math.sin(p * 4)), cy - r * (0.20 + 0.50 * p));
      }}
    }}
  }}

  // Interactive Click/Fling/Press World-Native Burst (Sumi-e Ink Slash on vo-thuat, Splash on water, RGB ring on keycap!)
  for (const b of f.bursts) {{
    const p = clamp(b.t / b.dur, 0, 1);
    if (wp.fx === 'ink') {{
      ctx.save();
      ctx.strokeStyle = DARK ? '#F8FAFC' : '#141413';
      ctx.lineWidth = S * 0.040 * (1 - p);
      ctx.lineCap = 'round';
      ctx.globalAlpha = (1 - p) * 0.90;
      ctx.beginPath();
      ctx.arc(cx, cy, S * (0.30 + 0.14 * smooth01(p)), -Math.PI * 0.85 + p * 0.6, Math.PI * 0.35 + p * 1.4);
      ctx.stroke();
      ctx.fillStyle = '#C8282E';
      for (let i = 0; i < 5; i++) {{
        const a = -0.6 + i * 0.55 + p * 0.8;
        ctx.beginPath(); ctx.arc(cx + Math.cos(a) * S * (0.28 + 0.18 * p), cy + Math.sin(a) * S * (0.28 + 0.18 * p), S * 0.015 * (1 - p), 0, TAU); ctx.fill();
      }}
      ctx.restore();
    }} else {{
      const ringCol = wp.phys === 'keycap' ? `hsl(${{(t * 160) % 360}},95%,62%)` : fxCol;
      ctx.strokeStyle = ringCol; ctx.lineWidth = S * 0.024 * (1 - p);
      ctx.globalAlpha = (1 - p) * 0.88;
      ctx.beginPath(); ctx.arc(cx, cy, S * (0.20 + 0.29 * smooth01(p)), 0, TAU); ctx.stroke();
      for (let i = 0; i < 7; i++) {{
        const a = i * (TAU / 7) + p * 0.7;
        const dist = S * (0.18 + 0.28 * smooth01(p));
        ctx.globalAlpha = (1 - p) * 0.92;
        drawStar4(ctx, cx + Math.cos(a) * dist, cy + Math.sin(a) * dist, S * 0.030 * (1 - 0.45 * p), i % 2 ? '#FACC15' : ringCol);
      }}
    }}
  }}

  // AndroidCode Compact Status HUD Badges (keeps REAL bot clearly visible inside!)
  if (f.morph && f.m > 0.02) {{
    const col = f.gray > 0.5 ? '#94A3B8' : solidOf();
    const [g0, g1] = f.gray > 0.5 ? ['#94A3B8', '#64748B'] : gradOf();
    const a = f.m, sw = S * 0.032;
    const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
    const medCy = bottomMorph ? S * 0.44 : cy;
    const medR = bottomMorph ? S * 0.27 : S * 0.29;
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
        const ang = i * (TAU / 6) + ease * 1.8, dist = r * (1.06 - 0.52 * ease);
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
        const p = (t * 0.95 + i / 3) % 1, q = f.morph === 'sending' ? p : (1 - p);
        ctx.fillStyle = g0; ctx.globalAlpha = a * Math.sin(Math.PI * p);
        ctx.beginPath(); ctx.arc(cx + r * (0.45 + 0.60 * q), cy - r * (0.45 + 0.60 * q), S * (0.036 - 0.012 * q), 0, TAU); ctx.fill();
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
      ctx.fillStyle = g0; ctx.beginPath(); ctx.arc(cx + (u - 0.5) * r * 1.35, S * 0.17 - Math.abs(Math.sin(Math.PI * u * 2)) * S * 0.08, S * 0.040, 0, TAU); ctx.fill();
    }} else if (f.morph === 'powering-down') {{
      const p = 0.5 + 0.5 * Math.cos(t * 2.1);
      ctx.strokeStyle = '#94A3B8'; ctx.lineWidth = sw * 0.8; ctx.globalAlpha = a * (0.25 + 0.45 * p);
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.94 + 0.04 * p), 0, TAU); ctx.stroke();
    }}
  }}

  // Contextual Developer & Expressive Cues
  if (f.ex.cue && f.m < 0.25 && !(isHero && curDisabled)) {{
    const col = solidOf(), [g0] = gradOf(), cue = f.ex.cue;
    if (cue === 'confetti') {{
      const cols = ['#FACC15', '#22C55E', '#3B82F6', '#FB7185', '#A855F7'];
      for (let i = 0; i < 8; i++) {{
        const p = (t * 0.74 + i / 8) % 1, ang = -Math.PI * 0.90 + i * 0.34, dist = r * (0.62 + 0.44 * p);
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
