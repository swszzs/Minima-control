"""Generate the Minima app icon (assets/minima.ico) with pure Python stdlib.

Geometry mirrors ui/src/components/Logo.tsx and src/main.rs::icon_sample (64-unit grid):
soft rounded-square dark glass plate (indigo gradient, violet halo, thin violet->magenta rim)
holding the rounded gradient "M" monogram and a mint dot.
"""
import math
import os
import struct
import zlib

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "minima.ico")

# Plate: rounded square x 3.5..60.5, rx 19
PLATE_HW = 28.5
PLATE_R = 19.0
PLATE_STOPS = [
    (0.0, (33, 29, 85)),
    (0.5, (19, 16, 56)),
    (1.0, (11, 9, 34)),
]
# Soft violet halo behind the monogram
HALO_R = 23.0
HALO_STOPS = [(0.0, 0.42), (0.6, 0.12), (1.0, 0.0)]
HALO_RGB = (124, 107, 255)
# Thin rim light (stroke centred 0.8 inside the plate edge)
RIM_HALF = 0.65
RIM_A = 0.8
RIM_STOPS = [
    (0.0, (154, 140, 255)),
    (0.55, (183, 125, 255)),
    (1.0, (255, 106, 217)),
]
# Rounded "M" monogram stroke (glyph space, 64-grid)
M_POINTS = [(15.4, 44.6), (15.4, 17.6), (32.0, 34.6), (48.6, 17.6), (48.6, 44.6)]
M_STROKE_HALF = 4.2
M_GRAD_STOPS = [
    (0.0, (139, 123, 255)),
    (0.55, (184, 120, 255)),
    (1.0, (255, 95, 210)),
]
M_GRAD_X1, M_GRAD_Y1, M_GRAD_X2, M_GRAD_Y2 = 15.4, 16.0, 48.6, 44.0
# Mint dot below the M
DOT_C = (32.0, 51.6)
DOT_R = 3.0
DOT_RGB = (94, 234, 212)
# Glyph placement inside the plate
G_SCALE = 0.8
G_OFF = (32.0 - 32.0 * G_SCALE, 30.5 - 32.0 * G_SCALE)


def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))


def lerp(a, b, t):
    return a + (b - a) * t


def piecewise(stops, t):
    if t <= stops[0][0]:
        return stops[0][1]
    for i in range(len(stops) - 1):
        a0, v0 = stops[i]
        a1, v1 = stops[i + 1]
        if t <= a1:
            return lerp(v0, v1, (t - a0) / (a1 - a0))
    return stops[-1][1]


def color_stops(stops, t):
    t = clamp(t)
    for i in range(len(stops) - 1):
        t0, c0 = stops[i]
        t1, c1 = stops[i + 1]
        if t <= t1:
            k = (t - t0) / (t1 - t0)
            return tuple(lerp(c0[j], c1[j], k) for j in range(3))
    return stops[-1][1]


def sd_round_rect(x, y, cx, cy, hw, hh, r):
    dx = abs(x - cx) - hw + r
    dy = abs(y - cy) - hh + r
    return math.hypot(max(dx, 0.0), max(dy, 0.0)) + min(max(dx, dy), 0.0) - r


def dist_segment(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    l2 = vx * vx + vy * vy
    if l2 <= 1e-9:
        return math.hypot(px - ax, py - ay)
    t = clamp((wx * vx + wy * vy) / l2)
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))


def m_dist(gx, gy):
    return min(
        dist_segment(gx, gy, M_POINTS[i][0], M_POINTS[i][1], M_POINTS[i + 1][0], M_POINTS[i + 1][1])
        for i in range(len(M_POINTS) - 1)
    )


def glyph_pixel(gx, gy):
    """Return (r, g, b) of the bare monogram at glyph-space point (64-grid), or None."""
    if m_dist(gx, gy) <= M_STROKE_HALF:
        vx, vy = M_GRAD_X2 - M_GRAD_X1, M_GRAD_Y2 - M_GRAD_Y1
        t = ((gx - M_GRAD_X1) * vx + (gy - M_GRAD_Y1) * vy) / (vx * vx + vy * vy)
        return color_stops(M_GRAD_STOPS, t)
    if math.hypot(gx - DOT_C[0], gy - DOT_C[1]) <= DOT_R:
        return DOT_RGB
    return None


