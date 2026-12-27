"""Generate the Minima app icon (assets/minima.ico) with pure Python stdlib."""
import math
import os
import struct
import zlib

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "minima.ico")

PURPLE = (124, 58, 237)
LILAC = (192, 132, 252)
PINK = (255, 95, 200)


def lerp(a, b, t):
    return a + (b - a) * t


def gradient(t):
    t = max(0.0, min(1.0, t))
    if t < 0.55:
        k = t / 0.55
        return tuple(lerp(PURPLE[i], LILAC[i], k) for i in range(3))
    k = (t - 0.55) / 0.45
    return tuple(lerp(LILAC[i], PINK[i], k) for i in range(3))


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
    t = max(0.0, min(1.0, (wx * vx + wy * vy) / l2))
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))


M_POINTS = [(0.27, 0.71), (0.27, 0.31), (0.50, 0.57), (0.73, 0.31), (0.73, 0.71)]


def sample(x, y):
    """Return RGBA for normalized point (x, y) in [0, 1]."""
    d = sd_round_rect(x, y, 0.5, 0.5, 0.46, 0.46, 0.22)
    if d > 0:
        return (0, 0, 0, 0)
    t = (x + y) * 0.5
    r, g, b = gradient(t)
    # subtle diagonal highlight
    hi = max(0.0, 1.0 - abs((x - y) - (-0.18)) * 3.2) * 0.10
    r, g, b = r + (255 - r) * hi, g + (255 - g) * hi, b + (255 - b) * hi
    stroke = 0.047
    md = min(
        dist_segment(x, y, *M_POINTS[i], *M_POINTS[i + 1]) for i in range(len(M_POINTS) - 1)
    )
    # small accent dot under the M
    dot = math.hypot(x - 0.5, y - 0.805) - 0.042
    if md <= stroke or dot <= 0.0:
        r, g, b = 255, 255, 255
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


def png_bytes(size, rows):
    raw = b"".join(b"\x00" + r for r in rows)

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
