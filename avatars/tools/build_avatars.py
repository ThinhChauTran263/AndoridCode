#!/usr/bin/env python3
"""
One-command build, render, QA, contact-sheet, and WebP export pipeline for AndroidCode Avatars.

Usage:
  python avatars/tools/build_avatars.py --phase 1
  python avatars/tools/build_avatars.py --phase 1 --skip-webp   # fast SVG + QA + contact sheets only
  python avatars/tools/build_avatars.py --phase 1 --manifest-status qa-pass
"""

from __future__ import annotations
import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import io
import json
import math
import os
import re
import sys
import time
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import numpy as np
from lxml import etree
from PIL import Image, ImageDraw, ImageFont
import resvg_py

# Allow running from repo root or avatars/tools
TOOLS_DIR = Path(__file__).resolve().parent
AVATARS_DIR = TOOLS_DIR.parent
REPO_ROOT = AVATARS_DIR.parent
sys.path.insert(0, str(TOOLS_DIR))

import doi_hinh_svg as dh

LIGHT_BG = (0xFA, 0xF9, 0xF5)  # #FAF9F5
DARK_BG  = (0x0E, 0x11, 0x16)  # #0E1116

EXPORT_SIZES_AVATAR = [16, 24, 32, 48, 96, 192, 512]
EXPORT_SIZES_GLYPH  = [16, 24]
REQUIRED_LAYERS = ["base", "body", "jersey", "pattern", "number", "accessory", "detail"]


# ---------------------------------------------------------------------------
# SVG Rendering via resvg
# ---------------------------------------------------------------------------

def render_svg_rgba(svg_text: str, size: int) -> Image.Image:
    png_bytes = resvg_py.svg_to_bytes(svg_string=svg_text, width=size, height=size)
    return Image.open(io.BytesIO(png_bytes)).convert("RGBA")


def composite_on_bg(img: Image.Image, bg_rgb: Tuple[int, int, int]) -> Image.Image:
    bg = Image.new("RGBA", img.size, bg_rgb + (255,))
    bg.alpha_composite(img)
    return bg.convert("RGB")


# ---------------------------------------------------------------------------
# Automated QA Checks (Checklist 8.2)
# ---------------------------------------------------------------------------

