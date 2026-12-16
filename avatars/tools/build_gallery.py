#!/usr/bin/env python3
"""
Builds `avatars/gallery.html` — AndroidCode's 100% ORIGINAL Multi-World Bot Stage
& Mobile Workspace Simulator covering ALL 56 authentic AndroidCode art worlds (560 members).

- Preserves 100% of every set's authentic original vector artwork (all 614 clean
  multi-layer SVGs embedded cleanly with `#state-bg` stripped so ZERO static ring clutter!).
- Animates each bot's real semantic SVG layers (`#base`, `#body/#jersey/#pattern/#number`,
  `#accessory`, `#detail`) independently with critically-damped springs + world-specific
  physics (top-hook pendulum lanterns, Z-axis pressing keycaps, buoyant water puppets,
  hovering spacecraft/mecha/neon circuits, athletic tabletop Đội Hình figurines).
- Synchronized 60fps World-Native Atmosphere & AndroidCode Developer HUD Canvas.
- Original AndroidCode Mobile IDE Simulator showing real-time agent logs & live
  multi-size Android previews (16dp / 24dp / 48dp / 72dp).
- Works 100% offline via `file://` in Chrome, Edge, Firefox, Safari.
"""

from __future__ import annotations
import json
from pathlib import Path
import re
import sys
from lxml import etree

TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

import doi_hinh_svg as dh
import motion_spec as ms
import studio_modules_js as sm
import world_puppeteer_js as wp
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def clean_multilayer_svg(svg_path: Path) -> str:
    """Strip static `#state-bg` ring and CSS `<style>`, unwrap `.anim-*`, keep clean semantic layers."""
    root = etree.fromstring(svg_path.read_text(encoding="utf-8").encode("utf-8"))
    for ch in list(root):
        tag = etree.QName(ch).localname.lower()
        if tag == "style" or ch.get("id") == "state-bg" or ch.get("class") == "anim-ring":
            root.remove(ch)
            continue
        if tag == "g" and ch.get("class") in ("anim-actor", "anim-detail", "anim-evo"):
            idx = list(root).index(ch)
            for sub in list(ch):
                ch.remove(sub)
                root.insert(idx, sub)
                idx += 1
            root.remove(ch)
    s = etree.tostring(root, encoding="unicode")
    s = re.sub(r">\s+<", "><", s)
    return s


