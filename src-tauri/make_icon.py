import math, struct, zlib

N = 1024
CX = CY = 512.0
HALF = 412.0
RAD = 190.0
W = 54.0

def sd_rrect(px, py):
    qx = abs(px - CX) - HALF + RAD
    qy = abs(py - CY) - HALF + RAD
    return min(max(qx, qy), 0.0) + math.hypot(max(qx, 0.0), max(qy, 0.0)) - RAD

def sd_seg(px, py, ax, ay, bx, by):
    pax, pay = px - ax, py - ay
    bax, bay = bx - ax, by - ay
    h = max(0.0, min(1.0, (pax * bax + pay * bay) / (bax * bax + bay * bay)))
    return math.hypot(pax - bax * h, pay - bay * h)

top = [(300, 400, 724, 400), (724, 400, 636, 312), (724, 400, 636, 488)]
bot = [(724, 624, 300, 624), (300, 624, 388, 536), (300, 624, 388, 712)]

def cov(d):
    return max(0.0, min(1.0, 0.5 - d))

def lerp(a, b, t):
    return a + (b - a) * t

BG_TOP = (52, 61, 79)
BG_BOT = (20, 24, 33)
WHITE = (255, 255, 255)
ACCENT = (110, 168, 254)

rows = []
for y in range(N):
    py = y + 0.5
    row = bytearray([0])
    t = (py - (CY - HALF)) / (2 * HALF)
    t = max(0.0, min(1.0, t))
    base = tuple(lerp(BG_TOP[i], BG_BOT[i], t) for i in range(3))
    for x in range(N):
        px = x + 0.5
        a = cov(sd_rrect(px, py))
        if a <= 0.0:
            row += b"\x00\x00\x00\x00"
            continue
        r, g, b = base
        if 250 < px < 780 and 260 < py < 760:
            dt = min(sd_seg(px, py, *s) for s in top) - W / 2
            db = min(sd_seg(px, py, *s) for s in bot) - W / 2
            ct, cb = cov(dt), cov(db)
            if ct > 0:
                r, g, b = (lerp(r, WHITE[0], ct), lerp(g, WHITE[1], ct), lerp(b, WHITE[2], ct))
            if cb > 0:
                r, g, b = (lerp(r, ACCENT[0], cb), lerp(g, ACCENT[1], cb), lerp(b, ACCENT[2], cb))
        row += bytes((int(r), int(g), int(b), int(a * 255)))
    rows.append(bytes(row))

raw = b"".join(rows)
def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)

png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)) \
      + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")
open("icon.png", "wb").write(png)
print("done")
