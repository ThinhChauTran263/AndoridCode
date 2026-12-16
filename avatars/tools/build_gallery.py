#!/usr/bin/env python3
"""
Builds `avatars/gallery.html` — AndroidCode's full 54-Expression Interactive Motion Studio
covering ALL 56 bot sets (Core Đội Hình + 9 Free + 14 Premium + 23 Seasonal + 9 Internal-Only).

Every single one of the 56 sets has:
- 360x360 Retina DPR 60fps Spring-Physics Hero Canvas with:
  * Interactive Pokes (Spin 360°, Bounce squash & stretch, Nod, Spark) + click-to-bounce
  * Live 2.5D Pointer Gaze tracking (yaw/pitch tilt + parallax)
  * 20-step Auto-Play Workday Coding Agent Demo (Play/Pause, 0.6x/1x/1.5x, clickable timeline)
  * Member Switcher (all 10 variants), Evolution Lv.0-Lv.5, Dust 0-2, Disabled 40%, Reduce Motion
  * 12 Accent Color Swatches & Light/Dark Theme toggle
- Section 1: 17 Work States (live Retina Canvas cards)
- Section 2: 17 Reactions (live Retina Canvas cards)
- Section 3: 14 Morph Indicators (bot scales smoothly into core + animated vector HUD)
- Section 4:  6 Product & Showcase states
- Section 5: 10 Members of the active set (click any to animate across ALL 54 cards!) + 12 Evolution layers
- Section 6: All 56 Bot Sets visual catalog picker (filter by tier + search + `?set=<slug>` deep links)
- Section 7: 24 Original Motion Clips table
- Section 8: Timing constants & Agent Activity Mapping table
- Section 9: Exportable AndroidCode JSON spec with 1-click Copy

100% original AndroidCode spring physics, clip evaluators, morph indicators, and reaction cues.
Works 100% offline via `file://` in Chrome, Edge, Firefox, Safari.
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
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def build_catalog_data():
    catalog = []

    # 1. Core Đội Hình (all 10 members have all 6 clean actor poses!)
    core_members = []
    for m in dh.CORE_MEMBERS:
        v = m["variant"]
        poses = {st: f"core-doi-hinh/export/actor/actor_doi-hinh_{v}_{st}_256.webp" for st in dh.STATES}
        core_members.append({
            "slug": v,
            "name": f"{m['name_vi']} (#{m['number']})" if m["number"] else m["name_vi"],
            "short": m["name_vi"],
            "poses": poses,
            "glyph": f"core-doi-hinh/export/webp/avatar_doi-hinh_{v}_glyph24_24.webp",
            "svg": f"core-doi-hinh/src/doi-hinh/doi-hinh_{v}_idle.svg",
            "animWebp": f"core-doi-hinh/export/webp-animated/avatar_doi-hinh_{v}_working_192_anim.webp",
        })
    catalog.append({
        "set": "doi-hinh",
        "title": "Đội Hình (Hệ Lõi)",
        "tier": "core",
        "ip": "goc",
        "rep": "tien-dao",
        "style": "Tượng bàn bi-lắc 3D đầu trứng không mặt · 10 vai trò × 6 dáng gốc + 54 biểu cảm + Tiến hoá Lv.0–Lv.5",
        "contact": "qa/doi-hinh-contact.png",
        "rive": "core-doi-hinh/riv/doi-hinh.rive-spec.md",
        "thumb": "core-doi-hinh/export/actor/actor_doi-hinh_tien-dao_idle_256.webp",
        "members": core_members,
    })

    # 2. All 55 Skins (each member has clean actor idle sprite; rep has all 6 poses)
    def add_group(defs, tier_name, is_internal=False):
        for s in defs:
            slug = s["set"]
            rep = s["rep"]
            base_rel = f"internal-only/{slug}" if is_internal else f"skins/{tier_name}/{slug}"
            rep_poses = {st: f"{base_rel}/export/actor/actor_{slug}_{rep}_{st}_256.webp" for st in dh.STATES}
            members = []
            for m in s["members"]:
                if m == rep:
                    poses = rep_poses
                else:
                    idle_p = f"{base_rel}/export/actor/actor_{slug}_{m}_idle_256.webp"
                    poses = {"idle": idle_p}
                members.append({
                    "slug": m,
                    "name": m.replace("-", " ").title(),
                    "short": m,
                    "poses": poses,
                    "glyph": f"{base_rel}/export/webp/avatar_{slug}_{m}_idle_24.webp",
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
                "thumb": f"{base_rel}/export/actor/actor_{slug}_{rep}_idle_256.webp",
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

    evo_assets = {
        "1": {"layer": "front", "name": "Cấp 1 · Tập Sự",        "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-l1-tap-su_overlay_192.webp"},
        "2": {"layer": "front", "name": "Cấp 2 · Chính Thức",    "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-l2-chinh-thuc_overlay_192.webp"},
        "3": {"layer": "front", "name": "Cấp 3 · Kỳ Cựu",        "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-l3-ky-cuu_overlay_192.webp"},
        "4": {"layer": "back",  "name": "Cấp 4 · Huyền Thoại",   "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-l4-huyen-thoai_overlay_192.webp"},
        "5": {"layer": "back",  "name": "Cấp 5 · Huyền Thoại Vàng", "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-l5-huyen-thoai-vang_overlay_192.webp"},
        "dust1": {"layer": "front", "name": "Lớp Bụi (3–7 ngày)", "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-dust_overlay_192.webp"},
        "dust2": {"layer": "front", "name": "Lớp Phai (>7 ngày)", "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-faded_overlay_192.webp"},
        "medals": [
            {"id": "bug",     "name": "Huy chương Sửa Lỗi", "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-medal-bug_overlay_192.webp"},
            {"id": "release", "name": "Huy chương Release", "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-medal-release_overlay_192.webp"},
            {"id": "review",  "name": "Huy chương Review",  "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-medal-review_overlay_192.webp"},
            {"id": "night",   "name": "Huy chương Cú Đêm",  "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-medal-night_overlay_192.webp"},
            {"id": "streak",  "name": "Huy chương Chuỗi",   "img": "core-doi-hinh/export/webp/avatar_doi-hinh_evo-medal-streak_overlay_192.webp"},
        ],
    }

    page = f"""<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>AndroidCode Bots — Studio Biểu Cảm &amp; Chuyển Động 60fps (56 Bộ · 54 Biểu Cảm)</title>
