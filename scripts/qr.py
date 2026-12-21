#!/usr/bin/env python3
"""Read the QR codes on a screenshot: what the firmware drew, decoded as a phone would.

    python3 scripts/qr.py SCREENSHOT.png ...

A golden picture only says the screen is as it was; a QR code says what it should be. It reads
back only when the picture is not mirrored, not cropped and not torn, and its text comes from the
firmware. A light code on a dark ground, as a dark theme draws it, reads as "inverted: " and its
text. scripts/regress.py checks a proof's `qr` with it. The code may be turned by
quarter turns (a panel mounted sideways); versions 1 to 10, no error correction: a screenshot has
no noise. The layout and the tables are ISO/IEC 18004's.
"""
import sys

# per error correction level, for versions 1..10: check codewords per block, blocks
ECC = {"L": ([7, 10, 15, 20, 26, 18, 20, 24, 30, 18], [1, 1, 1, 1, 1, 2, 2, 2, 2, 4]),
       "M": ([10, 16, 26, 18, 24, 16, 18, 22, 22, 26], [1, 1, 1, 2, 2, 4, 4, 4, 5, 5]),
       "Q": ([13, 22, 18, 26, 18, 24, 18, 22, 20, 24], [1, 1, 2, 2, 4, 4, 6, 6, 8, 8]),
       "H": ([17, 28, 22, 16, 22, 28, 26, 26, 24, 28], [1, 1, 2, 4, 4, 4, 5, 6, 8, 8])}
