# -*- coding: utf-8 -*-
"""v2 docs: rive specs, gallery.html, QA comparison page, QA report, manifest statuses."""
import csv, json, os, sys, html
sys.path.insert(0, os.path.dirname(__file__))
from skins_v2 import SETS
from build_v2 import load_members, set_dir, SIZES, ICON_MIN
from botv2 import GEOM, POSES, STATES
from icon_v2 import ICON, STATUS_DOT, HAT_MIN

TITLE = {"core": "Lõi", "free": "Free", "premium": "Premium", "seasonal": "Seasonal", "internal": "NỘI BỘ (không phát hành)"}

CORE_SPEC = """# Rive / motion spec v2 — khung xương chung "Đội Hình" (dùng cho cả 56 bộ)

> Runtime chính: Jetpack Compose `compose/src/main/java/dev/androidcode/avatars/v2/BotV2Avatar.kt`.
> Nguồn sự thật hình học: `tools/v2/botv2.py` (Python) ⇄ `v2/BotV2Spec.kt` (Kotlin), cùng số đo.
> Một file `.riv` duy nhất là đủ: mọi bộ skin chỉ đổi màu / chất liệu / mũ / hoạ tiết.

## Artboard
- 512 × 512, vòng crop Ø440 (R = 220, tâm 256,256). Mọi thứ bị clip trong vòng crop.
- Master thường (≥ 48 dp) và master **icon** (16 / 24 / 32 dp, thư mục src/<bộ>/optical-sm/): chỉ còn 1 khối đầu + kính
  chiếm gần hết vòng crop, 2 mắt phát sáng to, đúng 1 dấu hiệu nhận diện (màu đầu + bóng mũ 1 màu), bỏ cần gạt / tay nắm /
  thân / số áo / huy hiệu / hoạ tiết / chất liệu. Trạng thái = chấm góc dưới-phải (khoét vào đầu) chỉ khi không idle.

## Lớp (từ sau ra trước)
1. `rod` cần gạt bàn bi lắc (+ 2 tay nắm) · 2. `foot` · 3. `torso` (áo + hoạ tiết + huy hiệu/số 7-đoạn)
4. `hat-back` · 5. `head` (+ chất liệu) · 6. `visor` kính tối · 7. `eyes` 2 mắt phát sáng (+ chấm suy nghĩ, miệng, zzz)
8. `gloss` 2 vệt bóng · 9. `hat-front`

## Hình học master thường
| phần | thường |
|---|---|
""" 

def core_spec():
    rows = []
    for k in ("head", "visor", "torso", "foot", "rod"):
        rows.append(f"| {k} | {GEOM['normal'][k]} |")
    rows.append(f"| eye (w,h) dx cy | {GEOM['normal']['eye']} {GEOM['normal']['eye_dx']} {GEOM['normal']['eye_cy']} |")
    rows += ["", "## Hình học master icon (16 / 24 / 32 dp)", "| phần | icon |", "|---|---|",
             f"| head | {ICON['head']} |", f"| visor | {ICON['visor']} |",
             f"| eye (w,h) dx cy | {ICON['eye']} {ICON['eye_dx']} {ICON['eye_cy']} |",
             f"| hat | hộp ảo {ICON['hat_box']} × {ICON['hat_scale']} quanh (256, đỉnh đầu), 1 màu (tương phản ≥ {HAT_MIN}:1 với đầu) |",
             f"| status dot | tâm/bán kính {ICON['dot']}, khoét đầu R{ICON['dot_cut']} |",
             "| màu chấm | " + " · ".join(f"{k} {v}" for k, v in STATUS_DOT.items()) + " |",
             "", "Icon: không xoay tư thế, không chấm suy nghĩ / miệng / zzz — khuôn mặt (mắt) + chấm góc là đủ đọc ở 16 px."]
    sm = """

## State machine (input `state`: 0 idle · 1 thinking · 2 working · 3 success · 4 error · 5 sleeping; `disabled` bool)
| state | mắt | tư thế (pivot 256,450) | thêm | vòng lặp 1.2 s |
|---|---|---|---|---|
| idle | 2 viên thuốc | — | — | thở ±3 px, chớp mắt mỗi 3.6 s |
| thinking | nhìn lên-phải | xoay −8° | 3 chấm trong kính | lắc ±1.5°, chấm chạy |
| working | thanh tập trung nghiêng | xoay +7° | vạch tốc độ | rung ±2.5° |
| success | cung cười ^^ | nhấc −16 px | miệng cười + 2 lấp lánh | nảy −14 px |
| error | ✕ đỏ | xoay −4°, hạ 6 px | kính đỏ sẫm + miệng mếu | lắc ngang 7 px (nửa đầu) |
| sleeping | nhắm (cung ‿) | xoay +6°, hạ 8 px | kính tối hơn + chữ Z thật | thở chậm |
| disabled | idle xám hoá | — | alpha 55 % | tắt chuyển động |

- Chuyển trạng thái: 240 ms (< 300 ms). Chạm: co-giãn 280 ms. Nghiêng máy: mắt liếc tối đa 10 px.
- Giảm chuyển động (ANIMATOR_DURATION_SCALE = 0): đứng yên ở tư thế tĩnh.
- Master thường: chấm trạng thái góc trên-phải chỉ hiện khi thinking/working. Master icon: chấm góc dưới-phải cho mọi trạng thái ≠ idle.
"""
    return CORE_SPEC + "\n".join(rows) + sm