<style>
:root{{--bg:#f6f6f7;--card:#ffffff;--ink:#16171a;--mute:#666b75;--line:#e3e5ea;--acc:#1D4ED8;--ok:#15803D;--warn:#B45309;--err:#DC2626;--chip:#eef0f4;--stageBg:#f2f3f7}}
[data-theme=dark]{{--bg:#0f1012;--card:#181a1e;--ink:#f2f3f5;--mute:#949aa6;--line:#292c33;--acc:#60A5FA;--ok:#4ADE80;--warn:#FBBF24;--err:#F87171;--chip:#23262d;--stageBg:#121418}}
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
.chip.ok{{color:var(--ok)}}.chip.inf{{color:var(--warn)}}.chip.err{{color:var(--err)}}
.badge{{font-size:10.5px;font-weight:700;padding:2px 8px;border-radius:99px;text-transform:uppercase;letter-spacing:.25px}}
.badge.core{{background:#15803D;color:#fff}}.badge.free{{background:#0284C7;color:#fff}}.badge.premium{{background:#D97706;color:#fff}}.badge.seasonal{{background:#7C3AED;color:#fff}}.badge.internal{{background:#DC2626;color:#fff}}
button,select,input[type=search]{{font:inherit;font-size:13.5px;color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:10px;padding:6px 12px;cursor:pointer;transition:border-color .15s,background .15s}}
input[type=search]{{cursor:text;min-width:180px}}
button:hover,select:hover{{border-color:var(--acc)}}
button.on{{background:var(--acc);border-color:var(--acc);color:#fff}}
.sw{{display:flex;gap:6px;flex-wrap:wrap;align-items:center}}
.sw i{{width:21px;height:21px;border-radius:50%;border:2px solid transparent;cursor:pointer;display:block;transition:transform .12s}}
.sw i:hover{{transform:scale(1.12)}}
.sw i.on{{border-color:var(--ink);transform:scale(1.1)}}
.panel{{background:var(--card);border:1px solid var(--line);border-radius:18px;padding:16px}}
.set-strip-wrap{{margin:10px 0 14px;background:var(--card);border:1px solid var(--line);border-radius:16px;padding:12px}}
.set-strip{{display:flex;gap:8px;overflow-x:auto;padding:4px 2px 6px;scrollbar-width:thin}}
.set-pill{{flex:0 0 auto;display:flex;align-items:center;gap:8px;padding:6px 10px 6px 7px;border-radius:12px;border:1px solid var(--line);background:var(--bg);cursor:pointer;transition:border-color .15s,transform .12s}}
.set-pill:hover{{border-color:var(--acc);transform:translateY(-1px)}}
.set-pill.on{{border-color:var(--acc);background:rgba(29,78,216,.11);box-shadow:0 0 0 1px var(--acc) inset}}
.set-pill img{{width:34px;height:34px;object-fit:contain;display:block}}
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
.roster{{display:grid;grid-template-columns:repeat(auto-fill,minmax(106px,1fr));gap:8px;margin-top:10px}}
.m-card{{background:var(--bg);border:1px solid var(--line);border-radius:13px;padding:8px 6px;text-align:center;cursor:pointer;transition:border-color .15s}}
.m-card:hover,.m-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.m-card img{{width:68px;height:68px;object-fit:contain;display:block;margin:0 auto 4px}}
.m-card .mn{{font-size:12px;font-weight:600;line-height:1.2}}.m-card .ms{{font-size:10.5px;color:var(--mute);font-family:ui-monospace,Menlo,monospace}}
.all-sets-grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(170px,1fr));gap:10px;margin-top:10px}}
.set-card{{background:var(--bg);border:1px solid var(--line);border-radius:14px;padding:10px;cursor:pointer;transition:border-color .15s,transform .12s;display:flex;flex-direction:column;gap:6px}}
.set-card:hover{{border-color:var(--acc);transform:translateY(-2px)}}
.set-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.set-card.internal{{border-color:rgba(220,38,38,.45)}}
.set-card-top{{display:flex;align-items:center;gap:10px}}
.set-card-top img{{width:56px;height:56px;object-fit:contain;flex:0 0 auto}}
.set-card .title{{font-weight:650;font-size:13.5px;line-height:1.25}}
.set-card .slug{{font-size:11px;color:var(--mute);font-family:ui-monospace,Menlo,monospace}}
.set-card .desc{{font-size:11.5px;color:var(--mute);line-height:1.35}}
.mini-strip{{display:flex;gap:10px;align-items:center;flex-wrap:wrap;margin-top:8px}}
.mini-strip .msz{{text-align:center;font-size:10.5px;color:var(--mute)}}
.mini-strip img{{display:block;margin:0 auto 2px;object-fit:contain}}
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
    <span>Biểu cảm &amp; Chuyển động của Bot — AndroidCode</span>
    <span class="live-pill"><i></i>60FPS LIVE · 56 BỘ × 54 BIỂU CẢM</span>
  </h1>
  <p class="sub">Hệ chuyển động lò xo (spring-physics), 24 clip, 54 biểu cảm, 14 bộ chỉ báo Morph và tương tác 2.5D nguyên bản của AndroidCode — áp dụng đồng nhất cho toàn bộ <strong>56 bộ bot (560 thành viên)</strong> và chạy đồng bộ trên module Jetpack Compose (<code>AvatarExpressions.kt</code>).</p>
  <div class="bar">
    <span class="chip ok">● app dùng = trạng thái runtime thật</span>
    <span class="chip inf">● bộ mẫu = cảm xúc / phản ứng / trình diễn</span>
    <button id="themeBtn">☾ / ☀ Giao diện</button>
    <span class="sw" id="sw" title="Đổi màu chỉ báo & điểm nhấn"></span>
  </div>
</header>

<main>
  <!-- 56-Set Quick Switcher Bar -->
  <section class="set-strip-wrap">
    <div class="bar" style="margin:0 0 8px">
      <strong style="font-size:13.5px">Đổi bộ bot (56 bộ):</strong>
      <button class="tf on" data-t="all">Tất cả (56)</button>
      <button class="tf" data-t="core">Lõi (1)</button>
      <button class="tf" data-t="free">Free (9)</button>
      <button class="tf" data-t="premium">Premium (14)</button>
      <button class="tf" data-t="seasonal">Seasonal (23)</button>
      <button class="tf" data-t="internal" style="color:var(--err)">Nội bộ (9)</button>
      <input type="search" id="setSearch" placeholder="Tìm bộ bot (vd: gốm, mecha, thủy đình...)">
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
          <button data-poke="spark">✨ Nháy</button>
          <button id="gazeBtn" class="on">👀 Nhìn theo con trỏ</button>
        </div>
      </div>

      <div>
        <div class="cap"><span id="bigName">…</span> <span id="activeSetBadge" class="badge core">CORE</span></div>
        <div class="kv" id="bigDesc"></div>
        <div class="kv" id="bigSpec"></div>
        <div class="kv" id="bigSrc"></div>

        <!-- Set Member + Evolution + Accessibility Controls -->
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
  <p class="sub">Các trạng thái AndroidCode tự gán cho bot theo hoạt động thực tế của agent (hàm <code>BotExpression.resolveForActivity</code>). Bấm một thẻ bất kỳ để xem lớn và tương tác ở trên.</p>
  <div class="grid" id="g-work"></div>

  <h2>2. 17 Cảm xúc / phản ứng (bộ “Reactions”)</h2>
  <p class="sub">Dùng cho onboarding, ăn mừng lên cấp Evolution, hoàn thành sprint, cảnh báo lỗi hoặc phản hồi tương tác chạm.</p>
  <div class="grid" id="g-react"></div>

  <h2>3. 14 Hình biến thân (morph) — bot hóa thành bộ chỉ báo</h2>
  <p class="sub">Khi bot chạy tác vụ chuyên biệt (suy nghĩ, quét radar, đợi mạng, đọc chính tả, gửi/nhận, viết...), thân bot thu gọn mượt bằng lò xo vào tâm lõi và bật bộ chỉ báo vector 60fps xung quanh.</p>
  <div class="grid" id="g-morph"></div>

  <h2>4. 6 Trạng thái sản phẩm &amp; thương hiệu</h2>
  <p class="sub">Dùng cho thông báo, kéo thả, tủ trưng bày skin, và màn hình giới thiệu.</p>
  <div class="grid" id="g-other"></div>

  <h2>5. 10 Thành viên trong bộ <span id="rosterTitle">Đội Hình</span> &amp; Đa cỡ hiển thị</h2>
  <p class="sub">Bấm vào bất kỳ thành viên nào để đưa nhân vật đó lên Hero Stage và toàn bộ 54 thẻ biểu cảm ở trên.</p>
  <div class="panel">
    <div class="roster" id="rosterGrid"></div>
    <div class="mini-strip" id="miniStrip"></div>
    <h3 style="margin:16px 0 6px;font-size:14px">12 Lớp Tiến Hoá GĐ2 (chồng lên mọi trạng thái, không che số áo)</h3>
    <div class="roster" id="evoRoster"></div>
  </div>

  <h2>6. Toàn bộ 56 Bộ Bot AndroidCode (bấm bộ bất kỳ để mở đủ 54 biểu cảm)</h2>
  <p class="sub">1 bộ lõi Đội Hình + 9 Free + 14 Premium + 23 Seasonal + 9 bộ <code>internal-only</code> (chỉ dùng nội bộ, tách riêng khỏi <code>SkinRegistry.RELEASE_SKINS</code>).</p>
  <div class="panel">
    <div class="all-sets-grid" id="allSetsGrid"></div>
  </div>

  <h2>7. Chuỗi chuyển động (clip) — 24 đoạn nguyên bản</h2>
  <div class="panel scroll"><table id="clipsTbl"></table></div>

  <h2>8. Bảng thời gian, hằng số &amp; ánh xạ hoạt động Agent</h2>
  <div class="panel scroll"><table id="timingTbl"></table></div>

  <h2>9. Đặc tả JSON chuẩn cho AndroidCode (bộ đang chọn + 54 biểu cảm)</h2>
  <div class="panel">
    <button id="copySpec">Sao chép JSON</button>
    <span class="note" style="margin-left:8px">Khớp 1-1 với <code>avatars/tokens/motion-expressions.json</code> và <code>avatars/compose/.../AvatarExpressions.kt</code></span>
    <pre id="specPre"></pre>
  </div>

  <p class="note" style="margin-top:20px">Ghi chú sản xuất: Toàn bộ vector, sprite actor, vật lý lò xo, 24 clip và 14 chỉ báo Morph là thiết kế &amp; mã nguồn nguyên bản của AndroidCode. 9 bộ trong <code>internal-only/</code> được đánh dấu đỏ và không đưa vào bản build phát hành.</p>
</main>

<script>
const CATALOG = {json.dumps(catalog, ensure_ascii=False)};
const SPEC = {json.dumps(spec, ensure_ascii=False)};
const EVO_ASSETS = {json.dumps(evo_assets, ensure_ascii=False)};

const EXPR_BY_SLUG = Object.fromEntries(SPEC.expressions.map(e => [e.slug, e]));
const SET_BY_SLUG = Object.fromEntries(CATALOG.map(s => [s.set, s]));
const PAL = SPEC.accents;

/* ---------- Theme & Accent Color ---------- */
let ACCENT = 'cobalt';
let DARK = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
const gradOf = () => DARK ? PAL[ACCENT].dark : PAL[ACCENT].light;
const solidOf = () => PAL[ACCENT].solid[DARK ? 1 : 0];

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
  dot.title = v.vn;
  dot.dataset.k = k;
  dot.onclick = () => {{ ACCENT = k; syncTheme(); }};
  swHost.appendChild(dot);
}}
document.getElementById('themeBtn').onclick = () => {{ DARK = !DARK; syncTheme(); }};
syncTheme();

/* ---------- Image Cache (clean 256px ringless actor WebP sprites) ---------- */
const IMG_CACHE = new Map();
function getImg(src) {{
  if (!src) return null;
  let rec = IMG_CACHE.get(src);
  if (!rec) {{
    const img = new Image();
    rec = {{ img, ok: false }};
    img.onload = () => {{ rec.ok = true; }};
    img.src = src;
    IMG_CACHE.set(src, rec);
  }}
  return rec.ok ? rec.img : null;
}}

/* ---------- Active Set & Member State ---------- */
const urlParams = new URLSearchParams(location.search);
let curSet = SET_BY_SLUG[urlParams.get('set')] || CATALOG[0];
let curMember = curSet.members.find(m => m.slug === curSet.rep) || curSet.members[0];
let curEvo = 3;
let curDust = 0;
let curDisabled = false;
let curReduceMotion = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
let curTierFilter = 'all';
let curSearch = '';

function actorSrcFor(ex, morphAmt) {{
  // Inside Morph HUD indicators, always use the pure unobstructed idle actor sprite
  if (morphAmt > 0.12) return curMember.poses.idle;
  // Core Đội Hình has bespoke full-body poses (sprint, dive, celebrate, slump, sit on bench)
  if (curSet.set === 'doi-hinh') {{
    return curMember.poses[ex.coreState] || curMember.poses.idle;
  }}
  // For skins: use clean idle sprite everywhere except exact sleeping pose so cues never double up!
  if (ex.slug === 'sleeping' && curMember.poses.sleeping) return curMember.poses.sleeping;
  return curMember.poses.idle;
}}

function preloadActiveMember() {{
  Object.values(curMember.poses).forEach(getImg);
  Object.values(EVO_ASSETS).forEach(v => {{
    if (v && v.img) getImg(v.img);
  }});
}}

/* ---------- Original AndroidCode Spring-Physics & Expression Engine ---------- */
const TAU = Math.PI * 2;
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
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

function evaluateClipTarget(slug, t) {{
  switch (slug) {{
    case 'idle': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 3.2);
      const lk = Math.sin(TAU * t / 5.4);
      return {{ ox: lk * 5, oy: -6 * b, sx: 1 - 0.015 * b, sy: 1 + 0.032 * b, rot: lk * 2.2, yaw: lk * 13, pitch: 0 }};
    }}
    case 'listening': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 2.4);
      return {{ ox: 0, oy: -5 * p, sx: 1.02 + 0.02 * p, sy: 1.02 + 0.02 * p, rot: 2.2 * Math.sin(TAU * t / 3.2), yaw: 0, pitch: -8 - 4 * p }};
    }}
    case 'thinking':
    case 'dots': {{
      const s = Math.sin(TAU * t / 2.0);
      return {{ ox: 0, oy: -5 * Math.abs(s), sx: 1, sy: 1 + 0.02 * Math.abs(s), rot: s * 5.5, yaw: s * 15, pitch: 0 }};
    }}
    case 'streaming': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.85);
      const w = Math.sin(TAU * t / 1.7);
      return {{ ox: 0, oy: -8 * p, sx: 1 - 0.03 * p, sy: 1 + 0.048 * p, rot: w * 4.2, yaw: w * 10, pitch: 0 }};
    }}
    case 'searching':
    case 'radar': {{
      const s = Math.sin(TAU * t / 2.4);
      return {{ ox: s * 6, oy: 0, sx: 1, sy: 1, rot: s * 4.5, yaw: s * 22, pitch: 0 }};
    }}
    case 'reading': {{
      const sc = Math.sin(TAU * t / 2.2);
      const ln = Math.sin(TAU * t / 0.72);
      return {{ ox: sc * 9, oy: 3 * ln, sx: 1, sy: 1, rot: sc * 3.8, yaw: sc * 19, pitch: 8 }};
    }}
    case 'working': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.78);
      return {{ ox: 7 * p, oy: -12 * p, sx: 1.03 - 0.06 * p, sy: 0.97 + 0.075 * p, rot: 5.5 * p, yaw: 10 * p, pitch: 0 }};
    }}
    case 'coding': {{
      const tap = Math.abs(Math.sin(TAU * t / 0.55));
      const sw = Math.sin(TAU * t / 1.6);
      return {{ ox: sw * 5, oy: -7.5 * tap, sx: 1.03 - 0.04 * tap, sy: 0.97 + 0.055 * tap, rot: sw * 3.8, yaw: sw * 8, pitch: 6 }};
    }}
    case 'running': {{
      const p = 0.5 - 0.5 * Math.cos(TAU * t / 0.95);
      return {{ ox: 0, oy: -9 * p, sx: 1 - 0.025 * p, sy: 1 + 0.042 * p, rot: 3.2 * Math.sin(TAU * t / 0.95), yaw: 0, pitch: 0 }};
    }}
    case 'computing': {{
      const s = Math.sin(TAU * t / 2.2);
      return {{ ox: s * 4.5, oy: -4.5 * Math.abs(s), sx: 1.02, sy: 1.02, rot: s * 3, yaw: s * 15, pitch: 6 + 3 * Math.cos(TAU * t / 1.1) }};
    }}
    case 'controlling': {{
      const gx = Math.sin(TAU * t / 2.0), gy = Math.cos(TAU * t / 1.5);
      return {{ ox: gx * 11, oy: gy * 7 - 4, sx: 1, sy: 1, rot: gx * 5.5, yaw: gx * 16, pitch: gy * 6 }};
    }}
    case 'waiting':
    case 'orbit': {{
      const f = Math.sin(TAU * t / 2.6);
      return {{ ox: 0, oy: -6 * f, sx: 1, sy: 1, rot: 2.8 * Math.cos(TAU * t / 2.6), yaw: 0, pitch: 0 }};
    }}
    case 'blocked':
    case 'confused': {{
      const u = (t % 2.1) / 2.1;
      const sh = u < 0.56 ? Math.sin(u / 0.56 * TAU * 2) * (1 - u / 0.56) : 0;
      return {{ ox: sh * 12, oy: 0, sx: 1, sy: 1, rot: sh * 9.5, yaw: sh * 24, pitch: 0 }};
    }}
    case 'finished':
    case 'happy':
    case 'excited': {{
      const cyc = slug === 'excited' ? 1.25 : 1.85;
      const u = (t % cyc) / cyc;
      const hop = u < 0.38 ? Math.sin(Math.PI * u / 0.38) : (u < 0.68 ? 0.56 * Math.sin(Math.PI * (u - 0.38) / 0.30) : 0);
      const amp = slug === 'excited' ? 30 : 22;
      const sq = u < 0.08 ? 0.08 : 0;
      return {{ ox: 0, oy: -amp * hop, sx: 1 + sq - 0.075 * hop, sy: 1 - sq + 0.095 * hop, rot: Math.sin(TAU * u) * (slug === 'excited' ? 9 : 5.5), yaw: 0, pitch: -6 * hop }};
    }}
    case 'laughing': {{
      const g = Math.abs(Math.sin(TAU * t / 0.38));
      return {{ ox: 0, oy: -10 * g, sx: 1.07 - 0.09 * g, sy: 0.92 + 0.12 * g, rot: 4.5 * Math.sin(TAU * t / 0.76), yaw: 0, pitch: 0 }};
    }}
    case 'proud':
    case 'logo': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.4);
      return {{ ox: 0, oy: -10 - 5 * s, sx: 1.03 + 0.02 * s, sy: 1.05 + 0.03 * s, rot: 0, yaw: Math.sin(TAU * t / 4.8) * 11, pitch: -10 }};
    }}
    case 'curious': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.0);
      return {{ ox: 6 * s, oy: -4 * s, sx: 1.04, sy: 1.04, rot: 11 * s - 3, yaw: 15 * s, pitch: -4 }};
    }}
    case 'playful':
    case 'showcase': {{
      const u = (t % 3.6) / 3.6;
      if (u < 0.22) {{ const a = Math.sin(Math.PI * u / 0.22); return {{ ox: -15 * a, oy: 0, sx: 1, sy: 1, rot: -10 * a, yaw: -16 * a, pitch: 0 }}; }}
      if (u < 0.44) {{ const a = Math.sin(Math.PI * (u - 0.22) / 0.22); return {{ ox: 15 * a, oy: 0, sx: 1, sy: 1, rot: 10 * a, yaw: 16 * a, pitch: 0 }}; }}
      if (u < 0.62) {{ const a = Math.sin(Math.PI * (u - 0.44) / 0.18); return {{ ox: 0, oy: -24 * a, sx: 1 - 0.07 * a, sy: 1 + 0.09 * a, rot: 0, yaw: 0, pitch: -8 * a }}; }}
      const sp = (u - 0.62) / 0.38;
      return {{ ox: 0, oy: -15 * Math.sin(Math.PI * sp), sx: 1, sy: 1, rot: 6 * Math.sin(TAU * sp), yaw: 360 * sp, pitch: 0 }};
    }}
    case 'shy': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 2.8);
      return {{ ox: -8 * s, oy: 4 * s, sx: 0.96, sy: 0.96, rot: -7.5 * s, yaw: -20 * s, pitch: 6 * s }};
    }}
    case 'surprised': {{
      const u = (t % 1.8) / 1.8;
      const pop = u < 0.35 ? Math.sin(Math.PI * u / 0.35) : 0.15 * Math.sin(TAU * u);
      return {{ ox: 0, oy: -25 * pop, sx: 1 - 0.08 * pop, sy: 1 + 0.13 * pop, rot: 0, yaw: 0, pitch: -6 * pop }};
    }}
    case 'suspicious': {{
      const s = Math.sin(TAU * t / 2.8);
      return {{ ox: s * 7.5, oy: 6, sx: 1.05, sy: 0.93, rot: -3.2 * s, yaw: s * 22, pitch: 6 }};
    }}
    case 'angry':
    case 'alerting': {{
      const v = Math.sin(TAU * t * 9.5);
      return {{ ox: v * 5.8, oy: 3, sx: 1.05, sy: 0.95, rot: v * 3.8, yaw: v * 8, pitch: 6 }};
    }}
    case 'failed': {{
      const u = (t % 2.2) / 2.2;
      if (u < 0.36) {{
        const sh = Math.sin(u / 0.36 * TAU * 2.5) * (1 - u / 0.36);
        return {{ ox: sh * 14, oy: 0, sx: 1, sy: 1, rot: sh * 7.5, yaw: sh * 16, pitch: 0 }};
      }}
      return {{ ox: 0, oy: 12, sx: 1.03, sy: 0.94, rot: -5, yaw: 0, pitch: 12 }};
    }}
    case 'sad': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 3.4);
      return {{ ox: 0, oy: 14 + 4 * s, sx: 1.02, sy: 0.93, rot: -6, yaw: 0, pitch: 14 }};
    }}
    case 'sleeping':
    case 'powering-down': {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 4.8);
      return {{ ox: 0, oy: 8 + 3 * b, sx: 1.02 + 0.016 * b, sy: 0.96 - 0.02 * b, rot: 4.5, yaw: 0, pitch: 10 }};
    }}
    case 'drowsy': {{
      const n = 0.5 - 0.5 * Math.cos(TAU * t / 2.6);
      return {{ ox: 0, oy: 6 + 10 * n, sx: 1.02, sy: 0.96, rot: 7.5 * Math.sin(TAU * t / 3.2), yaw: 0, pitch: 15 * n }};
    }}
    case 'bored': {{
      const s = 0.5 - 0.5 * Math.cos(TAU * t / 4.0);
      return {{ ox: -6, oy: 7 + 3 * s, sx: 1.03, sy: 0.95, rot: -8, yaw: -10, pitch: 8 }};
    }}
    case 'scared': {{
      const sh = Math.sin(TAU * t * 11);
      return {{ ox: -8 + sh * 3.8, oy: 8, sx: 0.90, sy: 0.90, rot: -5 + sh * 2.2, yaw: -12, pitch: 6 }};
    }}
    case 'celebrate': {{
      const u = (t % 2.6) / 2.6;
      const hop = Math.abs(Math.sin(TAU * u));
      return {{ ox: 0, oy: -24 * hop, sx: 0.94 + 0.09 * (1 - hop), sy: 1.09 * hop + 0.94 * (1 - hop), rot: 7.5 * Math.sin(TAU * u), yaw: 360 * u, pitch: 0 }};
    }}
    case 'approving': {{
      const u = (t % 1.4) / 1.4;
      const nod = u < 0.72 ? Math.sin(u / 0.72 * TAU * 2) : 0;
      return {{ ox: 0, oy: 8.5 * nod, sx: 1 + 0.03 * Math.abs(nod), sy: 1 - 0.03 * Math.abs(nod), rot: 0, yaw: 0, pitch: 17 * nod }};
    }}
    case 'waking': {{
      const u = (t % 1.6) / 1.6;
      const st = Math.sin(Math.PI * Math.min(1, u / 0.65));
      return {{ ox: 0, oy: -19 * st, sx: 1 - 0.08 * st, sy: 1 + 0.14 * st, rot: 0, yaw: 0, pitch: -8 * st }};
    }}
    case 'humming': {{
      const s = Math.sin(TAU * t / 1.8);
      return {{ ox: s * 8.5, oy: -6.5 * Math.abs(s), sx: 1, sy: 1 + 0.03 * Math.abs(s), rot: s * 7.5, yaw: s * 11, pitch: 0 }};
    }}
    case 'notifying': {{
      const u = (t % 1.6) / 1.6;
      const pop = u < 0.45 ? Math.sin(Math.PI * u / 0.45) : 0;
      const ring = u < 0.45 ? Math.sin(u * 34) * 8.5 * pop : 0;
      return {{ ox: 0, oy: -20 * pop, sx: 1 - 0.05 * pop, sy: 1 + 0.085 * pop, rot: ring, yaw: 0, pitch: 0 }};
    }}
    case 'dragging': {{
      const s = Math.sin(TAU * t / 1.8);
      return {{ ox: s * 13, oy: -22 + Math.cos(TAU * t / 1.8) * 5, sx: 0.96, sy: 1.04, rot: -s * 12, yaw: -s * 14, pitch: -6 }};
    }}
    case 'turntable': {{
      const u = (t % 4.6) / 4.6;
      return {{ ox: 0, oy: -6 * Math.sin(TAU * u), sx: 1, sy: 1, rot: 0, yaw: 360 * u, pitch: 0 }};
    }}
    default: {{
      const b = 0.5 - 0.5 * Math.cos(TAU * t / 2.6);
      return {{ ox: 0, oy: -4.5 * b, sx: 1 - 0.012 * b, sy: 1 + 0.024 * b, rot: 0, yaw: 0, pitch: 0 }};
    }}
  }}
}}