def rel_lum_rgb(rgb: np.ndarray) -> np.ndarray:
    """Vectorized WCAG 2.1 relative luminance for RGB float array in [0, 1]."""
    lin = np.where(rgb <= 0.03928, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    return 0.2126 * lin[..., 0] + 0.7152 * lin[..., 1] + 0.0722 * lin[..., 2]


def contrast_from_lum(l1: float, l2: float) -> float:
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def validate_svg_file(svg_path: Path, check_bounds: bool = True, check_contrast: bool = True) -> Dict:
    text = svg_path.read_text(encoding="utf-8")
    errors: List[str] = []
    warnings: List[str] = []

    # 1. XML & pure-vector compliance
    try:
        root = etree.fromstring(text.encode("utf-8"))
    except Exception as exc:
        return {"file": str(svg_path), "ok": False, "errors": [f"Invalid XML: {exc}"], "warnings": []}

    vb = root.get("viewBox")
    if vb != "0 0 512 512":
        errors.append(f"viewBox={vb!r} != '0 0 512 512'")

    for elem in root.iter():
        tag = etree.QName(elem).localname.lower()
        if tag in ("image", "text", "tspan", "filter", "foreignobject"):
            errors.append(f"Forbidden SVG tag <{tag}>")
        style_attr = elem.get("style", "")
        if "filter" in style_attr.lower():
            errors.append(f"Forbidden CSS filter in style={style_attr!r}")

    ids = {elem.get("id") for elem in root.iter() if elem.get("id")}
    missing_layers = [lid for lid in REQUIRED_LAYERS if lid not in ids]
    if missing_layers:
        errors.append(f"Missing required layers: {missing_layers}")

    metrics: Dict = {}
    if check_bounds or check_contrast:
        img = render_svg_rgba(text, 512)
        arr = np.asarray(img, dtype=np.uint8)
        alpha = arr[..., 3]
        ys, xs = np.where(alpha > 12)
        if len(xs) == 0:
            errors.append("Rendered SVG is completely empty")
        else:
            x0, x1 = int(xs.min()), int(xs.max())
            y0, y1 = int(ys.min()), int(ys.max())
            # Radial distance from canvas center (255.5, 255.5)
            dists = np.sqrt((xs - 255.5) ** 2 + (ys - 255.5) ** 2)
            max_r = float(dists.max())
            metrics["bbox"] = [x0, y0, x1, y1]
            metrics["max_radius"] = round(max_r, 2)

            if check_bounds:
                if x0 < 48 or y0 < 48 or x1 > 464 or y1 > 464:
                    errors.append(f"Outside 48px safe margin [48..464]: bbox={[x0, y0, x1, y1]}")
                if max_r > 220.0:
                    errors.append(f"Outside 440px crop circle (R<=220): max_r={max_r:.2f}")

            if check_contrast:
                # Evaluate foreground visibility against light (#FAF9F5) and dark (#0E1116)
                fg_mask = alpha > 160
                if np.any(fg_mask):
                    fg_rgb = arr[fg_mask, :3].astype(np.float32) / 255.0
                    fg_lums = rel_lum_rgb(fg_rgb)
                    light_l = float(rel_lum_rgb(np.array(LIGHT_BG, dtype=np.float32) / 255.0))
                    dark_l  = float(rel_lum_rgb(np.array(DARK_BG, dtype=np.float32) / 255.0))

                    # Contrast distribution: 85th percentile contrast of silhouette pixels
                    c_light_arr = np.maximum(fg_lums, light_l) + 0.05
                    c_light_arr /= np.minimum(fg_lums, light_l) + 0.05
                    c_dark_arr = np.maximum(fg_lums, dark_l) + 0.05
                    c_dark_arr /= np.minimum(fg_lums, dark_l) + 0.05

                    mean_c_light = float(np.mean(c_light_arr))
                    mean_c_dark = float(np.mean(c_dark_arr))
                    p75_c_light = float(np.percentile(c_light_arr, 75))
                    p75_c_dark = float(np.percentile(c_dark_arr, 75))
                    metrics["contrast_light_mean"] = round(mean_c_light, 2)
                    metrics["contrast_dark_mean"] = round(mean_c_dark, 2)
                    metrics["contrast_light_p75"] = round(p75_c_light, 2)
                    metrics["contrast_dark_p75"] = round(p75_c_dark, 2)

                    if mean_c_light < 3.0:
                        errors.append(f"Low light-mode contrast: mean={mean_c_light:.2f} < 3.0")
                    if mean_c_dark < 3.0:
                        errors.append(f"Low dark-mode contrast: mean={mean_c_dark:.2f} < 3.0")

    return {
        "file": str(svg_path.relative_to(AVATARS_DIR)),
        "ok": len(errors) == 0,
        "errors": errors,
        "warnings": warnings,
        "metrics": metrics,
    }


# ---------------------------------------------------------------------------
# Contact Sheet Builders for Visual Self-Review
# ---------------------------------------------------------------------------

def _load_font(size: int) -> ImageFont.ImageFont:
    for cand in [
        "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/arial.ttf",
        "C:/Windows/Fonts/consola.ttf",
    ]:
        if Path(cand).exists():
            try:
                return ImageFont.truetype(cand, size)
            except Exception:
                pass
    return ImageFont.load_default()


def build_silhouette_img(svg_text: str, size: int = 192) -> Image.Image:
    """Strip state-bg ring and fill figurine pure black to test silhouette recognizability."""
    root = etree.fromstring(svg_text.encode("utf-8"))
    for g in list(root):
        if g.get("id") == "state-bg":
            root.remove(g)
    cleaned = etree.tostring(root, encoding="unicode")
    rgba = render_svg_rgba(cleaned, size)
    arr = np.asarray(rgba, dtype=np.uint8).copy()
    mask = arr[..., 3] > 20
    arr[mask, 0] = 20
    arr[mask, 1] = 22
    arr[mask, 2] = 28
    arr[mask, 3] = 255
    arr[~mask, 3] = 0
    return Image.fromarray(arr, mode="RGBA")


def build_batch_contact_sheet(
    members: List[Dict],
    set_dir: Path,
    out_path: Path,
    title: str,
) -> None:
    """
    Build contact sheet for a batch of 5 members:
    Columns: Member Label | 6 states (192px light) | glyph24 (96/48/24/16 light & dark) | 6 states (96px dark)
    Clean, crisp, scannable layout!
    """
    f_title = _load_font(26)
    f_sub = _load_font(16)
    f_lbl = _load_font(14)

    cell = 160
    pad = 14
    left_w = 180
    cols = 7  # 6 states + glyph
    row_h_light = cell + 30
    row_h_dark = 96 + 26
    block_h = row_h_light + row_h_dark + 12

    W = left_w + cols * (cell + pad) + pad
    H = 92 + len(members) * block_h + 24

    sheet = Image.new("RGB", (W, H), (240, 240, 236))
    draw = ImageDraw.Draw(sheet)
    draw.rectangle([0, 0, W, 82], fill=(22, 27, 34))
    draw.text((20, 12), title, fill=(248, 250, 252), font=f_title)

    col_names = ["idle", "thinking", "working", "success", "error", "sleeping", "glyph24"]
    for ci, cname in enumerate(col_names):
        cx = left_w + ci * (cell + pad) + cell // 2
        draw.text((cx - 32, 54), cname.upper(), fill=(160, 175, 195), font=f_lbl)

    y_cur = 92
    for spec in members:
        v = spec["variant"]
        # Light strip background
        draw.rectangle([0, y_cur, W, y_cur + row_h_light], fill=LIGHT_BG)
        # Dark strip background
        draw.rectangle([0, y_cur + row_h_light, W, y_cur + row_h_light + row_h_dark], fill=DARK_BG)

        draw.text((16, y_cur + 24), spec["name_vi"], fill=(20, 20, 19), font=f_sub)
        draw.text((16, y_cur + 48), v, fill=(90, 95, 105), font=f_lbl)
        pal_slug = dh.PALETTES[spec["palette"]][0]
        num_str = f"#{spec['number']}" if spec["number"] is not None else "no-num"
        draw.text((16, y_cur + 68), f"{num_str} · {spec['pattern']}", fill=(90, 95, 105), font=f_lbl)
        draw.text((16, y_cur + 88), pal_slug, fill=(90, 95, 105), font=f_lbl)
        draw.text((16, y_cur + row_h_light + 34), "DARK #0E1116", fill=(160, 172, 188), font=f_lbl)
        draw.text((16, y_cur + row_h_light + 54), "96 / 48 / 24 / 16", fill=(120, 132, 148), font=f_lbl)

        for ci, st in enumerate(dh.STATES):
            svg_p = set_dir / f"doi-hinh_{v}_{st}.svg"
            svg_t = svg_p.read_text(encoding="utf-8")
            x = left_w + ci * (cell + pad)
            # Light 160px
            im_l = render_svg_rgba(svg_t, cell)
            sheet.paste(composite_on_bg(im_l, LIGHT_BG), (x, y_cur + 12))
            # Dark 84px + 48px + 24px
            im_d84 = render_svg_rgba(svg_t, 84)
            im_d48 = render_svg_rgba(svg_t, 48)
            im_d24 = render_svg_rgba(svg_t, 24)
            sheet.paste(composite_on_bg(im_d84, DARK_BG), (x + 2, y_cur + row_h_light + 12))
            sheet.paste(composite_on_bg(im_d48, DARK_BG), (x + 90, y_cur + row_h_light + 16))
            sheet.paste(composite_on_bg(im_d24, DARK_BG), (x + 102, y_cur + row_h_light + 70))

        # Column 7: Glyph24 multi-size light & dark
        gl_svg = (set_dir / f"doi-hinh_{v}_glyph24.svg").read_text(encoding="utf-8")
        gx = left_w + 6 * (cell + pad)
        for sz, ox, oy in [(96, 4, 14), (48, 108, 14), (24, 108, 70), (16, 138, 74)]:
            im_g = render_svg_rgba(gl_svg, sz)
            sheet.paste(composite_on_bg(im_g, LIGHT_BG), (gx + ox, y_cur + oy))
        for sz, ox, oy in [(72, 4, 14), (48, 84, 14), (24, 84, 68), (16, 114, 72)]:
            im_g = render_svg_rgba(gl_svg, sz)
            sheet.paste(composite_on_bg(im_g, DARK_BG), (gx + ox, y_cur + row_h_light + oy))

        y_cur += block_h

    out_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_path, format="PNG")


