"""Generate the GeoForceCare logo (concept A, "Puncak Jejaring") as vectors.

Usage (from the repo root):
    python docs/brand/generate_logos.py docs/brand

Writes SVG files and Android VectorDrawable XML. Standard library only.
All output is UTF-8 without BOM, LF line endings. Raster files (PNG/ICO)
are produced afterwards by render_png.py from these SVGs.
"""
import sys
from pathlib import Path

OUT = Path(".")

# Palette (see README.md for roles and contrast ratios)
RIMBA = "#0B5D4B"       # primary, light contexts; icon tile
TINTA = "#10201B"       # text on light
MALAM = "#0C1714"       # dark background; dark icon tile
MINT = "#6FD9B8"        # primary on dark
SINYAL = "#F2A23C"      # accent on dark / on the Rimba tile
SINYAL_TUA = "#B4620E"  # accent on light backgrounds
PUTIH = "#FFFFFF"
SALJU = "#EEF3F0"       # text on dark

FONT = ("'Plus Jakarta Sans', 'Inter', 'Segoe UI', 'Helvetica Neue', "
        "Arial, sans-serif")

# The mark on a 64-unit grid: a mountain drawn as a mesh graph.
# Base nodes L, R, inner node C, summit node S (the lit "present" node).
L, R, S, C = (10, 50), (54, 50), (32, 14), (32, 38)
EDGES = [(L, S), (S, R), (L, R), (L, C), (C, R), (C, S)]
NODE_R = 4.5
SUMMIT_R = 6.5
MARK_CENTER = (32, 31)  # centre of the mark's bounding box
ICON_SW = 5.0     # thicker strokes for the icon so it survives 16 px
LOCKUP_SW = 4.5


def fmt(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


class Tx:
    """Uniform scale about the mark centre, then move that centre to (cx, cy)."""

    def __init__(self, scale=1.0, cx=32.0, cy=31.0):
        self.s, self.cx, self.cy = scale, cx, cy

    def p(self, pt):
        return (self.cx + (pt[0] - MARK_CENTER[0]) * self.s,
                self.cy + (pt[1] - MARK_CENTER[1]) * self.s)

    def d(self, v):
        return v * self.s


# Android adaptive icon canvas is 108 dp; launchers mask it and only the
# central 66 dp circle (radius 33) is guaranteed visible. Scale 0.85 puts the
# mark's farthest point at ~30 dp from the centre.
A_TX = Tx(0.85, 54, 54)
A_SW = ICON_SW
# PWA maskable icon: keep everything inside the central circle of radius
# 0.4 x size (25.6 units). Farthest point ~35.4 units, so scale 0.7 -> ~24.8.
MASKABLE_TX = Tx(0.7, 32, 32)


def edges_path(tx):
    parts = []
    for a, b in EDGES:
        (ax, ay), (bx, by) = tx.p(a), tx.p(b)
        parts.append(f"M{fmt(ax)} {fmt(ay)}L{fmt(bx)} {fmt(by)}")
    return " ".join(parts)


def circle_path(c, r):
    x, y = c
    return (f"M{fmt(x - r)} {fmt(y)}a{fmt(r)} {fmt(r)} 0 1 0 {fmt(2 * r)} 0"
            f"a{fmt(r)} {fmt(r)} 0 1 0 {fmt(-2 * r)} 0z")


def mark_svg(line, accent, sw, tx=None):
    tx = tx or Tx()
    nodes = "".join(
        f'<circle cx="{fmt(tx.p(n)[0])}" cy="{fmt(tx.p(n)[1])}" r="{fmt(tx.d(NODE_R))}" '
        f'fill="{line}"/>' for n in (L, R, C))
    sx, sy = tx.p(S)
    return (
        f'<path d="{edges_path(tx)}" fill="none" stroke="{line}" '
        f'stroke-width="{fmt(tx.d(sw))}" stroke-linecap="round" stroke-linejoin="round"/>'
        f"{nodes}"
        f'<circle cx="{fmt(sx)}" cy="{fmt(sy)}" r="{fmt(tx.d(SUMMIT_R))}" fill="{accent}"/>'
    )


def svg(view, w, h, title, body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" width="{w}" '
        f'height="{h}" role="img" aria-labelledby="t">\n'
        f'<title id="t">{title}</title>\n{body}\n</svg>\n'
    )


def write(rel, text):
    path = OUT / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))
    return path


def vector(paths):
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="108dp"\n'
        '    android:height="108dp"\n'
        '    android:viewportWidth="108"\n'
        '    android:viewportHeight="108">\n'
        + "".join(paths)
        + "</vector>\n"
    )