class BotInstance {{
  constructor(slug, phaseOffset = 0) {{
    this.slug = slug;
    this.t = phaseOffset;
    this.stT = phaseOffset;
    this.vis = true;
    this.acc = 0;
    this.pokes = [];
    this.gx = 0; this.gy = 0; this.gHeld = false;
    const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
    this.spX = new Spring(0, 15);
    this.spY = new Spring(0, 15);
    this.spSx = new Spring(1, 16);
    this.spSy = new Spring(1, 16);
    this.spRot = new Spring(0, 15);
    this.spYaw = new Spring(0, 14);
    this.spPitch = new Spring(0, 14);
    this.spMorph = new Spring(ex.morph ? 1 : 0, 13);
    this.spGray = new Spring(ex.gray ? 1 : 0, 10);
    this.spGx = new Spring(0, 12);
    this.spGy = new Spring(0, 12);
    this.activeMorph = ex.morph || null;
  }}
  setExpression(slug) {{
    if (this.slug === slug) return;
    this.slug = slug;
    this.stT = 0;
    const ex = EXPR_BY_SLUG[slug];
    if (ex && ex.morph) this.activeMorph = ex.morph;
    if (curReduceMotion) {{
      this.spMorph.snap(ex && ex.morph ? 1 : 0);
      this.spGray.snap(ex && ex.gray ? 1 : 0);
      if (!ex || !ex.morph) this.activeMorph = null;
    }}
  }}
  poke(kind) {{
    if (curReduceMotion) return;
    const dur = kind === 'spin' ? 0.90 : kind === 'bounce' ? 0.62 : kind === 'nod' ? 0.50 : 0.45;
    this.pokes.push({{ kind, t: 0, dur }});
  }}
  setGaze(x, y) {{
    if (x == null) {{ this.gHeld = false; this.gx = 0; this.gy = 0; return; }}
    this.gHeld = true; this.gx = clamp(x, -1, 1); this.gy = clamp(y, -1, 1);
  }}
  step(dt) {{
    dt = Math.min(dt, 0.05);
    this.t += dt; this.stT += dt;
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    if (curReduceMotion) {{
      this.pokes.length = 0;
      this.spMorph.snap(ex.morph ? 1 : 0);
      this.spGray.snap(ex.gray ? 1 : 0);
      this.activeMorph = ex.morph || null;
      return;
    }}
    for (let i = this.pokes.length - 1; i >= 0; i--) {{
      this.pokes[i].t += dt;
      if (this.pokes[i].t >= this.pokes[i].dur) this.pokes.splice(i, 1);
    }}
    const p = evaluateClipTarget(this.slug, this.stT);
    this.spX.t = p.ox; this.spY.t = p.oy; this.spSx.t = p.sx; this.spSy.t = p.sy;
    this.spRot.t = p.rot; this.spYaw.t = p.yaw; this.spPitch.t = p.pitch;
    this.spMorph.t = ex.morph ? 1 : 0;
    this.spGray.t = ex.gray ? 1 : 0;
    this.spGx.t = this.gHeld ? this.gx : 0;
    this.spGy.t = this.gHeld ? this.gy : 0;
    this.spX.step(dt); this.spY.step(dt); this.spSx.step(dt); this.spSy.step(dt);
    this.spRot.step(dt); this.spYaw.step(dt); this.spPitch.step(dt);
    this.spMorph.step(dt); this.spGray.step(dt); this.spGx.step(dt); this.spGy.step(dt);
    if (!ex.morph && this.spMorph.v < 0.01) this.activeMorph = null;
    else if (ex.morph) this.activeMorph = ex.morph;
  }}
  frame(disabled = false) {{
    const ex = EXPR_BY_SLUG[this.slug] || SPEC.expressions[0];
    if (curReduceMotion) {{
      const alpha = disabled ? 0.40 : (ex.gray ? 0.70 : 1);
      return {{ ex, t: this.t, ox: 0, oy: 0, sx: 1, sy: 1, rot: 0, yaw: 0, pitch: 0, m: ex.morph ? 1 : 0, morph: ex.morph, spark: 0, alpha, gray: ex.gray ? 1 : 0, gx: 0, gy: 0, shadow: 1 }};
    }}
    let pyaw = 0, ppitch = 0, plift = 0, psx = 1, psy = 1, spark = 0;
    for (const pk of this.pokes) {{
      const u = clamp(pk.t / pk.dur, 0, 1);
      if (pk.kind === 'spin') {{
        pyaw += 180 * (1 - Math.cos(Math.PI * u));
        plift -= 12 * Math.sin(Math.PI * u);
      }} else if (pk.kind === 'bounce') {{
        const sq = smoothBump(u, 0, 0.20) + smoothBump(u, 0.80, 1);
        const st = smoothBump(u, 0.20, 0.80);
        plift -= 38 * Math.sin(Math.PI * clamp((u - 0.14) / 0.72, 0, 1));
        psx *= 1 + 0.12 * sq - 0.06 * st;
        psy *= 1 - 0.13 * sq + 0.09 * st;
      }} else if (pk.kind === 'nod') {{
        ppitch += 18 * Math.sin(Math.PI * 2 * u) * (1 - 0.3 * u);
        plift += 6 * Math.sin(Math.PI * 2 * u);
      }} else if (pk.kind === 'spark') {{
        const pl = Math.sin(Math.PI * u);
        spark = Math.max(spark, pl);
        psx *= 1 + 0.06 * pl; psy *= 1 + 0.06 * pl;
      }}
    }}
    const m = clamp(this.spMorph.v, 0, 1);
    const blend = 1 - 0.55 * m;
    const gx = this.spGx.v, gy = this.spGy.v;
    const ox = (this.spX.v + gx * 14 * (1 - m)) * blend;
    const oy = (this.spY.v + plift + gy * 10 * (1 - m)) * blend;
    const sx = clamp(this.spSx.v * psx, 0.68, 1.32);
    const sy = clamp(this.spSy.v * psy, 0.68, 1.32);
    const rot = this.spRot.v * blend + gx * 4 * (1 - m);
    const yaw = this.spYaw.v + pyaw + gx * 24 * (1 - m);
    const pitch = this.spPitch.v + ppitch - gy * 16 * (1 - m);
    const alpha = disabled ? 0.40 : (this.slug === 'powering-down' ? 0.52 + 0.20 * Math.cos(this.stT * 2.2) : (this.slug === 'sleeping' ? 0.78 : 1));
    const shadow = clamp(1 + oy / 150, 0.55, 1.22) * (1 - 0.55 * m);
    return {{ ex, t: this.t, ox, oy, sx, sy, rot, yaw, pitch, m, morph: this.activeMorph, spark, alpha, gray: clamp(this.spGray.v, 0, 1), gx, gy, shadow }};
  }}
}}