def build_overview_and_silhouette_sheets(set_dir: Path, qa_dir: Path) -> None:
    """Build lineup + multi-size + glyph + silhouette master QA contact sheets."""
    f_title = _load_font(26)
    f_sub = _load_font(16)
    f_lbl = _load_font(13)

    # 1. Lineup + Silhouette + Glyphs master contact sheet (qa/doi-hinh-contact.png)
    cols = 10
    col_w = 176
    W = cols * col_w + 40
    H = 980
    img = Image.new("RGB", (W, H), LIGHT_BG)
    draw = ImageDraw.Draw(img)

    # Header
    draw.rectangle([0, 0, W, 64], fill=(20, 24, 31))
    draw.text((22, 16), "AndroidCode GĐ1 — Đội Hình Master QA Contact Sheet (Light / Dark / Silhouette / 16–192dp)", fill=(248, 250, 252), font=f_title)

    # Band 1: 192px (scaled to 164px) on Light #FAF9F5
    y1 = 76
    draw.text((22, y1), "1. IDLE FIGURINES — LIGHT (#FAF9F5) @ 192dp", fill=(30, 35, 42), font=f_sub)
    # Band 2: Dark #0E1116 (96 + 48 + 24 + 16)
    y2 = 292
    draw.rectangle([0, y2, W, y2 + 230], fill=DARK_BG)
    draw.text((22, y2 + 10), "2. IDLE FIGURINES — DARK (#0E1116) @ 128 / 48 / 24 / 16dp", fill=(220, 228, 238), font=f_sub)
    # Band 3: Pure Black Silhouette test on White
    y3 = 532
    draw.rectangle([0, y3, W, y3 + 206], fill=(255, 255, 255))
    draw.text((22, y3 + 8), "3. SILHOUETTE RECOGNIZABILITY TEST (PURE BLACK FILL)", fill=(20, 20, 20), font=f_sub)
    # Band 4: Glyphs 16/24/32/48/96 on Light & Dark
    y4 = 746
    draw.rectangle([0, y4, W, y4 + 114], fill=LIGHT_BG)
    draw.rectangle([0, y4 + 114, W, H], fill=DARK_BG)
    draw.text((22, y4 + 6), "4. GLYPH24 LEGIBILITY — LIGHT & DARK (64 / 32 / 24 / 16px)", fill=(30, 35, 42), font=f_sub)

    for idx, spec in enumerate(dh.CORE_MEMBERS):
        v = spec["variant"]
        x = 20 + idx * col_w
        svg_idle = (set_dir / f"doi-hinh_{v}_idle.svg").read_text(encoding="utf-8")
        svg_gl = (set_dir / f"doi-hinh_{v}_glyph24.svg").read_text(encoding="utf-8")

        # Band 1: Light
        im1 = render_svg_rgba(svg_idle, 160)
        img.paste(composite_on_bg(im1, LIGHT_BG), (x + 8, y1 + 26))
        draw.text((x + 12, y1 + 190), f"{spec['name_vi']}", fill=(20, 20, 19), font=f_lbl)

        # Band 2: Dark multi-size
        im_d128 = render_svg_rgba(svg_idle, 112)
        im_d48 = render_svg_rgba(svg_idle, 48)
        im_d24 = render_svg_rgba(svg_idle, 24)
        im_d16 = render_svg_rgba(svg_idle, 16)
        img.paste(composite_on_bg(im_d128, DARK_BG), (x + 4, y2 + 40))
        img.paste(composite_on_bg(im_d48, DARK_BG), (x + 118, y2 + 44))
        img.paste(composite_on_bg(im_d24, DARK_BG), (x + 120, y2 + 102))
        img.paste(composite_on_bg(im_d16, DARK_BG), (x + 148, y2 + 106))
        draw.text((x + 10, y2 + 166), v, fill=(160, 172, 188), font=f_lbl)

        # Band 3: Silhouette
        sil = build_silhouette_img(svg_idle, 150)
        img.paste(composite_on_bg(sil, (255, 255, 255)), (x + 13, y3 + 32))
        draw.text((x + 14, y3 + 184), v, fill=(40, 40, 40), font=f_lbl)

        # Band 4: Glyphs light & dark
        for sz, ox, oy in [(64, 8, 32), (32, 78, 32), (24, 116, 36), (16, 146, 40)]:
            g_im = render_svg_rgba(svg_gl, sz)
            img.paste(composite_on_bg(g_im, LIGHT_BG), (x + ox, y4 + oy))
            img.paste(composite_on_bg(g_im, DARK_BG), (x + ox, y4 + 128 + oy - 16))

    qa_dir.mkdir(parents=True, exist_ok=True)
    img.save(qa_dir / "doi-hinh-contact.png", format="PNG")

    # 2. Dedicated silhouette sheet
    sil_w = 5 * 220 + 40
    sil_h = 2 * 240 + 70
    sil_sheet = Image.new("RGB", (sil_w, sil_h), (255, 255, 255))
    sd = ImageDraw.Draw(sil_sheet)
    sd.rectangle([0, 0, sil_w, 52], fill=(20, 24, 31))
    sd.text((20, 13), "Đội Hình — Black Silhouette Readability Test (10 Core Members)", fill=(255, 255, 255), font=f_sub)
    for idx, spec in enumerate(dh.CORE_MEMBERS):
        r, c = divmod(idx, 5)
        x = 20 + c * 220
        y = 66 + r * 240
        svg_idle = (set_dir / f"doi-hinh_{spec['variant']}_idle.svg").read_text(encoding="utf-8")
        sil = build_silhouette_img(svg_idle, 196)
        sil_sheet.paste(composite_on_bg(sil, (255, 255, 255)), (x + 12, y))
        sd.text((x + 18, y + 204), f"{spec['name_vi']} ({spec['variant']})", fill=(20, 20, 20), font=f_lbl)
    sil_sheet.save(qa_dir / "doi-hinh-silhouette-contact.png", format="PNG")


