#!/usr/bin/env python3
"""Generate PanEye (盘眼) app icon assets: PNG (1024x1024), Windows .ico, and macOS .icns."""

from __future__ import annotations

import math
import shutil
import subprocess
import tempfile
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter


ROOT = Path(__file__).resolve().parent.parent
ICON_DIR = ROOT / "assets" / "icon"
OUT_PNG = ICON_DIR / "paneye-icon-1024.png"
OUT_WINDOWS_TRAY = ICON_DIR / "paneye-icon-32.png"
OUT_ICO = ICON_DIR / "PanEye.ico"
OUT_ICNS = ICON_DIR / "PanEye.icns"

# 2x supersampled canvas for crisp anti-aliased rendering
SCALE = 2
SIZE = 1024 * SCALE


def s(v: float) -> float:
    return v * SCALE


def squircle_polygon(cx: float, cy: float, half: float, power: float = 5.0, steps: int = 512):
    pts = []
    exp = 2.0 / power
    for i in range(steps):
        theta = (2.0 * math.pi * i) / steps
        ct = math.cos(theta)
        st = math.sin(theta)
        x = cx + half * math.copysign(abs(ct) ** exp, ct)
        y = cy + half * math.copysign(abs(st) ** exp, st)
        pts.append((x, y))
    return pts


def cubic_bezier(p0, p1, p2, p3, steps: int = 160):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        mt = 1.0 - t
        x = (mt**3) * p0[0] + 3 * (mt**2) * t * p1[0] + 3 * mt * (t**2) * p2[0] + (t**3) * p3[0]
        y = (mt**3) * p0[1] + 3 * (mt**2) * t * p1[1] + 3 * mt * (t**2) * p2[1] + (t**3) * p3[1]
        pts.append((x, y))
    return pts


def eye_polygon():
    p_left = (s(196), s(512))
    p_right = (s(828), s(512))
    top = cubic_bezier(p_left, (s(350), s(272)), (s(674), s(272)), p_right, 180)
    bot = cubic_bezier(p_right, (s(674), s(752)), (s(350), s(752)), p_left, 180)
    return top + bot[1:-1]


def vertical_gradient(size: int, top_rgb: tuple[int, int, int], mid_rgb: tuple[int, int, int], bot_rgb: tuple[int, int, int]) -> Image.Image:
    strip = Image.new("RGBA", (1, size))
    px = strip.load()
    y0 = int(s(100))
    y1 = int(s(924))
    span = max(1, y1 - y0)
    for y in range(size):
        t = max(0.0, min(1.0, (y - y0) / span))
        if t < 0.55:
            k = t / 0.55
            c = tuple(int(round(top_rgb[i] + (mid_rgb[i] - top_rgb[i]) * k)) for i in range(3))
        else:
            k = (t - 0.55) / 0.45
            c = tuple(int(round(mid_rgb[i] + (bot_rgb[i] - mid_rgb[i]) * k)) for i in range(3))
        px[0, y] = (*c, 255)
    return strip.resize((size, size), Image.Resampling.NEAREST)


def draw_stroke_along_closed_path(draw: ImageDraw.ImageDraw, pts, width: float, fill):
    radius = width * 0.5
    for idx in range(len(pts)):
        a = pts[idx]
        b = pts[(idx + 1) % len(pts)]
        draw.line([a, b], fill=fill, width=int(round(width)))
        draw.ellipse([a[0] - radius, a[1] - radius, a[0] + radius, a[1] + radius], fill=fill)


def draw_vertical_gradient_rounded_rect(
    canvas: Image.Image,
    bbox: tuple[float, float, float, float],
    radius: float,
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
):
    x0, y0, x1, y1 = [int(round(v)) for v in bbox]
    w = max(1, x1 - x0)
    h = max(1, y1 - y0)

    grad_strip = Image.new("RGBA", (1, h))
    px = grad_strip.load()
    for y in range(h):
        k = y / max(1, h - 1)
        c = tuple(int(round(top_rgb[i] + (bot_rgb[i] - top_rgb[i]) * k)) for i in range(3))
        px[0, y] = (*c, 255)
    grad_box = grad_strip.resize((w, h), Image.Resampling.NEAREST)

    mask = Image.new("L", (w, h), 0)
    mdraw = ImageDraw.Draw(mask)
    mdraw.rounded_rectangle([0, 0, w - 1, h - 1], radius=radius, fill=255)

    layer = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    layer.paste(grad_box, (x0, y0), mask)
    canvas.alpha_composite(layer)