/* ---------- Crisp Retina Canvas Renderer (14 Morphs + 30 Cues + 2.5D Rig) ---------- */
function renderScale() {{ return Math.max(2, window.devicePixelRatio || 1); }}
let RS = renderScale();

function drawMorph(ctx, kind, t, a, S, col, g0, g1) {{
  const cx = S / 2, cy = S / 2, r = S * 0.40, sw = S * 0.036;
  ctx.save();
  ctx.globalAlpha = a;
  if (kind === 'dots') {{
    const by = cy + r * 0.80, gap = S * 0.095;
    for (let i = -1; i <= 1; i++) {{
      const ph = Math.max(0, Math.sin(t * 5.2 - i * 0.78));
      const dr = S * (0.028 + 0.012 * ph);
      ctx.fillStyle = col;
      ctx.globalAlpha = a * (0.45 + 0.55 * ph);
      ctx.beginPath(); ctx.arc(cx + i * gap, by - ph * S * 0.06, dr, 0, TAU); ctx.fill();
    }}
  }} else if (kind === 'orbit') {{
    ctx.strokeStyle = col; ctx.lineWidth = sw * 0.48; ctx.globalAlpha = a * 0.22;
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
    for (let i = 0; i < 5; i++) {{
      const ang = t * 2.5 + i * (TAU / 5);
      const px = cx + Math.cos(ang) * r, py = cy + Math.sin(ang) * r;
      const dr = S * (0.022 + 0.013 * (0.5 + 0.5 * Math.sin(ang + t)));
      ctx.fillStyle = i % 2 === 0 ? g0 : g1;
      ctx.globalAlpha = a * (0.45 + 0.55 * (i / 4));
      ctx.beginPath(); ctx.arc(px, py, dr, 0, TAU); ctx.fill();
    }}
  }} else if (kind === 'radar') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.55 + i / 3) % 1;
      ctx.strokeStyle = col; ctx.lineWidth = sw * (1 - 0.55 * p);
      ctx.globalAlpha = a * (1 - p) * 0.85;
      ctx.beginPath(); ctx.arc(cx, cy, S * (0.19 + 0.27 * p), 0, TAU); ctx.stroke();
    }}
    const sweep = (t * 2.6) % TAU;
    ctx.strokeStyle = g0; ctx.lineWidth = sw * 0.9; ctx.lineCap = 'round'; ctx.globalAlpha = a * 0.75;
    ctx.beginPath(); ctx.arc(cx, cy, r, sweep, sweep + 0.95); ctx.stroke();
  }} else if (kind === 'progress') {{
    const pct = (t % 2.5) / 2.5;
    ctx.strokeStyle = col; ctx.lineWidth = sw; ctx.globalAlpha = a * 0.18;
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
    const gr = ctx.createLinearGradient(cx - r, cy - r, cx + r, cy + r);
    gr.addColorStop(0, g0); gr.addColorStop(1, g1);
    ctx.strokeStyle = gr; ctx.lineCap = 'round'; ctx.globalAlpha = a * 0.95;
    ctx.beginPath(); ctx.arc(cx, cy, r, -Math.PI / 2, -Math.PI / 2 + TAU * pct); ctx.stroke();
    const ex = cx + Math.cos(-Math.PI / 2 + TAU * pct) * r, ey = cy + Math.sin(-Math.PI / 2 + TAU * pct) * r;
    ctx.fillStyle = g0; ctx.beginPath(); ctx.arc(ex, ey, sw * 0.65, 0, TAU); ctx.fill();
  }} else if (kind === 'spawning') {{
    const p = (t % 2.0) / 2.0, ease = 1 - (1 - p) ** 2;
    for (let i = 0; i < 6; i++) {{
      const ang = i * (TAU / 6) + p * 1.5;
      const dist = r * (1.08 - 0.72 * ease);
      ctx.fillStyle = i % 2 ? g0 : g1;
      ctx.globalAlpha = a * Math.sin(Math.PI * p);
      ctx.beginPath(); ctx.arc(cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist, S * 0.032 * (0.55 + 0.45 * (1 - p)), 0, TAU); ctx.fill();
    }}
  }} else if (kind === 'loading') {{
    const d = t * 3.6;
    ctx.strokeStyle = g0; ctx.lineWidth = sw; ctx.lineCap = 'round'; ctx.globalAlpha = a * 0.92;
    ctx.beginPath(); ctx.arc(cx, cy, r, d, d + 1.9); ctx.stroke();
    ctx.strokeStyle = g1; ctx.lineWidth = sw * 0.72; ctx.globalAlpha = a * 0.65;
    ctx.beginPath(); ctx.arc(cx, cy, r * 0.80, -d * 1.35, -d * 1.35 + 1.5); ctx.stroke();
  }} else if (kind === 'dictating') {{
    const by = cy + r * 0.78, gap = S * 0.068, bw = S * 0.036;
    ctx.fillStyle = col;
    for (let i = -2; i <= 2; i++) {{
      const h = S * (0.045 + 0.085 * Math.abs(Math.sin(t * 6.8 + i * 1.1)));
      ctx.globalAlpha = a * (0.65 + 0.35 * Math.abs(Math.sin(t * 5 + i)));
      ctx.beginPath(); ctx.roundRect(cx + i * gap - bw / 2, by - h / 2, bw, h, bw / 2); ctx.fill();
    }}
  }} else if (kind === 'sending') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.95 + i / 3) % 1;
      const px = cx + r * (0.28 + 0.78 * p), py = cy - r * (0.28 + 0.78 * p);
      ctx.strokeStyle = g0; ctx.lineWidth = sw * 0.75; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      ctx.globalAlpha = a * (1 - p);
      const sz = S * 0.048 * (1 - 0.25 * p);
      ctx.beginPath(); ctx.moveTo(px - sz, py - sz * 0.2); ctx.lineTo(px + sz * 0.4, py - sz * 0.4); ctx.lineTo(px + sz * 0.2, py + sz); ctx.stroke();
    }}
  }} else if (kind === 'receiving') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.95 + i / 3) % 1;
      const px = cx + r * (1.02 - 0.74 * p), py = cy - r * (1.02 - 0.74 * p);
      ctx.strokeStyle = g1; ctx.lineWidth = sw * 0.75; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      ctx.globalAlpha = a * p;
      const sz = S * 0.046;
      ctx.beginPath(); ctx.moveTo(px + sz * 0.3, py - sz); ctx.lineTo(px - sz * 0.4, py + sz * 0.4); ctx.lineTo(px + sz, py + sz * 0.2); ctx.stroke();
    }}
  }} else if (kind === 'uploading') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 1.05 + i / 3) % 1;
      const px = cx + (i - 1) * S * 0.14, py = cy + r * 0.72 - r * 1.48 * p;
      ctx.fillStyle = i === 1 ? g0 : g1;
      ctx.globalAlpha = a * Math.sin(Math.PI * p);
      ctx.beginPath(); ctx.roundRect(px - S * 0.018, py - S * 0.042, S * 0.036, S * 0.084, S * 0.018); ctx.fill();
    }}
  }} else if (kind === 'writing') {{
    const by = cy + r * 0.80, p = (t * 0.65) % 1, x0 = cx - r * 0.65, x1 = cx + r * 0.65;
    const curX = x0 + (x1 - x0) * p;
    ctx.strokeStyle = col; ctx.lineWidth = sw * 0.75; ctx.lineCap = 'round'; ctx.globalAlpha = a * 0.9;
    ctx.beginPath();
    for (let x = x0; x <= curX; x += Math.max(2, S * 0.015)) {{
      const u = (x - x0) / (x1 - x0);
      const y = by + Math.sin(u * 14) * S * 0.022;
      if (x === x0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }}
    ctx.stroke();
    // Tiny floating stylus nib at active tip
    const tipY = by + Math.sin(p * 14) * S * 0.022;
    ctx.save(); ctx.translate(curX, tipY); ctx.rotate(-0.65);
    ctx.fillStyle = g0; ctx.beginPath(); ctx.roundRect(0, -S * 0.02, S * 0.13, S * 0.04, S * 0.02); ctx.fill();
    ctx.restore();
  }} else if (kind === 'alerting') {{
    const pl = 0.5 + 0.5 * Math.sin(t * 10);
    ctx.strokeStyle = '#DC2626'; ctx.lineWidth = sw * (0.85 + 0.35 * pl); ctx.globalAlpha = a * (0.4 + 0.6 * pl);
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
    const bx = cx + r * 0.68, by = cy - r * 0.68, br = S * 0.085;
    ctx.fillStyle = '#DC2626'; ctx.globalAlpha = a;
    ctx.beginPath(); ctx.arc(bx, by, br, 0, TAU); ctx.fill();
    ctx.fillStyle = '#fff'; ctx.font = `800 ${{Math.round(S * 0.11)}}px system-ui`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText('!', bx, by + 1);
  }} else if (kind === 'bouncing') {{
    const u = (t * 1.45) % 1;
    const bx = cx + (u - 0.5) * r * 1.35;
    const by = cy - r * 0.62 - Math.abs(Math.sin(Math.PI * u * 2)) * S * 0.12;
    ctx.fillStyle = g0; ctx.globalAlpha = a * 0.95;
    ctx.beginPath(); ctx.arc(bx, by, S * 0.045, 0, TAU); ctx.fill();
  }} else if (kind === 'powering-down') {{
    const p = 0.5 + 0.5 * Math.cos(t * 2.1);
    ctx.strokeStyle = '#94A3B8'; ctx.lineWidth = sw * 0.8; ctx.globalAlpha = a * (0.25 + 0.45 * p);
    ctx.beginPath(); ctx.arc(cx, cy, r * (0.93 + 0.05 * p), 0, TAU); ctx.stroke();
  }}
  ctx.restore();
}}

