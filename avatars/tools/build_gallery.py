#!/usr/bin/env python3
"""
Builds `avatars/gallery.html` powered by AndroidCode's 100% original Living 3D-Shaded Bot,
Spherical Eye-Morpher, Secondary-Physics Prop Rig, and Seamless 14-Morph Indicator Engine.

Applies uniformly to ALL 56 AndroidCode bot sets (560 members):
- Hero 360x360 Retina Canvas: Spin / Bounce / Nod / Blink / Gaze-tracking + 20-step Workday Demo
- Section 1: 17 Work States (live 3D-shaded blinking Canvas cards)
- Section 2: 17 Reactions (live 3D-shaded expressive eye + body choreography)
- Section 3: 14 Seamless Morph Indicators (3D core orb + silky vector HUD)
- Section 4:  6 Product & Brand Showcase states
- Section 5: 10 Live Eye Moods (click any to test live 3D spherical gaze & blinking!)
- Section 6: 10 Live Members of active set (click any to switch whole Studio!)
- Section 7: All 56 Bot Sets visual catalog picker (tier filter + search + `?set=<slug>`)
- Section 8-10: 24 Clips table, Timing & Activity table, Exportable JSON Spec
"""

from __future__ import annotations
import json
from pathlib import Path
import sys

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

import doi_hinh_svg as dh
import motion_spec as ms
import living_engine_js as le
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def build_catalog_data():
    catalog = []

    core_members = []
    for idx, m in enumerate(dh.CORE_MEMBERS):
        v = m["variant"]
        core_members.append({
            "idx": idx,
            "slug": v,
            "name": f"{m['name_vi']} (#{m['number']})" if m["number"] else m["name_vi"],
            "short": m["name_vi"],
            "svg": f"core-doi-hinh/src/doi-hinh/doi-hinh_{v}_idle.svg",
            "animWebp": f"core-doi-hinh/export/webp-animated/avatar_doi-hinh_{v}_working_192_anim.webp",
        })
    catalog.append({
        "set": "doi-hinh",
        "title": "Đội Hình (Hệ Lõi)",
        "tier": "core",
        "ip": "goc",
        "rep": "tien-dao",
        "style": "Tượng cầu thủ 3D bóng mượt có khớp tay/chân/bóng, áo đấu & số áo, đầu 3D xoay độc lập + Tiến hoá Lv.0–5",
        "contact": "qa/doi-hinh-contact.png",
        "rive": "core-doi-hinh/riv/doi-hinh.rive-spec.md",
        "members": core_members,
    })

    def add_group(defs, tier_name, is_internal=False):
        for s in defs:
            slug = s["set"]
            rep = s["rep"]
            base_rel = f"internal-only/{slug}" if is_internal else f"skins/{tier_name}/{slug}"
            members = []
            for idx, m in enumerate(s["members"]):
                members.append({
                    "idx": idx,
                    "slug": m,
                    "name": m.replace("-", " ").title(),
                    "short": m,
                    "svg": f"{base_rel}/src/{slug}/{slug}_{m}.svg",
                    "animWebp": f"{base_rel}/export/webp-animated/avatar_{slug}_{rep}_working_192_anim.webp",
                })
            catalog.append({
                "set": slug,
                "title": s["title_vi"],
                "tier": "internal" if is_internal else tier_name,
                "ip": s["ip_flag"],
                "rep": rep,
                "style": s["style"],
                "contact": f"qa/{slug}-contact.png",
                "rive": f"{base_rel}/riv/{slug}.rive-spec.md",
                "members": members,
            })

    add_group(FREE_SKIN_DEFS, "free")
    add_group(PREMIUM_SKIN_DEFS, "premium")
    add_group(SEASONAL_SKIN_DEFS, "seasonal")
    add_group(INTERNAL_SKIN_DEFS, "seasonal", is_internal=True)
    return catalog


