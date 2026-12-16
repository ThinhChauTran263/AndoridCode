#!/usr/bin/env python3
"""
Builds `avatars/gallery.html` — an offline visual browser for ALL 56 produced pure-vector
AndroidCode avatar sets (GĐ1 Core + GĐ2 Evolution & Widgets + GĐ3 Free/Premium + GĐ4 Seasonal/Internal-Only).

Open `D:\VibeCodeProject\AndroidCode\avatars\gallery.html` directly in Chrome/Edge!
"""

from __future__ import annotations
import html
import json
from pathlib import Path

AVATARS_DIR = Path(__file__).resolve().parents[1]

import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
import doi_hinh_svg as dh
from skins.free_skins import FREE_SKIN_DEFS
from skins.premium_skins import PREMIUM_SKIN_DEFS
from skins.seasonal_skins import SEASONAL_SKIN_DEFS
from skins.internal_skins import INTERNAL_SKIN_DEFS


def build_gallery() -> Path:
    catalog = []

    # 1. Core Đội Hình (GĐ1)
    catalog.append({
        "set": "doi-hinh",
        "title": "Đội Hình (Hệ Lõi)",
        "tier": "core",
        "ip": "goc",
        "style": "3D tượng bàn bi-lắc đầu trứng không mặt · 10 thành viên × 6 trạng thái + 10 glyph24",
        "contact": "qa/doi-hinh-contact.png",
        "rive": "core-doi-hinh/riv/doi-hinh.rive-spec.md",
        "items": [
            {
                "label": f"{m['name_vi']} (#{m['number']})" if m["number"] else m["name_vi"],
                "svg": f"core-doi-hinh/src/doi-hinh/doi-hinh_{m['variant']}_idle.svg",
                "glyph": f"core-doi-hinh/src/doi-hinh/doi-hinh_{m['variant']}_glyph24.svg",
            }
            for m in dh.CORE_MEMBERS
        ],
        "states": [
            {"state": st, "svg": f"core-doi-hinh/src/doi-hinh/doi-hinh_tien-dao_{st}.svg"}
            for st in dh.STATES
        ],
    })

    # 2. All 55 Skins (GĐ3 + GĐ4)
    def add_group(defs, tier_name, is_internal=False):
        for s in defs:
            slug = s["set"]
            base_rel = f"internal-only/{slug}" if is_internal else f"skins/{tier_name}/{slug}"
            catalog.append({
                "set": slug,
                "title": s["title_vi"],
                "tier": "internal" if is_internal else tier_name,
                "ip": s["ip_flag"],
                "style": s["style"],
                "contact": f"qa/{slug}-contact.png",
                "rive": f"{base_rel}/riv/{slug}.rive-spec.md",
                "items": [
                    {
                        "label": m,
                        "svg": f"{base_rel}/src/{slug}/{slug}_{m}.svg",
                    }
                    for m in s["members"]
                ],
                "states": [
                    {
                        "state": st,
                        "svg": f"{base_rel}/src/{slug}/{slug}_{s['rep']}.svg"
                        if st == "idle"
                        else f"{base_rel}/src/{slug}/{slug}_{s['rep']}_{st}.svg",
                    }
                    for st in dh.STATES
                ],
            })

    add_group(FREE_SKIN_DEFS, "free")
    add_group(PREMIUM_SKIN_DEFS, "premium")
    add_group(SEASONAL_SKIN_DEFS, "seasonal")
    add_group(INTERNAL_SKIN_DEFS, "seasonal", is_internal=True)

    evo_items = [
        ("Cấp 1 · Tập Sự", "core-doi-hinh/evolution/evo-l1-tap-su.svg"),
        ("Cấp 2 · Chính Thức", "core-doi-hinh/evolution/evo-l2-chinh-thuc.svg"),
        ("Cấp 3 · Kỳ Cựu", "core-doi-hinh/evolution/evo-l3-ky-cuu.svg"),
        ("Cấp 4 · Huyền Thoại", "core-doi-hinh/evolution/evo-l4-huyen-thoai.svg"),
        ("Cấp 5 · Vàng", "core-doi-hinh/evolution/evo-l5-huyen-thoai-vang.svg"),
        ("Lớp Bụi", "core-doi-hinh/evolution/evo-dust.svg"),
        ("Lớp Phai", "core-doi-hinh/evolution/evo-faded.svg"),
        ("Huy chương Bug", "core-doi-hinh/evolution/evo-medal-bug.svg"),
        ("Huy chương Release", "core-doi-hinh/evolution/evo-medal-release.svg"),
        ("Huy chương Review", "core-doi-hinh/evolution/evo-medal-review.svg"),
        ("Huy chương Cú Đêm", "core-doi-hinh/evolution/evo-medal-night.svg"),
        ("Huy chương Chuỗi", "core-doi-hinh/evolution/evo-medal-streak.svg"),
    ]

    page = f"""<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>AndroidCode Avatars — 56 Bộ Vector Production Gallery</title>
<style>
  :root {{ --bg:#FAF9F5; --card:#FFFFFF; --text:#141413; --muted:#6B7280; --border:#E5E7EB; }}
  body.dark {{ --bg:#0E1116; --card:#161B22; --text:#E6EDF3; --muted:#8B949E; --border:#30363D; }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif; background:var(--bg); color:var(--text); transition:background .2s,color .2s; }}
  header {{ position:sticky; top:0; z-index:20; background:var(--card); border-bottom:1px solid var(--border); padding:14px 20px; display:flex; flex-wrap:wrap; gap:12px; align-items:center; justify-content:space-between; }}
  h1 {{ margin:0; font-size:18px; }}
  .sub {{ font-size:12px; color:var(--muted); }}
  .bar {{ display:flex; flex-wrap:wrap; gap:8px; align-items:center; }}
  button {{ border:1px solid var(--border); background:var(--bg); color:var(--text); padding:6px 12px; border-radius:999px; cursor:pointer; font-size:13px; font-weight:600; }}
  button.on {{ background:#2F6FD6; color:#fff; border-color:#2F6FD6; }}
  button.warn.on {{ background:#B91C1C; border-color:#B91C1C; }}
  main {{ max-width:1440px; margin:0 auto; padding:20px; display:flex; flex-direction:column; gap:20px; }}
  .panel {{ background:var(--card); border:1px solid var(--border); border-radius:16px; padding:16px; }}
  .panel.internal {{ border-color:#B91C1C; }}
  .head {{ display:flex; flex-wrap:wrap; gap:10px; align-items:baseline; justify-content:space-between; margin-bottom:12px; }}
  .badge {{ font-size:11px; font-weight:700; padding:2px 8px; border-radius:999px; text-transform:uppercase; background:#E5E7EB; color:#111; }}
  .badge.core {{ background:#2E9E5B; color:#fff; }}
  .badge.free {{ background:#0EA5E9; color:#fff; }}
  .badge.premium {{ background:#D4A73A; color:#111; }}
  .badge.seasonal {{ background:#8B5CF6; color:#fff; }}
  .badge.internal {{ background:#DC2626; color:#fff; }}
  .grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(112px,1fr)); gap:10px; }}
  .cell {{ background:var(--bg); border:1px solid var(--border); border-radius:12px; padding:8px; text-align:center; }}
  .cell img {{ width:var(--sz,96px); height:var(--sz,96px); display:block; margin:0 auto 6px; object-fit:contain; }}
  .lbl {{ font-size:11px; color:var(--muted); word-break:break-word; }}
  .states {{ display:flex; flex-wrap:wrap; gap:8px; margin-top:12px; padding-top:12px; border-top:1px dashed var(--border); align-items:center; }}
  .states img {{ width:64px; height:64px; }}
  .links a {{ color:#2F6FD6; font-size:12px; text-decoration:none; margin-left:10px; }}
  .links a:hover {{ text-decoration:underline; }}
</style>
</head>
<body>
<header>
  <div>
    <h1>AndroidCode Avatars — 56 Bộ Vector Production (GĐ1 → GĐ4 · 970/970 Manifest)</h1>
    <div class="sub">1 Lõi Đội Hình + 12 Lớp Tiến Hoá + 2 Widget + 9 Free + 14 Premium + 23 Seasonal + 9 Internal-Only · 6.279 WebP · 100% Pure Vector SVG</div>
  </div>
  <div class="bar">
    <button class="f on" data-f="all">Tất cả (56)</button>
    <button class="f" data-f="core">Lõi (1)</button>
    <button class="f" data-f="free">Free (9)</button>
    <button class="f" data-f="premium">Premium (14)</button>
    <button class="f" data-f="seasonal">Seasonal (23)</button>
    <button class="f warn" data-f="internal">Internal-Only (9)</button>
    <button id="szBtn">Cỡ: 96px</button>
    <button id="themeBtn">Đổi nền Sáng/Tối</button>
  </div>
</header>
<main>
  <section class="panel">
    <div class="head">
      <div><strong>GĐ2 · 12 Lớp Tiến Hoá &amp; 2 Widget Glance</strong> <span class="badge core">GĐ2</span></div>
      <div class="links">
        <a href="qa/doi-hinh-evolution-contact.png" target="_blank">Contact Sheet Tiến Hoá</a>
        <a href="qa/widgets-contact.png" target="_blank">Contact Sheet Widget</a>
        <a href="qa/report-GD1.md" target="_blank">Report GĐ1</a>
        <a href="qa/report-GD2.md" target="_blank">Report GĐ2</a>
        <a href="qa/report-GD3.md" target="_blank">Report GĐ3</a>
        <a href="qa/report-GD4.md" target="_blank">Report GĐ4</a>
      </div>
    </div>
    <div class="grid" id="evoGrid"></div>
  </section>
  <div id="sets"></div>
</main>
<script>
const CATALOG = {json.dumps(catalog, ensure_ascii=False)};
const EVO = {json.dumps(evo_items, ensure_ascii=False)};
const evoGrid = document.getElementById('evoGrid');
evoGrid.innerHTML = EVO.map(([lbl, src]) => `<div class="cell"><img src="${{src}}" loading="lazy"/><div class="lbl">${{lbl}}</div></div>`).join('');

const setsEl = document.getElementById('sets');
function render(filter) {{
  const list = CATALOG.filter(s => filter === 'all' || s.tier === filter);
  setsEl.innerHTML = list.map(s => `
    <section class="panel ${{s.tier === 'internal' ? 'internal' : ''}}">
      <div class="head">
        <div>
          <strong>${{s.title}}</strong> <code>${{s.set}}</code>
          <span class="badge ${{s.tier}}">${{s.tier === 'internal' ? 'CHỈ DÙNG NỘI BỘ' : s.tier}}</span>
          <div class="sub">${{s.style}}</div>
        </div>
        <div class="links">
          <a href="${{s.contact}}" target="_blank">Contact Sheet PNG</a>
          <a href="${{s.rive}}" target="_blank">Rive Spec</a>
        </div>
      </div>
      <div class="grid">
        ${{s.items.map(it => `<div class="cell"><img src="${{it.svg}}" loading="lazy"/><div class="lbl">${{it.label}}</div></div>`).join('')}}
      </div>
      <div class="states">
        <span class="sub">6 trạng thái:</span>
        ${{s.states.map(st => `<div class="cell"><img src="${{st.svg}}" loading="lazy"/><div class="lbl">${{st.state}}</div></div>`).join('')}}
      </div>
    </section>
  `).join('');
}}
render('all');
document.querySelectorAll('.f').forEach(b => b.onclick = () => {{
  document.querySelectorAll('.f').forEach(x => x.classList.remove('on'));
  b.classList.add('on');
  render(b.dataset.f);
}});
document.getElementById('themeBtn').onclick = () => document.body.classList.toggle('dark');
const sizes = [96, 48, 24, 16, 128]; let si = 0;
document.getElementById('szBtn').onclick = () => {{
  si = (si + 1) % sizes.length;
  document.documentElement.style.setProperty('--sz', sizes[si] + 'px');
  document.getElementById('szBtn').textContent = 'Cỡ: ' + sizes[si] + 'px';
}};
</script>
</body>
</html>
"""
    out = AVATARS_DIR / "gallery.html"
    out.write_text(page, encoding="utf-8")
    return out


if __name__ == "__main__":
    p = build_gallery()
    print(f"Built offline gallery -> {p} ({p.stat().st_size} bytes)")