def build_catalog_and_svgs():
    catalog = []
    svg_bank = {}

    # 1. Core Đội Hình (all 10 members × all 6 authentic full-body poses!)
    core_members = []
    for idx, m in enumerate(dh.CORE_MEMBERS):
        v = m["variant"]
        pose_keys = {}
        for st in dh.STATES:
            key = f"doi-hinh/{v}/{st}"
            svg_bank[key] = clean_multilayer_svg(AVATARS_DIR / f"core-doi-hinh/src/doi-hinh/doi-hinh_{v}_{st}.svg")
            pose_keys[st] = key
        core_members.append({
            "idx": idx,
            "slug": v,
            "name": f"{m['name_vi']} (#{m['number']})" if m["number"] else m["name_vi"],
            "short": m["name_vi"],
            "poses": pose_keys,
            "glyph": f"core-doi-hinh/export/webp/avatar_doi-hinh_{v}_glyph24_24.webp",
            "thumb": f"core-doi-hinh/export/actor/actor_doi-hinh_{v}_idle_256.webp",
            "svg": f"core-doi-hinh/src/doi-hinh/doi-hinh_{v}_idle.svg",
            "animWebp": f"core-doi-hinh/export/webp-animated/avatar_doi-hinh_{v}_working_192_anim.webp",
        })
    catalog.append({
        "set": "doi-hinh",
        "title": "Đội Hình (Hệ Lõi)",
        "tier": "core",
        "ip": "goc",
        "rep": "tien-dao",
        "style": "Tượng cầu thủ bàn bi-lắc nguyên bản · 10 vai trò × 6 dáng gốc + số áo vector + Tiến hoá Lv.0–5",
        "contact": "qa/doi-hinh-contact.png",
        "rive": "core-doi-hinh/riv/doi-hinh.rive-spec.md",
        "thumb": "core-doi-hinh/export/actor/actor_doi-hinh_tien-dao_idle_256.webp",
        "members": core_members,
    })

    # 2. All 55 Skins (every single one of the 550 unique members' real multi-layer SVG!)
    def add_group(defs, tier_name, is_internal=False):
        for s in defs:
            slug = s["set"]
            rep = s["rep"]
            base_rel = f"internal-only/{slug}" if is_internal else f"skins/{tier_name}/{slug}"
            src_root = (AVATARS_DIR / "internal-only" / slug) if is_internal else (AVATARS_DIR / "skins" / tier_name / slug)
            members = []
            for idx, m in enumerate(s["members"]):
                key = f"{slug}/{m}/idle"
                svg_bank[key] = clean_multilayer_svg(src_root / f"src/{slug}/{slug}_{m}.svg")
                members.append({
                    "idx": idx,
                    "slug": m,
                    "name": m.replace("-", " ").title(),
                    "short": m,
                    "poses": {"idle": key},
                    "glyph": f"{base_rel}/export/webp/avatar_{slug}_{m}_idle_24.webp",
                    "thumb": f"{base_rel}/export/actor/actor_{slug}_{m}_idle_256.webp",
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
    return catalog, svg_bank


def build_gallery() -> Path:
    catalog, svg_bank = build_catalog_and_svgs()
    spec = ms.build_motion_spec()
    engine_js = wp.get_puppeteer_engine_js()
    studio_js = sm.get_squad_and_seed_js()

    page = f"""<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>AndroidCode Bot Studio — 56 Thế Giới Nguyên Bản × 54 Biểu Cảm Sống 60fps</title>
<style>
:root{{--bg:#FAF9F5;--card:#FFFFFF;--ink:#141413;--mute:#646973;--line:#E5E4DE;--acc:#2F6FD6;--ok:#2E9E5B;--warn:#D97706;--err:#D7263D;--chip:#EFECE4;--stageBg:#F4F2EA;--termBg:#151921;--termInk:#D8E2F0}}
[data-theme=dark]{{--bg:#0E1116;--card:#161B22;--ink:#E6EDF3;--mute:#8B949E;--line:#2A313C;--acc:#58A6FF;--ok:#3FB950;--warn:#F2B53C;--err:#FF6B6B;--chip:#21262D;--stageBg:#11161E;--termBg:#0A0D12;--termInk:#C9D1D9}}
*{{box-sizing:border-box}}
html{{-webkit-text-size-adjust:100%}}
body{{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;padding-bottom:72px;transition:background .2s,color .2s}}
header{{padding:22px 16px 10px;max-width:1220px;margin:0 auto}}
h1{{font-size:23px;margin:0 0 5px;letter-spacing:-.35px;display:flex;align-items:center;gap:10px;flex-wrap:wrap}}
h2{{font-size:18px;margin:34px 0 4px;letter-spacing:-.2px}}
.sub{{color:var(--mute);font-size:13.5px;margin:0}}
main{{max-width:1220px;margin:0 auto;padding:0 16px}}
.live-pill{{display:inline-flex;align-items:center;gap:6px;font-size:11.5px;font-weight:700;padding:3px 10px;border-radius:99px;background:rgba(46,158,91,.15);color:var(--ok)}}
.live-pill i{{width:7px;height:7px;border-radius:50%;background:currentColor;display:block;animation:acPulse 1.3s ease-in-out infinite}}
@keyframes acPulse{{0%,100%{{opacity:1;transform:scale(1)}}50%{{opacity:.35;transform:scale(.75)}}}}
.bar{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:10px 0}}
.chip{{display:inline-flex;align-items:center;gap:5px;background:var(--chip);border-radius:99px;padding:2px 9px;font-size:11.8px;color:var(--mute);white-space:nowrap}}
.chip.ok{{color:var(--ok)}}.chip.inf{{color:var(--warn)}}
.badge{{font-size:10.5px;font-weight:700;padding:2px 8px;border-radius:99px;text-transform:uppercase;letter-spacing:.25px}}
.badge.core{{background:#2E9E5B;color:#fff}}.badge.free{{background:#0284C7;color:#fff}}.badge.premium{{background:#D97706;color:#fff}}.badge.seasonal{{background:#7C3AED;color:#fff}}.badge.internal{{background:#DC2626;color:#fff}}
button,select,input[type=search]{{font:inherit;font-size:13.2px;color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:10px;padding:6px 11px;cursor:pointer;transition:border-color .15s,background .15s}}
input[type=search]{{cursor:text;min-width:190px}}
button:hover,select:hover{{border-color:var(--acc)}}
button.on{{background:var(--acc);border-color:var(--acc);color:#fff}}
.sw{{display:flex;gap:6px;flex-wrap:wrap;align-items:center}}
.sw i{{width:20px;height:20px;border-radius:50%;border:2px solid transparent;cursor:pointer;display:block;transition:transform .12s}}
.sw i:hover{{transform:scale(1.12)}}.sw i.on{{border-color:var(--ink);transform:scale(1.1)}}
.panel{{background:var(--card);border:1px solid var(--line);border-radius:18px;padding:16px}}
.set-strip-wrap{{margin:10px 0 14px;background:var(--card);border:1px solid var(--line);border-radius:16px;padding:12px}}
.set-strip{{display:flex;gap:8px;overflow-x:auto;padding:4px 2px 6px;scrollbar-width:thin}}
.set-pill{{flex:0 0 auto;display:flex;align-items:center;gap:8px;padding:6px 11px 6px 7px;border-radius:12px;border:1px solid var(--line);background:var(--bg);cursor:pointer;transition:border-color .15s,transform .12s}}
.set-pill:hover{{border-color:var(--acc);transform:translateY(-1px)}}
.set-pill.on{{border-color:var(--acc);background:rgba(47,111,214,.11);box-shadow:0 0 0 1px var(--acc) inset}}
.set-pill img{{width:36px;height:36px;object-fit:contain;display:block}}
.set-pill .st-t{{font-size:12.5px;font-weight:650;line-height:1.15;white-space:nowrap}}
.set-pill .st-s{{font-size:10.5px;color:var(--mute);line-height:1.1}}
.stage{{display:grid;grid-template-columns:minmax(0,376px) 1fr;gap:20px;align-items:start}}
@media(max-width:860px){{.stage{{grid-template-columns:1fr}}}}
.hero-box{{background:var(--stageBg);border:1px solid var(--line);border-radius:18px;padding:12px 10px 10px;text-align:center}}
.rig-stage{{position:relative;width:100%;max-width:340px;aspect-ratio:1;margin:0 auto;cursor:grab;user-select:none;touch-action:none}}
.rig-stage.grabbing{{cursor:grabbing}}
.gesture-hint{{font-size:11.2px;color:var(--mute);margin:2px 0 6px;letter-spacing:.1px}}
.rig-stage .bg-layer,.rig-stage .svg-layer,.rig-stage .fx-layer{{position:absolute;inset:0;width:100%;height:100%;pointer-events:none}}
.rig-stage .bg-layer{{z-index:0}}
.rig-stage .svg-layer{{z-index:1;padding:10px}}
.rig-stage .fx-layer{{z-index:2}}
.world-tag{{display:inline-flex;align-items:center;gap:6px;font-size:11.5px;font-weight:600;padding:3px 10px;border-radius:99px;background:var(--card);border:1px solid var(--line);color:var(--mute);margin-bottom:6px}}
.cap{{font-size:20px;font-weight:700;margin:0 0 4px;display:flex;align-items:center;gap:8px;flex-wrap:wrap}}
.kv{{font-size:13px;color:var(--mute);margin:3px 0}}.kv b{{color:var(--ink);font-weight:600}}
/* Authentic AndroidCode Mobile IDE Simulator Card */
.ide-card{{background:var(--termBg);color:var(--termInk);border-radius:14px;padding:12px 14px;margin:10px 0;border:1px solid rgba(148,163,184,.18)}}
.ide-top{{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;margin-bottom:8px}}
.ide-dots{{display:flex;align-items:center;gap:6px;font-size:11.5px;font-family:ui-monospace,Menlo,Consolas,monospace;color:#8B949E}}
.ide-dots i{{width:8px;height:8px;border-radius:50%;display:inline-block}}
.ide-log{{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12.5px;line-height:1.45;padding:8px 10px;border-radius:9px;background:rgba(255,255,255,.04);color:#7EE787;margin-bottom:10px}}
.ide-sizes{{display:flex;align-items:center;gap:12px;flex-wrap:wrap}}
.ide-sz{{display:flex;align-items:center;gap:6px;background:rgba(255,255,255,.05);padding:4px 9px;border-radius:10px;font-size:11px;color:#9CA3AF}}
.ide-sz img{{display:block;object-fit:contain}}
.ctrl-grid{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:10px 0;padding:10px 12px;border-radius:12px;background:var(--bg);border:1px solid var(--line)}}
.ctrl-grid label{{font-size:12px;color:var(--mute);font-weight:600;display:inline-flex;align-items:center;gap:5px}}
.tl{{display:flex;flex-wrap:wrap;gap:5px;margin-top:6px}}
.tl span{{font-size:11.5px;padding:3px 9px;border-radius:99px;background:var(--chip);color:var(--mute);cursor:pointer;transition:background .15s,color .15s}}
.tl span:hover{{color:var(--ink)}}.tl span.cur{{background:var(--acc);color:#fff;font-weight:600}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(156px,1fr));gap:10px;margin-top:10px}}
.card{{background:var(--card);border:1px solid var(--line);border-radius:16px;padding:10px 8px 10px;text-align:center;cursor:pointer;transition:border-color .15s,transform .12s}}
.card:hover{{border-color:var(--acc);transform:translateY(-2px)}}
.card.sel{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.card-stage{{position:relative;width:118px;height:118px;margin:0 auto;border-radius:14px;background:radial-gradient(circle at 50% 42%, var(--stageBg) 0%, transparent 76%)}}
.card-stage .svg-layer,.card-stage .fx-layer{{position:absolute;inset:0;width:100%;height:100%;pointer-events:none}}
.card-stage .svg-layer{{padding:4px}}
.card-stage .fx-layer{{z-index:2}}
.card .n{{font-weight:650;font-size:13.8px;margin-top:4px}}
.card .e{{font-size:11px;color:var(--mute);font-family:ui-monospace,Menlo,Consolas,monospace}}
.card .w{{font-size:11.5px;color:var(--mute);margin-top:4px;line-height:1.35;min-height:2.7em}}
/* 4-Bot Multi-Agent Live Squad & FNV-1a Seed Playground */
.squad-grid{{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px;margin-top:10px}}
@media(max-width:680px){{.squad-grid{{grid-template-columns:repeat(2,minmax(0,1fr))}}}}
.sq-card{{background:var(--bg);border:1px solid var(--line);border-radius:16px;padding:10px 8px;text-align:center;transition:border-color .18s,box-shadow .18s}}
.sq-card.focus{{border-color:var(--acc);box-shadow:0 0 0 1.5px var(--acc) inset}}
.sq-stage{{position:relative;width:132px;height:132px;margin:0 auto;cursor:grab;user-select:none;touch-action:none;border-radius:14px;background:radial-gradient(circle at 50% 42%, var(--stageBg) 0%, transparent 76%)}}
.sq-stage:active{{cursor:grabbing}}
.sq-stage .svg-layer,.sq-stage .fx-layer{{position:absolute;inset:0;width:100%;height:100%;pointer-events:none}}
.sq-stage .svg-layer{{padding:6px;z-index:1}}.sq-stage .fx-layer{{z-index:2}}
.sq-role{{font-weight:700;font-size:13.5px;margin-top:4px}}
.sq-state{{font-size:11.5px;color:var(--mute)}}
.seed-grid{{display:grid;grid-template-columns:minmax(0,220px) 1fr;gap:18px;align-items:center;margin-top:10px}}
@media(max-width:720px){{.seed-grid{{grid-template-columns:1fr}}}}
.seed-stage{{position:relative;width:210px;height:210px;margin:0 auto;background:var(--stageBg);border:1px solid var(--line);border-radius:18px;cursor:pointer;user-select:none}}
.seed-stage .bg-layer,.seed-stage .svg-layer,.seed-stage .fx-layer{{position:absolute;inset:0;width:100%;height:100%;pointer-events:none}}
.seed-stage .bg-layer{{z-index:0}}.seed-stage .svg-layer{{z-index:1;padding:8px}}.seed-stage .fx-layer{{z-index:2}}
.swatch-dot{{display:inline-block;width:11px;height:11px;border-radius:50%;border:1px solid var(--line);vertical-align:middle;margin-right:4px}}
.seed-code{{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px;background:var(--termBg);color:#7EE787;padding:8px 10px;border-radius:10px;margin-top:8px;overflow-x:auto}}
.roster{{display:grid;grid-template-columns:repeat(auto-fill,minmax(112px,1fr));gap:8px;margin-top:10px}}
.m-card{{background:var(--bg);border:1px solid var(--line);border-radius:13px;padding:8px 6px;text-align:center;cursor:pointer;transition:border-color .15s,transform .12s}}
.m-card:hover{{border-color:var(--acc);transform:translateY(-1px)}}
.m-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.m-card img{{width:74px;height:74px;object-fit:contain;display:block;margin:0 auto 4px}}
.m-card .mn{{font-size:12px;font-weight:600;line-height:1.2}}.m-card .ms{{font-size:10.5px;color:var(--mute);font-family:ui-monospace,Menlo,Consolas,monospace}}
.all-sets-grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(188px,1fr));gap:10px;margin-top:10px}}
.set-card{{background:var(--bg);border:1px solid var(--line);border-radius:14px;padding:10px;cursor:pointer;transition:border-color .15s,transform .12s;display:flex;flex-direction:column;gap:6px}}
.set-card:hover{{border-color:var(--acc);transform:translateY(-2px)}}
.set-card.on{{border-color:var(--acc);box-shadow:0 0 0 1px var(--acc) inset}}
.set-card.internal{{border-color:rgba(220,38,38,.45)}}
.set-card-top{{display:flex;align-items:center;gap:10px}}
.set-card-top img{{width:58px;height:58px;object-fit:contain;flex:0 0 auto}}
.set-card .title{{font-weight:650;font-size:13.5px;line-height:1.25}}
.set-card .slug{{font-size:11px;color:var(--mute);font-family:ui-monospace,Menlo,Consolas,monospace}}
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
    <span>AndroidCode Bot Studio — 56 Thế Giới Nguyên Bản</span>
    <span class="live-pill"><i></i>10/10 SPECULAR RIG · GRAB &amp; FLING PHYSICS · 560 TẠO HÌNH GỐC</span>
  </h1>
  <p class="sub">Giữ nguyên <strong>100% tạo hình vector nguyên bản</strong> của 56 thế giới với <strong>ánh sáng vật liệu động bám theo dáng bot</strong> (men gốm, sơn mài dát vàng, nhựa bóng, kim loại, lụa đèn lồng), <strong>kéo-thả vật lý thật</strong> (lắc đèn lồng con lắc kép, nhấn giữ phím cơ click/clack, kéo co giãn thả bật, vỗ cánh giấy xếp, sóng nước phủ chân rối thủy đình) và khớp động từng chi 60fps.</p>
  <div class="bar">
    <span class="chip ok">● tạo hình gốc 100% vector</span>
    <span class="chip inf">● ánh sáng vật liệu động + kéo-thả vật lý thật + khớp từng chi</span>
    <button id="themeBtn">☾ / ☀ Nền Sáng (#FAF9F5) / Tối (#0E1116)</button>
    <span class="sw" id="sw" title="Đổi màu chỉ báo HUD"></span>
  </div>
</header>

<main>
  <!-- 56-World Switcher -->
  <section class="set-strip-wrap">
    <div class="bar" style="margin:0 0 8px">
      <strong style="font-size:13.5px">Chọn thế giới bot (56 bộ nguyên bản):</strong>
      <button class="tf on" data-t="all">Tất cả (56)</button>
      <button class="tf" data-t="core">Lõi (1)</button>
      <button class="tf" data-t="free">Free (9)</button>
      <button class="tf" data-t="premium">Premium (14)</button>
      <button class="tf" data-t="seasonal">Seasonal (23)</button>
      <button class="tf" data-t="internal" style="color:var(--err)">Nội bộ (9)</button>
      <input type="search" id="setSearch" placeholder="Tìm thế giới (vd: gốm, đèn lồng, phím cơ, thủy đình...)">
    </div>
    <div class="set-strip" id="setStrip"></div>
  </section>

  <!-- Hero Stage + Live AndroidCode Mobile Workspace Simulator -->
  <section class="panel">
    <div class="stage">
      <div class="hero-box">
        <div class="world-tag" id="worldTag">Thế giới · Vật lý</div>
        <div class="rig-stage" id="heroStage" title="Kéo-thả, nhấn giữ hoặc bấm trực tiếp lên bot!">
          <canvas class="bg-layer" id="heroBg"></canvas>
          <div class="svg-layer" id="heroSvgHost"></div>
          <canvas class="fx-layer" id="heroFx"></canvas>
        </div>
        <div class="gesture-hint" id="gestureHint">Kéo-thả co giãn đàn hồi · Bấm để tương tác</div>
        <div class="bar" style="justify-content:center;margin:8px 0 2px">
          <button data-poke="bounce">🎯 Tương tác</button>
          <button data-poke="sprint">⚡ Tăng tốc</button>
          <button data-poke="celebrate">🎉 Ăn mừng</button>
          <button data-poke="nod">✓ Xác nhận</button>
          <button id="blinkBtn" title="Chớp mắt (các bộ có mắt gốc)">👁 Chớp</button>
          <button id="gazeBtn" class="on">👀 Parallax 3D</button>
          <button id="sfxBtn" title="Bật/tắt âm thanh chất liệu (Web Audio)">🔇 Âm thanh</button>
        </div>
      </div>

      <div>
        <div class="cap"><span id="bigName">…</span> <span id="activeSetBadge" class="badge core">CORE</span></div>
        <div class="kv" id="bigDesc"></div>
        <div class="kv" id="bigSpec"></div>

        <!-- Original AndroidCode Mobile IDE Simulator -->
        <div class="ide-card">
          <div class="ide-top">
            <div class="ide-dots">
              <i style="background:#FF5F56"></i><i style="background:#FFBD2E"></i><i style="background:#27C93F"></i>
              <span style="margin-left:6px">AndroidCode · Mobile Agent Runtime</span>
            </div>
            <div style="display:flex;gap:6px;align-items:center">
              <button id="demoBtn" class="on" style="padding:3px 10px;font-size:12px">⏸ Tạm dừng</button>
              <select id="spd" style="padding:3px 8px;font-size:12px"><option value="1">1×</option><option value="1.5">1.5×</option><option value="0.6">0.6×</option></select>
            </div>
          </div>
          <div class="ide-log" id="ideLog">androidcode&gt; sẵn sàng…</div>
          <div class="ide-sizes" id="ideSizes"></div>
        </div>

        <div class="tl" id="tl"></div>

        <div class="ctrl-grid">
          <label>Thành viên (10 tạo hình): <select id="memberSel"></select></label>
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
      </div>
    </div>
  </section>

  <!-- 4-Bot Cross-Reactive Multi-Agent Live Squad -->
  <section class="panel" style="margin-top:14px">
    <div class="bar" style="margin:0;justify-content:space-between">
      <div>
        <strong style="font-size:15.5px">Sân Khấu Đội Hình 4 Bot Trực Chiến (Multi-Agent Live Squad)</strong>
        <div class="sub">Chạm hoặc kéo bất kỳ bot nào — 3 đồng đội còn lại sẽ tự quay mắt nhìn &amp; phản ứng dây chuyền theo đúng thế giới đang chọn.</div>
      </div>
      <div class="bar" style="margin:0">
        <button id="sqAutoBtn" class="on">⏸ Pipeline tự động</button>
        <button id="sqBugBtn">🔥 Bắt lỗi test</button>
        <button id="sqWaveBtn">🎉 Sóng ăn mừng</button>
      </div>
    </div>
    <div class="squad-grid" id="squadGrid"></div>
    <div class="seed-code" id="sqLog" style="margin:10px 0 0">squad> sẵn sàng điều phối 4 agent song song…</div>
  </section>

  <!-- Live Deterministic Seed Playground (1:1 Parity with AvatarGenerator.kt) -->
  <section class="panel" style="margin-top:14px">
    <div class="bar" style="margin:0;justify-content:space-between">
      <div>
        <strong style="font-size:15.5px">Phòng Thử Seed Tất Định — FNV-1a 64-bit + SplitMix64 (khớp 1:1 <code>AvatarGenerator.kt</code>)</strong>
        <div class="sub">Nhập <code>botId / role / repoId</code> bất kỳ để sinh trực tiếp tượng Đội Hình vector 60fps (0 font ngoài) và kiểm chứng cơ chế tự tránh trùng số áo trong cùng workspace.</div>
      </div>
      <div class="bar" style="margin:0">
        <button id="seedAddWs" class="on">+ Thêm vào Workspace</button>
        <button id="seedClearWs">↺ Xóa Workspace</button>
        <button id="seedCopyKt">📋 Sao chép BotConfig</button>
      </div>
    </div>
    <div class="seed-grid">
      <div class="seed-stage" id="seedStage" title="Bấm để xem bot tự sinh ăn mừng!">
        <canvas class="bg-layer" id="seedBg"></canvas>
        <div class="svg-layer" id="seedSvgHost"></div>
        <canvas class="fx-layer" id="seedFx"></canvas>
      </div>
      <div>
        <div class="ctrl-grid" style="margin-top:0">
          <label>botId: <input type="search" id="seedBotId" value="deploy-bot-1" style="min-width:130px;width:140px"></label>
          <label>role:
            <select id="seedRole">
              <option value="deployer" selected>deployer (Tiền Đạo #9)</option>
              <option value="security">security (Thủ Môn #1)</option>
              <option value="coder">coder (Tiền Vệ PN #4/#6)</option>
              <option value="frontend">frontend (Tiền Vệ Cánh #7/#11)</option>
              <option value="planner">planner (Kiến Thiết #8)</option>
              <option value="architect">architect (Tấn Công #10)</option>
              <option value="qa">qa (Hậu Vệ Cánh #2/#3)</option>
              <option value="reviewer">reviewer (Trọng Tài)</option>
              <option value="lead">lead (Đội Trưởng #6)</option>
              <option value="pm">pm (Huấn Luyện Viên)</option>
              <option value="subagent">subagent (Dự Bị #12–99)</option>
              <option value="custom-ai">custom-ai (Tự do #12–99)</option>
            </select>
          </label>
          <label>repoId: <input type="search" id="seedRepo" value="androidcode" style="min-width:120px;width:130px"></label>
          <label>Trạng thái:
            <select id="seedExpr">
              <option value="idle">Rảnh (idle)</option>
              <option value="working" selected>Đang làm (working)</option>
              <option value="celebrate">Ăn mừng (celebrate)</option>
              <option value="thinking">Đang nghĩ (thinking)</option>
            </select>
          </label>
        </div>
        <div class="kv" id="seedMeta"></div>
        <div class="seed-code" id="seedKotlin"></div>
        <div class="bar" id="seedWsList" style="margin:8px 0 0"><span class="note">Chưa có bot nào trong workspace giả lập — bấm "+ Thêm vào Workspace" nhiều lần với cùng vai trò để thấy số áo tự tránh trùng.</span></div>
      </div>
    </div>
  </section>

  <h2>1. 17 Trạng thái lập trình thực tế (App Runtime)</h2>
  <p class="sub">Tất cả đều giữ nguyên tạo hình vector gốc của bộ đang chọn, phối hợp chuyển động rig đa lớp theo vật lý thế giới và ký hiệu lập trình sắc nét.</p>
  <div class="grid" id="g-work"></div>

  <h2>2. 17 Cảm xúc &amp; Phản ứng (Ngôn ngữ cơ thể + Hiệu ứng thế giới)</h2>
  <p class="sub">Diễn cảm bằng nhịp điệu, trọng lượng, độ trễ phụ kiện và hiệu ứng chất liệu — tôn trọng tuyệt đối tạo hình nguyên bản của từng bộ (không ghép mắt giả lên ấm trà, phím cơ hay tượng đầu trứng).</p>
  <div class="grid" id="g-react"></div>

  <h2>3. 14 Chỉ báo tác vụ gọn (AndroidCode Compact HUD Badges)</h2>
  <p class="sub">Giữ nguyên bot thật rõ nét bên trong khung chỉ báo gọn cùng 14 bộ chỉ báo vector 60fps — nhận ra ngay đúng bot của bạn ở mọi trạng thái.</p>
  <div class="grid" id="g-morph"></div>

  <h2>4. 6 Chế độ trình diễn &amp; giao diện</h2>
  <div class="grid" id="g-other"></div>

  <h2>5. Đủ <span id="rosterCount">10</span> thành viên nguyên bản trong bộ <span id="rosterTitle">Đội Hình</span></h2>
  <p class="sub">Mỗi thành viên là một tạo hình vector riêng biệt. Bấm thành viên bất kỳ để đưa lên sân khấu và chạy đủ 54 biểu cảm cho riêng nhân vật đó.</p>
  <div class="panel"><div class="roster" id="rosterGrid"></div></div>

  <h2>6. Thư viện toàn bộ 56 Thế Giới Bot AndroidCode</h2>
  <p class="sub">1 hệ lõi Đội Hình + 9 Free + 14 Premium + 23 Seasonal + 9 bộ <code>internal-only</code> (đánh dấu đỏ, tách riêng khỏi bản phát hành).</p>
  <div class="panel"><div class="all-sets-grid" id="allSetsGrid"></div></div>

  <h2>7. 24 Chuỗi chuyển động &amp; Hằng số kỹ thuật</h2>
  <div class="panel scroll"><table id="clipsTbl"></table></div>
  <div class="panel scroll" style="margin-top:10px"><table id="timingTbl"></table></div>

  <h2>8. Đặc tả JSON chuẩn cho AndroidCode</h2>
  <div class="panel">
    <button id="copySpec">Sao chép JSON</button>
    <span class="note" style="margin-left:8px">Đồng bộ 1-1 với <code>avatars/tokens/motion-expressions.json</code> và <code>avatars/compose/</code></span>
    <pre id="specPre"></pre>
  </div>
</main>

<script>
const CATALOG = {json.dumps(catalog, ensure_ascii=False)};
const SVG_BANK = {json.dumps(svg_bank, ensure_ascii=False)};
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
let curReduceMotion = !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
let curTierFilter = 'all';
let curSearch = '';

function renderScale() {{ return Math.max(2, window.devicePixelRatio || 1); }}
let RS = renderScale();

{engine_js}
{studio_js}

/* ---------- Theme & Accent ---------- */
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

function currentWorld() {{
  return WORLD_PROFILES[curSet.set] || WORLD_PROFILES['doi-hinh'];
}}
function svgForMember(coreState) {{
  const k = curMember.poses[coreState] || curMember.poses.idle;
  return SVG_BANK[k] || SVG_BANK[curMember.poses.idle];
}}

/* ---------- Build All 54 Real Multi-Layer SVG Cards ---------- */
const GROUPS = {{ work: 'g-work', react: 'g-react', morph: 'g-morph', other: 'g-other' }};
const cards = {{}};
const io = new IntersectionObserver(es => es.forEach(e => {{
  const c = cards[e.target._key];
  if (c) c.bot.vis = e.isIntersecting;
}}), {{ rootMargin: '140px' }});

let phaseSeed = 0;
for (const ex of SPEC.expressions) {{
  const host = document.getElementById(GROUPS[ex.group]);
  const el = document.createElement('div');
  el.className = 'card';
  el.innerHTML = `<div class="card-stage"><div class="svg-layer"></div><canvas class="fx-layer"></canvas></div><div class="n"></div><div class="e"></div><div class="w"></div><div style="margin-top:4px"><span class="chip ${{ex.src === 'app' ? 'ok' : ''}}">${{ex.src === 'app' ? 'app dùng' : 'bộ mẫu'}}</span></div>`;
  el.querySelector('.n').textContent = ex.vn;
  el.querySelector('.e').textContent = ex.slug;
  el.querySelector('.w').textContent = ex.when;
  host.appendChild(el);
  const svgHost = el.querySelector('.svg-layer');
  const fxCv = el.querySelector('.fx-layer');
  el._key = ex.slug;
  io.observe(el);
  const bot = new PuppetBot(ex.slug, (phaseSeed += 0.43));
  cards[ex.slug] = {{ el, svgHost, fxCv, bot, rig: null, ex }};
  el.onclick = () => selectExpression(ex.slug, true);
}}

/* ---------- Hero Stage & Live Rig Mounting ---------- */
const heroStage = document.getElementById('heroStage');
const heroBgCv = document.getElementById('heroBg');
const heroSvgHost = document.getElementById('heroSvgHost');
const heroFxCv = document.getElementById('heroFx');
const heroBot = new PuppetBot('working', 0);
let heroRig = null;
let heroMountedSvgKey = '';
let selectedSlug = 'working';

function mountAllCardsForActiveMember() {{
  heroMountedSvgKey = '';
  const wp = currentWorld();
  for (const c of Object.values(cards)) {{
    const st = (curSet.set === 'doi-hinh' && !c.ex.morph) ? c.ex.coreState : 'idle';
    c.rig = mountRiggedSvg(c.svgHost, svgForMember(st), curSet.set, wp);
  }}
  ensureHeroSvg(selectedSlug);
}}

function ensureHeroSvg(slug) {{
  const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
  const st = (curSet.set === 'doi-hinh' && !ex.morph) ? ex.coreState : 'idle';
  const k = curMember.poses[st] || curMember.poses.idle;
  if (k !== heroMountedSvgKey) {{
    heroRig = mountRiggedSvg(heroSvgHost, SVG_BANK[k], curSet.set, currentWorld(), true);
    window._heroRig = heroRig;
    heroMountedSvgKey = k;
  }}
}}

function selectExpression(slug, fromUser) {{
  const ex = EXPR_BY_SLUG[slug] || SPEC.expressions[0];
  selectedSlug = ex.slug;
  Object.values(cards).forEach(c => c.el.classList.remove('sel'));
  if (cards[ex.slug]) cards[ex.slug].el.classList.add('sel');
  if (fromUser) {{ demo.on = false; syncDemoBtn(); }}
  heroBot.setExpression(ex.slug);
  ensureHeroSvg(ex.slug);
  [...tlHost.children].forEach((c, j) => c.classList.toggle('cur', SEQ[j].slug === ex.slug));

  const wp = currentWorld();
  document.getElementById('worldTag').textContent = `${{wp.worldVi}} · vật liệu: ${{wp.mat || 'vinyl'}} · vật lý: ${{wp.phys}}`;
  const hints = {{
    pendulum: 'Kéo ngang để kéo đèn lồng · Thả tay để dao động con lắc kép',
    keycap:   'Nhấn giữ để đè phím cơ (Click xuống / Clack lên) · Bật loa để nghe',
    water:    'Kéo-thả nhấc rối nước bắn sóng ao sen · Bấm để nhún',
  }};
  document.getElementById('gestureHint').textContent = hints[wp.phys] || 'Kéo-thả co giãn đàn hồi · Thả tay để bật ngược · Bấm để tương tác';
  document.getElementById('bigName').textContent = `${{ex.vn}} · ${{ex.slug}}`;
  document.getElementById('bigDesc').textContent = ex.when;
  document.getElementById('bigSpec').innerHTML =
    `<b>Tạo hình gốc:</b> ${{curSet.title}} — ${{curMember.name}} · <b>Clip:</b> <code>${{ex.clip}}</code> · <b>Lõi 6-state:</b> <code>${{ex.coreState}}</code>` +
    (ex.morph ? ` · <b>HUD:</b> <code>${{ex.morph}}</code>` : '');
  document.getElementById('ideLog').textContent = AGENT_LOGS[ex.slug] || `androidcode> state=${{ex.slug}} (${{curSet.set}}/${{curMember.slug}})`;
}}

document.querySelectorAll('[data-poke]').forEach(b => b.onclick = () => heroBot.poke(b.dataset.poke, currentWorld()));
document.getElementById('blinkBtn').onclick = () => heroBot.blink();
const sfxBtn = document.getElementById('sfxBtn');
sfxBtn.onclick = () => {{
  SFX_ON = !SFX_ON;
  sfxBtn.classList.toggle('on', SFX_ON);
  sfxBtn.textContent = SFX_ON ? '🔊 Âm thanh' : '🔇 Âm thanh';
  if (SFX_ON) playWorldSfx(currentWorld().sfx, 'poke');
}};

// True Tactile Grab / Stretch / Swing / Press-Hold / Fling Pointer Handling!
let grabState = null;
heroStage.addEventListener('pointerdown', e => {{
  if (e.button !== 0 && e.pointerType === 'mouse') return;
  try {{ heroStage.setPointerCapture(e.pointerId); }} catch (_) {{}}
  const r = heroStage.getBoundingClientRect();
  grabState = {{
    id: e.pointerId, sx: e.clientX, sy: e.clientY,
    px: e.clientX, py: e.clientY, pt: performance.now(),
    vx: 0, vy: 0, maxD: 0, w: Math.max(120, r.width),
  }};
  heroStage.classList.add('grabbing');
  heroBot.startGrab(currentWorld());
}});
heroStage.addEventListener('pointermove', e => {{
  if (!grabState || e.pointerId !== grabState.id) return;
  const now = performance.now();
  const dt = Math.max(0.008, (now - grabState.pt) / 1000);
  grabState.vx = clamp((e.clientX - grabState.px) / dt, -1400, 1400);
  grabState.vy = clamp((e.clientY - grabState.py) / dt, -1400, 1400);
  grabState.px = e.clientX; grabState.py = e.clientY; grabState.pt = now;
  const dx = e.clientX - grabState.sx, dy = e.clientY - grabState.sy;
  grabState.maxD = Math.max(grabState.maxD, Math.hypot(dx, dy));
  heroBot.moveGrab(dx / (grabState.w * 0.34), dy / (grabState.w * 0.34));
}});
function finishGrab(e) {{
  if (!grabState || (e && e.pointerId !== undefined && e.pointerId !== grabState.id)) return;
  const st = grabState;
  grabState = null;
  heroStage.classList.remove('grabbing');
  heroBot.releaseGrab(st.vx, st.vy, currentWorld(), st.maxD < 8);
}}
heroStage.addEventListener('pointerup', finishGrab);
heroStage.addEventListener('pointercancel', finishGrab);

let gazeOn = true;
const gazeBtn = document.getElementById('gazeBtn');
gazeBtn.onclick = () => {{ gazeOn = !gazeOn; gazeBtn.classList.toggle('on', gazeOn); if (!gazeOn) heroBot.setGaze(null); }};
function handlePointer(e) {{
  if (!gazeOn) return;
  const r = heroStage.getBoundingClientRect();
  const p = e.touches ? e.touches[0] : e;
  const nx = clamp((p.clientX - (r.left + r.width / 2)) / (r.width * 0.72), -1, 1);
  const ny = clamp((p.clientY - (r.top + r.height / 2)) / (r.height * 0.72), -1, 1);
  heroBot.setGaze(nx, ny);
}}
window.addEventListener('pointermove', handlePointer);
heroStage.addEventListener('pointerleave', () => heroBot.setGaze(null));

/* ---------- 20-Step Live AndroidCode Mobile Agent Demo ---------- */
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
}}
function syncDemoBtn() {{
  const b = document.getElementById('demoBtn');
  b.textContent = demo.on ? '⏸ Tạm dừng' : '▶ Chạy demo';
  b.classList.toggle('on', demo.on);
}}
document.getElementById('demoBtn').onclick = () => {{ demo.on = !demo.on; syncDemoBtn(); if (demo.on) demoGo(demo.i); }};
let spd = 1;
document.getElementById('spd').onchange = e => spd = +e.target.value;

/* ---------- Set Catalog, 10 Real Original Members & JSON Spec ---------- */
function renderSetLists() {{
  const q = curSearch.trim().toLowerCase();
  const list = CATALOG.filter(s =>
    (curTierFilter === 'all' || s.tier === curTierFilter) &&
    (!q || s.title.toLowerCase().includes(q) || s.set.toLowerCase().includes(q) || s.style.toLowerCase().includes(q))
  );

  document.getElementById('setStrip').innerHTML = list.map(s => `
    <div class="set-pill ${{s.set === curSet.set ? 'on' : ''}}" data-set="${{s.set}}">
      <img src="${{s.thumb}}" loading="lazy" alt="${{s.title}}">
      <div>
        <div class="st-t">${{s.title}}</div>
        <div class="st-s">${{s.set}} · ${{s.tier === 'internal' ? 'NỘI BỘ' : s.tier}}</div>
      </div>
    </div>
  `).join('');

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
  const b = document.getElementById('activeSetBadge');
  b.className = 'badge ' + curSet.tier;
  b.textContent = curSet.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : curSet.tier.toUpperCase();

  const memSel = document.getElementById('memberSel');
  memSel.innerHTML = curSet.members.map(m => `<option value="${{m.slug}}" ${{m.slug === curMember.slug ? 'selected' : ''}}>${{m.name}}</option>`).join('');

  // Simultaneous multi-size Android UI previews inside Mobile IDE card
  document.getElementById('ideSizes').innerHTML = [
    [16, '16dp chip', curMember.glyph],
    [24, '24dp chat', curMember.glyph],
    [36, '36dp notif', curMember.thumb],
    [48, '48dp card', curMember.thumb],
  ].map(([sz, lbl, src]) =>
    `<div class="ide-sz"><img src="${{src}}" style="width:${{sz}}px;height:${{sz}}px"><span>${{lbl}}</span></div>`
  ).join('');

  document.getElementById('setLinks').innerHTML =
    `<b>Tài sản gốc bộ ${{curSet.title}}:</b> ` +
    `<a href="${{curSet.contact}}" target="_blank">Contact Sheet PNG</a> · ` +
    `<a href="${{curSet.rive}}" target="_blank">Rive Spec</a> · ` +
    `<a href="${{curMember.svg}}" target="_blank">SVG 60fps gốc</a> · ` +
    `<a href="${{curMember.animWebp}}" target="_blank">Animated WebP (Android)</a>`;

  document.getElementById('rosterCount').textContent = String(curSet.members.length);
  document.getElementById('rosterTitle').textContent = `${{curSet.title}} (${{curSet.set}})`;
  document.getElementById('rosterGrid').innerHTML = curSet.members.map(m => `
    <div class="m-card ${{m.slug === curMember.slug ? 'on' : ''}}" data-m="${{m.slug}}">
      <img src="${{m.thumb}}" loading="lazy" alt="${{m.name}}">
      <div class="mn">${{m.short}}</div>
      <div class="ms">${{m.slug}}</div>
    </div>
  `).join('');
  document.querySelectorAll('[data-m]').forEach(el => {{
    el.onclick = () => {{
      curMember = curSet.members.find(m => m.slug === el.dataset.m) || curSet.members[0];
      renderRosterAndMeta();
      mountAllCardsForActiveMember();
      selectExpression(selectedSlug, false);
      heroBot.poke('bounce', currentWorld());
    }};
  }});

  const wp = currentWorld();
  const activeJson = {{
    set: curSet.set, title: curSet.title, tier: curSet.tier, ipFlag: curSet.ip,
    worldPhysics: wp, activeMember: curMember.slug, members: curSet.members.map(m => m.slug),
    expressionsCount: SPEC.expressions.length, expressions: SPEC.expressions,
    clips: SPEC.clips, activityMap: SPEC.activityMap,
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
  mountAllCardsForActiveMember();
  mountSquadForActiveSet();
  selectExpression(selectedSlug, false);
  heroBot.poke('bounce', currentWorld());
  if (scrollTop) window.scrollTo({{ top: 0, behavior: 'smooth' }});
}}

document.getElementById('memberSel').onchange = e => {{
  curMember = curSet.members.find(m => m.slug === e.target.value) || curSet.members[0];
  renderRosterAndMeta();
  mountAllCardsForActiveMember();
  selectExpression(selectedSlug, false);
  heroBot.poke('bounce', currentWorld());
}};
document.getElementById('evoSel').onchange = e => {{ curEvo = +e.target.value; }};
document.getElementById('dustSel').onchange = e => {{ curDust = +e.target.value; }};
document.getElementById('disChk').onchange = e => {{ curDisabled = e.target.checked; }};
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

/* ---------- Initialize & 60fps Multi-Layer SVG + Particle Render Loop ---------- */
renderSetLists();
renderRosterAndMeta();
mountAllCardsForActiveMember();
initSquadUi();
mountSquadForActiveSet();
initSeedPlayground();
seedBot.setExpression('working');
demoGo(0);

let lastNow = performance.now();
function loop(now) {{
  const dt = Math.min(0.05, (now - lastNow) / 1000);
  lastNow = now;
  const rsNow = renderScale();
  if (rsNow !== RS) RS = rsNow;

  const wp = currentWorld();
  if (demo.on) {{
    demo.t += dt * spd;
    if (demo.t >= SEQ[demo.i].sec) demoGo(demo.i + 1);
  }}

  heroBot.step(dt * (demo.on ? spd : 1), wp.phys);
  const hf = heroBot.frame(wp.phys, curDisabled);
  applyRigToSvg(heroRig, hf, wp, true);
  drawBackStageCanvas(heroBgCv, hf, wp, true);
  drawStageFxCanvas(heroFxCv, hf, wp, true);

  stepSquad(dt, wp);
  stepSeedPlayground(dt);

  for (const c of Object.values(cards)) {{
    if (!c.bot.vis) continue;
    c.bot.acc += dt;
    if (c.bot.acc < 1 / 30) continue;
    c.bot.step(c.bot.acc, wp.phys);
    c.bot.acc = 0;
    const cf = c.bot.frame(wp.phys, false);
    applyRigToSvg(c.rig, cf, wp, false);
    drawStageFxCanvas(c.fxCv, cf, wp, false);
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
    print(f"Built AndroidCode Multi-World SVG Studio -> {p} ({p.stat().st_size / 1024:.1f} KB)")