def render_master_icon() -> Image.Image:
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))

    # 1. Ambient drop shadow under macOS squircle
    shadow_mask = Image.new("L", (SIZE, SIZE), 0)
    sdraw = ImageDraw.Draw(shadow_mask)
    shadow_poly = squircle_polygon(s(512), s(526), s(412))
    sdraw.polygon(shadow_poly, fill=140)
    shadow_blur = shadow_mask.filter(ImageFilter.GaussianBlur(radius=s(26)))
    shadow_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 255))
    shadow_layer.putalpha(shadow_blur)
    canvas.alpha_composite(shadow_layer)

    # 2. Squircle base tile with obsidian slate vertical gradient
    tile_poly = squircle_polygon(s(512), s(512), s(412))
    tile_mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(tile_mask).polygon(tile_poly, fill=255)
    grad_bg = vertical_gradient(SIZE, (37, 40, 52), (23, 25, 34), (14, 16, 22))
    tile_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    tile_layer.paste(grad_bg, (0, 0), tile_mask)
    canvas.alpha_composite(tile_layer)

    # 3. Subtle radial crimson/emerald glow inside tile
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    gdraw = ImageDraw.Draw(glow)
    gdraw.ellipse([s(210), s(210), s(814), s(814)], fill=(240, 69, 75, 42))
    gdraw.ellipse([s(290), s(310), s(650), s(720)], fill=(34, 176, 125, 22))
    glow = glow.filter(ImageFilter.GaussianBlur(radius=s(95)))
    glow_clipped = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    glow_clipped.paste(glow, (0, 0), tile_mask)
    canvas.alpha_composite(glow_clipped)

    # 4. Inner glass highlight rim
    rim_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    rdraw = ImageDraw.Draw(rim_layer)
    rim_poly = squircle_polygon(s(512), s(512), s(410))
    draw_stroke_along_closed_path(rdraw, rim_poly, s(2.5), (255, 255, 255, 28))
    rim_clipped = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    rim_clipped.paste(rim_layer, (0, 0), tile_mask)
    canvas.alpha_composite(rim_clipped)

    # 5. Eye interior (deep dark aperture)
    eye_pts = eye_polygon()
    eye_mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(eye_mask).polygon(eye_pts, fill=255)

    eye_inner = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    edraw = ImageDraw.Draw(eye_inner)
    edraw.polygon(eye_pts, fill=(10, 12, 18, 255))

    # Iris circle + inner ring (leaves clean breathing room inside eyelids)
    cx, cy, r_iris = s(512), s(512), s(142)
    edraw.ellipse([cx - r_iris, cy - r_iris, cx + r_iris, cy + r_iris], fill=(24, 27, 38, 255), outline=(112, 120, 142, 255), width=int(s(7)))
    r_inner = s(127)
    edraw.ellipse([cx - r_inner, cy - r_inner, cx + r_inner, cy + r_inner], outline=(255, 255, 255, 18), width=int(s(2)))

    # 6. Candlesticks inside iris (Bear green, Mid red, Bull rising red)
    # Left green candle
    edraw.rounded_rectangle([s(437), s(472), s(447), s(584)], radius=s(5), fill=(34, 176, 125, 255))
    draw_vertical_gradient_rounded_rect(eye_inner, (s(425), s(498), s(459), s(560)), s(7), (53, 204, 148), (26, 155, 108))

    # Middle red candle
    edraw.rounded_rectangle([s(507), s(446), s(517), s(550)], radius=s(5), fill=(240, 69, 75, 255))
    draw_vertical_gradient_rounded_rect(eye_inner, (s(495), s(472), s(529), s(524)), s(7), (255, 107, 112), (230, 57, 64))

    # Right tall bull red candle
    edraw.rounded_rectangle([s(577), s(406), s(587), s(526)], radius=s(5), fill=(255, 107, 112, 255))
    draw_vertical_gradient_rounded_rect(eye_inner, (s(565), s(430), s(599), s(500)), s(7), (255, 118, 122), (225, 48, 56))

    # Specular eye glint
    edraw.ellipse([s(410), s(410), s(434), s(434)], fill=(255, 255, 255, 185))

    # Clip interior to eye shape
    eye_clipped = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    eye_clipped.paste(eye_inner, (0, 0), eye_mask)
    canvas.alpha_composite(eye_clipped)

    # 7. Metallic silver eye contour frame with subtle top-to-bottom sheen
    frame_mask = Image.new("L", (SIZE, SIZE), 0)
    fdraw = ImageDraw.Draw(frame_mask)
    draw_stroke_along_closed_path(fdraw, eye_pts, s(22), 255)
    frame_grad = vertical_gradient(SIZE, (248, 249, 253), (224, 228, 238), (166, 174, 191))
    frame_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    frame_layer.paste(frame_grad, (0, 0), frame_mask)
    canvas.alpha_composite(frame_layer)

    return canvas.resize((1024, 1024), Image.Resampling.LANCZOS)


def build_ico(master: Image.Image, out_ico: Path):
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master.save(out_ico, format="ICO", sizes=ico_sizes)


def build_icns(master: Image.Image, out_icns: Path):
    sizes = [
        ("icon_16x16.png", 16),
        ("icon_16x16@2x.png", 32),
        ("icon_32x32.png", 32),
        ("icon_32x32@2x.png", 64),
        ("icon_128x128.png", 128),
        ("icon_128x128@2x.png", 256),
        ("icon_256x256.png", 256),
        ("icon_256x256@2x.png", 512),
        ("icon_512x512.png", 512),
        ("icon_512x512@2x.png", 1024),
    ]
    with tempfile.TemporaryDirectory() as tmp:
        iconset_dir = Path(tmp) / "PanEye.iconset"
        iconset_dir.mkdir(parents=True, exist_ok=True)
        for filename, px in sizes:
            resized = master.resize((px, px), Image.Resampling.LANCZOS)
            resized.save(iconset_dir / filename, format="PNG")

        subprocess.run(
            ["iconutil", "-c", "icns", str(iconset_dir), "-o", str(out_icns)],
            check=True,
        )


def main():
    ICON_DIR.mkdir(parents=True, exist_ok=True)
    master = render_master_icon()
    master.save(OUT_PNG, format="PNG")
    master.resize((32, 32), Image.Resampling.LANCZOS).save(OUT_WINDOWS_TRAY)
    build_ico(master, OUT_ICO)
    if shutil.which("iconutil") is not None:
        build_icns(master, OUT_ICNS)
        print(f"Generated {OUT_PNG}, {OUT_ICO}, and {OUT_ICNS}")
    else:
        print(f"Generated {OUT_PNG} and {OUT_ICO} (skipped .icns: macOS iconutil not found)")


if __name__ == "__main__":
    main()
