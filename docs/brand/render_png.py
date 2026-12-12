"""Render the GeoForceCare icon to PNG/ICO from the same geometry as the SVGs.

Usage (from the repo root):
    python docs/brand/render_png.py docs/brand

Needs Pillow. Draws each icon at 8x and downsamples (LANCZOS) for clean
anti-aliasing, so no SVG renderer or browser is required.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

import generate_logos as g

SS = 8  # supersampling factor


def hex_rgba(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4)) + (255,)


def draw_mark(d, k, tx, line, accent, sw):
    """k = pixels per grid unit (already supersampled)."""
    def px(pt):
        x, y = tx.p(pt)
        return (x * k, y * k)

    w = tx.d(sw) * k
    lc = hex_rgba(line)
    for a, b in g.EDGES:
        pa, pb = px(a), px(b)
        d.line([pa, pb], fill=lc, width=round(w))
        for x, y in (pa, pb):  # round caps and joins
            d.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=lc)
    for n in (g.L, g.R, g.C):
        x, y = px(n)
        r = tx.d(g.NODE_R) * k
        d.ellipse([x - r, y - r, x + r, y + r], fill=lc)
    x, y = px(g.S)
    r = tx.d(g.SUMMIT_R) * k
    d.ellipse([x - r, y - r, x + r, y + r], fill=hex_rgba(accent))


def render(size, grid, tile, bg, line, accent, tx, sw=g.ICON_SW):
    big = size * SS
    k = big / grid
    im = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    if tile == "rounded":
        d.rounded_rectangle([0, 0, big - 1, big - 1], radius=14 * k, fill=hex_rgba(bg))
    elif tile == "square":
        d.rectangle([0, 0, big, big], fill=hex_rgba(bg))
    elif tile == "circle":
        d.ellipse([0, 0, big - 1, big - 1], fill=hex_rgba(bg))
    draw_mark(d, k, tx, line, accent, sw)
    return im.resize((size, size), Image.LANCZOS)


def save(img, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, optimize=True)
    return path


def main(out):
    std = g.Tx()
    light = dict(grid=64, tile="rounded", bg=g.RIMBA, line=g.PUTIH, accent=g.SINYAL, tx=std)
    dark = dict(grid=64, tile="rounded", bg=g.MALAM, line=g.MINT, accent=g.SINYAL, tx=std)

    # General-purpose PNGs (rounded tile, transparent corners).
    for s in (16, 32, 48, 64, 128, 256, 512):
        save(render(s, **light), out / "png" / f"ikon-terang-{s}.png")
    for s in (64, 512):
        save(render(s, **dark), out / "png" / f"ikon-gelap-{s}.png")

    # Web: favicon.ico, PWA icons, Apple touch icon.
    web = out / "web"
    ico_sizes = (16, 32, 48)
    frames = [render(s, **light) for s in ico_sizes]
    web.mkdir(parents=True, exist_ok=True)
    frames[-1].save(web / "favicon.ico", sizes=[(s, s) for s in ico_sizes],
                    append_images=frames[:-1])
    save(render(192, **light), web / "icon-192.png")
    save(render(512, **light), web / "icon-512.png")
    full = dict(grid=64, tile="square", bg=g.RIMBA, line=g.PUTIH, accent=g.SINYAL)
    save(render(180, tx=std, **full).convert("RGB"), web / "apple-touch-icon.png")
    save(render(512, tx=g.MASKABLE_TX, **full).convert("RGB"),
         web / "icon-maskable-512.png")

    # Android legacy launcher PNGs (pre-API 26) + Play Store icon.
    # Legacy icons show the central 72 dp of the 108 dp adaptive canvas.
    legacy_tx = g.Tx(g.A_TX.s, 36, 36)
    for dpi, s in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96),
                   ("xxhdpi", 144), ("xxxhdpi", 192)):
        res = out / "android" / "res" / f"mipmap-{dpi}"
        save(render(s, **light), res / "ic_launcher.png")
        save(render(s, grid=72, tile="circle", bg=g.RIMBA, line=g.PUTIH,
                    accent=g.SINYAL, tx=legacy_tx), res / "ic_launcher_round.png")
    save(render(512, tx=std, **full).convert("RGB"), out / "android" / "play-store-512.png")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
    print("ok")