function drawStar4(ctx, x, y, r, col) {{
  ctx.fillStyle = col;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {{
    const rad = i % 2 === 0 ? r : r * 0.32;
    const a = i * Math.PI / 4;
    if (i === 0) ctx.moveTo(x + Math.cos(a) * rad, y + Math.sin(a) * rad);
    else ctx.lineTo(x + Math.cos(a) * rad, y + Math.sin(a) * rad);
  }}
  ctx.closePath(); ctx.fill();
}}

function drawCue(ctx, cue, t, S, col, g0, g1) {{
  const cx = S / 2, cy = S / 2, r = S * 0.40;
  ctx.save();
  if (cue === 'confetti') {{
    const cols = ['#FACC15', '#22C55E', '#3B82F6', '#FB7185', '#A855F7'];
    for (let i = 0; i < 8; i++) {{
      const p = (t * 0.72 + i / 8) % 1;
      const ang = -Math.PI * 0.88 + i * 0.34;
      const dist = r * (0.58 + 0.52 * p);
      ctx.save();
      ctx.translate(cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist + p * p * S * 0.08);
      ctx.rotate(p * 6 + i);
      ctx.globalAlpha = Math.sin(Math.PI * p);
      ctx.fillStyle = cols[i % cols.length];
      ctx.fillRect(-S * 0.024, -S * 0.012, S * 0.048, S * 0.024);
      ctx.restore();
    }}
  }} else if (cue === 'sparkle' || cue === 'starburst' || cue === 'spark') {{
    const n = cue === 'starburst' ? 6 : 4;
    for (let i = 0; i < n; i++) {{
      const p = (t * 0.9 + i / n) % 1;
      const ang = -Math.PI * 0.85 + i * (TAU / n);
      const dist = r * (0.68 + 0.25 * p);
      ctx.globalAlpha = Math.sin(Math.PI * p);
      drawStar4(ctx, cx + Math.cos(ang) * dist, cy + Math.sin(ang) * dist, S * (0.042 + 0.018 * Math.sin(Math.PI * p)), i % 2 ? '#FACC15' : g0);
    }}
  }} else if (cue === 'zzz') {{
    ctx.font = `700 ${{Math.round(S * 0.095)}}px system-ui`;
    ctx.fillStyle = '#94A3B8'; ctx.textAlign = 'center';
    for (let i = 0; i < 3; i++) {{
      const p = (t * 0.42 + i / 3) % 1;
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.9;
      ctx.fillText(i === 2 ? 'Z' : 'z', cx + r * (0.35 + 0.45 * p), cy - r * (0.28 + 0.58 * p));
    }}
  }} else if (cue === 'question' || cue === 'dizzy') {{
    const bob = Math.sin(t * 4.5) * S * 0.03;
    ctx.font = `800 ${{Math.round(S * 0.14)}}px system-ui`;
    ctx.fillStyle = '#F59E0B'; ctx.textAlign = 'center';
    ctx.fillText('?', cx + r * 0.66, cy - r * 0.52 + bob);
  }} else if (cue === 'alert' || cue === 'shock') {{
    const sc = 1 + 0.12 * Math.sin(t * 9);
    ctx.save(); ctx.translate(cx + r * 0.66, cy - r * 0.58); ctx.scale(sc, sc);
    ctx.fillStyle = cue === 'alert' ? '#DC2626' : '#F59E0B';
    ctx.beginPath(); ctx.arc(0, 0, S * 0.075, 0, TAU); ctx.fill();
    ctx.fillStyle = '#fff'; ctx.font = `800 ${{Math.round(S * 0.10)}}px system-ui`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText('!', 0, 1);
    ctx.restore();
  }} else if (cue === 'code' || cue === 'terminal') {{
    const p = 0.5 + 0.5 * Math.sin(t * 6);
    ctx.fillStyle = col; ctx.globalAlpha = 0.65 + 0.35 * p;
    ctx.font = `800 ${{Math.round(S * 0.10)}}px ui-monospace,Menlo,monospace`; ctx.textAlign = 'center';
    ctx.fillText(cue === 'code' ? '</>' : '>_', cx + r * 0.64, cy - r * 0.58 - p * S * 0.02);
  }} else if (cue === 'stream') {{
    const by = cy + r * 0.80;
    for (let i = 0; i < 3; i++) {{
      const w = S * (0.14 + 0.10 * Math.abs(Math.sin(t * 5 + i * 1.3)));
      ctx.fillStyle = col; ctx.globalAlpha = 0.45 + 0.45 * (i === 1 ? 1 : 0.6);
      ctx.beginPath(); ctx.roundRect(cx - w / 2, by + (i - 1) * S * 0.032, w, S * 0.018, S * 0.009); ctx.fill();
    }}
  }} else if (cue === 'listen') {{
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.8 + i * 0.5) % 1;
      ctx.strokeStyle = col; ctx.lineWidth = S * 0.022; ctx.lineCap = 'round'; ctx.globalAlpha = (1 - p) * 0.8;
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.76 + 0.26 * p), -0.45, 0.45); ctx.stroke();
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.76 + 0.26 * p), Math.PI - 0.45, Math.PI + 0.45); ctx.stroke();
    }}
  }} else if (cue === 'work') {{
    const deg = t * 4.5;
    ctx.strokeStyle = col; ctx.lineWidth = S * 0.028; ctx.lineCap = 'round'; ctx.globalAlpha = 0.78;
    ctx.beginPath(); ctx.arc(cx, cy, r, deg, deg + 2.2); ctx.stroke();
    for (let i = 0; i < 3; i++) {{
      const p = (t * 1.9 + i / 3) % 1;
      const sx = cx - r * 0.95 + p * S * 0.14, sy = cy - S * 0.08 + i * S * 0.08;
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.8;
      ctx.beginPath(); ctx.moveTo(sx, sy); ctx.lineTo(sx - S * 0.08, sy); ctx.stroke();
    }}
  }} else if (cue === 'steam') {{
    for (let i = 0; i < 3; i++) {{
      const p = (t * 1.3 + i / 3) % 1;
      ctx.fillStyle = '#EF4444'; ctx.globalAlpha = (1 - p) * 0.65;
      ctx.beginPath(); ctx.arc(cx + (i - 1) * S * 0.14, cy - r * (0.48 + 0.48 * p), S * (0.025 + 0.022 * p), 0, TAU); ctx.fill();
    }}
  }} else if (cue === 'blush') {{
    const p = 0.6 + 0.4 * Math.sin(t * 3.5);
    ctx.fillStyle = '#F472B6'; ctx.globalAlpha = 0.24 * p;
    ctx.beginPath(); ctx.arc(cx - S * 0.14, cy + S * 0.02, S * 0.085, 0, TAU); ctx.fill();
    ctx.beginPath(); ctx.arc(cx + S * 0.14, cy + S * 0.02, S * 0.085, 0, TAU); ctx.fill();
  }} else if (cue === 'rain' || cue === 'sweat') {{
    ctx.fillStyle = '#38BDF8';
    const count = cue === 'rain' ? 3 : 1;
    for (let i = 0; i < count; i++) {{
      const p = (t * 1.1 + i / count) % 1;
      const dx = cue === 'sweat' ? cx + r * 0.58 : cx + (i - 1) * S * 0.16;
      const dy = cy - r * 0.55 + p * S * 0.24;
      ctx.globalAlpha = Math.sin(Math.PI * p) * 0.88;
      ctx.beginPath(); ctx.arc(dx, dy, S * 0.026, 0, TAU); ctx.fill();
    }}
  }} else if (cue === 'music') {{
    ctx.font = `700 ${{Math.round(S * 0.11)}}px system-ui`; ctx.fillStyle = col;
    for (let i = 0; i < 2; i++) {{
      const p = (t * 0.62 + i * 0.5) % 1;
      ctx.globalAlpha = Math.sin(Math.PI * p);
      ctx.fillText(i ? '♫' : '♪', cx + r * (0.45 + 0.25 * Math.sin(p * 4)), cy - r * (0.30 + 0.55 * p));
    }}
  }} else if (cue === 'bell') {{
    for (let i = 0; i < 2; i++) {{
      const p = (t * 1.1 + i * 0.5) % 1;
      ctx.strokeStyle = '#22C55E'; ctx.lineWidth = S * 0.024; ctx.globalAlpha = (1 - p) * 0.85;
      ctx.beginPath(); ctx.arc(cx, cy, r * (0.72 + 0.34 * p), 0, TAU); ctx.stroke();
    }}
  }} else if (cue === 'check') {{
    ctx.strokeStyle = '#22C55E'; ctx.lineWidth = S * 0.030; ctx.globalAlpha = 0.85;
    ctx.beginPath(); ctx.arc(cx, cy, r, 0, TAU); ctx.stroke();
  }} else if (cue === 'gleam') {{
    const p = (t * 0.55) % 1;
    ctx.save(); ctx.translate(cx, cy); ctx.rotate(-0.55);
    ctx.strokeStyle = '#FDE047'; ctx.lineWidth = S * 0.045; ctx.lineCap = 'round';
    ctx.globalAlpha = Math.sin(Math.PI * p) * 0.50;
    const x = -r + p * r * 2;
    ctx.beginPath(); ctx.moveTo(x, -r * 0.55); ctx.lineTo(x, r * 0.55); ctx.stroke();
    ctx.restore();
  }} else if (cue === 'ring3d') {{
    ctx.strokeStyle = col; ctx.lineWidth = S * 0.022; ctx.globalAlpha = 0.42;
    ctx.beginPath(); ctx.ellipse(cx, cy + S * 0.33, S * 0.34, S * 0.08, 0, 0, TAU); ctx.stroke();
  }} else if (cue === 'read' || cue === 'circuit' || cue === 'target' || cue === 'squint') {{
    const p = 0.5 + 0.5 * Math.sin(t * 3.5);
    ctx.strokeStyle = col; ctx.lineWidth = S * 0.022; ctx.globalAlpha = 0.30 + 0.35 * p;
    ctx.setLineDash([S * 0.08, S * 0.06]);
    ctx.beginPath(); ctx.arc(cx, cy, r, t, t + TAU); ctx.stroke();
    ctx.setLineDash([]);
  }}
  ctx.restore();
}}

