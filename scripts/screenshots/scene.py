#!/usr/bin/env python3
"""Draw a made-up 1920x1080 desktop for the store screenshots."""

import math
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1920, 1080
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"


def font(size, bold=False):
    return ImageFont.truetype(BOLD if bold else FONT, size)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def wallpaper():
    image = Image.new("RGB", (W, H))
    top, bottom = (24, 74, 104), (52, 36, 98)
    px = image.load()
    for y in range(H):
        for x in range(0, W):
            t = min(1.0, max(0.0, (y / H) * 0.7 + (x / W) * 0.3))
            px[x, y] = lerp(top, bottom, t)
    glow = Image.new("RGB", (W, H), (0, 0, 0))
    d = ImageDraw.Draw(glow)
    d.ellipse((1250, -250, 2150, 650), fill=(70, 120, 150))
    d.ellipse((-300, 600, 700, 1500), fill=(110, 60, 130))
    glow = glow.filter(ImageFilter.GaussianBlur(160))
    return Image.blend(image, Image.eval(glow, lambda v: v), 0.35)


def shadow(base, box, radius=14):
    layer = Image.new("RGBA", base.size, (0, 0, 0, 0))
    ImageDraw.Draw(layer).rounded_rectangle(
        (box[0] + 6, box[1] + 14, box[2] + 6, box[3] + 18), 12, fill=(0, 0, 0, 120)
    )
    layer = layer.filter(ImageFilter.GaussianBlur(radius))
    base.alpha_composite(layer)


def window(base, box, title, body=(250, 250, 252)):
    shadow(base, box)
    d = ImageDraw.Draw(base)
    d.rounded_rectangle(box, 10, fill=body, outline=(40, 40, 52), width=1)
    d.rounded_rectangle((box[0], box[1], box[2], box[1] + 40), 10, fill=(236, 237, 242))
    d.rectangle((box[0] + 1, box[1] + 30, box[2] - 1, box[1] + 40), fill=(236, 237, 242))
    d.line((box[0], box[1] + 40, box[2], box[1] + 40), fill=(214, 216, 224))
    for i, color in enumerate([(236, 95, 90), (240, 190, 70), (98, 196, 98)]):
        cx = box[2] - 26 - i * 24
        d.ellipse((cx - 7, box[1] + 13, cx + 7, box[1] + 27), fill=color)
    d.text((box[0] + 18, box[1] + 11), title, font=font(17, True), fill=(50, 52, 64))
    return d


def landscape(base, box):
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    scene = Image.new("RGB", (w, h))
    px = scene.load()
    for y in range(h):
        c = lerp((255, 196, 140), (120, 170, 230), 1 - y / (h * 0.62)) if y < h * 0.62 else (0, 0, 0)
        for x in range(w):
            px[x, y] = c
    d = ImageDraw.Draw(scene)
    d.ellipse((w * 0.68, h * 0.18, w * 0.68 + 90, h * 0.18 + 90), fill=(255, 236, 190))
    d.polygon([(0, h * 0.62), (w * 0.18, h * 0.30), (w * 0.34, h * 0.52), (w * 0.52, h * 0.24),
               (w * 0.74, h * 0.56), (w * 0.88, h * 0.38), (w, h * 0.58), (w, h * 0.62)], fill=(92, 104, 140))
    d.polygon([(w * 0.46, h * 0.31), (w * 0.52, h * 0.24), (w * 0.58, h * 0.32), (w * 0.53, h * 0.30)],
              fill=(240, 244, 250))
    d.polygon([(w * 0.13, h * 0.37), (w * 0.18, h * 0.30), (w * 0.23, h * 0.37)], fill=(240, 244, 250))
    d.polygon([(0, h * 0.66), (w * 0.25, h * 0.50), (w * 0.45, h * 0.64), (w * 0.7, h * 0.48),
               (w, h * 0.63), (w, h * 0.66)], fill=(58, 96, 92))
    for y in range(int(h * 0.62), h):
        t = (y - h * 0.62) / (h * 0.38)
        d.line((0, y, w, y), fill=lerp((70, 120, 160), (30, 60, 90), t))
    d.rectangle((0, int(h * 0.62), w, int(h * 0.66)), fill=(58, 96, 92))
    for i in range(14):
        x = 30 + i * (w - 60) / 13
        hgt = 60 + (i * 37 % 50)
        d.polygon([(x, h * 0.66 - hgt), (x - 18, h * 0.66), (x + 18, h * 0.66)], fill=(34, 70, 60))
    for i in range(9):
        y = h * 0.72 + i * 22
        d.line((w * 0.1 + i * 30, y, w * 0.9 - i * 40, y), fill=(120, 160, 200), width=2)
    base.paste(scene, (x0, y0))