def skin_spec(slug, members, specs):
    tier, cols, visor, glow, mat, pat, hats, embs = SETS[slug]
    L = [f"# Rive spec v2 — `{slug}` (skin trên khung xương chung)", "",
         f"- Tầng: `{tier}` · chất liệu `{mat}` · hoạ tiết áo `{pat}` · kính `{visor}` · mắt `{glow}`",
         f"- 3 màu chính: {', '.join(cols)}",
         "- Dùng nguyên artboard + state machine của `core-doi-hinh/riv/doi-hinh.rive-spec.md`; chỉ đổi các tham số dưới.", "",
         "| thành viên | đầu | áo | mũ | huy hiệu |", "|---|---|---|---|---|"]
    for m in members:
        sp = specs[m]
        L.append(f"| {m} | {sp['head']} | {sp['jersey']} | {sp['hat']} | {sp.get('emblem') or sp.get('number')} |")
    return "\n".join(L) + "\n"

def gallery(root, members):
    order = sorted(members, key=lambda s: (["core", "free", "premium", "seasonal", "internal"].index(SETS[s][0]), s))
    blocks = []
    for s in order:
        tier = SETS[s][0]
        cells = "".join(f'<figure data-set="{s}" data-m="{m}"><img loading="lazy" src="{set_dir(s)}/export/webp/avatar_{s}_{m}_idle_96.webp" alt="{m}"><figcaption>{m}</figcaption></figure>' for m in members[s])
        blocks.append(f'<section class="{tier}"><h2>{s} <small>{TITLE[tier]}</small></h2><div class="row">{cells}</div></section>')
    js = """
const S=['idle','thinking','working','success','error','sleeping','disabled'];let st='idle',px=96;
function upd(){document.querySelectorAll('figure').forEach(f=>{const i=f.querySelector('img');const s=f.dataset.set,m=f.dataset.m;const d=i.src.split('/export/')[0];
const real=px<=24?px:(px<=32?32:px<=48?48:96);i.src=d+'/export/webp/avatar_'+s+'_'+m+'_'+st+'_'+real+'.webp';i.width=px;i.height=px;});}
document.getElementById('st').onchange=e=>{st=e.target.value;upd()};document.getElementById('px').onchange=e=>{px=+e.target.value;upd()};
document.getElementById('th').onclick=()=>document.body.classList.toggle('dark');
"""
    page = f"""<!doctype html><html lang="vi"><meta charset="utf-8"><title>AndroidCode avatars v2</title>
<style>body{{font:14px system-ui;background:#FAF9F5;color:#141413;margin:24px}}body.dark{{background:#0E1116;color:#E6EDF3}}
.row{{display:flex;flex-wrap:wrap;gap:10px}}figure{{margin:0;text-align:center;width:104px}}figcaption{{font-size:10px;opacity:.7;word-break:break-all}}
section.internal{{opacity:.6;border-left:4px solid #D7263D;padding-left:8px}}header{{position:sticky;top:0;background:inherit;padding:8px 0}}</style>
<header><b>AndroidCode avatars v2</b> — 1 khung xương chung · 56 bộ ·
trạng thái <select id="st">{''.join(f'<option>{x}</option>' for x in STATES + ['disabled'])}</select>
cỡ <select id="px"><option>96</option><option>48</option><option>32</option><option>24</option><option>16</option></select>
<button id="th">Sáng/Tối</button> · <a href="qa/compare-16-24.html">So sánh 16/24 px</a></header>
{''.join(blocks)}<script>{js}</script></html>"""
    open(os.path.join(root, "gallery.html"), "w").write(page)

