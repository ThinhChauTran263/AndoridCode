#!/usr/bin/env python3
"""
Interactive Multi-Agent 4-Bot Cross-Reactive Squad & Deterministic FNV-1a/SplitMix64
Seed Playground JS module for `avatars/gallery.html`.

- 4-Bot Squad: mounts 4 live articulated bots from the active world running a real
  AndroidCode multi-agent pipeline (Planner · Coder · Tester · Reviewer). Clicking or
  dragging any bot causes the other 3 teammates to turn their gaze toward it and give
  a staggered sympathetic reaction wave!
- Seed Playground: bit-for-bit JS BigInt parity with `AvatarGenerator.kt` (FNV-1a 64-bit
  + SplitMix64 + role mapping + workspace `(palette, number)` collision resolution) with
  a real-time pure-vector articulated Đội Hình SVG synthesizer (zero `<text>`!) and
  one-click Kotlin `BotConfig(...)` code copy.
"""

from __future__ import annotations
import json
import doi_hinh_svg as dh


def get_squad_and_seed_js() -> str:
    palettes_json = json.dumps(
        [{"idx": i, "slug": p[0], "c1": p[1], "c2": p[2]} for i, p in enumerate(dh.PALETTES)],
        ensure_ascii=False,
    )
    bases_json = json.dumps(
        [{"idx": i, "slug": b[0], "col": b[1]} for i, b in enumerate(dh.BASES)],
        ensure_ascii=False,
    )
    digits_json = json.dumps(dh.DIGIT_PATHS, ensure_ascii=False)

    return f"""
/* ============================================================================
 * 1. Multi-Agent 4-Bot Live Squad ("Đội Hình Trực Chiến") — Cross-Bot Reactions
 * ============================================================================ */
const SQUAD_ROLES = [
  {{ id: 'planner',  label: 'Planner',  doiMember: 'tien-ve-kien-thiet', idx: 0 }},
  {{ id: 'coder',    label: 'Coder',    doiMember: 'tien-ve-canh',       idx: 1 }},
  {{ id: 'tester',   label: 'Tester',   doiMember: 'hau-ve-canh',        idx: 2 }},
  {{ id: 'reviewer', label: 'Reviewer', doiMember: 'trong-tai',          idx: 3 }},
];

const SQUAD_PIPELINE = [
  {{ name: 'Phân tích yêu cầu',    exprs: ['thinking',  'listening', 'idle',      'idle'],      log: 'planner> tách spec thành 3 task · coder lắng nghe sẵn sàng' }},
  {{ name: 'Viết mã & Refactor',   exprs: ['reading',   'coding',    'waiting',   'idle'],      log: 'coder> triển khai ArticulatedRig.kt · tester chờ build xanh' }},
  {{ name: 'Chạy Unit Test',       exprs: ['idle',      'streaming', 'running',   'searching'], log: 'tester> chạy 20 unit test Compose · reviewer soi diff PR' }},
  {{ name: 'Bắt lỗi & Vá nóng',    exprs: ['surprised', 'working',   'failed',    'alerting'],  log: 'tester> phát hiện 1 assert lệch · coder đang sửa gấp!' }},
  {{ name: 'Merge Xanh & Ăn Mừng', exprs: ['celebrate', 'finished',  'happy',     'approving'], log: 'reviewer> LGTM! Merge thành công — cả đội ăn mừng!' }},
];

const squadSlots = [];
let squadAuto = true;
let squadStageIdx = 0;
let squadTimer = 0;
let squadFocusTimer = 0;
let squadVis = true;

function initSquadUi() {{
  const grid = document.getElementById('squadGrid');
  if (!grid) return;
  const sio = new IntersectionObserver(es => {{ squadVis = es[0].isIntersecting; }}, {{ rootMargin: '140px' }});
  sio.observe(grid);

  SQUAD_ROLES.forEach((role, i) => {{
    const card = document.createElement('div');
    card.className = 'sq-card';
    card.innerHTML = `
      <div class="sq-stage" title="Bấm hoặc kéo để tương tác — đồng đội sẽ ngoái nhìn!">
        <div class="svg-layer"></div>
        <canvas class="fx-layer"></canvas>
      </div>
      <div class="sq-role">${{role.label}}</div>
      <div class="sq-state">…</div>
    `;
    grid.appendChild(card);
    const stageEl = card.querySelector('.sq-stage');
    const svgHost = card.querySelector('.svg-layer');
    const fxCv = card.querySelector('.fx-layer');
    const stateEl = card.querySelector('.sq-state');
    const bot = new PuppetBot(SQUAD_PIPELINE[0].exprs[i], i * 0.55);
    const slot = {{ i, role, card, stageEl, svgHost, fxCv, stateEl, bot, rig: null, mountedKey: '' }};
    squadSlots.push(slot);

    // Direct tap/drag interaction on each teammate triggers cross-bot gaze & nod wave!
    let gs = null;
    stageEl.addEventListener('pointerdown', e => {{
      if (e.button !== 0 && e.pointerType === 'mouse') return;
      try {{ stageEl.setPointerCapture(e.pointerId); }} catch (_) {{}}
      const r = stageEl.getBoundingClientRect();
      gs = {{ id: e.pointerId, sx: e.clientX, sy: e.clientY, px: e.clientX, py: e.clientY, pt: performance.now(), vx: 0, vy: 0, maxD: 0, w: Math.max(80, r.width) }};
      bot.startGrab(currentWorld());
      triggerCrossBotReaction(i, 'chạm tương tác');
    }});
    stageEl.addEventListener('pointermove', e => {{
      if (!gs || e.pointerId !== gs.id) return;
      const now = performance.now(), dt = Math.max(0.008, (now - gs.pt) / 1000);
      gs.vx = clamp((e.clientX - gs.px) / dt, -1200, 1200);
      gs.vy = clamp((e.clientY - gs.py) / dt, -1200, 1200);
      gs.px = e.clientX; gs.py = e.clientY; gs.pt = now;
      const dx = e.clientX - gs.sx, dy = e.clientY - gs.sy;
      gs.maxD = Math.max(gs.maxD, Math.hypot(dx, dy));
      bot.moveGrab(dx / (gs.w * 0.34), dy / (gs.w * 0.34));
    }});
    const endSq = e => {{
      if (!gs || (e && e.pointerId !== undefined && e.pointerId !== gs.id)) return;
      const st = gs; gs = null;
      bot.releaseGrab(st.vx, st.vy, currentWorld(), st.maxD < 8);
    }};
    stageEl.addEventListener('pointerup', endSq);
    stageEl.addEventListener('pointercancel', endSq);
  }});

  document.getElementById('sqAutoBtn').onclick = () => {{
    squadAuto = !squadAuto;
    const b = document.getElementById('sqAutoBtn');
    b.classList.toggle('on', squadAuto);
    b.textContent = squadAuto ? '⏸ Pipeline tự động' : '▶ Chạy Pipeline';
  }};
  document.getElementById('sqBugBtn').onclick = () => {{
    squadAuto = false;
    document.getElementById('sqAutoBtn').classList.remove('on');
    document.getElementById('sqAutoBtn').textContent = '▶ Chạy Pipeline';
    applySquadStage(3);
    squadSlots[2].bot.poke('bounce', currentWorld());
    triggerCrossBotReaction(2, 'báo lỗi test');
  }};
  document.getElementById('sqWaveBtn').onclick = () => {{
    squadAuto = false;
    document.getElementById('sqAutoBtn').classList.remove('on');
    document.getElementById('sqAutoBtn').textContent = '▶ Chạy Pipeline';
    applySquadStage(4);
    const wp = currentWorld();
    squadSlots.forEach((s, idx) => {{
      setTimeout(() => s.bot.poke('celebrate', idx === 0 ? wp : null), idx * 140);
    }});
    document.getElementById('sqLog').textContent = 'squad> Sóng ăn mừng Mexican Wave toàn đội hình 4 bot!';
  }};
}}

function triggerCrossBotReaction(srcIdx, reason) {{
  squadFocusTimer = 2.0;
  const others = [];
  squadSlots.forEach((s, j) => {{
    s.card.classList.toggle('focus', j === srcIdx);
    if (j === srcIdx) return;
    others.push(s.role.label);
    const dir = srcIdx > j ? 0.85 : -0.85;
    s.bot.setGaze(dir, -0.10);
    setTimeout(() => s.bot.poke('nod', null), Math.abs(srcIdx - j) * 85);
  }});
  const el = document.getElementById('sqLog');
  if (el) el.textContent = `squad> ${{squadSlots[srcIdx].role.label}} vừa ${{reason}} — ${{others.join(', ')}} đồng loạt ngoái nhìn & gật đầu!`;
}}

function squadMemberForSlot(slot) {{
  if (curSet.set === 'doi-hinh') {{
    return curSet.members.find(m => m.slug === slot.role.doiMember) || curSet.members[slot.i % curSet.members.length];
  }}
  return curSet.members[slot.i % curSet.members.length];
}}

function mountSquadForActiveSet() {{
  const wp = currentWorld();
  for (const s of squadSlots) {{
    const m = squadMemberForSlot(s);
    const ex = EXPR_BY_SLUG[s.bot.slug] || SPEC.expressions[0];
    const st = (curSet.set === 'doi-hinh' && !ex.morph) ? ex.coreState : 'idle';
    const k = m.poses[st] || m.poses.idle;
    s.rig = mountRiggedSvg(s.svgHost, SVG_BANK[k], curSet.set, wp, false);
    s.mountedKey = k;
  }}
  applySquadStage(squadStageIdx);
}}

function applySquadStage(idx) {{
  squadStageIdx = idx % SQUAD_PIPELINE.length;
  squadTimer = 0;
  const stg = SQUAD_PIPELINE[squadStageIdx];
  const wp = currentWorld();
  squadSlots.forEach((s, i) => {{
    const slug = stg.exprs[i];
    s.bot.setExpression(slug);
    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    s.stateEl.textContent = ex.vn;
    if (curSet.set === 'doi-hinh') {{
      const m = squadMemberForSlot(s);
      const st = ex.morph ? 'idle' : ex.coreState;
      const k = m.poses[st] || m.poses.idle;
      if (k !== s.mountedKey) {{
        s.rig = mountRiggedSvg(s.svgHost, SVG_BANK[k], curSet.set, wp, false);
        s.mountedKey = k;
      }}
    }}
  }});
  const logEl = document.getElementById('sqLog');
  if (logEl) logEl.textContent = `[${{stg.name}}] ${{stg.log}}`;
}}

function stepSquad(dt, wp) {{
  if (!squadSlots.length || !squadVis) return;
  if (squadFocusTimer > 0) {{
    squadFocusTimer -= dt;
    if (squadFocusTimer <= 0) {{
      squadSlots.forEach(s => {{ s.bot.setGaze(null); s.card.classList.remove('focus'); }});
    }}
  }}
  if (squadAuto && !curReduceMotion) {{
    squadTimer += dt;
    if (squadTimer >= 2.6) applySquadStage(squadStageIdx + 1);
  }}
  for (const s of squadSlots) {{
    s.bot.step(dt, wp.phys);
    const sf = s.bot.frame(wp.phys, false);
    applyRigToSvg(s.rig, sf, wp, false);
    drawStageFxCanvas(s.fxCv, sf, wp, false);
  }}
}}

/* ============================================================================
 * 2. Deterministic Seed Playground (1:1 Parity with AvatarGenerator.kt!)
 * ============================================================================ */
const DH_PALETTES = {palettes_json};
const DH_BASES = {bases_json};
const DH_DIGITS = {digits_json};
const DH_PATTERNS = [
  {{ slug: 'plain', vi: 'Trơn' }}, {{ slug: 'pinstripes', vi: 'Sọc dọc' }},
  {{ slug: 'hoops', vi: 'Sọc ngang' }}, {{ slug: 'sash', vi: 'Chéo' }},
  {{ slug: 'halves', vi: 'Chia đôi' }}, {{ slug: 'chevron', vi: 'Chevron' }},
];
const DH_ACCESSORIES = [
  {{ slug: 'khong', vi: 'Không' }}, {{ slug: 'bang-doi-truong', vi: 'Băng đội trưởng' }},
  {{ slug: 'khan-co-vu', vi: 'Khăn cổ vũ' }}, {{ slug: 'bang-deo-tay', vi: 'Băng đeo tay' }},
  {{ slug: 'tat-soc', vi: 'Tất sọc' }}, {{ slug: 'bong-duoi-chan', vi: 'Bóng dưới chân' }},
  {{ slug: 'gang-thu-mon', vi: 'Găng thủ môn' }}, {{ slug: 'coi', vi: 'Còi' }},
];
const DH_FREE_FIGS = [
  {{ slug: 'trung-ve', vi: 'Trung Vệ' }}, {{ slug: 'hau-ve-canh', vi: 'Hậu Vệ Cánh' }},
  {{ slug: 'tien-ve-phong-ngu', vi: 'Tiền Vệ Phòng Ngự' }}, {{ slug: 'tien-ve-kien-thiet', vi: 'Tiền Vệ Kiến Thiết' }},
  {{ slug: 'tien-ve-canh', vi: 'Tiền Vệ Cánh' }}, {{ slug: 'tien-ve-tan-cong', vi: 'Tiền Vệ Tấn Công' }},
  {{ slug: 'tien-dao', vi: 'Tiền Đạo' }}, {{ slug: 'du-bi', vi: 'Dự Bị' }},
];
const DH_ROLE_TABLE = [
  {{ keys: ['security', 'guardrail'],         fig: {{ slug: 'thu-mon', vi: 'Thủ Môn' }},                nums: [1],      acc: 6 }},
  {{ keys: ['reviewer', 'review'],            fig: {{ slug: 'trong-tai', vi: 'Trọng Tài', ref: 1 }},    nums: [null],   acc: 7 }},
  {{ keys: ['qa', 'tester', 'test'],          fig: {{ slug: 'hau-ve-canh', vi: 'Hậu Vệ Cánh' }},        nums: [2, 3],   acc: null }},
  {{ keys: ['planner'],                       fig: {{ slug: 'tien-ve-kien-thiet', vi: 'Tiền Vệ KT' }},  nums: [8],      acc: null }},
  {{ keys: ['frontend', 'ui'],                fig: {{ slug: 'tien-ve-canh', vi: 'Tiền Vệ Cánh' }},      nums: [7, 11],  acc: null }},
  {{ keys: ['architect'],                     fig: {{ slug: 'tien-ve-tan-cong', vi: 'Tiền Vệ TC' }},    nums: [10],     acc: null }},
  {{ keys: ['deployer', 'release', 'ci'],     fig: {{ slug: 'tien-dao', vi: 'Tiền Đạo' }},              nums: [9],      acc: null }},
  {{ keys: ['lead', 'orchestrator'],          fig: {{ slug: 'doi-truong', vi: 'Đội Trưởng', cap: 1 }},  nums: [6],      acc: 1 }},
  {{ keys: ['pm', 'product', 'manager'],      fig: {{ slug: 'huan-luyen-vien', vi: 'HLV', coat: 1 }},   nums: [null],   acc: null }},
  {{ keys: ['subagent', 'worker'],            fig: {{ slug: 'du-bi', vi: 'Dự Bị', bib: 1 }},            nums: [],       acc: null }},
  {{ keys: ['researcher', 'research'],        fig: {{ slug: 'tro-ly-hlv', vi: 'Trợ Lý HLV', coat: 1 }}, nums: [null],   acc: null }},
  {{ keys: ['monitor', 'devops', 'observ'],   fig: {{ slug: 'tro-ly-trong-tai', vi: 'Trợ Lý TT', ref: 1 }}, nums: [null], acc: null }},
  {{ keys: ['coder', 'backend', 'developer'], fig: {{ slug: 'tien-ve-phong-ngu', vi: 'Tiền Vệ PN' }},   nums: [4, 6],   acc: null }},
];

const MASK64 = 0xffffffffffffffffn;
const UTF8_ENC = new TextEncoder();
function fnv1a64(str) {{
  let h = 0xcbf29ce484222325n;
  for (const b of UTF8_ENC.encode(str)) {{
    h ^= BigInt(b);
    h = (h * 0x100000001b3n) & MASK64;
  }}
  return h;
}}
function mix64(x) {{
  let z = (x + 0x9e3779b97f4a7c15n) & MASK64;
  z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & MASK64;
  z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & MASK64;
  return (z ^ (z >> 31n)) & MASK64;
}}
function resolveSeedCollision(palIdx, num, takenSet) {{
  if (num == null) return {{ num: null, collided: false }};
  if (!takenSet.has(`${{palIdx}}:${{num}}`)) return {{ num, collided: false }};
  let cand = num < 12 ? 12 : 12 + ((num - 12 + 1) % 88);
  let guard = 0;
  while (takenSet.has(`${{palIdx}}:${{cand}}`) && guard < 88) {{
    cand = 12 + ((cand - 12 + 1) % 88);
    guard++;
  }}
  return {{ num: cand, collided: true }};
}}
function generateAvatarSeedJs(botId, roleRaw, repoId, promptHash, takenSet) {{
  const role = roleRaw.trim().toLowerCase();
  const seed = fnv1a64(`${{role}}|${{promptHash}}|${{repoId}}|${{botId}}`);
  const h1 = mix64(seed), h2 = mix64(h1), h3 = mix64(h2), h4 = mix64(h3);
  const rule = DH_ROLE_TABLE.find(r => r.keys.some(k => role.includes(k))) || null;
  const figure = rule ? rule.fig : DH_FREE_FIGS[Number(h1 % 8n)];
  let rawNum;
  if (!rule || rule.nums.length === 0) rawNum = 12 + Number(h3 % 88n);
  else if (rule.nums.length === 1) rawNum = rule.nums[0];
  else rawNum = rule.nums[Number(h1 % 2n)];
  const palIdx = Number(h1 % 16n);
  const patIdx = Number(h2 % 6n);
  const accIdx = (rule && rule.acc != null) ? rule.acc : Number(h4 % 6n);
  const baseIdx = Number(fnv1a64(repoId) % 8n);
  const res = resolveSeedCollision(palIdx, rawNum, takenSet);
  return {{
    seedHex: '0x' + seed.toString(16).toUpperCase().padStart(16, '0'),
    figure, palette: DH_PALETTES[palIdx], pattern: DH_PATTERNS[patIdx],
    accessory: DH_ACCESSORIES[accIdx], base: DH_BASES[baseIdx],
    number: res.num, rawNumber: rawNum, collided: res.collided,
    captain: figure.slug === 'doi-truong' || accIdx === 1,
  }};
}}

function _hexLum(h) {{
  const r = parseInt(h.slice(1, 3), 16) / 255, g = parseInt(h.slice(3, 5), 16) / 255, b = parseInt(h.slice(5, 7), 16) / 255;
  const lin = c => c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}}
function _shadeHex(h, f) {{
  let r = parseInt(h.slice(1, 3), 16), g = parseInt(h.slice(3, 5), 16), b = parseInt(h.slice(5, 7), 16);
  r = Math.round(clamp(r * f, 0, 255)); g = Math.round(clamp(g * f, 0, 255)); b = Math.round(clamp(b * f, 0, 255));
  return '#' + [r, g, b].map(x => x.toString(16).padStart(2, '0')).join('');
}}
function _vectorNumberSvg(num, bgHex) {{
  if (num == null) return '';
  const digits = String(num), h = 60, sy = h / 140, sx = digits.length === 2 ? sy * 0.86 : sy;
  const dw = 100 * sx, gap = digits.length > 1 ? 10 * sy : 0, tot = digits.length * dw + (digits.length - 1) * gap;
  const x0 = 256 - tot / 2, y0 = 268 - h / 2, sw = (8.5 / sx).toFixed(2);
  const wRatio = 1.05 / (_hexLum(bgHex) + 0.05);
  const fill = wRatio >= 4.5 ? '#FFFFFF' : '#14171F', stroke = fill === '#FFFFFF' ? '#14171F' : '#FFFFFF';
  let p1 = '', p2 = '';
  for (let i = 0; i < digits.length; i++) {{
    const d = DH_DIGITS[digits[i]] || '';
    const tf = `translate(${{(x0 + i * (dw + gap)).toFixed(1)}},${{y0.toFixed(1)}}) scale(${{sx.toFixed(4)}},${{sy.toFixed(4)}})`;
    p1 += `<path d="${{d}}" transform="${{tf}}" fill="${{stroke}}" fill-rule="evenodd" stroke="${{stroke}}" stroke-width="${{sw}}" stroke-linejoin="round"/>`;
    p2 += `<path d="${{d}}" transform="${{tf}}" fill="${{fill}}" fill-rule="evenodd"/>`;
  }}
  return p1 + p2;
}}

/* Real-time pure-vector articulated Đội Hình SVG synthesizer (zero <text>, full data-rig joints!) */
function buildCustomDoiHinhSvg(p) {{
  const c1 = p.figure.ref ? '#232832' : (p.figure.coat ? '#333D4E' : p.palette.c1);
  const c2 = p.figure.ref ? '#F5F5F0' : (p.figure.coat ? '#D8C6A0' : p.palette.c2);
  const bc = p.base.col, bdk = _shadeHex(bc, 0.68), shorts = p.figure.ref ? '#1B1F26' : c2;
  const jerseyD = p.figure.coat
    ? 'M 218 194 L 186 208 Q 178 214 178 228 L 176 370 Q 176 378 188 378 H 324 Q 336 378 336 370 L 334 228 Q 334 214 326 208 L 294 194 Z'
    : 'M 218 194 L 184 210 Q 174 216 176 232 L 184 252 L 194 252 L 196 318 Q 196 326 206 326 H 306 Q 316 326 316 318 L 318 252 L 328 252 L 336 232 Q 338 216 328 210 L 294 194 Z';
  let patSvg = '';
  if (!p.figure.coat && !p.figure.ref) {{
    if (p.pattern.slug === 'pinstripes') {{ for (let x = 172; x < 346; x += 22) patSvg += `<rect x="${{x}}" y="175" width="10" height="180" fill="${{c2}}"/>`; }}
    else if (p.pattern.slug === 'hoops') {{ for (let y = 204; y < 340; y += 30) patSvg += `<rect x="140" y="${{y}}" width="232" height="15" fill="${{c2}}"/>`; }}
    else if (p.pattern.slug === 'sash') patSvg = `<polygon points="168,175 208,175 360,350 318,350" fill="${{c2}}"/>`;
    else if (p.pattern.slug === 'halves') patSvg = `<rect x="256" y="175" width="140" height="180" fill="${{c2}}"/>`;
    else if (p.pattern.slug === 'chevron') patSvg = `<polygon points="140,201 256,253 372,201 372,229 256,281 140,229" fill="${{c2}}"/><polygon points="140,249 256,301 372,249 372,273 256,325 140,273" fill="${{c2}}"/>`;
  }}
  const bibSvg = p.figure.bib ? '<path d="M 216 202 H 232 Q 256 226 280 202 H 296 L 306 236 V 322 H 206 V 236 Z" fill="#F28C28" stroke="#1A1D24" stroke-width="5.5" stroke-linejoin="round"/>' : '';
  const numBg = p.figure.bib ? '#F28C28' : c1;
  const numSvg = (!p.figure.coat && !p.figure.ref) ? _vectorNumberSvg(p.number, numBg) : '';
  const stripedSocks = p.accessory.slug === 'tat-soc' ? `<rect x="210" y="378" width="26" height="8" rx="3" fill="${{c2}}"/><rect x="276" y="378" width="26" height="8" rx="3" fill="${{c2}}"/>` : '';
  let accSvg = '';
  if (p.figure.slug === 'thu-mon' || p.accessory.slug === 'gang-thu-mon') {{
    accSvg += '<rect x="122" y="256" width="36" height="44" rx="14" fill="#39FF88" stroke="#1A1D24" stroke-width="6"/><rect x="354" y="242" width="36" height="44" rx="14" fill="#39FF88" stroke="#1A1D24" stroke-width="6"/>';
  }}
  if (p.captain) {{
    accSvg += '<rect x="312" y="232" width="32" height="17" rx="5" fill="#FFD54A" stroke="#1A1D24" stroke-width="4.5"/>';
  }}
  if (p.accessory.slug === 'coi' || p.figure.ref) {{
    accSvg += '<circle cx="256" cy="252" r="10" fill="#CBD5E1" stroke="#1A1D24" stroke-width="4.5"/><rect x="148" y="128" width="30" height="42" rx="5" fill="#FFD54A" stroke="#1A1D24" stroke-width="5.5"/>';
  }}
  if (p.accessory.slug === 'bong-duoi-chan' || p.figure.slug === 'tien-dao' || p.figure.slug === 'tien-ve-kien-thiet') {{
    accSvg += '<g data-rig="ball" data-px="332" data-py="408"><circle cx="332" cy="408" r="19" fill="#FFFFFF" stroke="#1A1D24" stroke-width="5.5"/><polygon points="332,400 340,406 337,415 327,415 324,406" fill="#1A1D24"/></g>';
  }}
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
    <defs>
      <clipPath id="jclip_seed"><path d="${{jerseyD}}"/></clipPath>
      <radialGradient id="hg_seed" cx="36%" cy="32%" r="68%"><stop offset="0%" stop-color="#FFF7EC"/><stop offset="55%" stop-color="#F4E5D2"/><stop offset="100%" stop-color="#DEC4A4"/></radialGradient>
    </defs>
    <g id="base">
      <ellipse cx="256" cy="446" rx="96" ry="14" fill="#000" opacity="0.22"/>
      <path d="M 164 428 L 164 441 A 92 17 0 0 0 348 441 L 348 428 Z" fill="${{bdk}}" stroke="#1A1D24" stroke-width="6.5" stroke-linejoin="round"/>
      <ellipse cx="256" cy="428" rx="92" ry="17" fill="${{bc}}" stroke="#1A1D24" stroke-width="6.5"/>
      <path d="M 190 424 Q 256 414 307 422" fill="none" stroke="#FFF" stroke-width="4" stroke-linecap="round" opacity="0.5"/>
    </g>
    <g id="body">
      <g data-rig="legs" data-px="256" data-py="336">
        <line x1="232" y1="334" x2="220" y2="416" stroke="#1A1D24" stroke-width="36" stroke-linecap="round"/>
        <line x1="232" y1="334" x2="220" y2="416" stroke="${{p.figure.coat ? '#252B36' : c1}}" stroke-width="23" stroke-linecap="round"/>
        <line x1="280" y1="334" x2="292" y2="416" stroke="#1A1D24" stroke-width="36" stroke-linecap="round"/>
        <line x1="280" y1="334" x2="292" y2="416" stroke="${{p.figure.coat ? '#252B36' : c1}}" stroke-width="23" stroke-linecap="round"/>
        <ellipse cx="214" cy="424" rx="20" ry="11" fill="#22262E" stroke="#1A1D24" stroke-width="6"/>
        <ellipse cx="298" cy="424" rx="20" ry="11" fill="#22262E" stroke="#1A1D24" stroke-width="6"/>
        ${{stripedSocks}}
      </g>
      <g data-rig="arms" data-px="256" data-py="228">
        <line x1="202" y1="228" x2="148" y2="274" stroke="#1A1D24" stroke-width="34" stroke-linecap="round"/>
        <line x1="202" y1="228" x2="148" y2="274" stroke="${{c1}}" stroke-width="21" stroke-linecap="round"/>
        <line x1="310" y1="228" x2="362" y2="256" stroke="#1A1D24" stroke-width="34" stroke-linecap="round"/>
        <line x1="310" y1="228" x2="362" y2="256" stroke="${{c1}}" stroke-width="21" stroke-linecap="round"/>
        <circle cx="144" cy="278" r="12.5" fill="#F4E5D2" stroke="#1A1D24" stroke-width="6"/>
        <circle cx="368" cy="260" r="12.5" fill="#F4E5D2" stroke="#1A1D24" stroke-width="6"/>
      </g>
      ${{p.figure.coat ? '' : `<path d="M 198 320 H 314 L 318 356 Q 318 364 308 364 H 264 L 256 346 L 248 364 H 204 Q 194 364 194 356 Z" fill="${{shorts}}" stroke="#1A1D24" stroke-width="6.5" stroke-linejoin="round"/>`}}
      <g data-rig="head" data-px="256" data-py="186">
        <g transform="translate(256,146)">
          <rect x="-12" y="36" width="24" height="22" rx="8" fill="#DEC4A4" stroke="#1A1D24" stroke-width="6"/>
          <path d="M 0 -52 C 28 -52 43 -28 42 2 C 41 28 24 46 0 46 C -24 46 -41 28 -42 2 C -43 -28 -28 -52 0 -52 Z" fill="url(#hg_seed)" stroke="#1A1D24" stroke-width="7" stroke-linejoin="round"/>
          <ellipse cx="-16" cy="-22" rx="12" ry="18" transform="rotate(-22 -16 -22)" fill="#FFFFFF" opacity="0.72"/>
        </g>
      </g>
    </g>
    <g id="jersey"><path d="${{jerseyD}}" fill="${{c1}}" stroke="#1A1D24" stroke-width="7" stroke-linejoin="round"/></g>
    <g id="pattern">
      <g clip-path="url(#jclip_seed)">${{patSvg}}<rect x="174" y="190" width="38" height="192" fill="#FFF" opacity="0.16"/><rect x="292" y="190" width="50" height="192" fill="#000" opacity="0.14"/></g>
      <path d="${{jerseyD}}" fill="none" stroke="#1A1D24" stroke-width="7" stroke-linejoin="round"/>
      <path d="M 226 194 Q 256 220 286 194" fill="none" stroke="${{c2}}" stroke-width="9" stroke-linecap="round"/>
      ${{bibSvg}}
    </g>
    <g id="number">${{numSvg}}</g>
    <g id="accessory">${{accSvg}}</g>
    <g id="detail"></g>
  </svg>`;
}}

const seedBot = new PuppetBot('idle', 0.25);
let seedRig = null;
let seedVis = false;
const workspaceTaken = new Set();
const workspaceRoster = [];

function initSeedPlayground() {{
  const host = document.getElementById('seedStage');
  if (!host) return;
  const sio = new IntersectionObserver(es => {{ seedVis = es[0].isIntersecting; }}, {{ rootMargin: '140px' }});
  sio.observe(host);

  const inId = document.getElementById('seedBotId');
  const inRole = document.getElementById('seedRole');
  const inRepo = document.getElementById('seedRepo');
  const inExpr = document.getElementById('seedExpr');

  const updatePreview = (bounce = false) => {{
    const p = generateAvatarSeedJs(inId.value || 'bot-1', inRole.value || 'deployer', inRepo.value || 'androidcode', '', workspaceTaken);
    seedRig = mountRiggedSvg(document.getElementById('seedSvgHost'), buildCustomDoiHinhSvg(p), 'doi-hinh', WORLD_PROFILES['doi-hinh'], true);
    window._seedParams = p;
    document.getElementById('seedMeta').innerHTML =
      `<b>Seed 64-bit:</b> <code>${{p.seedHex}}</code> · <b>Vai trò:</b> ${{p.figure.vi}}` +
      ` · <b>Màu áo:</b> <span class="swatch-dot" style="background:${{p.palette.c1}}"></span><code>${{p.palette.slug}}</code>` +
      ` · <b>Họa tiết:</b> ${{p.pattern.vi}} · <b>Số áo:</b> <code>${{p.number != null ? '#' + p.number : 'không số'}}</code>` +
      (p.collided ? ` <span class="chip inf">đã tự né trùng từ #${{p.rawNumber}} → #${{p.number}}</span>` : '') +
      ` · <b>Đế:</b> <span class="swatch-dot" style="background:${{p.base.col}}"></span><code>${{p.base.slug}}</code>` +
      ` · <b>Phụ kiện:</b> ${{p.accessory.vi}}`;
    document.getElementById('seedKotlin').textContent =
      `BotConfig(botId = "${{inId.value || 'bot-1'}}", role = "${{inRole.value || 'deployer'}}", repoId = "${{inRepo.value || 'androidcode'}}", skinId = "doi-hinh")`;
    if (bounce) seedBot.poke('bounce', WORLD_PROFILES['doi-hinh']);
  }};

  inId.oninput = () => updatePreview(false);
  inRole.onchange = () => updatePreview(true);
  inRepo.oninput = () => updatePreview(false);
  inExpr.onchange = () => seedBot.setExpression(inExpr.value);
  host.onclick = () => seedBot.poke('celebrate', WORLD_PROFILES['doi-hinh']);

  document.getElementById('seedAddWs').onclick = () => {{
    const p = generateAvatarSeedJs(inId.value || 'bot-1', inRole.value || 'deployer', inRepo.value || 'androidcode', '', workspaceTaken);
    if (p.number != null) workspaceTaken.add(`${{p.palette.idx}}:${{p.number}}`);
    workspaceRoster.push({{ id: inId.value || 'bot-1', role: inRole.value, p }});
    document.getElementById('seedWsList').innerHTML = workspaceRoster.map(x =>
      `<span class="chip ok"><span class="swatch-dot" style="background:${{x.p.palette.c1}}"></span>${{x.id}} · ${{x.p.figure.vi}} ${{x.p.number != null ? '#' + x.p.number : ''}}${{x.p.collided ? ' (né trùng)' : ''}}</span>`
    ).join('');
    // Auto-increment botId suffix so clicking repeatedly immediately tests collision avoidance!
    const m = (inId.value || 'bot-1').match(/^(.*?)(\\d+)$/);
    inId.value = m ? (m[1] + (Number(m[2]) + 1)) : ((inId.value || 'bot') + '-2');
    updatePreview(true);
  }};
  document.getElementById('seedClearWs').onclick = () => {{
    workspaceTaken.clear(); workspaceRoster.length = 0;
    document.getElementById('seedWsList').innerHTML = '<span class="note">Chưa có bot nào trong workspace giả lập — bấm "+ Thêm vào Workspace" nhiều lần với cùng vai trò để thấy số áo tự tránh trùng.</span>';
    updatePreview(false);
  }};
  document.getElementById('seedCopyKt').onclick = () => {{
    const txt = document.getElementById('seedKotlin').textContent;
    if (navigator.clipboard) navigator.clipboard.writeText(txt);
    const btn = document.getElementById('seedCopyKt');
    btn.textContent = '✓ Đã chép Kotlin';
    setTimeout(() => btn.textContent = '📋 Sao chép BotConfig', 1600);
  }};

  updatePreview(false);
}}

function stepSeedPlayground(dt) {{
  if (!seedRig || !seedVis) return;
  const wp = WORLD_PROFILES['doi-hinh'];
  seedBot.step(dt, wp.phys);
  const sf = seedBot.frame(wp.phys, false);
  applyRigToSvg(seedRig, sf, wp, true);
  drawBackStageCanvas(document.getElementById('seedBg'), sf, wp, true);
  drawStageFxCanvas(document.getElementById('seedFx'), sf, wp, true);
}}
"""