# ---------------------------------------------------------------------------
# WebP Exporter (440 files for Phase 1, verified < 3 MB)
# ---------------------------------------------------------------------------

def export_phase1_webps(set_dir: Path, out_dir: Path) -> Dict:
    out_dir.mkdir(parents=True, exist_ok=True)
    t0 = time.perf_counter()

    jobs: List[Tuple[str, int, Path, bool]] = []
    for spec in dh.CORE_MEMBERS:
        v = spec["variant"]
        for st in dh.STATES:
            svg_text = (set_dir / f"doi-hinh_{v}_{st}.svg").read_text(encoding="utf-8")
            for sz in EXPORT_SIZES_AVATAR:
                dest = out_dir / f"avatar_doi-hinh_{v}_{st}_{sz}.webp"
                jobs.append((svg_text, sz, dest, sz <= 48))

        gl_text = (set_dir / f"doi-hinh_{v}_glyph24.svg").read_text(encoding="utf-8")
        for sz in EXPORT_SIZES_GLYPH:
            dest = out_dir / f"avatar_doi-hinh_{v}_glyph24_{sz}.webp"
            jobs.append((gl_text, sz, dest, True))

    def _run_job(job: Tuple[str, int, Path, bool]) -> int:
        svg_text, sz, dest, is_lossless = job
        img = render_svg_rgba(svg_text, sz)
        if is_lossless:
            img.save(dest, format="WEBP", lossless=True, method=4)
        else:
            img.save(dest, format="WEBP", quality=90, method=4)
        return dest.stat().st_size

    workers = min(8, os.cpu_count() or 4)
    with ThreadPoolExecutor(max_workers=workers) as pool:
        sizes = list(pool.map(_run_job, jobs))

    total_bytes = sum(sizes)
    elapsed = time.perf_counter() - t0
    return {
        "count": len(sizes),
        "total_bytes": total_bytes,
        "total_mb": round(total_bytes / (1024 * 1024), 3),
        "elapsed_sec": round(elapsed, 2),
        "under_3mb": total_bytes < 3 * 1024 * 1024,
    }