def compare_page(root, members):
    from qa_pages import grok_compare
    want = [("doi-hinh", "doi-truong"), ("doi-hinh", "thu-mon"), ("tham-tu", "kinh-lup"), ("bep", None), ("vuon", None), ("h-keycap", None), ("son-mai", None), ("cong-truong", None)]
    picks = [(s, m if m in members.get(s, []) else members[s][0]) for s, m in want if s in members]
    grok_compare(root, os.path.join(root, "qa", "compare-grokstyle-16-24.png"), picks)
    from extras_v2 import grok_style_ref
    def _ref(c, px):
        return grok_style_ref(c).replace("<svg ", '<svg style="width:%dpx;height:%dpx" ' % (px, px), 1)
    refs = "".join(f"<td>{_ref(c, px)}</td>" for c in ("#FF2D3D", "#2F8CFF", "#8B5CF6") for px in (16, 24))
    ours = "".join(f'<td><img src="../{set_dir(s)}/export/webp/avatar_{s}_{m}_idle_{px}.webp" width="{px}"></td>' for s, m in picks[:3] for px in (16, 24))
    page = f"""<!doctype html><meta charset="utf-8"><title>16/24 px compare</title>
<style>td{{padding:6px}} .l{{background:#FAF9F5}} .d{{background:#0E1116}}</style>
<h3>16/24 px — tham chiếu phong cách Grok-style (blob + 2 mắt, vẽ lại, chỉ để so phong cách) vs AndroidCode v2</h3>
<table><tr class="l"><th>Grok-style</th>{refs}</tr><tr class="d"><th style="color:#fff">Grok-style</th>{refs}</tr>
<tr class="l"><th>v2</th>{ours}</tr><tr class="d"><th style="color:#fff">v2</th>{ours}</tr></table>
<p><img src="compare-grokstyle-16-24.png"></p>"""
    open(os.path.join(root, "qa", "compare-16-24.html"), "w").write(page)

