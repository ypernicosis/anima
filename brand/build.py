#!/usr/bin/env python3
"""Builds the anima mark, wordmark, lockups, icons and construction sheet from geometry.

    pip install fonttools uharfbuzz skia-pathops cairosvg pillow
    python3 brand/build.py

The mark is the open gear: the round panel of ateliet became a part, the part became
a ring, and the ring holds the page. Twelve machined teeth, the two medianizes at 13°
opening the inner void as four keyways, and the hub still in non-photo blue.
The wordmark is Newsreader Italic (SIL OFL 1.1), outlined, so no font ships.
"""
import math
import os
import re
import urllib.request
from pathlib import Path

import pathops

BRAND = Path(__file__).resolve().parent
CACHE = Path(os.environ.get("ANIMA_FONT_CACHE", Path.home() / ".cache" / "techne-brand"))

PAPER = "#F4F2EC"
INK = "#18181C"
BLUE = "#9BD3EA"   # non-photo blue, the colour of underdrawing
GUIDE = "#86C6E3"  # hairlines, guides, dimensions

# ── geometry ─────────────────────────────────────────────────────────────────
# The box is the ateliet page (232..792 of a 1024 canvas), so the three marks share a grid.

BOX = (232, 232, 792, 792)
CX, CY = 512, 512
RADIUS = 280
GUTTER = 44          # the medianiz of the ateliet page
HUB = 22             # radius of the blue hub
SLANT = 13.0         # the stem angle of Newsreader Italic
TEETH = 12           # four quadrants of three teeth
TOOTH_DEPTH = 0.09   # 25 of 280: a machined tooth, not a sun
TOOTH_ROOT = 15.0    # angular width at the root, degrees
TOOTH_TIP = 12.5     # angular width at the tip, degrees
TOOTH_PHASE = -2.0   # a valley at 13°, so the keyways end between teeth
INNER = 160          # radius of the page opening
WEB = 55             # solid band between the keyway and the root circle


# ── primitives ───────────────────────────────────────────────────────────────

def poly(pts):
    p = pathops.Path()
    pen = p.getPen()
    pen.moveTo(pts[0])
    for q in pts[1:]:
        pen.lineTo(q)
    pen.closePath()
    return p


def rect(x0, y0, x1, y1):
    return poly([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])


def circle(cx, cy, r):
    p = pathops.Path()
    pen = p.getPen()
    k = 0.5522847498 * r
    pen.moveTo((cx + r, cy))
    pen.curveTo((cx + r, cy + k), (cx + k, cy + r), (cx, cy + r))
    pen.curveTo((cx - k, cy + r), (cx - r, cy + k), (cx - r, cy))
    pen.curveTo((cx - r, cy - k), (cx - k, cy - r), (cx, cy - r))
    pen.curveTo((cx + k, cy - r), (cx + r, cy - k), (cx + r, cy))
    pen.closePath()
    return p


def bar(angle, length, width, cx=CX, cy=CY):
    a = math.radians(angle)
    ux, uy = math.cos(a), math.sin(a)
    nx, ny = -uy, ux
    h = width / 2
    return poly([(cx - ux * length - nx * h, cy - uy * length - ny * h),
                 (cx + ux * length - nx * h, cy + uy * length - ny * h),
                 (cx + ux * length + nx * h, cy + uy * length + ny * h),
                 (cx - ux * length + nx * h, cy - uy * length + ny * h)])


