# contact-sheet helper (box QA only)
import io
from build_v2 import _svg2png
from PIL import Image, ImageDraw, ImageFont

def render(svg, px):
    png = _svg2png(svg, px)
    return Image.open(io.BytesIO(png)).convert("RGBA")

def render_any(svg_big, svg_small, px):
    # optical sizes: <=24 uses the small master; downsample from 4x for clean AA
    src = svg_small if (px <= 24 and svg_small) else svg_big
    big = render(src, max(px * 4, 128))
    return big.resize((px, px), Image.LANCZOS)

def sheet(rows, out, sizes=(128, 48, 24, 16), label_w=170, scale_small=1):
    """rows: list of (label, [(svg_big, svg_small), ...])"""
    font = ImageFont.load_default()
    ncols = max(len(r[1]) for r in rows)
    cell = {s: max(s, 20) + 8 for s in sizes}
    colw = sum(cell[s] for s in sizes) * 2 + 10
    W = label_w + ncols * colw
    rowh = max(sizes) + 16
    H = len(rows) * rowh + 10
    img = Image.new("RGB", (W, H), "#DDDDDD")
    d = ImageDraw.Draw(img)
    for ri, (label, items) in enumerate(rows):
        y = 5 + ri * rowh
        d.text((6, y + rowh // 2 - 6), label[:28], fill="#000", font=font)
        for ci, (b, s) in enumerate(items):
            x = label_w + ci * colw
            for bg in ("#FAF9F5", "#0E1116"):
                for sz in sizes:
                    d.rectangle([x, y, x + cell[sz] - 1, y + rowh - 4], fill=bg)
                    im = render_any(b, s, sz)
                    img.paste(im, (x + 4, y + (rowh - 4 - sz) // 2), im)
                    x += cell[sz]
            
    img.save(out)
    return out