def chart(d, box):
    x0, y0, x1, y1 = box
    d.text((x0, y0), "Visitors per month", font=font(22, True), fill=(40, 42, 54))
    d.text((x0, y0 + 32), "Website and shop, 2026", font=font(15), fill=(110, 112, 128))
    gx0, gy0, gx1, gy1 = x0 + 46, y0 + 80, x1, y1 - 34
    for i in range(5):
        y = gy1 - i * (gy1 - gy0) / 4
        d.line((gx0, y, gx1, y), fill=(226, 228, 236))
        d.text((x0, y - 9), f"{i * 5}k", font=font(14), fill=(130, 132, 146))
    months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug"]
    web = [8, 9.5, 11, 10, 13.5, 15, 17.5, 19]
    shop = [4, 5, 6.5, 6, 7.5, 9, 10, 12.5]
    step = (gx1 - gx0) / len(months)
    for i, m in enumerate(months):
        bx = gx0 + i * step + step * 0.18
        bw = step * 0.3
        for j, (values, color) in enumerate([(web, (72, 118, 230)), (shop, (250, 150, 70))]):
            top = gy1 - values[i] / 20 * (gy1 - gy0)
            d.rounded_rectangle((bx + j * bw, top, bx + (j + 1) * bw - 3, gy1), 4, fill=color)
        d.text((gx0 + i * step + step * 0.28, gy1 + 8), m, font=font(14), fill=(110, 112, 128))
    lx = x1 - 210
    for k, (name, color) in enumerate([("Website", (72, 118, 230)), ("Shop", (250, 150, 70))]):
        d.rounded_rectangle((lx + k * 110, y0 + 8, lx + k * 110 + 14, y0 + 22), 3, fill=color)
        d.text((lx + k * 110 + 22, y0 + 5), name, font=font(15), fill=(70, 72, 86))


def main(out):
    base = wallpaper().convert("RGBA")
    d = ImageDraw.Draw(base)
    d.rectangle((0, 0, W, 34), fill=(18, 20, 28))
    d.text((W / 2 - 36, 8), "Tue 10:24", font=font(16, True), fill=(230, 232, 240))
    for i, label in enumerate(["Files", "Photos", "Mail"]):
        d.text((24 + i * 90, 8), label, font=font(15), fill=(190, 194, 210))
    d.ellipse((W - 40, 10, W - 26, 24), fill=(120, 200, 140))

    window(base, (110, 120, 1010, 760), "Lake trip, day 3.jpg")
    landscape(base, (111, 161, 1009, 759))

    d = window(base, (1060, 230, 1820, 830), "Report – visitors.ods")
    chart(d, (1100, 290, 1780, 650))
    rows = [("Month", "Website", "Shop", "Change"), ("June", "15 020", "9 040", "+11%"),
            ("July", "17 480", "10 110", "+16%"), ("August", "19 060", "12 470", "+9%")]
    for r, row in enumerate(rows):
        y = 670 + r * 36
        if r == 0:
            d.rectangle((1100, y - 6, 1780, y + 26), fill=(240, 242, 248))
        for c, cell in enumerate(row):
            d.text((1112 + c * 170, y), cell, font=font(16, r == 0), fill=(60, 62, 76))

    d = window(base, (180, 800, 640, 1040), "To do", body=(255, 248, 196))
    for i, item in enumerate(["Send the report to Sam", "Book the cabin for May", "Print the lake photos"]):
        y = 862 + i * 52
        d.rounded_rectangle((206, y, 228, y + 22), 5, outline=(150, 130, 60), width=2)
        if i == 0:
            d.line((210, y + 11, 216, y + 18, 225, y + 4), fill=(80, 140, 70), width=3)
        d.text((244, y), item, font=font(19), fill=(70, 60, 30))
    base.convert("RGB").save(out)


if __name__ == "__main__":
    main(sys.argv[1])