function drawBot(cv, bot, isHero = false) {{
  const r = cv.getBoundingClientRect();
  const S = r.width || cv.clientWidth || (isHero ? 340 : 116);
  const px = Math.max(1, Math.round(S * RS));
  if (cv.width !== px || cv.height !== px) {{ cv.width = px; cv.height = px; }}
  const ctx = cv.getContext('2d');
  const k = px / S;
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.clearRect(0, 0, S, S);

  const f = bot.frame(isHero && curDisabled);
  const col = f.gray ? '#94A3B8' : solidOf();
  const [g0, g1] = f.gray ? ['#94A3B8', '#64748B'] : gradOf();
  const cx = S / 2, cy = S / 2;
  const unit = S / 512;

  // 1. Dynamic contact shadow
  ctx.save();
  ctx.fillStyle = DARK ? 'rgba(0,0,0,0.42)' : 'rgba(15,23,42,0.14)';
  ctx.globalAlpha = f.alpha * (1 - 0.55 * f.m);
  ctx.beginPath();
  ctx.ellipse(cx + f.ox * unit * 0.5, S * 0.855, S * 0.21 * f.shadow, S * 0.036 * f.shadow, 0, 0, TAU);
  ctx.fill();
  ctx.restore();

  // 2. Hero Evolution Back Layer (Lv.4 glow / Lv.5 golden aura)
  if (isHero && curEvo >= 4 && !curDisabled) {{
    const backImg = getImg(EVO_ASSETS[String(curEvo)].img);
    if (backImg) {{
      ctx.save();
      ctx.globalAlpha = (0.78 + 0.22 * Math.sin(f.t * 2.6)) * (1 - 0.5 * f.m);
      ctx.drawImage(backImg, -f.gx * 5, -f.gy * 5, S, S);
      ctx.restore();
    }}
  }}

  // 3. Soft Morph core medallion backdrop when morphed
  if (f.m > 0.04) {{
    const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
    const medCy = bottomMorph ? S * 0.43 : cy;
    const medR = (bottomMorph ? S * 0.235 : S * 0.245) * f.m;
    ctx.save();
    ctx.fillStyle = DARK ? 'rgba(255,255,255,0.055)' : 'rgba(15,23,42,0.045)';
    ctx.strokeStyle = col;
    ctx.lineWidth = S * 0.018;
    ctx.globalAlpha = f.m * 0.9;
    ctx.beginPath();
    ctx.arc(cx, medCy, medR, 0, TAU);
    ctx.fill();
    ctx.globalAlpha = f.m * 0.30;
    ctx.stroke();
    ctx.restore();
  }}

  // 4. Clean 2.5D Spring-Physics Actor Sprite (smoothly centers into medallion during Morph!)
  const spriteImg = getImg(actorSrcFor(f.ex, f.m)) || getImg(curMember.poses.idle);
  if (spriteImg) {{
    ctx.save();
    const bottomMorph = (f.morph === 'dots' || f.morph === 'dictating' || f.morph === 'writing');
    const anchorY = S * 0.82;
    const targetMorphCy = bottomMorph ? S * 0.43 : cy;
    const pivotY = anchorY * (1 - f.m) + targetMorphCy * f.m;
    const morphCore = 1 - 0.46 * f.m;
    const yawRad = f.yaw * Math.PI / 180;
    const cosY = Math.cos(yawRad);
    // Smooth 2.5D horizontal foreshortening (never vanishes to zero width at 90°)
    const scaleYaw = (cosY >= 0 ? 1 : -1) * (0.24 + 0.76 * Math.abs(cosY));
    const skewY = Math.sin(yawRad) * 0.055;
    const pitchShift = (f.pitch / 24) * S * 0.03 * (1 - f.m);

    ctx.translate(cx + f.ox * unit, pivotY + f.oy * unit + pitchShift);
    ctx.rotate(f.rot * Math.PI / 180);
    ctx.transform(1, skewY, 0, 1, 0, 0);
    ctx.scale(f.sx * morphCore * scaleYaw, f.sy * morphCore);
    ctx.globalAlpha = f.alpha;
    if (f.gray > 0.08 && 'filter' in ctx) {{
      ctx.filter = `grayscale(${{Math.round(f.gray * 92)}}%)`;
    }}
    const drawS = S * 0.90;
    const localYNormal = -anchorY + (S - drawS) / 2;
    const localYMorph = -drawS / 2;
    const localY = localYNormal * (1 - f.m) + localYMorph * f.m;
    ctx.drawImage(spriteImg, -drawS / 2, localY, drawS, drawS);
    ctx.filter = 'none';
    ctx.restore();
  }}

  // 5. Hero Evolution Front Layer (Lv.1-3 trim/medals) & Dust
  if (isHero && !curDisabled) {{
    if (curEvo >= 1 && curEvo <= 3 && curSet.set === 'doi-hinh') {{
      const frontImg = getImg(EVO_ASSETS[String(curEvo)].img);
      if (frontImg) {{
        ctx.save();
        ctx.globalAlpha = f.alpha * (1 - 0.65 * f.m);
        ctx.drawImage(frontImg, f.gx * 6 + f.ox * unit, f.gy * 6 + f.oy * unit, S, S);
        ctx.restore();
      }}
    }}
    if (curDust >= 1) {{
      const dImg = getImg(EVO_ASSETS['dust' + curDust].img);
      if (dImg) {{
        ctx.save();
        ctx.globalAlpha = 0.85 * (1 - 0.5 * f.m);
        ctx.drawImage(dImg, f.gx * 8, f.gy * 8, S, S);
        ctx.restore();
      }}
    }}
  }}

  // 6. Morph Indicator Overlay
  if (f.morph && f.m > 0.02) {{
    drawMorph(ctx, f.morph, f.t, f.m, S, col, g0, g1);
  }}

  // 7. Expressive Reaction / Activity Cue
  if (f.ex.cue && !(isHero && curDisabled)) {{
    drawCue(ctx, f.ex.cue, f.t, S, col, g0, g1);
  }}

  // 8. Spark Poke Ring
  if (f.spark > 0.02) {{
    ctx.save();
    ctx.strokeStyle = col;
    ctx.lineWidth = S * 0.028;
    ctx.globalAlpha = f.spark * 0.65;
    ctx.beginPath(); ctx.arc(cx, cy, S * (0.32 + 0.14 * f.spark), 0, TAU); ctx.stroke();
    ctx.restore();
  }}
}}

