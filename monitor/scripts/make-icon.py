#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
# Copyright (c) 2026 StarsailsClover
"""Render the VirtualDesktopMCP app icon: white tile + Lucide `monitor` glyph.

Lucide `monitor` (ISC License, https://lucide.dev/icons/monitor) in a 24x24
viewBox: rect (2,3,20,14,rx=2), stand line (8,21)-(16,21), stem (12,17)-(12,21),
stroke-width 2, round caps/joins. The glyph is centred on a 1024x1024 canvas
and rendered with 4x supersampling, then written as:

  build/icon.png   1024x1024 RGBA (transparent corners outside the white tile)
  build/icon.ico   16/24/32/48/64/128/256 multi-size Windows icon
  electron/icon.png  256x256 runtime window icon (packed into asar)

Run from anywhere: `python3 monitor/scripts/make-icon.py`.
"""

from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
SS = 4  # supersampling factor
TILE_RADIUS = 224  # rounded white tile, ~22% of the canvas
GLYPH_SCALE = 24.75  # 24-unit Lucide grid -> ~594 px box (58% of canvas)
STROKE = 2.0  # Lucide default stroke-width in grid units
COLOR = (17, 17, 17, 255)
WHITE = (255, 255, 255, 255)
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]


def px(gx: float, gy: float, s: float, c: float) -> tuple[float, float]:
    """Lucide grid coordinate -> supersampled canvas coordinate."""
    return (c + (gx - 12.0) * s, c + (gy - 12.0) * s)


def render() -> Image.Image:
    n = SIZE * SS
    c = n / 2.0
    s = GLYPH_SCALE * SS
    w = STROKE * s
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # White rounded tile (full-bleed, transparent corners).
    d.rounded_rectangle([0, 0, n - 1, n - 1], radius=TILE_RADIUS * SS, fill=WHITE)

    # Lucide `monitor` rect x=2 y=3 w=20 h=14 rx=2, stroke centred on the path.
    x0, y0 = px(2.0, 3.0, s, c)
    x1, y1 = px(22.0, 17.0, s, c)
    half = w / 2.0
    d.rounded_rectangle(
        [x0 - half, y0 - half, x1 + half, y1 + half],
        radius=2.0 * s + half,
        outline=COLOR,
        width=int(round(w)),
    )

    # Stand: (8,21)-(16,21) and stem (12,17)-(12,21), round caps.
    def seg(ax: float, ay: float, bx: float, by: float) -> None:
        p0 = px(ax, ay, s, c)
        p1 = px(bx, by, s, c)
        d.line([p0, p1], fill=COLOR, width=int(round(w)))
        r = w / 2.0
        for (px_, py_) in (p0, p1):
            d.ellipse([px_ - r, py_ - r, px_ + r, py_ + r], fill=COLOR)

    seg(8.0, 21.0, 16.0, 21.0)
    seg(12.0, 17.0, 12.0, 21.0)

    return img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)


def main() -> None:
    root = Path(__file__).resolve().parent.parent / "build"
    root.mkdir(parents=True, exist_ok=True)
    img = render()
    img.save(root / "icon.png", "PNG", optimize=True)

    # Multi-size .ico: let Pillow downsample the 1024 master for each entry.
    img.save(root / "icon.ico", format="ICO", sizes=[(s, s) for s in ICO_SIZES])

    # Runtime window icon (256 px) next to main.cjs; `build/` is the
    # electron-builder buildResources directory and is not packed into asar.
    small = img.resize((256, 256), Image.Resampling.LANCZOS)
    electron_dir = Path(__file__).resolve().parent.parent / "electron"
    small.save(electron_dir / "icon.png", "PNG", optimize=True)
    print("wrote", root / "icon.png", root / "icon.ico", electron_dir / "icon.png")


if __name__ == "__main__":
    main()