"""Builds src/desk/jarvis-pixel.ttf: 5x7 bitmap letters as squares.

Base glyphs: the classic 5x7 "glcdfont" from Adafruit GFX (BSD licence, see
THIRD_PARTY_NOTICES.md); the Portuguese accents are drawn here. One pixel is 1/8 em, so sizes that
are multiples of 8 px come out crisp. No dependency: python scripts/pixel-font.py
"""
import struct, os, time
HEX = """0000000000 00005F0000 0007000700 147F147F14 242A7F2A12 2313086462 3649562050 0008070300 001C224100 0041221C00
2A1C7F1C2A 08083E0808 0080703000 0808080808 0000606000 2010080402 3E5149453E 00427F4000 7249494946 2141494D33
1814127F10 2745454539 3C4A494931 4121110907 3649494936 464949291E 0000140000 0040340000 0008142241 1414141414
0041221408 0201590906 3E415D594E 7C1211127C 7F49494936 3E41414122 7F4141413E 7F49494941 7F09090901 3E41415173
7F0808087F 00417F4100 2040413F01 7F08142241 7F40404040 7F021C027F 7F0408107F 3E4141413E 7F09090906 3E4151215E
7F09192946 2649494932 03017F0103 3F4040403F 1F2040201F 3F4038403F 6314081463 0304780403 6159494D43 007F414141
0204081020 004141417F 0402010204 4040404040 0003070800 2054547840 7F28444438 3844444428 384444287F 3854545418
00087E0902 18A4A49C78 7F08040478 00447D4000 2040403D00 7F10284400 00417F4000 7C04780478 7C08040478 3844444438
FC18242418 18242418FC 7C08040408 4854545424 04043F4424 3C4040207C 1C2040201C 3C4030403C 4428102844 4C9090907C
4464544C44 0008364100 0000770000 0041360800 0201020402""".split()
g = {}
for i, h in enumerate(HEX):
    cols = bytes.fromhex(h)
    g[32 + i] = {(x, y) for x in range(5) for y in range(8) if cols[x] >> y & 1}
ACC = {  # two rows, bottom one first above the letter
    "acute": ["...#.", "..#.."], "grave": [".#...", "..#.."], "circ": ["..#..", ".#.#."],
    "tilde": [".#..#", "#.##."], "uml": [".....", ".#.#."],
}
def acc(base, kind):
    b = set(g[ord(base)]); top = -3 if base.isupper() else -1
    if base == "i": b = {p for p in b if p[1] > 1}
    if not base.isupper(): top = -1 if kind != "uml" else 0
    if not base.isupper(): top = 0
    return b | {(x, top + r) for r, row in enumerate(ACC[kind]) for x, c in enumerate(row) if c == "#"}
for chars, kind in (("áéíóúÁÉÍÓÚ", "acute"), ("àÀ", "grave"), ("âêôÂÊÔ", "circ"), ("ãõñÃÕÑ", "tilde"), ("üÜ", "uml")):
    import unicodedata
    for ch in chars: g[ord(ch)] = acc(unicodedata.normalize("NFD", ch)[0], kind)
for ch, b in (("ç", "c"), ("Ç", "C")): g[ord(ch)] = g[ord(b)] | {(2, 7), (1, 8), (2, 8)}
pat = lambda rows, y0=0: {(x, y0 + y) for y, r in enumerate(rows) for x, c in enumerate(r) if c == "#"}
g[ord("°")] = pat([".##..", "#..#.", ".##.."]); g[ord("º")] = g[ord("°")]
g[ord("·")] = {(2, 3)}; g[ord("•")] = pat(["###", "###", "###"], 2); g[ord("…")] = {(0, 6), (2, 6), (4, 6)}
g[ord("–")] = {(x, 3) for x in range(1, 5)}; g[ord("—")] = {(x, 3) for x in range(5)}
g[ord("“")] = g[ord("”")] = g[34]; g[ord("‘")] = g[ord("’")] = g[39]; g[0xA0] = set()
g[ord("→")] = pat(["..#..", "...#.", "#####", "...#.", "..#.."], 1)
g[ord("✓")] = pat(["....#", "...##", "#.##.", "###..", ".#..."], 1)
U = 128; EM = 1024; ASC, DESC = 10 * U, 2 * U
order = [None] + sorted(g)
def outline(px):
    cs = []
    for y in sorted({p[1] for p in px}):
        xs = sorted(x for x, yy in px if yy == y); i = 0
        while i < len(xs):
            j = i
            while j + 1 < len(xs) and xs[j + 1] == xs[j] + 1: j += 1
            x0, x1, y1, y0 = xs[i] * U, (xs[j] + 1) * U, (7 - y) * U, (6 - y) * U
            cs.append([(x0, y0), (x0, y1), (x1, y1), (x1, y0)]); i = j + 1
    return cs