/* ---------- Build All 54 Expression Cards (4 Sections) ---------- */
const GROUPS = {{ work: 'g-work', react: 'g-react', morph: 'g-morph', other: 'g-other' }};
const cards = {{}};
const io = new IntersectionObserver(es => es.forEach(e => {{
  const c = cards[e.target._key];
  if (c) c.bot.vis = e.isIntersecting;
}}), {{ rootMargin: '100px' }});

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
  const bot = new BotInstance(ex.slug, (phaseSeed += 0.37));
  cards[ex.slug] = {{ el, cv, bot }};
  el.onclick = () => selectExpression(ex.slug, true);
}}

/* ---------- Hero Bot & Workday Demo ---------- */
const bigCv = document.getElementById('big');
const heroBot = new BotInstance('working', 0);
let selectedExpr = 'working';

function selectExpression(slug, fromUser) {{
  const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
  selectedExpr = ex.slug;
  Object.values(cards).forEach(c => c.el.classList.remove('sel'));
  if (cards[ex.slug]) cards[ex.slug].el.classList.add('sel');
  if (fromUser) {{ demo.on = false; syncDemoBtn(); }}
  heroBot.setExpression(ex.slug);

  document.getElementById('bigName').textContent = `${{ex.vn}} · ${{ex.slug}}`;
  document.getElementById('bigDesc').textContent = ex.when;
  document.getElementById('bigSpec').innerHTML =
    `<b>Bộ đang xem:</b> ${{curSet.title}} (${{curMember.name}}) · <b>Clip:</b> <code>${{ex.clip}}</code> · <b>Lõi 6-state:</b> <code>${{ex.coreState}}</code>` +
    (ex.morph ? ` · <b>Morph:</b> <code>${{ex.morph}}</code>` : '') +
    (ex.next ? ` · <b>Tự chuyển:</b> <code>${{ex.next}}</code> (sau ${{ex.holdSec}}s)` : '');
  document.getElementById('bigSrc').innerHTML = ex.src === 'app'
    ? '<span class="chip ok">app dùng</span> ánh xạ trực tiếp từ trạng thái thực thi của agent trong <code>AvatarExpressions.kt</code>'
    : '<span class="chip inf">bộ mẫu</span> dùng cho phản ứng cảm xúc, milestone Evolution và màn trình diễn';
}}