# ---------------------------------------------------------------------------
# Manifest CSV Status Updater (ONLY modifies status column for target phase)
# ---------------------------------------------------------------------------

def update_manifest_phase1(manifest_path: Path, new_status: str, include_generators: bool = True) -> int:
    with manifest_path.open("r", encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        fieldnames = list(reader.fieldnames or [])
        rows = list(reader)

    updated = 0
    for r in rows:
        if r["priority_phase"] == "1" and r["set"] == "bong-da":
            if not include_generators and r["variant"] == "generator":
                continue
            if r["variant"] == "generator" and r["state"] == "rive-state-machine":
                r["status"] = "rive-spec-ready"
            else:
                r["status"] = new_status
            updated += 1

    with manifest_path.open("w", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(rows)

    return updated


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------

def main() -> int:
    ap = argparse.ArgumentParser(description="Build & QA AndroidCode Avatars (Phases 1..4 or all)")
    ap.add_argument("--phase", type=str, default="all", choices=["1", "2", "3", "4", "all"], help="Production phase to build")
    ap.add_argument("--skip-webp", action="store_true", help="Skip WebP export (fast QA iteration)")
    ap.add_argument("--manifest-status", type=str, default=None, help="Optional status to write to target manifest rows")
    args = ap.parse_args()

    phases = ["1", "2", "3", "4"] if args.phase == "all" else [args.phase]
    overall_ok = True

    if "1" in phases:
        core_dir = AVATARS_DIR / "core-doi-hinh"
        set_dir = core_dir / "src" / "doi-hinh"
        webp_dir = core_dir / "export" / "webp"
        qa_dir = AVATARS_DIR / "qa"

        print("[GĐ1 1/4] Generating Phase 1 Đội Hình SVGs (modular components + 60 states + 10 glyphs)...")
        written = dh.generate_all_phase1_svgs(core_dir)
        print(f"      components={len(written['components'])}, states={len(written['states'])}, glyphs={len(written['glyphs'])}")

        print("[GĐ1 2/4] Running automated SVG/bounds/crop-circle/contrast QA...")
        qa_results = []
        for p in sorted(set_dir.glob("*.svg")):
            qa_results.append(validate_svg_file(p, check_bounds=True, check_contrast=True))
        for p in sorted((core_dir / "src").glob("*.svg")):
            qa_results.append(validate_svg_file(p, check_bounds=True, check_contrast=False))

        failed = [r for r in qa_results if not r["ok"]]
        print(f"      checked={len(qa_results)}, passed={len(qa_results) - len(failed)}, failed={len(failed)}")
        if failed:
            overall_ok = False

        print("[GĐ1 3/4] Rendering visual QA contact sheets...")
        build_batch_contact_sheet(
            dh.CORE_MEMBERS[:5], set_dir, qa_dir / "doi-hinh-batch1-contact.png",
            "Đội Hình GĐ1 — Batch 1 (Thủ Môn, Trung Vệ, Hậu Vệ Cánh, TV Kiến Thiết, TV Cánh)"
        )
        build_batch_contact_sheet(
            dh.CORE_MEMBERS[5:], set_dir, qa_dir / "doi-hinh-batch2-contact.png",
            "Đội Hình GĐ1 — Batch 2 (Tiền Đạo, Đội Trưởng, Dự Bị, Trọng Tài, Huấn Luyện Viên)"
        )
        build_overview_and_silhouette_sheets(set_dir, qa_dir)

        webp_summary = None
        if not args.skip_webp:
            print("[GĐ1 4/4] Exporting WebP fallback package (440 files)...")
            webp_summary = export_phase1_webps(set_dir, webp_dir)
            print(f"      Exported {webp_summary['count']} WebPs in {webp_summary['elapsed_sec']}s -> {webp_summary['total_mb']} MB (under 3MB: {webp_summary['under_3mb']})")

        qa_json = {
            "phase": 1,
            "svg_checked": len(qa_results),
            "svg_passed": len(qa_results) - len(failed),
            "svg_failed": len(failed),
            "failures": failed,
            "webp": webp_summary,
            "details": qa_results,
        }
        (qa_dir / "qa-gd1-metrics.json").write_text(json.dumps(qa_json, indent=2, ensure_ascii=False), encoding="utf-8")

        if args.manifest_status:
            n_upd = update_manifest_phase1(REPO_ROOT / "avatar-manifest.csv", args.manifest_status)
            print(f"[Manifest] Updated {n_upd} Phase 1 rows")

    if "2" in phases:
        import evolution_widgets_svg as ew
        print("[GĐ2] Generating 12 Evolution SVGs, 36 WebPs, Glance widgets & contact sheets...")
        res2 = ew.generate_phase2_assets(AVATARS_DIR)
        print(f"      {res2}")

    if "3" in phases:
        from skins.free_skins import produce_all_free_skins
        from skins.premium_skins import produce_all_premium_skins
        from skins.common import build_tier_overview_sheet, update_manifest_for_sets
        print("[GĐ3] Producing 9 Free + 14 Premium skins...")
        r_f = produce_all_free_skins(export_webp=not args.skip_webp)
        r_p = produce_all_premium_skins(export_webp=not args.skip_webp)
        build_tier_overview_sheet(r_f, AVATARS_DIR / "qa" / "gd3-free-overview.png", "GĐ3 QA — 9 Free Skins Overview")
        build_tier_overview_sheet(r_p, AVATARS_DIR / "qa" / "gd3-premium-overview.png", "GĐ3 QA — 14 Premium Skins Overview")
        if any(r["qa_failed"] for r in r_f + r_p):
            overall_ok = False
        if args.manifest_status:
            update_manifest_for_sets([r["set"] for r in r_f + r_p], status_avatar=args.manifest_status)

    if "4" in phases:
        from skins.seasonal_skins import produce_all_seasonal_skins
        from skins.internal_skins import produce_all_internal_skins
        from skins.common import build_tier_overview_sheet, update_manifest_for_sets
        print("[GĐ4] Producing 23 Seasonal + 9 Internal-Only skins...")
        r_s = produce_all_seasonal_skins(export_webp=not args.skip_webp)
        r_i = produce_all_internal_skins(export_webp=not args.skip_webp)
        build_tier_overview_sheet(r_s, AVATARS_DIR / "qa" / "gd4-seasonal-overview.png", "GĐ4 QA — 23 Public Seasonal Skins Overview")
        build_tier_overview_sheet(r_i, AVATARS_DIR / "qa" / "gd4-internal-overview.png", "GĐ4 QA — 9 INTERNAL-ONLY Fan Skins (DO NOT SHIP)")
        if any(r["qa_failed"] for r in r_s + r_i):
            overall_ok = False
        if args.manifest_status:
            update_manifest_for_sets([r["set"] for r in r_s + r_i], status_avatar=args.manifest_status)

    if not args.skip_webp and args.phase == "all":
        import export_animations as ea
        import export_actor_sprites as eas
        import motion_spec as ms
        ms.write_motion_spec_json()
        print("[Anim] Exporting 390 multi-frame looping Animated WebPs (192px)...")
        n_anim, total_anim_b = ea.export_all_animated_webps(size=192)
        print(f"      Exported {n_anim} Animated WebPs ({total_anim_b / (1024 * 1024):.2f} MB)")
        print("[Actor] Exporting 889 clean ringless actor sprites (256px) for 54-expression engine...")
        n_act, total_act_b = eas.export_all_actor_sprites(size=256)
        print(f"      Exported {n_act} actor sprites ({total_act_b / (1024 * 1024):.2f} MB)")

    import build_gallery as bg
    gal = bg.build_gallery()
    print(f"[Gallery] Updated 56-set 54-expression Studio -> {gal}")
    return 0 if overall_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