def glyph(cs):
    if not cs: return b"", (0, 0, 0, 0)
    pts = [p for c in cs for p in c]; xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    box = (min(xs), min(ys), max(xs), max(ys)); out = struct.pack(">h4h", len(cs), *box)
    out += b"".join(struct.pack(">H", 4 * i + 3) for i in range(len(cs))) + struct.pack(">H", 0) + b"\x01" * len(pts)
    for k in (0, 1):
        last = 0
        for p in pts: out += struct.pack(">h", p[k] - last); last = p[k]
    return out + b"\0" * (-len(out) % 4), box
box_notdef = {(x, y) for x in range(5) for y in range(7) if x in (0, 4) or y in (0, 6)}
glyf, loca, hmtx, boxes, maxc = b"", [0], b"", [], 0
for c in order:
    cs = outline(box_notdef if c is None else g[c]); maxc = max(maxc, len(cs)); d, b = glyph(cs)
    glyf += d; loca.append(len(glyf)); boxes.append(b); hmtx += struct.pack(">Hh", 6 * U, b[0])
n = len(order); codes = order[1:]
segs = []
for i, c in enumerate(codes):
    if segs and codes[i - 1] == c - 1: segs[-1][1] = c
    else: segs.append([c, c, i + 1])
segs.append([0xFFFF, 0xFFFF, 0]); k = len(segs); e = k.bit_length() - 1
sub = struct.pack(">HHHHHHH", 4, 16 + 8 * k, 0, 2 * k, 2 * 2 ** e, e, 2 * k - 2 * 2 ** e)
sub += b"".join(struct.pack(">H", s[1]) for s in segs) + b"\0\0" + b"".join(struct.pack(">H", s[0]) for s in segs)
sub += b"".join(struct.pack(">H", (s[2] - s[0]) % 65536 if s[2] else 1) for s in segs) + b"\0\0" * k
cmap = struct.pack(">HHHHI", 0, 1, 3, 1, 12) + sub
xm = [min(b[i] for b in boxes) for i in (0, 1)] + [max(b[i] for b in boxes) for i in (2, 3)]
now = 3_900_000_000
T = {
 b"head": struct.pack(">IIIIHHQQ4hHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, EM, now, now, *xm, 0, 8, 2, 1, 0),
 b"hhea": struct.pack(">IhhhHhhhhhhhhhhhH", 0x10000, ASC, -DESC, 0, 6 * U, 0, 0, 5 * U, 1, 0, 0, 0, 0, 0, 0, 0, n),
 b"maxp": struct.pack(">IHHHHHHHHHHHHHH", 0x10000, n, maxc * 4, maxc, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
 b"OS/2": struct.pack(">HhHHH10hh10sIIII4sHHHhhhHHIIhhHHH", 4, 6 * U, 400, 5, 0, *[0] * 10, 0, b"\0" * 10, 1, 0, 0, 0, b"JRVS", 64, 32, 0xFFFF, ASC, -DESC, 0, ASC, DESC, 1, 0, 5 * U, 7 * U, 0, 32, 1),
 b"hmtx": hmtx, b"cmap": cmap, b"loca": b"".join(struct.pack(">I", x) for x in loca), b"glyf": glyf,
 b"post": struct.pack(">IIhhIIIII", 0x30000, 0, -U, U // 2, 1, 0, 0, 0, 0),
}
names = [(1, "Jarvis Pixel"), (2, "Regular"), (3, "Jarvis Pixel 1"), (4, "Jarvis Pixel"), (5, "Version 1.0"), (6, "JarvisPixel")]
st = b""; rec = b""
for i, s in names: s = s.encode("utf-16-be"); rec += struct.pack(">6H", 3, 1, 0x409, i, len(s), len(st)); st += s
T[b"name"] = struct.pack(">HHH", 0, len(names), 6 + 12 * len(names)) + rec + st
def csum(d): d += b"\0" * (-len(d) % 4); return sum(struct.unpack(f">{len(d)//4}I", d)) & 0xFFFFFFFF
tags = sorted(T); m = len(tags); e = m.bit_length() - 1
hd = struct.pack(">IHHHH", 0x10000, m, 16 * 2 ** e, e, 16 * m - 16 * 2 ** e); off = 12 + 16 * m; body = b""; at = {}
for t in tags: at[t] = off + len(body); hd += struct.pack(">4sIII", t, csum(T[t]), at[t], len(T[t])); body += T[t] + b"\0" * (-len(T[t]) % 4)
f = bytearray(hd + body); struct.pack_into(">I", f, at[b"head"] + 8, (0xB1B0AFBA - csum(bytes(f))) & 0xFFFFFFFF)
p = os.path.join(os.path.dirname(__file__), "..", "src", "desk", "jarvis-pixel.ttf"); open(p, "wb").write(f); print(n, "glyphs", len(f), "bytes")