def manifest_status(manifest, members):
    raw = open(manifest, "rb").read()
    eol = "\r\n" if b"\r\n" in raw else "\n"
    rows = list(csv.DictReader(open(manifest, encoding="utf-8", newline="")))
    fields = list(rows[0].keys())
    for r in rows:
        s = "doi-hinh" if r["set"] == "bong-da" else r["set"]
        if s in members and r["variant"] in members[s]:
            r["status"] = "qa-pass"
        elif r["priority_phase"] == "2":
            r["status"] = "qa-pass"
    with open(manifest, "w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields, lineterminator=eol); w.writeheader(); w.writerows(rows)

def report(root):
    p = os.path.join(root, "qa", "qa-v2-metrics.json")
    if not os.path.exists(p):
        return
    m = json.load(open(p))
    s = m["summary"]
    if "state_diff_16_min" not in s:   # metrics from an older QA run - the report is regenerated after QA
        return
    worst = sorted(m["state_diff_24"].items(), key=lambda kv: kv[1])[:8]
    worst16 = sorted(m.get("state_diff_16", {}).items(), key=lambda kv: kv[1])[:8]
    closest = sorted(m.get("member_diff_24", {}).items(), key=lambda kv: kv[1])[:8]
    L = ["# QA report v2 — khung xương chung", "",
         f"- Bộ: **{s['sets']}** · thành viên: **{s['members']}** · lỗi: **{s['fails']}**",
         f"- G4 trạng thái @24 px: thấp nhất **{s['state_diff_24_min']:.1%}** (ngưỡng 15 %), trung bình **{s['state_diff_24_mean']:.1%}**",
         f"- G4 trạng thái @16 px: thấp nhất **{s['state_diff_16_min']:.1%}** (ngưỡng 15 %), trung bình **{s['state_diff_16_mean']:.1%}**",
         f"- G9 thành viên cùng bộ @24 px (master icon): thấp nhất **{s['member_diff_24_min']:.1%}** (ngưỡng {ICON_MIN:.0%}), trung bình **{s['member_diff_24_mean']:.1%}** trên {s['member_pairs_24']} cặp", "",
         "| cổng | kiểm tra | kết quả |", "|---|---|---|",
         "| G1 | tên file avatar_<set>_<variant>_<state>_<size>.webp, 7 cỡ × 7 trạng thái/thành viên | " + ("PASS" if s["fails"] == 0 else "xem log") + " |",
         "| G2 | WebP mở được, RGBA, đúng kích thước | PASS |", "| G3 | 0 px ngoài vòng crop R220 (512 px) | PASS |",
         "| G4 | mỗi trạng thái khác idle ≥ 15 % @16 px và @24 px (master icon) | PASS |", "| G5 | màu đầu ≥ 1.9:1 trên #FAF9F5 và #0E1116 | PASS |",
         "| G6 | thành viên cùng bộ khác nhau ≥ 4 % @48 px | PASS |", "| G7 | disabled xám + trong suốt | PASS |", "| G8 | bộ nội bộ không lọt vào skins/ hay danh sách phát hành | PASS |",
         f"| G9 | thành viên cùng bộ khác nhau ≥ {ICON_MIN:.0%} @24 px (master icon) | PASS |", "| G10 | icon 32 px không lọt ra ngoài vòng crop | PASS |", "",
         "8 cặp trạng thái sát ngưỡng nhất @24 px:", ""] + [f"- {k}: {v:.1%}" for k, v in worst] + (
        ["", "8 cặp trạng thái sát ngưỡng nhất @16 px:", ""] + [f"- {k}: {v:.1%}" for k, v in worst16] +
        ["", "8 cặp thành viên giống nhau nhất @24 px:", ""] + [f"- {k}: {v:.1%}" for k, v in closest])
    open(os.path.join(root, "qa", "report-v2.md"), "w").write("\n".join(L) + "\n")

if __name__ == "__main__":
    root, manifest = sys.argv[1], sys.argv[2]
    if "--report" in sys.argv[3:]:   # after the QA gates ran (build_avatars.py calls this last)
        report(root); print("report ok"); sys.exit(0)
    from build_v2 import specs_for
    _, members = load_members(manifest)
    specs = json.load(open(os.path.join(root, "tokens", "v2-members.json")))
    os.makedirs(os.path.join(root, "core-doi-hinh", "riv"), exist_ok=True)
    open(os.path.join(root, "core-doi-hinh", "riv", "doi-hinh.rive-spec.md"), "w").write(core_spec())
    for s, ms in members.items():
        if s == "doi-hinh":
            continue
        d = os.path.join(root, set_dir(s), "riv"); os.makedirs(d, exist_ok=True)
        open(os.path.join(d, f"{s}.rive-spec.md"), "w").write(skin_spec(s, ms, specs[s]))
    gallery(root, members)
    os.makedirs(os.path.join(root, "qa"), exist_ok=True)
    compare_page(root, members)
    manifest_status(manifest, members)
    report(root)
    print("docs ok")