def build_gallery() -> Path:
    catalog = build_catalog_data()
    spec = ms.build_motion_spec()
    engine_js = le.get_living_engine_js()

    page = f"""<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>Biểu cảm &amp; Chuyển động Bot — AndroidCode (56 Bộ · 54 Biểu Cảm · 3D Living Engine)</title>
<style>
:root{{--bg:#f6f6f7;--card:#ffffff;--ink:#16171a;--mute:#666b75;--line:#e3e5ea;--acc:#1D4ED8;--ok:#15803D;--warn:#B45309;--err:#DC2626;--chip:#eef0f4;--stageBg:#f2f4f8}}
[data-theme=dark]{{--bg:#0f1012;--card:#181a1e;--ink:#f2f3f5;--mute:#949aa6;--line:#292c33;--acc:#60A5FA;--ok:#4ADE80;--warn:#FBBF24;--err:#F87171;--chip:#23262d;--stageBg:#111318}}
*{{box-sizing:border-box}}
html{{-webkit-text-size-adjust:100%}}
body{{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;padding-bottom:72px;transition:background .2s,color .2s}}
header{{padding:22px 16px 10px;max-width:1200px;margin:0 auto}}
h1{{font-size:24px;margin:0 0 5px;letter-spacing:-.35px;display:flex;align-items:center;gap:10px;flex-wrap:wrap}}
h2{{font-size:18px;margin:34px 0 4px;letter-spacing:-.2px}}
.sub{{color:var(--mute);font-size:13.5px;margin:0}}
main{{max-width:1200px;margin:0 auto;padding:0 16px}}
.live-pill{{display:inline-flex;align-items:center;gap:6px;font-size:11.5px;font-weight:700;padding:3px 10px;border-radius:99px;background:rgba(34,197,94,.14);color:var(--ok)}}
.live-pill i{{width:7px;height:7px;border-radius:50%;background:currentColor;display:block;animation:acPulse 1.3s ease-in-out infinite}}
@keyframes acPulse{{0%,100%{{opacity:1;transform:scale(1)}}50%{{opacity:.35;transform:scale(.75)}}}}
.bar{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:12px 0}}
.chip{{display:inline-flex;align-items:center;gap:5px;background:var(--chip);border-radius:99px;padding:2px 9px;font-size:12px;color:var(--mute);white-space:nowrap}}
.chip.ok{{color:var(--ok)}}.chip.inf{{color:var(--warn)}}
.badge{{font-size:10.5px;font-weight:700;padding:2px 8px;border-radius:99px;text-transform:uppercase;letter-spacing:.25px}}
.badge.core{{background:#15803D;color:#fff}}.badge.free{{background:#0284C7;color:#fff}}.badge.premium{{background:#D97706;color:#fff}}.badge.seasonal{{background:#7C3AED;color:#fff}}.badge.internal{{background:#DC2626;color:#fff}}
button,select,input[type=search]{{font:inherit;font-size:13.5px;color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:10px;padding:6px 12px;cursor:pointer;transition:border-color .15s,background .15s}}
input[type=search]{{cursor:text;min-width:190px}}
button:hover,select:hover{{border-color:var(--acc)}}
button.on{{background:var(--acc);border-color:var(--acc);color:#fff}}
.sw{{display:flex;gap:6px;flex-wrap:wrap;align-items:center}}
.sw i{{width:21px;height:21px;border-radius:50%;border:2px solid transparent;cursor:pointer;display:block;transition:transform .12s}}
.sw i:hover{{transform:scale(1.12)}}
.sw i.on{{border-color:var(--ink);transform:scale(1.1)}}
.panel{{background:var(--card);border:1px solid var(--line);border-radius:18px;padding:16px}}
.set-strip-wrap{{margin:10px 0 14px;background:var(--card);border:1px solid var(--line);border-radius:16px;padding:12px}}
.set-strip{{display:flex;gap:8px;overflow-x:auto;padding:4px 2px 6px;scrollbar-width:thin}}
.set-pill{{flex:0 0 auto;display:flex;align-items:center;gap:8px;padding:6px 11px 6px 7px;border-radius:12px;border:1px solid var(--line);background:var(--bg);cursor:pointer;transition:border-color .15s,transform .12s}}
.set-pill:hover{{border-color:var(--acc);transform:translateY(-1px)}}
.set-pill.on{{border-color:var(--acc);background:rgba(29,78,216,.11);box-shadow:0 0 0 1px var(--acc) inset}}
.set-pill canvas{{width:34px;height:34px;display:block;flex:0 0 auto}}
.set-pill .st-t{{font-size:12.5px;font-weight:650;line-height:1.15;white-space:nowrap}}
.set-pill .st-s{{font-size:10.5px;color:var(--mute);line-height:1.1}}
.stage{{display:grid;grid-template-columns:minmax(0,370px) 1fr;gap:20px;align-items:start}}
@media(max-width:820px){{.stage{{grid-template-columns:1fr}}}}
.hero-box{{background:var(--stageBg);border:1px solid var(--line);border-radius:18px;padding:12px 10px 10px;text-align:center}}
.big{{aspect-ratio:1;width:100%;max-width:340px;margin:0 auto;display:block;touch-action:none;cursor:pointer}}
.cap{{font-size:21px;font-weight:700;margin:2px 0 4px;display:flex;align-items:center;gap:8px;flex-wrap:wrap}}
.kv{{font-size:13px;color:var(--mute);margin:4px 0}}.kv b{{color:var(--ink);font-weight:600}}
.ctrl-grid{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:10px 0;padding:10px 12px;border-radius:12px;background:var(--bg);border:1px solid var(--line)}}
.ctrl-grid label{{font-size:12px;color:var(--mute);font-weight:600;display:inline-flex;align-items:center;gap:5px}}
.demo{{display:flex;flex-direction:column;gap:8px;margin-top:6px}}
.tl{{display:flex;flex-wrap:wrap;gap:5px}}
.tl span{{font-size:11.5px;padding:3px 9px;border-radius:99px;background:var(--chip);color:var(--mute);cursor:pointer;transition:background .15s,color .15s}}
.tl span:hover{{color:var(--ink)}}
.tl span.cur{{background:var(--acc);color:#fff;font-weight:600}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(152px,1fr));gap:10px;margin-top:10px}}
.card{{background:var(--card);border:1px solid var(--line);border-radius:16px;padding:10px 8px 10px;text-align:center;cursor:pointer;transition:border-color .15s,transform .12s}}
.card:hover{{border-color:var(--acc);transform:translateY(-2px)}}
.card.sel{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.card canvas{{width:116px;height:116px;display:block;margin:0 auto}}
.card .n{{font-weight:650;font-size:14px;margin-top:2px}}
.card .e{{font-size:11px;color:var(--mute);font-family:ui-monospace,Menlo,Consolas,monospace}}
.card .w{{font-size:11.8px;color:var(--mute);margin-top:4px;line-height:1.35;min-height:2.7em}}
.roster{{display:grid;grid-template-columns:repeat(auto-fill,minmax(112px,1fr));gap:8px;margin-top:10px}}
.m-card{{background:var(--bg);border:1px solid var(--line);border-radius:13px;padding:8px 6px;text-align:center;cursor:pointer;transition:border-color .15s}}
.m-card:hover,.m-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.m-card canvas{{width:72px;height:72px;display:block;margin:0 auto 4px}}
.m-card .mn{{font-size:12px;font-weight:600;line-height:1.2}}.m-card .ms{{font-size:10.5px;color:var(--mute);font-family:ui-monospace,Menlo,monospace}}
.all-sets-grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(180px,1fr));gap:10px;margin-top:10px}}
.set-card{{background:var(--bg);border:1px solid var(--line);border-radius:14px;padding:10px;cursor:pointer;transition:border-color .15s,transform .12s;display:flex;flex-direction:column;gap:6px}}
.set-card:hover{{border-color:var(--acc);transform:translateY(-2px)}}
.set-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.set-card.internal{{border-color:rgba(220,38,38,.45)}}
.set-card-top{{display:flex;align-items:center;gap:10px}}
.set-card-top canvas{{width:56px;height:56px;flex:0 0 auto;display:block}}
.set-card .title{{font-weight:650;font-size:13.5px;line-height:1.25}}
.set-card .slug{{font-size:11px;color:var(--mute);font-family:ui-monospace,Menlo,monospace}}
.set-card .desc{{font-size:11.5px;color:var(--mute);line-height:1.35}}
table{{border-collapse:collapse;width:100%;font-size:13px}}
th,td{{border-bottom:1px solid var(--line);padding:7px 8px;text-align:left;vertical-align:top}}
th{{color:var(--mute);font-weight:600}}
.scroll{{overflow:auto}}
code,pre{{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px}}
pre{{background:var(--chip);padding:12px;border-radius:12px;max-height:300px;overflow:auto;white-space:pre-wrap;word-break:break-word;margin:10px 0 0}}
.note{{font-size:12.5px;color:var(--mute)}}
a{{color:var(--acc);text-decoration:none}}a:hover{{text-decoration:underline}}
</style>
</head>
<body>
<script>window.onerror=function(m,s,l,c){{document.body.insertAdjacentHTML("afterbegin","<pre style='color:#dc2626;padding:12px'>"+m+" @"+l+":"+c+"</pre>")}}</script>

<header>
  <h1>
    <span>Biểu cảm của Bot khi làm việc — AndroidCode</span>
    <span class="live-pill"><i></i>3D LIVING ENGINE · 56 BỘ × 54 BIỂU CẢM × 10 KHUÔN MẮT</span>
  </h1>
  <p class="sub">Bộ máy nhân vật 2.5D/3D sống nguyên bản (đổ bóng 3D studio, mắt chiếu mặt cong tự chớp &amp; nhìn theo con trỏ, vật lý lò xo thứ cấp cho tay/nắp/tua rua/cánh/dung dịch, và 14 Morph biến thân mượt thành lõi 3D) áp dụng cho toàn bộ <strong>56 bộ bot (560 thành viên)</strong>.</p>
  <div class="bar">
    <span class="chip ok">● app dùng = trạng thái runtime thật</span>
    <span class="chip inf">● bộ mẫu = cảm xúc / phản ứng / trình diễn</span>
    <button id="themeBtn">☾ / ☀ Giao diện</button>
    <span class="sw" id="sw" title="Đổi màu chỉ báo &amp; điểm nhấn"></span>
  </div>
</header>

<main>
  <!-- 56-Set Quick Switcher -->
  <section class="set-strip-wrap">
    <div class="bar" style="margin:0 0 8px">
      <strong style="font-size:13.5px">Đổi bộ bot (56 bộ sống 60fps):</strong>
      <button class="tf on" data-t="all">Tất cả (56)</button>
      <button class="tf" data-t="core">Lõi (1)</button>
      <button class="tf" data-t="free">Free (9)</button>
      <button class="tf" data-t="premium">Premium (14)</button>
      <button class="tf" data-t="seasonal">Seasonal (23)</button>
      <button class="tf" data-t="internal" style="color:var(--err)">Nội bộ (9)</button>
      <input type="search" id="setSearch" placeholder="Tìm bộ bot (vd: gốm, vũ trụ, thủy đình, mecha...)">
    </div>
    <div class="set-strip" id="setStrip"></div>
  </section>

  <!-- Hero Stage -->
  <section class="panel">
    <div class="stage">
      <div class="hero-box">
        <canvas id="big" class="big" title="Bấm trực tiếp để chọc nảy bot!"></canvas>
        <div class="bar" style="justify-content:center;margin:8px 0 2px">
          <button data-poke="spin">↻ Xoay</button>
          <button data-poke="bounce">⤴ Nảy</button>
          <button data-poke="nod">✓ Gật</button>
          <button id="blinkBtn">👁 Chớp</button>
          <button id="gazeBtn" class="on">👀 Nhìn theo con trỏ</button>
        </div>
      </div>

      <div>
        <div class="cap"><span id="bigName">…</span> <span id="activeSetBadge" class="badge core">CORE</span></div>
        <div class="kv" id="bigDesc"></div>
        <div class="kv" id="bigSpec"></div>
        <div class="kv" id="bigSrc"></div>

        <div class="ctrl-grid">
          <label>Thành viên: <select id="memberSel"></select></label>
          <label>Tiến hoá:
            <select id="evoSel">
              <option value="0">Lv.0 · Tân Binh</option>
              <option value="1">Lv.1 · Tập Sự</option>
              <option value="2">Lv.2 · Chính Thức</option>
              <option value="3" selected>Lv.3 · Kỳ Cựu</option>
              <option value="4">Lv.4 · Huyền Thoại (Glow)</option>
              <option value="5">Lv.5 · Huyền Thoại Vàng (Aura)</option>
            </select>
          </label>
          <label>Bụi:
            <select id="dustSel">
              <option value="0">Sạch</option>
              <option value="1">Bụi (3–7 ngày)</option>
              <option value="2">Phai (&gt;7 ngày)</option>
            </select>
          </label>
          <label id="facelessWrap"><input type="checkbox" id="facelessChk"> Đầu trứng cổ điển</label>
          <label><input type="checkbox" id="disChk"> Disabled 40%</label>
          <label><input type="checkbox" id="redChk"> Reduce Motion</label>
        </div>

        <div class="kv" id="setLinks"></div>

        <h2 style="margin:14px 0 6px;font-size:16px">Chạy thử như một bot đang làm việc (20 bước)</h2>
        <div class="demo">
          <div class="bar" style="margin:0">
            <button id="demoBtn" class="on">⏸ Tạm dừng</button>
            <label class="note">Tốc độ
              <select id="spd"><option value="1">1×</option><option value="1.5">1.5×</option><option value="0.6">0.6×</option></select>
            </label>
            <span class="note" id="demoCap" style="font-weight:600;color:var(--ink)"></span>
          </div>
          <div class="tl" id="tl"></div>
        </div>
      </div>
    </div>
  </section>

  <h2>1. 17 Trạng thái làm việc (thật sự app dùng)</h2>
  <p class="sub">Các trạng thái AndroidCode tự gán cho bot theo hoạt động thực tế của agent. Bấm một thẻ để xem lớn, chọc tương tác và di chuột để bot nhìn theo.</p>
  <div class="grid" id="g-work"></div>

  <h2>2. 17 Cảm xúc / phản ứng (bộ “Reactions”)</h2>
  <p class="sub">Mỗi cảm xúc có cấu trúc mắt morph riêng, nhịp đàn hồi lò xo và phản xạ phụ kiện (nắp ấm bật cười, cánh vỗ, đuôi/tua rua vẫy, pháo giấy, tia sao, hơi nóng bực…).</p>
  <div class="grid" id="g-react"></div>

  <h2>3. 14 Hình biến thân (morph) — bot hóa thành bộ chỉ báo 3D</h2>
  <p class="sub">Thân bot thu gọn mượt bằng lò xo thành lõi cầu 3D phát sáng và hóa thành bộ chỉ báo (3 chấm nhảy, quỹ đạo 3D có trước-sau, radar quét, vòng tiến độ, sóng âm giọng nói, cây bút viết nét mực…).</p>
  <div class="grid" id="g-morph"></div>

  <h2>4. 6 Trạng thái sản phẩm &amp; thương hiệu</h2>
  <div class="grid" id="g-other"></div>

  <h2>5. 10 Khuôn mặt (kiểu mắt 3D) gốc</h2>
  <p class="sub">Mắt chiếu trên mặt cầu 3D có độ sâu, tự chớp tự nhiên và chuyển hình mượt 260ms giữa mọi biểu cảm. Bấm bất kỳ khuôn mặt nào để xem lớn ở trên và rê chuột kiểm tra ánh mắt nhìn theo.</p>
  <div class="grid" id="g-face"></div>

  <h2>6. 10 Thành viên trong bộ <span id="rosterTitle">Đội Hình</span></h2>
  <p class="sub">Bấm vào bất kỳ thành viên nào để đưa nhân vật đó lên Hero Stage và toàn bộ 54 biểu cảm + 10 khuôn mắt ở trên.</p>
  <div class="panel"><div class="roster" id="rosterGrid"></div></div>

  <h2>7. Toàn bộ 56 Bộ Bot AndroidCode (mỗi bộ có chất liệu 3D &amp; phụ kiện sống riêng)</h2>
  <p class="sub">1 bộ lõi Đội Hình + 9 Free + 14 Premium + 23 Seasonal + 9 bộ <code>internal-only</code> (chỉ dùng nội bộ).</p>
  <div class="panel"><div class="all-sets-grid" id="allSetsGrid"></div></div>

  <h2>8. Chuỗi chuyển động (clip) — 24 đoạn nguyên bản</h2>
  <div class="panel scroll"><table id="clipsTbl"></table></div>

  <h2>9. Bảng thời gian &amp; hằng số</h2>
  <div class="panel scroll"><table id="timingTbl"></table></div>

  <h2>10. Đặc tả JSON chuẩn để bê vào AndroidCode</h2>
  <div class="panel">
    <button id="copySpec">Sao chép JSON</button>
    <span class="note" style="margin-left:8px">Đồng bộ 1-1 với <code>avatars/tokens/motion-expressions.json</code> và <code>avatars/compose/.../LivingBotRenderer.kt</code></span>
    <pre id="specPre"></pre>
  </div>
</main>

<script>
const CATALOG = {json.dumps(catalog, ensure_ascii=False)};
const SPEC = {json.dumps(spec, ensure_ascii=False)};
const EXPR_BY_SLUG = Object.fromEntries(SPEC.expressions.map(e => [e.slug, e]));
const SET_BY_SLUG = Object.fromEntries(CATALOG.map(s => [s.set, s]));
const PAL = SPEC.accents;

let ACCENT = 'cobalt';
let DARK = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
const gradOf = () => DARK ? PAL[ACCENT].dark : PAL[ACCENT].light;
const solidOf = () => PAL[ACCENT].solid[DARK ? 1 : 0];

const urlParams = new URLSearchParams(location.search);
let curSet = SET_BY_SLUG[urlParams.get('set')] || CATALOG[0];
let curMember = curSet.members.find(m => m.slug === curSet.rep) || curSet.members[0];
let curEvo = 3;
let curDust = 0;
let curDisabled = false;
let curFacelessCore = false;
let curReduceMotion = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
let curTierFilter = 'all';
let curSearch = '';

function renderScale() {{ return Math.max(2, window.devicePixelRatio || 1); }}
let RS = renderScale();

{engine_js}

/* ---------- Theme & Swatches ---------- */
function syncTheme() {{
  document.documentElement.dataset.theme = DARK ? 'dark' : 'light';
  document.documentElement.style.setProperty('--acc', solidOf());
  document.querySelectorAll('#sw i').forEach(el => {{
    el.style.background = PAL[el.dataset.k].solid[DARK ? 1 : 0];
    el.classList.toggle('on', el.dataset.k === ACCENT);
  }});
}}
const swHost = document.getElementById('sw');
for (const [k, v] of Object.entries(PAL)) {{
  const dot = document.createElement('i');
  dot.title = v.vn; dot.dataset.k = k;
  dot.onclick = () => {{ ACCENT = k; syncTheme(); }};
  swHost.appendChild(dot);
}}
document.getElementById('themeBtn').onclick = () => {{ DARK = !DARK; syncTheme(); }};
syncTheme();

/* ---------- Build 54 Expression Cards + 10 Eye Mood Cards ---------- */
const GROUPS = {{ work: 'g-work', react: 'g-react', morph: 'g-morph', other: 'g-other' }};
const cards = {{}};
const io = new IntersectionObserver(es => es.forEach(e => {{
  const c = cards[e.target._key];
  if (c) c.bot.vis = e.isIntersecting;
}}), {{ rootMargin: '120px' }});

let phaseSeed = 0;
for (const ex of SPEC.expressions) {{
  const host = document.getElementById(GROUPS[ex.group]);
  const el = document.createElement('div');
  el.className = 'card';
  el.innerHTML = `<canvas></canvas><div class="n"></div><div class="e"></div><div class="w"></div><div style="margin-top:4px"><span class="chip ${{ex.src === 'app' ? 'ok' : ''}}">${{ex.src === 'app' ? 'app dùng' : 'bộ mẫu'}}</span></div>`;
  el.querySelector('.n').textContent = ex.vn;
  el.querySelector('.e').textContent = ex.slug;
  el.querySelector('.w').textContent = ex.when;
  host.appendChild(el);
  const cv = el.querySelector('canvas');
  cv._key = ex.slug;
  io.observe(cv);
  const bot = new LivingBot(ex.slug, (phaseSeed += 0.41), null);
  cards[ex.slug] = {{ el, cv, bot }};
  el.onclick = () => selectExpression(ex.slug, true);
}}

for (const em of EYE_MOODS) {{
  const host = document.getElementById('g-face');
  const key = 'face:' + em.id;
  const el = document.createElement('div');
  el.className = 'card';
  el.innerHTML = `<canvas></canvas><div class="n"></div><div class="e"></div><div class="w"></div>`;
  el.querySelector('.n').textContent = em.vn;
  el.querySelector('.e').textContent = em.id;
  el.querySelector('.w').textContent = em.desc;
  host.appendChild(el);
  const cv = el.querySelector('canvas');
  cv._key = key;
  io.observe(cv);
  const bot = new LivingBot('idle', (phaseSeed += 0.37), em.id);
  cards[key] = {{ el, cv, bot }};
  el.onclick = () => selectExpression(key, true);
}}

/* ---------- Hero Stage & Interactions ---------- */
const bigCv = document.getElementById('big');
const heroBot = new LivingBot('working', 0, null);
let selectedKey = 'working';

function selectExpression(key, fromUser) {{
  selectedKey = key;
  Object.values(cards).forEach(c => c.el.classList.remove('sel'));
  if (cards[key]) cards[key].el.classList.add('sel');
  if (fromUser) {{ demo.on = false; syncDemoBtn(); }}

  if (key.startsWith('face:')) {{
    const moodId = key.slice(5);
    const em = EYE_MOODS.find(x => x.id === moodId) || EYE_MOODS[0];
    heroBot.setExpression('idle', moodId);
    document.getElementById('bigName').textContent = `Khuôn mặt: ${{em.vn}} · ${{em.id}}`;
    document.getElementById('bigDesc').textContent = em.desc;
    document.getElementById('bigSpec').innerHTML = `<b>Bộ đang xem:</b> ${{curSet.title}} (${{curMember.name}}) · <b>Chế độ:</b> Giữ khuôn mắt 3D <code>${{em.id}}</code> (rê chuột để mắt liếc theo!)`;
    document.getElementById('bigSrc').innerHTML = '<span class="chip ok">3D Spherical Eyes</span> morph mượt 260ms + tự chớp mắt tự nhiên';
    return;
  }}

  const ex = EXPR_BY_SLUG[key] || SPEC.expressions[0];
  heroBot.setExpression(ex.slug, null);
  const eyeMood = EXPR_EYE_MAP[ex.slug] || 'neutral';
  document.getElementById('bigName').textContent = `${{ex.vn}} · ${{ex.slug}}`;
  document.getElementById('bigDesc').textContent = ex.when;
  document.getElementById('bigSpec').innerHTML =
    `<b>Bộ:</b> ${{curSet.title}} (${{curMember.name}}) · <b>Clip:</b> <code>${{ex.clip}}</code> · <b>Mắt:</b> <code>${{eyeMood}}</code>` +
    (ex.morph ? ` · <b>Morph:</b> <code>${{ex.morph}}</code>` : '') +
    (ex.next ? ` · <b>Tự chuyển:</b> <code>${{ex.next}}</code> (${{ex.holdSec}}s)` : '');
  document.getElementById('bigSrc').innerHTML = ex.src === 'app'
    ? '<span class="chip ok">app dùng</span> ánh xạ trực tiếp từ trạng thái agent trong <code>AvatarExpressions.kt</code>'
    : '<span class="chip inf">bộ mẫu</span> dùng cho cảm xúc, ăn mừng Evolution &amp; trình diễn';
}}

document.querySelectorAll('[data-poke]').forEach(b => b.onclick = () => heroBot.poke(b.dataset.poke));
document.getElementById('blinkBtn').onclick = () => heroBot.blink();
bigCv.onclick = () => heroBot.poke('bounce');

let gazeOn = true;
const gazeBtn = document.getElementById('gazeBtn');
gazeBtn.onclick = () => {{ gazeOn = !gazeOn; gazeBtn.classList.toggle('on', gazeOn); if (!gazeOn) heroBot.setGaze(null); }};
function handlePointer(e) {{
  if (!gazeOn) return;
  const r = bigCv.getBoundingClientRect();
  const p = e.touches ? e.touches[0] : e;
  const nx = clamp((p.clientX - (r.left + r.width / 2)) / (r.width * 0.72), -1, 1);
  const ny = clamp((p.clientY - (r.top + r.height / 2)) / (r.height * 0.72), -1, 1);
  heroBot.setGaze(nx, ny);
}}
window.addEventListener('pointermove', handlePointer);
bigCv.addEventListener('pointerleave', () => heroBot.setGaze(null));

/* ---------- 20-Step Auto-Play Workday Demo ---------- */
const SEQ = SPEC.workdayDemo;
const demo = {{ on: true, i: 0, t: 0 }};
const tlHost = document.getElementById('tl');
SEQ.forEach((step, idx) => {{
  const sp = document.createElement('span');
  sp.textContent = EXPR_BY_SLUG[step.slug].vn;
  sp.onclick = () => {{ demo.on = true; syncDemoBtn(); demoGo(idx); }};
  tlHost.appendChild(sp);
}});
function demoGo(idx) {{
  demo.i = idx % SEQ.length; demo.t = 0;
  const st = SEQ[demo.i];
  selectExpression(st.slug, false);
  [...tlHost.children].forEach((c, j) => c.classList.toggle('cur', j === demo.i));
  document.getElementById('demoCap').textContent = st.caption;
}}
function syncDemoBtn() {{
  const b = document.getElementById('demoBtn');
  b.textContent = demo.on ? '⏸ Tạm dừng' : '▶ Chạy demo';
  b.classList.toggle('on', demo.on);
}}
document.getElementById('demoBtn').onclick = () => {{ demo.on = !demo.on; syncDemoBtn(); if (demo.on) demoGo(demo.i); }};
let spd = 1;
document.getElementById('spd').onchange = e => spd = +e.target.value;

/* ---------- Set Thumbnails (rendered directly with Living 3D Engine!) ---------- */
function paintThumbCanvas(cv, setSlug, memberIdx) {{
  const b = new LivingBot('idle', 0.4, 'happy');
  b.step(0.016);
  renderLivingBot(cv, b, setSlug, memberIdx, false);
}}

function renderSetLists() {{
  const q = curSearch.trim().toLowerCase();
  const list = CATALOG.filter(s =>
    (curTierFilter === 'all' || s.tier === curTierFilter) &&
    (!q || s.title.toLowerCase().includes(q) || s.set.toLowerCase().includes(q) || s.style.toLowerCase().includes(q))
  );

  const stripHost = document.getElementById('setStrip');
  stripHost.innerHTML = list.map(s => `
    <div class="set-pill ${{s.set === curSet.set ? 'on' : ''}}" data-set="${{s.set}}">
      <canvas width="68" height="68" data-thumb="${{s.set}}"></canvas>
      <div>
        <div class="st-t">${{s.title}}</div>
        <div class="st-s">${{s.set}} · ${{s.tier === 'internal' ? 'NỘI BỘ' : s.tier}}</div>
      </div>
    </div>
  `).join('');

  const gridHost = document.getElementById('allSetsGrid');
  gridHost.innerHTML = list.map(s => `
    <div class="set-card ${{s.tier === 'internal' ? 'internal' : ''}} ${{s.set === curSet.set ? 'on' : ''}}" data-set="${{s.set}}">
      <div class="set-card-top">
        <canvas width="112" height="112" data-thumb="${{s.set}}"></canvas>
        <div>
          <div class="title">${{s.title}}</div>
          <div class="slug">${{s.set}}</div>
          <span class="badge ${{s.tier}}" style="margin-top:3px;display:inline-block">${{s.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : s.tier}}</span>
        </div>
      </div>
      <div class="desc">${{s.style}}</div>
    </div>
  `).join('');

  document.querySelectorAll('[data-thumb]').forEach(cv => {{
    const s = SET_BY_SLUG[cv.dataset.thumb];
    const rIdx = s ? Math.max(0, s.members.findIndex(m => m.slug === s.rep)) : 0;
    paintThumbCanvas(cv, cv.dataset.thumb, rIdx);
  }});
  document.querySelectorAll('[data-set]').forEach(el => {{
    el.onclick = () => switchSet(el.dataset.set, true);
  }});
}}

function renderRosterAndMeta() {{
  const b = document.getElementById('activeSetBadge');
  b.className = 'badge ' + curSet.tier;
  b.textContent = curSet.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : curSet.tier.toUpperCase();
  document.getElementById('facelessWrap').style.display = curSet.set === 'doi-hinh' ? 'inline-flex' : 'none';

  const memSel = document.getElementById('memberSel');
  memSel.innerHTML = curSet.members.map(m => `<option value="${{m.slug}}" ${{m.slug === curMember.slug ? 'selected' : ''}}>${{m.name}}</option>`).join('');

  document.getElementById('setLinks').innerHTML =
    `<b>Tài sản gốc bộ ${{curSet.title}}:</b> ` +
    `<a href="${{curSet.contact}}" target="_blank">Contact Sheet PNG</a> · ` +
    `<a href="${{curSet.rive}}" target="_blank">Rive Spec</a> · ` +
    `<a href="${{curMember.svg}}" target="_blank">SVG 60fps</a> · ` +
    `<a href="${{curMember.animWebp}}" target="_blank">Animated WebP</a>`;

  document.getElementById('rosterTitle').textContent = `${{curSet.title}} (${{curSet.set}})`;
  document.getElementById('rosterGrid').innerHTML = curSet.members.map(m => `
    <div class="m-card ${{m.slug === curMember.slug ? 'on' : ''}}" data-m="${{m.slug}}">
      <canvas width="144" height="144" data-mthumb="${{m.idx}}"></canvas>
      <div class="mn">${{m.short}}</div>
      <div class="ms">${{m.slug}}</div>
    </div>
  `).join('');
  document.querySelectorAll('[data-mthumb]').forEach(cv => {{
    paintThumbCanvas(cv, curSet.set, +cv.dataset.mthumb);
  }});
  document.querySelectorAll('[data-m]').forEach(el => {{
    el.onclick = () => {{
      curMember = curSet.members.find(m => m.slug === el.dataset.m) || curSet.members[0];
      renderRosterAndMeta();
      selectExpression(selectedKey, false);
      heroBot.poke('bounce');
    }};
  }});

  const activeJson = {{
    set: curSet.set, title: curSet.title, tier: curSet.tier, ipFlag: curSet.ip,
    archetype: (SET_THEMES[curSet.set] || SET_THEMES['doi-hinh']).arch,
    activeMember: curMember.slug, members: curSet.members.map(m => m.slug),
    expressionsCount: SPEC.expressions.length, eyeMoodsCount: EYE_MOODS.length,
    expressions: SPEC.expressions, eyeMoods: EYE_MOODS, clips: SPEC.clips, activityMap: SPEC.activityMap,
  }};
  window._ACTIVE_JSON = activeJson;
  document.getElementById('specPre').textContent = JSON.stringify(activeJson, null, 2);
}}

function switchSet(slug, scrollTop = false) {{
  const found = SET_BY_SLUG[slug];
  if (!found) return;
  curSet = found;
  curMember = curSet.members.find(m => m.slug === curSet.rep) || curSet.members[0];
  try {{
    const u = new URL(location.href);
    u.searchParams.set('set', curSet.set);
    history.replaceState(null, '', u.toString());
  }} catch (e) {{}}
  renderSetLists();
  renderRosterAndMeta();
  selectExpression(selectedKey, false);
  heroBot.poke('bounce');
  if (scrollTop) window.scrollTo({{ top: 0, behavior: 'smooth' }});
}}

document.getElementById('memberSel').onchange = e => {{
  curMember = curSet.members.find(m => m.slug === e.target.value) || curSet.members[0];
  renderRosterAndMeta();
  selectExpression(selectedKey, false);
  heroBot.poke('bounce');
}};
document.getElementById('evoSel').onchange = e => {{ curEvo = +e.target.value; }};
document.getElementById('dustSel').onchange = e => {{ curDust = +e.target.value; }};
document.getElementById('disChk').onchange = e => {{ curDisabled = e.target.checked; }};
document.getElementById('facelessChk').onchange = e => {{ curFacelessCore = e.target.checked; }};
const redChk = document.getElementById('redChk');
redChk.checked = curReduceMotion;
redChk.onchange = e => {{ curReduceMotion = e.target.checked; }};

document.querySelectorAll('.tf').forEach(b => b.onclick = () => {{
  document.querySelectorAll('.tf').forEach(x => x.classList.remove('on'));
  b.classList.add('on'); curTierFilter = b.dataset.t; renderSetLists();
}});
document.getElementById('setSearch').oninput = e => {{ curSearch = e.target.value; renderSetLists(); }};

document.getElementById('clipsTbl').innerHTML =
  '<tr><th>Clip</th><th>Dài (s)</th><th>Điểm neo</th><th>Kênh chuyển động</th><th>Mô tả</th></tr>' +
  SPEC.clips.map(c => `<tr><td><code>${{c.name}}</code></td><td>${{c.duration}}</td><td>${{c.anchor}}</td><td><code>${{c.tracks.join(', ')}}</code></td><td>${{c.summary}}</td></tr>`).join('');

document.getElementById('timingTbl').innerHTML =
  '<tr><th>Hằng số / Quy tắc</th><th>Giá trị</th><th>Ý nghĩa</th></tr>' +
  SPEC.timing.map(r => `<tr><td>${{r.name}}</td><td><code>${{r.value}}</code></td><td>${{r.meaning}}</td></tr>`).join('');

document.getElementById('copySpec').onclick = () => {{
  if (navigator.clipboard) navigator.clipboard.writeText(JSON.stringify(window._ACTIVE_JSON, null, 2));
  const btn = document.getElementById('copySpec');
  btn.textContent = '✓ Đã sao chép JSON';
  setTimeout(() => btn.textContent = 'Sao chép JSON', 1800);
}};

/* ---------- Initialize & 60fps Render Loop ---------- */
renderSetLists();
renderRosterAndMeta();
demoGo(0);

let lastNow = performance.now();
function loop(now) {{
  const dt = Math.min(0.05, (now - lastNow) / 1000);
  lastNow = now;
  const rsNow = renderScale();
  if (rsNow !== RS) RS = rsNow;

  if (demo.on) {{
    demo.t += dt * spd;
    if (demo.t >= SEQ[demo.i].sec) demoGo(demo.i + 1);
  }}

  heroBot.step(dt * (demo.on ? spd : 1));
  renderLivingBot(bigCv, heroBot, curSet.set, curMember.idx, true);

  for (const c of Object.values(cards)) {{
    if (!c.bot.vis) continue;
    c.bot.acc += dt;
    if (c.bot.acc < 1 / 30) continue;
    c.bot.step(c.bot.acc);
    c.bot.acc = 0;
    renderLivingBot(c.cv, c.bot, curSet.set, curMember.idx, false);
  }}
  requestAnimationFrame(loop);
}}
requestAnimationFrame(loop);
</script>
</body>
</html>
"""
    out = AVATARS_DIR / "gallery.html"
    out.write_text(page, encoding="utf-8")
    return out


if __name__ == "__main__":
    p = build_gallery()
    print(f"Built Living 3D 56-set Studio -> {p} ({p.stat().st_size} bytes)")