MASKS = [lambda x, y: (x + y) % 2, lambda x, y: y % 2, lambda x, y: x % 3, lambda x, y: (x + y) % 3,
         lambda x, y: (x // 3 + y // 2) % 2, lambda x, y: x * y % 2 + x * y % 3,
         lambda x, y: (x * y % 2 + x * y % 3) % 2, lambda x, y: ((x + y) % 2 + x * y % 3) % 2]
ALNUM = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"


def reserved(version):
    """The modules of a symbol that carry no data: finders, timing, alignment, format, version."""
    n = 17 + 4 * version
    r = {(x, y) for y in range(n) for x in range(n)
         if (x < 9 and y < 9) or (x >= n - 8 and y < 9) or (x < 9 and y >= n - 8) or x == 6 or y == 6}
    if version >= 2:
        k = version // 7 + 2
        step = (version * 4 + k * 2 + 1) // (k * 2 - 2) * 2
        at = [6] + [n - 7 - i * step for i in range(k - 1)]
        for cy in at:
            for cx in at:
                if (cx, cy) not in ((6, 6), (6, max(at)), (max(at), 6)):
                    r |= {(cx + dx, cy + dy) for dy in range(-2, 3) for dx in range(-2, 3)}
    if version >= 7:
        r |= {(x, y) for x in range(6) for y in range(n - 11, n - 8)} | {(x, y) for y in range(6) for x in range(n - 11, n - 8)}
    return r


def decode(m):
    """The text of a symbol given as rows of booleans (True is dark), or None when it is none."""
    n, version = len(m), (len(m) - 17) // 4
    bits = [m[i][8] for i in range(6)] + [m[7][8], m[8][8], m[8][7]] + [m[8][14 - i] for i in range(9, 15)]
    fmt = sum(b << i for i, b in enumerate(bits)) ^ 0x5412
    rem = fmt >> 10
    for _ in range(10):
        rem = (rem << 1) ^ ((rem >> 9) * 0x537)
    if fmt & 0x3ff != rem:
        return None
    level, mask = "MLHQ"[fmt >> 13], MASKS[fmt >> 10 & 7]
    skip, stream, up = reserved(version), [], True
    for right in [c for c in range(n - 1, 0, -2) if c > 6] + [5, 3, 1]:
        for y in (range(n - 1, -1, -1) if up else range(n)):
            for x in (right, right - 1):
                if (x, y) not in skip:
                    stream.append(m[y][x] ^ (mask(x, y) == 0))
        up = not up
    words = [sum(b << 7 - i for i, b in enumerate(stream[k:k + 8])) for k in range(0, len(stream) // 8 * 8, 8)]
    # the blocks are interleaved, the short ones first
    check, blocks = ECC[level][0][version - 1], ECC[level][1][version - 1]
    short, longer = len(words) // blocks - check, len(words) % blocks
    data = [[] for _ in range(blocks)]
    at = iter(words + [0] * blocks)
    for k in range(short + (longer > 0)):
        for b in range(blocks):
            if k < short or b >= blocks - longer:
                data[b].append(next(at))
    value, left = int.from_bytes(bytes(w for b in data for w in b), "big"), 8 * sum(map(len, data))

    def take(k):
        nonlocal left
        left -= k
        return value >> left & ((1 << k) - 1) if left >= 0 else 0
    text = b""
    while left >= 4 and (mode := take(4)):
        if mode == 4:
            text += bytes(take(8) for _ in range(take(8 if version < 10 else 16)))
        elif mode == 2:                                      # alphanumeric: pairs of 11 bits
            count = take(9 if version < 10 else 11)
            for _ in range(count // 2):
                pair = take(11)
                text += (ALNUM[pair // 45 % 45] + ALNUM[pair % 45]).encode()
            text += ALNUM[take(6) % 45].encode() if count % 2 else b""
        elif mode == 1:
            count = take(10 if version < 10 else 12)
            text += b"".join(b"%0*d" % (k, take({3: 10, 2: 7, 1: 4}[k])) for k in [3] * (count // 3) + ([count % 3] if count % 3 else []))
        elif mode == 7:
            take(8)
        else:
            return None
    return text.decode(errors="replace")


def finders(dark):
    """The finder patterns' centres (x, y) and module size: dark-light-dark runs of 1:1:3:1:1
    along a row and a column."""
    w, h, found = len(dark[0]), len(dark), []

    def cross(get, length, at):
        """The middle dark run through `at` when the runs around it are 1:1:3:1:1."""
        if not get(at):
            return None
        ends = []
        for step in (-1, 1):
            p, runs = at, []
            for want in (True, False, True):
                start = p
                while 0 <= p < length and get(p) == want:
                    p += step
                runs.append(abs(p - start))
            ends.append((runs, at + step * runs[0]))
        (left, a), (right, b) = ends
        middle, unit = b - a - 1, (b - a - 1) / 3
        if unit >= 1 and all(abs(r - unit) <= max(1.0, unit * 0.5) for r in left[1:2] + right[1:2]) and min(left[2], right[2]) >= unit * 0.5:
            return (a + b) / 2, middle
        return None
    for y in range(0, h):
        x, row = 0, dark[y]
        while x < w:
            if not row[x]:
                x += 1
                continue
            end = x
            while end < w and row[end]:
                end += 1
            hit = cross(lambda p: row[p], w, (x + end) // 2) if end - x >= 3 else None
            if hit and round(hit[0]) < w:
                cx = hit[0]
                v = cross(lambda p: dark[p][round(cx)], h, y)
                if v and abs(v[1] - hit[1]) <= max(1, hit[1] * 0.34) and abs(v[0] - y) <= hit[1] / 2:
                    c = (cx, v[0], hit[1] / 3)
                    if not any(abs(c[0] - f[0]) <= c[2] * 2 and abs(c[1] - f[1]) <= c[2] * 2 for f in found):
                        found.append(c)
            x = end
    return found


def read(picture):
    """The texts of the QR codes on a picture (width, height, rows of RGB bytes)."""
    dark = [[r[i] * 299 + r[i + 1] * 587 + r[i + 2] * 114 < 128000 for i in range(0, len(r), 3)] for r in picture[2]]
    return codes(dark) + ["inverted: " + t for t in codes([[not d for d in r] for r in dark])]


def codes(dark):
    """The texts of the codes of a picture given as rows of booleans (True is dark)."""
    texts = []
    for _ in range(4):
        marks = finders(dark)
        for tl in marks:
            for tr in marks:
                for bl in marks:
                    side, unit = tr[0] - tl[0], tl[2]
                    if side < 12 * unit or abs(tr[1] - tl[1]) > unit or abs(bl[0] - tl[0]) > unit or abs(bl[1] - tl[1] - side) > unit * 1.5:
                        continue
                    version = round((side / unit + 7 - 17) / 4)
                    # the size from the drawing: the version whose pitch reads as a symbol
                    for v in sorted(range(1, 11), key=lambda v: abs(v - version))[:3]:
                        n = 17 + 4 * v
                        px, py = side / (n - 7), (bl[1] - tl[1]) / (n - 7)
                        x0, y0 = tl[0] - 3 * px, tl[1] - 3 * py
                        if x0 < 0 or y0 < 0 or round(x0 + (n - 1) * px) >= len(dark[0]) or round(y0 + (n - 1) * py) >= len(dark):
                            continue
                        text = decode([[dark[round(y0 + j * py)][round(x0 + i * px)] for i in range(n)] for j in range(n)])
                        if text and text not in texts:
                            texts.append(text)
        dark = [list(r) for r in zip(*dark[::-1])]       # a quarter turn, never a mirror
    return texts


if __name__ == "__main__":
    import regress
    for name in sys.argv[1:]:
        print(f"{name}: {read(regress.read_png(name))}")