def sample(x, y):
    """Return RGBA for normalized point (x, y) in [0, 1]."""
    px, py = x * 64.0, y * 64.0
    sd = sd_round_rect(x, y, 0.5, 0.5, PLATE_HW / 64.0, PLATE_HW / 64.0, PLATE_R / 64.0)
    if sd > 0:
        return (0, 0, 0, 0)
    # plate gradient (linear 0,0 -> .4,1 over the plate bbox)
    u = (px - 3.5) / 57.0
    v = (py - 3.5) / 57.0
    r, g, b = color_stops(PLATE_STOPS, (u * 0.4 + v) / 1.16)
    # soft halo behind the monogram
    hd = math.hypot(px - 32.0, py - 31.0) / HALO_R
    if hd < 1.0:
        ha = piecewise(HALO_STOPS, hd)
        r, g, b = r + (HALO_RGB[0] - r) * ha, g + (HALO_RGB[1] - g) * ha, b + (HALO_RGB[2] - b) * ha
    # rim light
    if abs(sd * 64.0 + 0.8) <= RIM_HALF:
        t2 = (px + py - 8.6) / 110.8
        rr, rg, rb = color_stops(RIM_STOPS, t2)
        r, g, b = r + (rr - r) * RIM_A, g + (rg - g) * RIM_A, b + (rb - b) * RIM_A
    # monogram (scaled into the plate)
    gx = (px - G_OFF[0]) / G_SCALE
    gy = (py - G_OFF[1]) / G_SCALE
    c = glyph_pixel(gx, gy)
    if c is not None:
        r, g, b = c
    return (int(round(r)), int(round(g)), int(round(b)), 255)


def render(size, ss):
    big = size * ss
    rows = []
    for py in range(size):
        row = bytearray()
        for px in range(size):
            acc = [0, 0, 0, 0]
            for sy in range(ss):
                for sx in range(ss):
                    x = (px * ss + sx + 0.5) / big
                    y = (py * ss + sy + 0.5) / big
                    r, g, b, a = sample(x, y)
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
            n = ss * ss
            a = acc[3] / n
            if a <= 0:
                row.extend((0, 0, 0, 0))
            else:
                row.extend(
                    (
                        int(round(acc[0] / acc[3] * 1.0)),
                        int(round(acc[1] / acc[3] * 1.0)),
                        int(round(acc[2] / acc[3] * 1.0)),
                        int(round(a)),
                    )
                )
        rows.append(bytes(row))
    return rows


def _paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def _filter_row(row, prev, bpp, ftype):
    """Apply one PNG scanline filter (0 None / 1 Sub / 2 Up / 3 Average / 4 Paeth)."""
    if ftype == 0:
        return row
    n = len(row)
    out = bytearray(n)
    if ftype == 1:
        for i in range(n):
            out[i] = (row[i] - (row[i - bpp] if i >= bpp else 0)) & 0xFF
    elif ftype == 2:
        for i in range(n):
            out[i] = (row[i] - (prev[i] if prev else 0)) & 0xFF
    elif ftype == 3:
        for i in range(n):
            a = row[i - bpp] if i >= bpp else 0
            b = prev[i] if prev else 0
            out[i] = (row[i] - ((a + b) >> 1)) & 0xFF
    else:
        for i in range(n):
            a = row[i - bpp] if i >= bpp else 0
            b = prev[i] if prev else 0
            c = prev[i - bpp] if (prev and i >= bpp) else 0
            out[i] = (row[i] - _paeth(a, b, c)) & 0xFF
    return bytes(out)


def png_bytes(size, rows):
    # 逐行挑选最优 PNG 滤波器后压缩，体积比固定 None 滤波小约 25%~35%
    bpp = 4
    raw = bytearray()
    prev = None
    for row in rows:
        best = None
        for ftype in (0, 1, 2, 3, 4):
            fr = _filter_row(row, prev, bpp, ftype)
            score = sum(min(v, 256 - v) for v in fr)
            if best is None or score < best[0]:
                best = (score, ftype, fr)
        raw.append(best[1])
        raw.extend(best[2])
        prev = row
    raw = bytes(raw)

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main():
    sizes = [256, 128, 64, 48, 32, 16]
    images = []
    for s in sizes:
        ss = 2 if s >= 128 else 4
        images.append((s, png_bytes(s, render(s, ss))))
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = b""
    data = b""
    for s, png in images:
        w = 0 if s >= 256 else s
        entries += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(png), offset)
        data += png
        offset += len(png)
    out = os.path.abspath(OUT)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "wb") as f:
        f.write(header + entries + data)
    print("wrote", out, len(header + entries + data), "bytes")


if __name__ == "__main__":
    main()
