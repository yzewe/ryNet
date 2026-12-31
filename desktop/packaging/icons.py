#!/usr/bin/env python3
import sys
from pathlib import Path

from PIL import Image, ImageDraw

LOGO = [
    310.3, 540.6,
    321.7, 539.8, 333.2, 539, 344.7, 538.2,
    391, 535, 433, 565.1, 444.9, 610,
    456.8, 654.8, 435.1, 701.8, 393.3, 721.8,
    384.3, 726.1, 375.4, 730.4, 366.5, 734.7,
    337.4, 748.6, 321.8, 780.8, 329, 812.3,
    336.1, 843.7, 364.1, 866, 396.3, 866,
    467.7, 866, 539, 866, 610.4, 866,
    657.2, 866, 699.5, 838.2, 718.1, 795.3,
    736.7, 752.3, 728, 702.4, 696, 668.3,
    691.4, 663.4, 686.8, 658.5, 682.2, 653.5,
    657.2, 626.9, 653.6, 586.6, 673.5, 555.9,
    678, 549.1, 682.4, 542.2, 686.9, 535.4,
    736.3, 459.2, 731.4, 360, 674.7, 289.1,
    618, 218.2, 522.2, 191.6, 437.1, 223.1,
    352, 254.7, 296.6, 337.2, 299.8, 428,
]
BG = (246, 216, 205)
ORANGE = (244, 142, 88)
PINK = (232, 92, 128)
OFF_BG = (222, 222, 226)
OFF_LINE = (104, 104, 112)

def points():
    pts = [(LOGO[0], LOGO[1])]
    for o in range(2, len(LOGO), 6):
        p0 = pts[-1]
        p1, p2, p3 = (LOGO[o], LOGO[o + 1]), (LOGO[o + 2], LOGO[o + 3]), (LOGO[o + 4], LOGO[o + 5])
        for j in range(1, 49):
            t = j / 48
            u = 1 - t
            pts.append(tuple(u ** 3 * p0[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k] + t ** 3 * p3[k] for k in range(2)))
    return pts

def stroke(draw, line, width):
    r = width / 2
    step = max(1.0, r / 4)
    prev = None
    for x, y in line:
        if prev is not None:
            dx, dy = x - prev[0], y - prev[1]
            dist = (dx * dx + dy * dy) ** 0.5
            n = int(dist / step)
            for i in range(1, n + 1):
                px, py = prev[0] + dx * i / (n + 1), prev[1] + dy * i / (n + 1)
                draw.ellipse((px - r, py - r, px + r, py + r), fill=255)
        draw.ellipse((x - r, y - r, x + r, y + r), fill=255)
        prev = (x, y)

def render(size, off=False, pad=None, radius=None):
    ss = 8 if size <= 256 else 4
    n = size * ss
    small = size <= 40
    pad = pad * ss if pad is not None else 0 if small else round(n * 0.04)
    radius = radius * ss if radius is not None else round((n - 2 * pad) * (0.3 if small else 0.26))
    bg = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    ImageDraw.Draw(bg).rounded_rectangle((pad, pad, n - pad - 1, n - pad - 1), radius, fill=(*(OFF_BG if off else BG), 255))
    pts = points()
    ys = [p[1] for p in pts]
    xs = [p[0] for p in pts]
    h = max(ys) - min(ys)
    frac = 0.62 if small else 0.56
    k = (n - 2 * pad) * frac / h
    cx, cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
    boost = {16: 2.1, 20: 1.9, 24: 1.75, 32: 1.5, 40: 1.35}.get(size, 1.0)
    width = max(1, round(68 * k * boost))
    line = [(n / 2 + (x - cx) * k, n / 2 + (y - cy) * k) for x, y in pts]
    mask = Image.new("L", (n, n), 0)
    stroke(ImageDraw.Draw(mask), line, width)
    if off:
        grad = Image.new("RGBA", (n, n), (*OFF_LINE, 255))
    else:
        grad = Image.new("RGBA", (n, n))
        gd = ImageDraw.Draw(grad)
        for yy in range(n):
            t = yy / (n - 1)
            gd.line([(0, yy), (n, yy)], fill=tuple(round(ORANGE[i] + (PINK[i] - ORANGE[i]) * t) for i in range(3)) + (255,))
    bg.paste(grad, (0, 0), mask)
    return bg.resize((size, size), Image.LANCZOS)

def main():
    res = Path(sys.argv[1])
    ico = Path(sys.argv[2])
    (res / "icons").mkdir(parents=True, exist_ok=True)
    for s in (16, 20, 24, 32, 40, 48, 64, 128, 256):
        render(s).save(res / "icons" / f"app-{s}.png")
    for s in (16, 20, 24, 32, 40, 48, 64):
        render(s, off=True).save(res / "icons" / f"tray-off-{s}.png")
    big = render(256)
    big.save(ico, sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)],
             append_images=[render(s) for s in (16, 20, 24, 32, 40, 48, 64, 128)])
    if len(sys.argv) > 3:
        mac().save(sys.argv[3])

def mac():
    canvas = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    canvas.paste(render(824, pad=0, radius=185), (100, 100))
    return canvas

if __name__ == "__main__":
    main()