def num(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def d_of(p):
    from fontTools.pens.svgPathPen import SVGPathPen
    pen = SVGPathPen(None, ntos=num)
    p.draw(pen)
    return pen.getCommands()


# ── the mark ─────────────────────────────────────────────────────────────────

def tooth(theta, root, tip, w_root, w_tip, cx=CX, cy=CY):
    """One machined tooth: straight flanks, a flat tip and a flat root chord."""
    def pt(r, a):
        ar = math.radians(a)
        return (cx + r * math.cos(ar), cy + r * math.sin(ar))
    return poly([pt(root, theta - w_root / 2), pt(tip, theta - w_tip / 2),
                 pt(tip, theta + w_tip / 2), pt(root, theta + w_root / 2)])


def spokes(angle=SLANT, width=GUTTER):
    a = bar(angle, 800, width)
    b = bar(angle + 90, 800, width)
    return pathops.op(a, b, pathops.PathOp.UNION)


def gear_d(radius=RADIUS, depth=TOOTH_DEPTH, teeth=TEETH, w_root=TOOTH_ROOT,
           w_tip=TOOTH_TIP, phase=TOOTH_PHASE, gutter=GUTTER, hub=HUB,
           inner=INNER, web=WEB):
    """(ring, hub): the open gear. The body is hollowed to `inner`; the two
    medianizes enter the void as keyways and stop `web` short of the root, so
    the toothed rim is continuous. `inner=None` gives the solid techne part."""
    root = radius * (1 - depth)
    body = circle(CX, CY, root)
    if inner:
        body = pathops.op(body, circle(CX, CY, inner), pathops.PathOp.DIFFERENCE)
    recess = pathops.op(spokes(width=gutter), circle(CX, CY, root - web), pathops.PathOp.INTERSECTION)
    body = pathops.op(body, recess, pathops.PathOp.DIFFERENCE)
    for i in range(teeth):
        body = pathops.op(body, tooth(phase + i * 360 / teeth, root, radius, w_root, w_tip),
                          pathops.PathOp.UNION)
    return d_of(body), d_of(circle(CX, CY, hub))


def mark_svg(mono=False):
    ring, hub = gear_d()
    ink = "currentColor" if mono else INK
    hub_color = ink if mono else BLUE
    x0, y0, x1, y1 = BOX
    inner = f'<path d="{ring}" fill="{ink}"/><path d="{hub}" fill="{hub_color}"/>'
    return svg(inner, 560, 560, f"{x0} {y0} {x1 - x0} {y1 - y0}")


# ── type ─────────────────────────────────────────────────────────────────────

FONTS = {
    "display": "Newsreader:ital,opsz,wght@1,72,400",
    "text": "Newsreader:ital,opsz,wght@1,16,400",
    "roman": "Newsreader:opsz,wght@16,400",
}


def font_file(key):
    CACHE.mkdir(parents=True, exist_ok=True)
    path = CACHE / f"newsreader-{key}.ttf"
    if not path.exists():
        css = urllib.request.urlopen(f"https://fonts.googleapis.com/css2?family={FONTS[key]}").read().decode()
        url = re.search(r"url\((https://[^)]+)\)", css).group(1)
        path.write_bytes(urllib.request.urlopen(url).read())
    return path


def text_path(key, text, size, x=0.0, y=0.0, tracking=0.0):
    """Shaped (kerned) text as SVG path data, baseline at (x, y). Returns (d, advance, metrics)."""
    from fontTools.ttLib import TTFont
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    from fontTools.pens.boundsPen import BoundsPen
    import uharfbuzz as hb
    path = font_file(key)
    f = TTFont(path)
    gs, upm, order = f.getGlyphSet(), f["head"].unitsPerEm, f.getGlyphOrder()
    font = hb.Font(hb.Face(hb.Blob.from_file_path(str(path))))
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(font, buf, {"kern": True})
    s, pen, bp, adv = size / upm, SVGPathPen(gs, ntos=num), BoundsPen(gs), 0
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        t = (s, 0, 0, -s, x + (adv + pos.x_offset) * s, y - pos.y_offset * s)
        gs[order[info.codepoint]].draw(TransformPen(pen, t))
        gs[order[info.codepoint]].draw(TransformPen(bp, t))
        adv += pos.x_advance + tracking * upm / 1000
    adv -= tracking * upm / 1000
    os2 = f["OS/2"]
    return pen.getCommands(), adv * s, {"cap": os2.sCapHeight * s, "xh": os2.sxHeight * s, "bounds": bp.bounds}


def svg(inner, w, h, vb=None):
    vb = vb or f"0 0 {w} {h}"
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" width="{w}" height="{h}">{inner}</svg>\n'


def _fit(inner, bounds, pad):
    x0, y0, x1, y1 = bounds
    x0, y0, x1, y1 = x0 - pad, y0 - pad, x1 + pad, y1 + pad
    return svg(inner, round(x1 - x0), round(y1 - y0), f"{x0:.1f} {y0:.1f} {x1 - x0:.1f} {y1 - y0:.1f}")


def wordmark(key="display", color="currentColor"):
    d, w, m = text_path(key, "anima", 200, tracking=-5 if key == "display" else 10)
    return _fit(f'<path d="{d}" fill="{color}"/>', m["bounds"], 4)


def lockup(dark=False):
    """The ring with the diameter of the wordmark's capitals, sitting on the baseline.
    On dark grounds the ink turns to paper; the hub stays blue."""
    d, w, m = text_path("display", "anima", 200)
    cap = m["cap"]
    side = cap * 1.08
    gap = side * 0.36
    k = side / (BOX[2] - BOX[0])
    ring, hub = gear_d()
    mk = (f'<g transform="translate(0,{-side:.2f}) scale({k:.5f}) translate({-BOX[0]},{-BOX[1]})">'
          f'<path d="{ring}" fill="{PAPER if dark else INK}"/><path d="{hub}" fill="{BLUE}"/></g>')
    tx = side + gap
    text = f'<path transform="translate({tx:.2f},0)" d="{d}" fill="{PAPER if dark else INK}"/>'
    bounds = (0, min(m["bounds"][1], -side), tx + m["bounds"][2], 0)
    return _fit(mk + text, bounds, 4)


# ── icons ────────────────────────────────────────────────────────────────────

def squircle(cx=512, cy=512, r=412, n=5.0, steps=240):
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        pts.append((cx + r * math.copysign(abs(c) ** (2 / n), c), cy + r * math.copysign(abs(s) ** (2 / n), s)))
    return "M" + " L".join(f"{x:.2f},{y:.2f}" for x, y in pts) + "Z"


def tile():
    """The paper tile: flat, no gradient, so the icon is three colours and nothing else."""
    return f'<path d="{squircle()}" fill="{PAPER}"/>'


def icon_large():
    ring, hub = gear_d()
    k = 0.62 * 1024 / (BOX[2] - BOX[0])
    g = (f'<g transform="translate(512,512) scale({k:.5f}) translate({-(BOX[0] + BOX[2]) / 2},{-((BOX[1] + BOX[3]) / 2)})">'
         f'<path d="{ring}" fill="{INK}"/><path d="{hub}" fill="{BLUE}"/></g>')
    return svg(tile() + g, 1024, 1024)


def icon_small():
    # Optical small size: ten teeth, deeper and wider, a thicker rim and keyway.
    ring, hub = gear_d(teeth=10, depth=0.11, w_root=20, w_tip=17, phase=-5,
                       gutter=52, web=55, inner=150, hub=26)
    k = 0.68 * 1024 / (BOX[2] - BOX[0])
    g = (f'<g transform="translate(512,512) scale({k:.5f}) translate({-(BOX[0] + BOX[2]) / 2},{-((BOX[1] + BOX[3]) / 2)})">'
         f'<path d="{ring}" fill="{INK}"/><path d="{hub}" fill="{BLUE}"/></g>')
    return svg(tile() + g, 1024, 1024)


# ── construction sheet ───────────────────────────────────────────────────────

def label(text, x, y, size=20, color=INK, tracking=40, key="roman", anchor="start"):
    d, adv, m = text_path(key, text, size, tracking=tracking)
    if anchor == "middle":
        x -= adv / 2
    elif anchor == "end":
        x -= adv
    return f'<path transform="translate({x:.2f},{y:.2f})" d="{d}" fill="{color}"/>'


def hair(x1, y1, x2, y2, color=GUIDE, w=1.2, dash=None):
    d = f' stroke-dasharray="{dash}"' if dash else ""
    return f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{color}" stroke-width="{w}"{d}/>'


def tick(x, y, s=7, color=GUIDE):
    """45° tick of a dimension line."""
    return f'<line x1="{x - s}" y1="{y + s}" x2="{x + s}" y2="{y - s}" stroke="{color}" stroke-width="1.4"/>'


def arc(cx, cy, r, a0, a1, color=BLUE, w=2):
    steps = 40
    pts = []
    for i in range(steps + 1):
        a = math.radians(a0 + (a1 - a0) * i / steps)
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    d = "M" + " L".join(f"{x:.2f},{y:.2f}" for x, y in pts)
    return f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{w}"/>'


def spec_sheet():
    W, H = 1600, 920
    x0, y0, x1, y1 = BOX
    mx, my = 400, 450            # mark centre on the sheet
    ox, oy = mx - CX, my - CY    # offset of the mark's own coordinates

    ring, hub = gear_d()
    out = [f'<rect width="{W}" height="{H}" fill="{PAPER}"/>']

    # crop ticks
    for cx, cy, dx, dy in [(48, 48, 1, 1), (W - 48, 48, -1, 1), (48, H - 48, 1, -1), (W - 48, H - 48, -1, -1)]:
        out.append(hair(cx, cy, cx + 24 * dx, cy))
        out.append(hair(cx, cy, cx, cy + 24 * dy))

    # construction box and the two axes, kept close to the part
    bx0, by0, bx1, by1 = x0 + ox, y0 + oy, x1 + ox, y1 + oy
    out.append(f'<rect x="{bx0}" y="{by0}" width="{bx1 - bx0}" height="{by1 - by0}" fill="none" '
               f'stroke="{GUIDE}" stroke-width="1" stroke-dasharray="3 6"/>')
    for ang in (SLANT, SLANT + 90):
        a = math.radians(ang)
        out.append(hair(mx - math.cos(a) * 280, my - math.sin(a) * 280,
                        mx + math.cos(a) * 280, my + math.sin(a) * 280, BLUE, 1.2, dash="10 5"))
    # the page opening, the root circle and the end of the keyways
    for r in (INNER, RADIUS * (1 - TOOTH_DEPTH), RADIUS * (1 - TOOTH_DEPTH) - WEB):
        out.append(f'<circle cx="{mx}" cy="{my}" r="{r:.1f}" fill="none" stroke="{GUIDE}" '
                   f'stroke-width="1" stroke-dasharray="3 6"/>')
    out.append(f'<g transform="translate({ox},{oy})"><path d="{ring}" fill="{INK}"/><path d="{hub}" fill="{BLUE}"/></g>')

    # caption
    out.append(label("marca", 860, 118, 14, "#6B6B70", 90))
    out.append(label("a engrenagem aberta,", 860, 168, 27, INK, 0))
    out.append(label("o anel que segura a página", 860, 202, 27, INK, 0))
    out.append(label("duas medianizes a 13°, o miolo em azul não-fotográfico", 860, 244, 16, "#6B6B70", 5))

    # measures
    rows = [("diâmetro", "560"), ("dentes", "12"), ("abertura", "320"),
            ("aro", "95"), ("eixo", "44"), ("ângulo", "13°")]
    ty = 330
    out.append(hair(860, ty, 1480, ty, GUIDE, 1))
    for name, value in rows:
        out.append(label(name, 860, ty + 35, 20, INK, 10))
        out.append(label(value, 1480, ty + 35, 20, INK, 0, anchor="end"))
        ty += 52
        out.append(hair(860, ty, 1480, ty, GUIDE, 1))

    # note
    out.append(label("o aro é contínuo; as medianizes entram no vão como chavetas.", 860, 674, 16, "#6B6B70", 5))
    out.append(label("o azul é o eixo, e aparece uma vez por peça.", 860, 700, 16, "#6B6B70", 5))

    # title block
    out.append(hair(110, 800, 1490, 800, GUIDE, 1))
    out.append(hair(110, 880, 1490, 880, GUIDE, 1))
    out.append(label("anima", 110, 852, 22, INK, 40))
    out.append(label("marca", 350, 852, 16, INK, 60))
    out.append(label("construção", 510, 852, 16, INK, 60))
    out.append(label("560 · 44 · 13°", 700, 852, 16, INK, 20))
    out.append(label("1:1", 1490, 852, 16, INK, 20, anchor="end"))
    return svg("".join(out), W, H)


# ── plates ───────────────────────────────────────────────────────────────────

def _inline(svg_text):
    """(inner, viewBox) of a generated svg, so it can be embedded and scaled."""
    m = re.search(r'viewBox="([^"]+)"', svg_text)
    inner = svg_text[svg_text.index(">") + 1:svg_text.rindex("</svg>")]
    return inner, [float(v) for v in m.group(1).replace(",", " ").split()]


def embed(svg_text, cx, cy, target_w):
    inner, (vx, vy, vw, vh) = _inline(svg_text)
    k = target_w / vw
    return (f'<g transform="translate({cx - (vx + vw / 2) * k:.2f},{cy - (vy + vh / 2) * k:.2f}) '
            f'scale({k:.5f})">{inner}</g>')


def plate(w, h, bg, inner, filename=None):
    return svg(f'<rect width="{w}" height="{h}" fill="{bg}"/>' + inner, w, h)


def corner_ticks(w, h, color=GUIDE, inset=48, length=24):
    out = []
    for cx, cy, dx, dy in [(inset, inset, 1, 1), (w - inset, inset, -1, 1),
                           (inset, h - inset, 1, -1), (w - inset, h - inset, -1, -1)]:
        out.append(hair(cx, cy, cx + length * dx, cy, color))
        out.append(hair(cx, cy, cx, cy + length * dy, color))
    return "".join(out)


def plate_mark():
    W = H = 1000
    mx, my = 500, 472
    size = 640
    out = [corner_ticks(W, H, inset=40, length=20)]
    out.append(f'<rect x="{mx - size / 2}" y="{my - size / 2}" width="{size}" height="{size}" fill="none" '
               f'stroke="{GUIDE}" stroke-width="1" stroke-dasharray="3 6"/>')
    out.append(embed(mark_svg(), mx, my, size))
    out.append(label("símbolo", 72, 928, 14, "#6B6B70", 90))
    out.append(label("ø 560 · 12 dentes · aro 95 · abertura 320 · eixo 44 · 13°", 928, 928, 14, "#6B6B70", 20, anchor="end"))
    return plate(W, H, PAPER, "".join(out))


def plate_lockup(dark=False):
    W, H = 1600, 760
    out = [corner_ticks(W, H, PAPER if dark else GUIDE)]
    out.append(embed(lockup(dark), 800, 348, 1000))
    muted = "#8A8A90" if dark else "#6B6B70"
    out.append(label("logotipo", 110, 660, 14, muted, 90))
    out.append(label("newsreader italic · 1,08 das maiúsculas · 0,36 de espaço", 1490, 660, 14, muted, 20, anchor="end"))
    return plate(W, H, INK if dark else PAPER, "".join(out))


def plate_palette():
    W, H = 1600, 560
    out = [f'<rect width="{W}" height="{H}" fill="{PAPER}"/>']
    chips = [("papel", PAPER, "#F4F2EC"), ("nanquim", INK, "#18181C"),
             ("azul não-fotográfico", BLUE, "#9BD3EA"), ("guia", GUIDE, "#86C6E3")]
    x, y, cw, ch, gap = 110, 104, 321, 240, 32
    for i, (name, color, hexv) in enumerate(chips):
        cx = x + i * (cw + gap)
        stroke = f' stroke="{GUIDE}" stroke-width="1"' if color == PAPER else ""
        out.append(f'<rect x="{cx}" y="{y}" width="{cw}" height="{ch}" fill="{color}"{stroke}/>')
        out.append(label(name, cx, y + ch + 44, 19, INK, 10))
        out.append(label(hexv, cx, y + ch + 72, 14, "#6B6B70", 100))
    out.append(label("a paleta", 110, 64, 14, "#6B6B70", 90))
    return plate(W, H, PAPER, "".join(out))


def plate_icons():
    W, H = 1600, 620
    out = [f'<rect width="{W}" height="{H}" fill="{PAPER}"/>']
    items = [(256, icon_large()), (128, icon_large()), (64, icon_small()), (32, icon_small())]
    gap = 84
    x = (W - (sum(s for s, _ in items) + gap * (len(items) - 1))) / 2
    base = 430
    for size, src in items:
        out.append(embed(src, x + size / 2, base - size / 2, size))
        out.append(label(str(size), x + size / 2, base + 44, 13, "#6B6B70", 60, anchor="middle"))
        x += size + gap
    out.append(label("o ícone", 110, 64, 14, "#6B6B70", 90))
    out.append(label("abaixo de 32 px, icon-small: dez dentes, mais grossos", 1490, 560, 14, "#6B6B70", 20, anchor="end"))
    return plate(W, H, PAPER, "".join(out))


# ── previews ─────────────────────────────────────────────────────────────────

def previews():
    """Render the check PNGs. Optional: needs cairosvg (and pillow for the sheet)."""
    try:
        import cairosvg
    except ImportError:
        print("preview: cairosvg not installed, skipping PNGs")
        return
    folder = BRAND / "preview"
    folder.mkdir(exist_ok=True)
    jobs = [
        ("mark.png", mark_svg(), 1024),
        ("lockup.png", lockup(), 1400),
        ("lockup-dark.png", lockup(dark=True), 1400),
        ("icon-256.png", icon_large(), 256),
        ("icon-64.png", icon_small(), 64),
        ("icon-32.png", icon_small(), 32),
        ("spec.png", spec_sheet(), 1600),
    ]
    for name, text, width in jobs:
        cairosvg.svg2png(bytestring=text.encode(), write_to=str(folder / name),
                         output_width=width, background_color=PAPER)
    try:
        from PIL import Image, ImageDraw
    except ImportError:
        print("preview: pillow not installed, no contact sheet")
        return
    sizes = [1024, 256, 64, 32]
    pad, label_h = 40, 34
    w = sum(sizes) + pad * (len(sizes) + 1)
    h = max(sizes) + pad * 2 + label_h
    sheet = Image.new("RGB", (w, h), PAPER)
    draw = ImageDraw.Draw(sheet)
    x = pad
    for size in sizes:
        tmp = folder / f"_sheet-{size}.png"
        cairosvg.svg2png(bytestring=mark_svg().encode(), write_to=str(tmp),
                         output_width=size, output_height=size, background_color=PAPER)
        sheet.paste(Image.open(tmp).convert("RGB"), (x, pad + max(sizes) - size))
        draw.text((x, pad + max(sizes) + 10), str(size), fill="#6B6B70")
        tmp.unlink()
        x += size + pad
    sheet.save(folder / "contact-sheet.png")
    print(f"preview: {folder.relative_to(BRAND.parent)}")


# ── write ────────────────────────────────────────────────────────────────────

def main():
    files = {
        "mark.svg": mark_svg(),
        "mark-mono.svg": mark_svg(mono=True),
        "wordmark.svg": wordmark("display"),
        "wordmark-text.svg": wordmark("text"),
        "lockup.svg": lockup(),
        "lockup-dark.svg": lockup(dark=True),
        "icon.svg": icon_large(),
        "icon-small.svg": icon_small(),
        "spec.svg": spec_sheet(),
        "plate-mark.svg": plate_mark(),
        "plate-lockup.svg": plate_lockup(),
        "plate-lockup-dark.svg": plate_lockup(dark=True),
        "plate-palette.svg": plate_palette(),
        "plate-icons.svg": plate_icons(),
    }
    for name, text in files.items():
        (BRAND / name).write_text(text)
    print("wrote", ", ".join(files))
    previews()


if __name__ == "__main__":
    main()