def vd_stroke(d, color, width):
    return (
        "    <path\n"
        f'        android:pathData="{d}"\n'
        f'        android:strokeColor="{color}"\n'
        f'        android:strokeWidth="{fmt(width)}"\n'
        '        android:strokeLineCap="round"\n'
        '        android:strokeLineJoin="round" />\n'
    )


def vd_fill(d, color):
    return (
        "    <path\n"
        f'        android:pathData="{d}"\n'
        f'        android:fillColor="{color}" />\n'
    )


def android_mark(line, accent):
    nodes = "".join(circle_path(A_TX.p(n), A_TX.d(NODE_R)) for n in (L, R, C))
    return [
        vd_stroke(edges_path(A_TX), line, A_TX.d(A_SW)),
        vd_fill(nodes, line),
        vd_fill(circle_path(A_TX.p(S), A_TX.d(SUMMIT_R)), accent),
    ]



def main():
    # --- Icon on a rounded tile: favicon, avatars, in-app use ---------------------
    write("ikon-terang.svg", svg(
        "0 0 64 64", 64, 64, "GeoForceCare",
        f'<rect width="64" height="64" rx="14" fill="{RIMBA}"/>\n'
        + mark_svg(PUTIH, SINYAL, ICON_SW)))
    write("ikon-gelap.svg", svg(
        "0 0 64 64", 64, 64, "GeoForceCare",
        f'<rect width="64" height="64" rx="14" fill="{MALAM}"/>\n'
        + mark_svg(MINT, SINYAL, ICON_SW)))
    write("favicon.svg", svg(
        "0 0 64 64", 64, 64, "GeoForceCare",
        f'<rect width="64" height="64" rx="14" fill="{RIMBA}"/>\n'
        + mark_svg(PUTIH, SINYAL, ICON_SW)))

    # --- Full-bleed square tiles: the platform applies its own mask --------------
    # Apple touch icon: iOS rounds the corners itself; mark at full size fits.
    write("src/ikon-penuh.svg", svg(
        "0 0 64 64", 64, 64, "GeoForceCare",
        f'<rect width="64" height="64" fill="{RIMBA}"/>\n'
        + mark_svg(PUTIH, SINYAL, ICON_SW)))
    # PWA maskable icon: mark kept inside the safe circle (see MASKABLE_TX).
    write("src/ikon-maskable.svg", svg(
        "0 0 64 64", 64, 64, "GeoForceCare",
        f'<rect width="64" height="64" fill="{RIMBA}"/>\n'
        + mark_svg(PUTIH, SINYAL, ICON_SW, MASKABLE_TX)))

    # --- Horizontal lockup: mark + wordmark, transparent background --------------
    for variant, line, acc, ink, care in (
        ("terang", RIMBA, SINYAL_TUA, TINTA, RIMBA),
        ("gelap", MINT, SINYAL, SALJU, MINT),
    ):
        word = (
            f'<text x="84" y="51" font-family="{FONT}" font-size="34" '
            f'font-weight="700" letter-spacing="-0.6" fill="{ink}">GeoForce'
            f'<tspan fill="{care}">Care</tspan></text>'
        )
        write(f"logo-{variant}.svg", svg(
            "0 0 344 72", 344, 72, "GeoForceCare",
            f'<g transform="translate(4 4)">{mark_svg(line, acc, LOCKUP_SW)}</g>\n{word}'))

    # --- Android adaptive icon (108 x 108 dp canvas) -----------------------------

    RES = "android/res"
    write(f"{RES}/drawable/ic_launcher_foreground.xml",
          vector(android_mark(PUTIH, SINYAL)))
    # Themed (Android 13+) icons use only the alpha of this layer.
    write(f"{RES}/drawable/ic_launcher_monochrome.xml",
          vector(android_mark(PUTIH, PUTIH)))
    write(f"{RES}/values/ic_launcher_background.xml",
          '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n'
          f'    <color name="ic_launcher_background">{RIMBA}</color>\n</resources>\n')
    adaptive = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        '    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n'
        '    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />\n'
        "</adaptive-icon>\n"
    )
    write(f"{RES}/mipmap-anydpi-v26/ic_launcher.xml", adaptive)
    write(f"{RES}/mipmap-anydpi-v26/ic_launcher_round.xml", adaptive)
    # SVG twin of the adaptive foreground, used to render legacy PNG mipmaps.
    write("src/android-foreground.svg", svg(
        "0 0 108 108", 108, 108, "GeoForceCare",
        mark_svg(PUTIH, SINYAL, A_SW, A_TX)))


if __name__ == "__main__":
    OUT = Path(sys.argv[1])
    main()
    print("ok")