document.querySelectorAll('[data-poke]').forEach(b => b.onclick = () => heroBot.poke(b.dataset.poke));
bigCv.onclick = () => heroBot.poke('bounce');

let gazeOn = true;
const gazeBtn = document.getElementById('gazeBtn');
gazeBtn.onclick = () => {{
  gazeOn = !gazeOn;
  gazeBtn.classList.toggle('on', gazeOn);
  if (!gazeOn) heroBot.setGaze(null);
}};
function handlePointer(e) {{
  if (!gazeOn) return;
  const r = bigCv.getBoundingClientRect();
  const p = e.touches ? e.touches[0] : e;
  const nx = clamp((p.clientX - (r.left + r.width / 2)) / (r.width * 0.75), -1, 1);
  const ny = clamp((p.clientY - (r.top + r.height / 2)) / (r.height * 0.75), -1, 1);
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
document.getElementById('demoBtn').onclick = () => {{
  demo.on = !demo.on; syncDemoBtn();
  if (demo.on) demoGo(demo.i);
}};
let spd = 1;
document.getElementById('spd').onchange = e => spd = +e.target.value;

/* ---------- Set Switcher, Member Roster, Evolution & JSON Spec ---------- */
function renderSetLists() {{
  const q = curSearch.trim().toLowerCase();
  const list = CATALOG.filter(s =>
    (curTierFilter === 'all' || s.tier === curTierFilter) &&
    (!q || s.title.toLowerCase().includes(q) || s.set.toLowerCase().includes(q) || s.style.toLowerCase().includes(q))
  );

  // Quick horizontal strip
  document.getElementById('setStrip').innerHTML = list.map(s => `
    <div class="set-pill ${{s.set === curSet.set ? 'on' : ''}}" data-set="${{s.set}}">
      <img src="${{s.thumb}}" loading="lazy" alt="${{s.title}}">
      <div>
        <div class="st-t">${{s.title}}</div>
        <div class="st-s">${{s.set}} · ${{s.tier === 'internal' ? 'NỘI BỘ' : s.tier}}</div>
      </div>
    </div>
  `).join('');

  // Section 6 full catalog grid
  document.getElementById('allSetsGrid').innerHTML = list.map(s => `
    <div class="set-card ${{s.tier === 'internal' ? 'internal' : ''}} ${{s.set === curSet.set ? 'on' : ''}}" data-set="${{s.set}}">
      <div class="set-card-top">
        <img src="${{s.thumb}}" loading="lazy" alt="${{s.title}}">
        <div>
          <div class="title">${{s.title}}</div>
          <div class="slug">${{s.set}}</div>
          <span class="badge ${{s.tier}}" style="margin-top:3px;display:inline-block">${{s.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : s.tier}}</span>
        </div>
      </div>
      <div class="desc">${{s.style}}</div>
    </div>
  `).join('');

  document.querySelectorAll('[data-set]').forEach(el => {{
    el.onclick = () => switchSet(el.dataset.set, true);
  }});
}}

function renderRosterAndMeta() {{
  preloadActiveMember();

  const b = document.getElementById('activeSetBadge');
  b.className = 'badge ' + curSet.tier;
  b.textContent = curSet.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : curSet.tier.toUpperCase();

  const memSel = document.getElementById('memberSel');
  memSel.innerHTML = curSet.members.map(m => `<option value="${{m.slug}}" ${{m.slug === curMember.slug ? 'selected' : ''}}>${{m.name}}</option>`).join('');

  document.getElementById('setLinks').innerHTML =
    `<b>Tài sản bộ ${{curSet.title}}:</b> ` +
    `<a href="${{curSet.contact}}" target="_blank">Contact Sheet PNG</a> · ` +
    `<a href="${{curSet.rive}}" target="_blank">Rive Spec</a> · ` +
    `<a href="${{curMember.svg}}" target="_blank">SVG 60fps gốc</a> · ` +
    `<a href="${{curMember.animWebp}}" target="_blank">Animated WebP (Android)</a>`;

  document.getElementById('rosterTitle').textContent = `${{curSet.title}} (${{curSet.set}})`;
  document.getElementById('rosterGrid').innerHTML = curSet.members.map(m => `
    <div class="m-card ${{m.slug === curMember.slug ? 'on' : ''}}" data-m="${{m.slug}}">
      <img src="${{m.poses.idle}}" loading="lazy" alt="${{m.name}}">
      <div class="mn">${{m.short}}</div>
      <div class="ms">${{m.slug}}</div>
    </div>
  `).join('');
  document.querySelectorAll('[data-m]').forEach(el => {{
    el.onclick = () => {{
      curMember = curSet.members.find(m => m.slug === el.dataset.m) || curSet.members[0];
      renderRosterAndMeta();
      selectExpression(selectedExpr, false);
    }};
  }});

  // Multi-size preview strip (16/24/32/48/72dp)
  document.getElementById('miniStrip').innerHTML =
    '<span class="note" style="font-weight:600">Kiểm đa cỡ (dp):</span>' +
    [16, 24, 32, 48, 72].map(sz => {{
      const src = sz <= 24 ? curMember.glyph : curMember.poses.idle;
      return `<div class="msz"><img src="${{src}}" style="width:${{sz}}px;height:${{sz}}px">${{sz}}dp</div>`;
    }}).join('');

  // Exportable JSON Spec for active set
  const activeJson = {{
    set: curSet.set,
    title: curSet.title,
    tier: curSet.tier,
    ipFlag: curSet.ip,
    activeMember: curMember.slug,
    members: curSet.members.map(m => m.slug),
    expressionsCount: SPEC.expressions.length,
    expressions: SPEC.expressions,
    clips: SPEC.clips,
    activityMap: SPEC.activityMap,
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
  selectExpression(selectedExpr, false);
  heroBot.poke('spark');
  if (scrollTop) window.scrollTo({{ top: 0, behavior: 'smooth' }});
}}

document.getElementById('memberSel').onchange = e => {{
  curMember = curSet.members.find(m => m.slug === e.target.value) || curSet.members[0];
  renderRosterAndMeta();
  selectExpression(selectedExpr, false);
}};
document.getElementById('evoSel').onchange = e => {{ curEvo = +e.target.value; }};
document.getElementById('dustSel').onchange = e => {{ curDust = +e.target.value; }};
document.getElementById('disChk').onchange = e => {{ curDisabled = e.target.checked; }};
const redChk = document.getElementById('redChk');
redChk.checked = curReduceMotion;
redChk.onchange = e => {{ curReduceMotion = e.target.checked; }};

document.querySelectorAll('.tf').forEach(b => b.onclick = () => {{
  document.querySelectorAll('.tf').forEach(x => x.classList.remove('on'));
  b.classList.add('on');
  curTierFilter = b.dataset.t;
  renderSetLists();
}});
document.getElementById('setSearch').oninput = e => {{ curSearch = e.target.value; renderSetLists(); }};

// Evolution 12-layer roster
const evoCards = [
  ['Lv.1 Tập Sự', EVO_ASSETS['1'].img],
  ['Lv.2 Chính Thức', EVO_ASSETS['2'].img],
  ['Lv.3 Kỳ Cựu', EVO_ASSETS['3'].img],
  ['Lv.4 Huyền Thoại', EVO_ASSETS['4'].img],
  ['Lv.5 Vàng', EVO_ASSETS['5'].img],
  ['Lớp Bụi', EVO_ASSETS.dust1.img],
  ['Lớp Phai', EVO_ASSETS.dust2.img],
  ...EVO_ASSETS.medals.map(m => [m.name, m.img]),
];
document.getElementById('evoRoster').innerHTML = evoCards.map(([lbl, src]) =>
  `<div class="m-card"><img src="${{src}}" loading="lazy"><div class="mn">${{lbl}}</div></div>`
).join('');

/* ---------- Engineering Tables (Sections 7 & 8) ---------- */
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

/* ---------- Initialize & 60fps Main Loop ---------- */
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
  drawBot(bigCv, heroBot, true);

  for (const c of Object.values(cards)) {{
    if (!c.bot.vis) continue;
    c.bot.acc += dt;
    if (c.bot.acc < 1 / 30) continue;
    c.bot.step(c.bot.acc);
    c.bot.acc = 0;
    drawBot(c.cv, c.bot, false);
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
    print(f"Built 56-set 54-expression Studio -> {p} ({p.stat().st_size} bytes)")
