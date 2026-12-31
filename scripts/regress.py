#!/usr/bin/env python3
"""Run every device's proofs: the firmware runs that show a device works, as its firmware.toml
lists them (`[[firmware.proof]]`, fields in devices/README.md), headless and in parallel, and
compare each run with its expected result: a small picture of the screen in
tests/golden/<device>/<name>.png and the lines it must print.

    python3 scripts/regress.py                     # every proof, cores / 2 at a time
    python3 scripts/regress.py core2 'waveshare'   # proofs of these devices, families or vendors
    python3 scripts/regress.py --soc esp32s3 -j 2  # by SoC, two runs at a time
    python3 scripts/regress.py --update esp32-s3-box-3/xiaozhi   # write a golden anew
    python3 scripts/regress.py --list              # what would run
    python3 scripts/regress.py --blind             # what the goldens cannot tell (runs nothing)

Firmware. It is looked for in $M5EMU_FIRMWARE_DIR (default firmware/) as
<vendor>/<family>/<file>, where `sh scripts/fetch-firmware.sh <family>` puts it; a zip archive
is run as the .bin unpacked beside it. A proof whose firmware is missing is reported and skipped
(--strict makes it a failure). The emulator is target/fast/m5emu or target/release/m5emu,
whichever is newer, unless --bin names one. Every run starts from the same seed and epoch
without the host's network (`--no-web --fast`), so that it repeats. Its screenshot and log go to
--out (default target/regress/<device>/; the log is the guest's console, then the emulator's),
with results.json for tools; a failing proof leaves <name>.thumb.png to put beside its golden.
Exits non-zero when a proof fails.

Verdict. It is strict, so that a proof fails when what it claims breaks:

    - the run must reach its `seconds` (m5emu exits non-zero when a headless run stops early),
      and its log must have no fault (a panic, a co-processor that stopped);
    - `console` lines are looked for in the guest's console (m5emu's stdout) only; what the
      world or a model observed goes in `log`, matched against the emulator's log without the
      echo of the script, so a console line must not be text the script types;
    - every complaint of the firmware (a line of level E or W, a crash, a line that says error or
      failed) is explained in scripts/complaints.toml, by its message (scripts/complaints.py says
      what counts); an unexplained one is reported, and fails the proof with --strict;
    - the screenshot, scaled to 96 pixels on its longer side, may differ from the golden by a
      mean of `tolerance` per channel (default 8) and in a share `pixels` of its pixels (default
      0.08) by more than 64 in some channel; unless the proof says `blank`, that share is at most
      half the share of the golden's pixels that differ from its dominant colour or from black,
      so a screen of either colour never passes; catalog.py --check refuses a golden with
      under 0.5 % such pixels unless the proof says `blank` and has console or log lines;
    - `scroll` is for a screen with a line that scrolls, whose phase at the end of the run moves
      with the firmware's timing: when such a screenshot differs from the golden, the run goes on
      for up to 30 s from a snapshot, a picture every 43 ms; each band of rows that move (at most two
      thirds of the screen) must be the golden's at some moment, give or take a pixel to the side, and
      the still rows must be the golden's, a band to half of its own content;
    - within those limits the screen must also be nearer to its golden than to the golden mirrored,
      upside down, turned by half, with red and blue swapped, or shifted by a twelfth of its longer
      side: judged by the pixels the two differ in, give or take one to the side (the still rows and
      each band that scrolls on their own; a shift along the band is only its phase). A golden that
      such damage leaves as it is, in all but 0.1 % of its pixels, cannot tell: --blind lists these,
      and the end of a run counts them. Goldens come from runs of this emulator, so this keeps a
      screen as it is; that it was right when it was recorded is for whoever looked at it;
    - `qr` is the text of a QR code the screen shows, read from the screenshot (scripts/qr.py): it
      reads only from a picture that is not mirrored, whole and in true colours;
    - scripted inputs come at or after the proof's `boot`.

Branches and snapshots. Proofs of the same firmware on the same device (and with the same
options) boot once: m5emu runs them as branches of one run (`--branches`), forked just before
each proof's first scripted input or its end, or at its `boot` time; each branch repeats its own
uninterrupted run exactly (docs/snapshots.md). --branch never runs every proof on its own,
--branch always branches even a firmware's only proof. --snapshots DIR keeps each firmware's
boot as a snapshot file named by the m5emu binary, the firmware and the options; a later run of
the same binary loads it and emulates only what comes after. Another binary never loads it.

Coverage and mutation. --coverage records into docs/coverage.json what each passing proof's run
reached (m5emu --coverage): the board parts that moved data (I2C chips that acknowledged,
SPI devices, panels switched on or drawn to, cards that took commands, UART, USB, audio and
camera parts) and, per SoC, the register blocks reached through a model and those that fell
back to register RAM. scripts/catalog.py writes the E4 lines of the Correctness sections from
it, and its --check fails when a proof has no coverage. --mutate KIND runs the proofs with one
kind of hardware broken on purpose (m5emu --mutate: i2c-corrupt, i2c-absent, gpio-irq,
display-blank, touch-dead, keys-dead, wifi-off, psram-late): the proofs that claim it should fail.

Determinism. --twice runs every selected proof again and compares the runs byte for byte: the
console, the emulator's log (with every core's registers at the end, `--dump-regs`), the
screenshot and the exit code. The other runs go to directories beside --out named by their
mode; several modes are joined by `+` against one first run:

    --twice                    the same run again: the emulator repeats itself
    --twice branch             --branch never against --branch always: a branch repeats the
                               straight run
    --twice snapshot           the second run saves a snapshot at a random time (--points of
                               them, seeded by --twice-seed and the proof), a new process loads
                               it and goes on: its output must be the end of the straight run's
    --twice env:NAME=VALUE     the second run with an environment variable set (comma-separated
                               for several): a knob that claims to change no result keeps it
                               (lines of compiled-code statistics aside)

Needs Python 3.11 or later (tomllib); nothing outside the standard library.
"""
import argparse
import concurrent.futures
import fnmatch
import hashlib
import json
import os
import pathlib
import random
import re
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import zlib

import complaints
import qr

ROOT = pathlib.Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "tests/golden"
COVERAGE = ROOT / "docs/coverage.json"
THUMB = 96            # the longer side of a golden picture, in pixels
TOLERANCE = 8.0       # mean difference allowed per channel (0..255) between the pictures
PIXELS = 0.08         # share of the picture's pixels allowed to differ by more than DIFF
DIFF = 64             # what counts as a differing pixel (largest channel difference)
SEED = "1"
EPOCH = "1767225600"  # 2026-01-01 00:00:00 UTC
SCROLL_FOR = 30       # how long a run goes on to look for the golden's phase of a line that scrolls (s)
SCROLL_STEP = 0.043   # and at which moments (s): not a multiple of a frame's time, or every picture
                      # may show a frame half sent
CONTENT = 0.005       # a picture whose pixels differ from its dominant colour or from black by
                      # more than DIFF in less than this share of them shows nothing: blank
MARGIN = 0.1          # by how much nearer a screen must be to its golden than to a damaged one: a
                      # share of the pixels that tell the two apart, or of a band's difference
TELLS = 0.001         # a golden and a damaged one that differ in less of their pixels are the same
PROOF_FIELDS = {"device", "name", "seconds", "boot", "script", "args", "coprocessor", "elf", "console", "log", "absent",
                "screen", "blank", "qr", "resets", "tolerance", "pixels", "scroll", "notes"}
# A scripted input the board or the world would not take (a key it does not have).
REFUSED = re.compile(r"\[script\] refused: ")
# What firmware prints when it crashes (ESP-IDF's panic handler, abort, assert, stack checks):
# a proof whose firmware crashed fails, whatever else it printed.
CRASH = re.compile(r"Guru Meditation Error|abort\(\) was called|assert failed: |\*\*\*ERROR\*\*\* A stack overflow|Stack smashing protect failure")
# Lines of the emulator's log (stderr) that say the run went wrong whatever the proof checks:
# the chip stopped (an unimplemented instruction, an exception it cannot take), a co-processor
# stopped, the emulator panicked or crashed.
FAULT = re.compile(r"^(?:\[emu\] (?:instruction \S+ at .* is not implemented|stopped: |co-processor \S+ stopped: |"
                   r"cannot start the application|the flash holds no firmware)|.*panicked at |m5emu: |m5emu crashed)", re.M)
# The explained complaints (scripts/complaints.toml).
KNOWN = complaints.entries()
# the end-of-run line: emulated seconds, instructions, chip resets
END = re.compile(r"^\[emu\] ([\d.]+) s emulated, (\d+) instructions, (\d+) resets", re.M)


# --- the proofs -----------------------------------------------------------------------------

def merge(base, over):
    out = dict(base)
    for k, v in over.items():
        out[k] = merge(out[k], v) if isinstance(v, dict) and isinstance(out.get(k), dict) else v
    return out


def families():
    """(vendor, family, devices {id: device}, firmware list) of every emulated family."""
    for path in sorted(ROOT.glob("devices/*/src/*/device.toml")):
        vendor, family = path.parts[-4], path.parts[-2]
        doc = tomllib.loads(path.read_text())
        devices = {d["id"]: merge(doc.get("common", {}), d) for d in doc.get("device", [])}
        fw_path = path.parent / "firmware.toml"
        firmware = tomllib.loads(fw_path.read_text()).get("firmware", []) if fw_path.exists() else []
        yield vendor, family, devices, firmware


def proof_device(proof, fw, devices):
    """The device a proof runs on: its own `device`, else the firmware's or the family's only one."""
    if "device" in proof:
        return proof["device"]
    ids = fw.get("devices", list(devices))
    return ids[0] if len(ids) == 1 else None


def check_proofs(fw_path, firmware, devices):
    """Mistakes in the proofs of one firmware.toml, as messages (used by scripts/catalog.py)."""
    errors = []
    seen = set()
    for fw in firmware:
        for p in fw.get("proof", []):
            where = f"{fw_path}: {fw.get('name', '?')}: proof {p.get('name', '?')}"
            for key in sorted(set(p) - PROOF_FIELDS):
                errors.append(f"{where} has {key}, which is not a proof field")
            dev = proof_device(p, fw, devices)
            if dev is None:
                errors.append(f"{where} needs a device: the firmware serves more than one")
                continue
            if dev not in devices:
                errors.append(f"{where} names {dev}, which device.toml does not have")
            elif dev not in fw.get("devices", list(devices)):
                errors.append(f"{where} runs on {dev}, which the firmware is not for")
            if not re.fullmatch(r"[a-z0-9][a-z0-9_.-]*", p.get("name", "")):
                errors.append(f"{where}: name must be lower-case letters, digits, '.', '_' or '-'")
            if (dev, p.get("name")) in seen:
                errors.append(f"{where}: {dev} has two proofs of this name")
            seen.add((dev, p.get("name")))
            if not isinstance(p.get("seconds"), (int, float)) or p["seconds"] <= 0:
                errors.append(f"{where}: seconds must be a positive number")
            elif "boot" in p and (not isinstance(p["boot"], (int, float)) or not 0 <= p["boot"] < p["seconds"]):
                errors.append(f"{where}: boot must be a number of seconds before the end")
            elif "boot" in p and script_times(p) and min(script_times(p)) < p["boot"]:
                errors.append(f"{where}: an input at {min(script_times(p))} s comes before its boot at {p['boot']} s, where it leaves the shared boot")
            if not isinstance(p.get("qr", ""), str) or ("qr" in p and not p.get("screen", True)):
                errors.append(f"{where}: qr is the text of a QR code on the proof's screen")
            for key in ("console", "log", "absent", "args"):
                if not all(isinstance(s, str) for s in p.get(key, [])):
                    errors.append(f"{where}: {key} must be a list of strings")
            if not isinstance(p.get("resets", 0), int) or isinstance(p.get("resets"), bool) or p.get("resets", 0) < 0:
                errors.append(f"{where}: resets must be a number of chip resets")
            if not isinstance(p.get("blank", False), bool):
                errors.append(f"{where}: blank must be true or false")
            elif p.get("blank") and not (p.get("console") or p.get("log")):
                errors.append(f"{where}: a blank screen proves nothing alone: blank needs console or log lines")
            if not isinstance(p.get("scroll", False), bool) or (p.get("scroll") and p.get("blank")):
                errors.append(f"{where}: scroll must be true or false, and a blank screen has no line that scrolls")
            if "coprocessor" in p and p["coprocessor"] not in {f.get("file") or f.get("url", "").rsplit("/", 1)[-1] for f in firmware}:
                errors.append(f"{where}: coprocessor {p['coprocessor']} is not a file of this firmware.toml")
            golden = GOLDEN / dev / f"{p.get('name')}.png"
            if p.get("screen", True) and not golden.exists():
                errors.append(f"{where}: no golden tests/golden/{dev}/{p.get('name')}.png (python3 scripts/regress.py --update {dev})")
            elif p.get("screen", True):
                errors.extend(f"{where}: {e}" for e in golden_problems(read_png(golden), p))
            elif "blank" in p or "scroll" in p:
                errors.append(f"{where}: {'blank' if 'blank' in p else 'scroll'} says what the screen shows, and this proof checks no screen")
            if not p.get("screen", True) and not p.get("console") and not p.get("log"):
                errors.append(f"{where} checks nothing: no screen and no console or log lines")
    return errors


def proofs():
    """Every proof as a dict with what a run needs."""
    for vendor, family, devices, firmware in families():
        files = {f.get("file") or f.get("url", "").rsplit("/", 1)[-1]: f for f in firmware}
        for fw in firmware:
            for p in fw.get("proof", []):
                dev = proof_device(p, fw, devices)
                yield {
                    **p, "device": dev, "vendor": vendor, "family": family,
                    "soc": devices.get(dev, {}).get("chip", {}).get("soc", "?"),
                    "firmware": fw["name"], "file": fw.get("file") or fw["url"].rsplit("/", 1)[-1],
                    "format": fw["format"], "coprocessor_format": files.get(p.get("coprocessor"), {}).get("format"),
                    "offset": fw.get("offset", 0),
                    "parts": [(part["offset"], part.get("file") or part["url"].rsplit("/", 1)[-1]) for part in fw.get("parts", [])],
                }


def image_path(vendor, family, file, fmt):
    base = pathlib.Path(os.environ.get("M5EMU_FIRMWARE_DIR", ROOT / "firmware"))
    path = base / vendor / family / file
    return path.with_suffix(".bin") if fmt == "zip" else path


# --- pictures -------------------------------------------------------------------------------

def read_png(path):
    """(width, height, rows of (r, g, b) bytes) of an 8-bit PNG without interlacing."""
    data = pathlib.Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat = 8, b""
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or interlace or ctype not in (0, 2, 4, 6):
                raise ValueError(f"{path}: only 8-bit, non-interlaced grey or RGB(A) PNGs")
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    bpp = {0: 1, 2: 3, 4: 2, 6: 4}[ctype]
    raw, stride, prev, rows = zlib.decompress(idat), w * bpp, bytearray(w * bpp), []
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], prev[i - bpp] if i >= bpp else 0
            if f == 1: line[i] = (line[i] + a) & 255
            elif f == 2: line[i] = (line[i] + b) & 255
            elif f == 3: line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if ctype in (0, 4):
            rows.append(bytes(v for x in range(w) for v in (line[x * bpp],) * 3))
        else:
            rows.append(bytes(line[x * bpp + k] for x in range(w) for k in range(3)))
    return w, h, rows


def write_png(path, w, h, rows):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    raw = b"".join(b"\x00" + r for r in rows)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def thumbnail(w, h, rows):
    """The picture scaled down so that its longer side is THUMB pixels, by averaging boxes."""
    scale = max(w, h) / THUMB
    if scale <= 1:
        return w, h, rows
    tw, th = max(1, round(w / scale)), max(1, round(h / scale))
    out = []
    for ty in range(th):
        y0, y1 = int(ty * h / th), max(int(ty * h / th) + 1, int((ty + 1) * h / th))
        line = bytearray()
        for tx in range(tw):
            x0, x1 = int(tx * w / tw), max(int(tx * w / tw) + 1, int((tx + 1) * w / tw))
            n, acc = (y1 - y0) * (x1 - x0), [0, 0, 0]
            for y in range(y0, y1):
                r = rows[y]
                for k in range(3):
                    acc[k] += sum(r[x0 * 3 + k:x1 * 3:3])
            line += bytes(round(a / n) for a in acc)
        out.append(bytes(line))
    return tw, th, out


def compare(a, b):
    """(mean channel difference, share of differing pixels) of two thumbnails, or None when
    their sizes differ."""
    (aw, ah, ar), (bw, bh, br) = a, b
    if (aw, ah) != (bw, bh):
        return None
    total, differ = 0, 0
    for ra, rb in zip(ar, br):
        d = [abs(x - y) for x, y in zip(ra, rb)]
        total += sum(d)
        differ += sum(1 for i in range(0, len(d), 3) if max(d[i:i + 3]) > DIFF)
    return total / (aw * ah * 3), differ / (aw * ah)


def moving(pics):
    """The rows that change from one moment of a run to another, as (first, last + 1); rows a
    still one apart belong together."""
    w, h, first = pics[0]
    rows = [y for y in range(h) if any(compare((w, 1, [p[2][y]]), (w, 1, [first[y]]))[1] for p in pics[1:])]
    bands = []
    for y in rows:
        if bands and y - bands[-1][1] <= 1:
            bands[-1][1] = y + 1
        else:
            bands.append([y, y + 1])
    return bands


def unlike(a, b):
    """The places where two rows differ, where a pixel may also be its neighbour to the left or
    right: scaled down, the same text at a place between two pixels gives other ones."""
    if a == b:
        return set()
    n = len(a)
    far = lambda r, i, s, j: any(abs(r[i + k] - s[j + k]) > DIFF for k in range(3))
    places = set()
    for i in range(0, n, 3):
        if a[i:i + 3] != b[i:i + 3] and far(a, i, b, i):
            beside = [j for j in (i - 3, i + 3) if 0 <= j < n]
            if all(far(a, i, b, j) for j in beside) or all(far(b, i, a, j) for j in beside):
                places.add(i)
    return places


def near(a, b):
    """The share of pixels of two pictures of a scrolling line that differ (`unlike`)."""
    return sum(len(unlike(ra, rb)) for ra, rb in zip(a[2], b[2])) / (a[0] * a[1])


def turned(pic):
    """A picture with rows and columns exchanged: on a glass mounted sideways a line runs down."""
    w, h, rows = pic
    return h, w, [b"".join(r[3 * x:3 * x + 3] for r in rows) for x in range(w)]


def shifted(pic, x, y):
    """A picture moved to the right and down, what leaves it coming in at the other side."""
    w, h, rows = pic
    rows = [r[3 * (w - x % w):] + r[:3 * (w - x % w)] for r in rows]
    return w, h, rows[h - y % h:] + rows[:h - y % h]


def mirrored(pic):
    return pic[0], pic[1], [b"".join(r[i:i + 3] for i in range(len(r) - 3, -1, -3)) for r in pic[2]]


def upside_down(pic):
    return pic[0], pic[1], pic[2][::-1]


def swapped(pic):
    return pic[0], pic[1], [b"".join(r[i:i + 3][::-1] for i in range(0, len(r), 3)) for r in pic[2]]


# What a wrong setting of a panel does to its picture.
DAMAGES = {
    "mirrored": mirrored,
    "upside down": upside_down,
    "turned by half": lambda pic: mirrored(upside_down(pic)),
    "with red and blue swapped": swapped,
    "shifted up": lambda pic: shifted(pic, 0, -THUMB // 12),
    "shifted down": lambda pic: shifted(pic, 0, THUMB // 12),
    "shifted left": lambda pic: shifted(pic, -THUMB // 12, 0),
    "shifted right": lambda pic: shifted(pic, THUMB // 12, 0),
}


def sides(got, golden, other):
    """Whether a picture is its golden or another: (the pixels that tell the two apart, the share
    of them that are the golden's less the share that are the other's). None when none do."""
    tell = votes = 0
    for g, want, wrong in zip(got[2], golden[2], other[2]):
        places = unlike(want, wrong)
        if places:
            tell += len(places)
            votes += len(places & unlike(g, wrong)) - len(places & unlike(g, want))
    return tell, votes / tell if tell else None


def mistaken(got, golden, others, size):
    """The damaged goldens a picture is as near to as to its golden, but for those that hardly
    differ from it; the pictures are all or a part of one of `size` pixels."""
    judged = ((name, *sides(got, golden, other)) for name, other in others.items())
    return [name for name, tell, side in judged if tell >= TELLS * size and side < MARGIN]


def damaged(golden):
    return {name: damage(golden) for name, damage in DAMAGES.items()}


def blind_to(golden, p):
    """The damages a proof does not see in its golden. A QR code it reads is not mirrored."""
    size = golden[0] * golden[1]
    return [name for name, other in damaged(golden).items() if sides(golden, golden, other)[0] < TELLS * size
            and not ("qr" in p and name in ("mirrored", "upside down"))]


def blindness(judged):
    """A line for every damage some of these goldens do not show, from (device, `blind_to`)."""
    lines, devices = [], {d for d, _ in judged}
    for name in DAMAGES:
        blind = sum(name in names for _, names in judged)
        if blind:
            dark = len(devices - {d for d, names in judged if name not in names})
            lines.append(f"{blind} of {len(judged)} goldens are the same {name}; {dark} of {len(devices)} devices have no other")
    return lines


def scrolled(pics, golden, p):
    """`scrolled_rows` on the picture, or on its columns when those are what moves."""
    if pics[0][:2] != golden[:2]:
        return None, None, None
    others = damaged(golden)
    found = scrolled_rows(pics, golden, p, others, ("shifted left", "shifted right"))
    if found[0] is None:
        problems, diff, whole = scrolled_rows([turned(q) for q in pics], turned(golden), p,
                                              {name: turned(other) for name, other in others.items()}, ("shifted up", "shifted down"))
        found = problems, diff, whole and turned(whole)
    return found


def scrolled_rows(pics, golden, p, others, along):
    """The verdict on a screen with lines that scroll, from pictures of many moments of one run:
    (problems, the still rows' difference, the picture judged). Every band of rows that move is
    taken whole from the moment it is most like the golden's; the still rows and each band must
    pass on their own, so that a line does not make up for what the rest lacks, and be nearer to
    the golden's than to those of the `others` (a band at its best moment for each, and not told
    from one shifted `along`). (None, None, None) when nothing moves or more than two thirds of the
    rows do: no line that scrolls."""
    w, h, rows = pics[0]
    bands = moving(pics)
    if not 0 < sum(b - a for a, b in bands) <= h * 2 / 3:
        return None, None, None
    rows, still = list(rows), [y for y in range(h) if not any(a <= y < b for a, b in bands)]
    part = lambda pic: (w, len(still), [pic[2][y] for y in still])
    got, want = part(pics[0]), part(golden)
    diff, (tol, pix) = compare(got, want), limits(want, p)
    problems = [f"the still rows differ: mean {diff[0]:.1f}, {diff[1]:.1%} of pixels (max {pix:.1%})"] if diff[0] > tol or diff[1] > pix else []
    found = []
    for a, b in bands:
        band = lambda pic: (w, b - a, pic[2][a:b])
        want = band(golden)
        least, best = min((near(band(q), want), k) for k, q in enumerate(pics))
        rows[a:b] = pics[best][2][a:b]
        # half of the text right, as for a whole picture; `pixels` is a share of one
        if least > content(want) / 2:
            problems.append(f"rows {a}-{b - 1} differ at every moment, at best {least:.1%} of pixels (max {content(want) / 2:.1%})")
        found.append((a, b, band, least))
    if not problems:
        problems += [f"the still rows are no nearer to the golden's than to it {name}"
                     for name in mistaken(got, part(golden), {name: part(other) for name, other in others.items()}, w * h)]
        for a, b, band, least in found:
            for name, other in others.items():
                if name not in along and band(other)[2] != band(golden)[2]:
                    wrong = min(near(band(q), band(other)) for q in pics)
                    if max(least, wrong) >= CONTENT and wrong - least < MARGIN * max(least, wrong):
                        problems.append(f"rows {a}-{b - 1} are no nearer to the golden's ({least:.1%} of pixels differ) than to it {name} ({wrong:.1%})")
    return problems, diff, (w, h, rows)


def dominant(pic):
    """The colour most pixels of a picture have (by 32-level buckets, averaged within its bucket)."""
    w, h, rows = pic
    counts, sums = {}, {}
    for r in rows:
        for i in range(0, len(r), 3):
            key = (r[i] >> 5, r[i + 1] >> 5, r[i + 2] >> 5)
            counts[key] = counts.get(key, 0) + 1
            acc = sums.setdefault(key, [0, 0, 0])
            acc[0] += r[i]; acc[1] += r[i + 1]; acc[2] += r[i + 2]
    key = max(counts, key=lambda k: (counts[k], k))
    return tuple(round(a / counts[key]) for a in sums[key])


def flat(pic, colour):
    """A picture of the same size as `pic` in one colour."""
    w, h, _ = pic
    return w, h, [bytes(colour) * w for _ in range(h)]


def content(pic):
    """The share of a picture's pixels that differ by more than DIFF from its dominant colour,
    or from black if that is less: what a flat screen of either would get wrong."""
    return min(compare(pic, flat(pic, colour))[1] for colour in (dominant(pic), (0, 0, 0)))


def limits(golden, p):
    """(mean, share of pixels) a screenshot may differ from the golden by. Unless the proof
    expects a blank screen, a run must also get more than half of the golden's content right,
    so that a screen of the golden's background colour or a black one never passes."""
    tol, pix = p.get("tolerance", TOLERANCE), p.get("pixels", PIXELS)
    return tol, pix if p.get("blank") else min(pix, content(golden) / 2)


def verdict(got, golden, p):
    """What is wrong with a screenshot (as a thumbnail) against the golden: a list of problems,
    and the (mean, share) difference or None."""
    diff = compare(got, golden)
    if diff is None:
        return [f"screen is {got[0]}x{got[1]}, golden is {golden[0]}x{golden[1]}"], None
    tol, pix = limits(golden, p)
    problems = []
    if not p.get("blank") and content(got) < CONTENT:
        problems.append(f"screen is blank ({content(got):.1%} of its pixels differ from one colour)")
    if diff[0] > tol or diff[1] > pix:
        problems.append(f"screen differs: mean {diff[0]:.1f} (max {tol}), {diff[1]:.1%} of pixels (max {pix:.1%})")
    if not problems:
        problems += [f"screen is no nearer to its golden than to it {name}"
                     for name in mistaken(got, golden, damaged(golden), golden[0] * golden[1])]
    return problems, diff


def golden_problems(golden, p):
    """Why a golden picture cannot tell a working screen from a dead one: it is blank while the
    proof does not say so, or a flat screen of its dominant colour or a black one passes it."""
    if p.get("blank"):
        return []
    if content(golden) < CONTENT:
        return [f"its golden is blank ({content(golden):.2%} of the pixels differ from one colour): a moment that shows "
                "something, or blank = true with console lines"]
    tol, pix = limits(golden, p)
    return [f"a {what} screen passes its golden" for what, colour in (("flat", dominant(golden)), ("black", (0, 0, 0)))
            if (d := compare(flat(golden, colour), golden))[0] <= tol and d[1] <= pix]


# --- running --------------------------------------------------------------------------------

def find_bin():
    found = [p for p in (ROOT / "target/fast/m5emu", ROOT / "target/release/m5emu") if p.exists()]
    return max(found, key=lambda p: p.stat().st_mtime) if found else None


def image_args(p):
    """The firmware (and co-processor) arguments of a proof's run, or (None, why) when a file is missing."""
    cmd = []
    if p.get("coprocessor"):
        co = image_path(p["vendor"], p["family"], p["coprocessor"], p["coprocessor_format"])
        if not co.exists():
            return None, f"no {co}"
        cmd += ["--coprocessor", str(co)]
    if p.get("elf"):
        # the application's ELF (its symbols: `--ble` hooks the controller through them)
        elf = image_path(p["vendor"], p["family"], p["elf"], "elf")
        if not elf.exists():
            return None, f"no {elf}"
        cmd += ["--elf", str(elf)]
    cmd += list(p.get("args", []))
    if p["parts"]:
        # a split image: every part at its offset
        for offset, file in p["parts"] + [(p["offset"], p["file"])]:
            path = image_path(p["vendor"], p["family"], file, "app-bin")
            if not path.exists():
                return None, f"no {path}"
            cmd.append(f"{offset:#x}:{path}")
    else:
        image = image_path(p["vendor"], p["family"], p["file"], p["format"])
        if not image.exists():
            return None, f"no {image}"
        cmd.append(str(image))
    return cmd, ""


def group_key(p):
    """Proofs with the same key run the same machine up to their first input: they can branch."""
    return (p["device"], p["vendor"], p["family"], p["file"], tuple(p["parts"]), p.get("coprocessor"), p.get("elf"), tuple(p.get("args", [])))


class Variant:
    """How one pass over the proofs runs: where its files go, how it branches, its environment
    and extra options, and for a snapshot round trip which of a proof's random points it takes."""
    def __init__(self, out, branch, env=None, extra=(), point=None, label="run"):
        self.out, self.branch, self.env, self.extra, self.point, self.label = pathlib.Path(out), branch, env or {}, list(extra), point, label

    def environ(self):
        return {**os.environ, **self.env} if self.env else None


def base_cmd(args, device, v=None):
    return [str(args.bin), "--device", device, "--no-web", "--fast", "--seed", SEED, "--epoch", EPOCH, "--no-internet"] + \
        (["--mutate", args.mutate] if getattr(args, "mutate", None) else []) + (v.extra if v else [])


def check(p, args, run, code, out, r, v=None):
    """Judge a finished run by what it printed, its exit code and its screenshot; returns the
    result. `run` holds the run's streams: `out` is the guest's console (m5emu's stdout: the
    chip's and a co-processor's UARTs and USB), `err` the emulator's log (stderr: its own lines,
    the world's and the models' observations, the echo of the script), `end` the part of `err`
    that is the proof's own run (without the boot it was loaded from)."""
    shot = out / f"{p['name']}.png"
    guest, log = run["out"], run["err"]
    m = END.search(run.get("end", log))
    if m:
        r["emulated"], r["resets"] = float(m.group(1)), int(m.group(3))
        if r["wall"] > 0:
            r["mips"] = int(m.group(2)) / r["wall"] / 1e6
    problems = []
    r["complaints"] = complaints.unexplained(guest, KNOWN)
    # an input the board or the world refused never reached the firmware: the proof did not do what it says
    refused = list(dict.fromkeys(l for l in log.splitlines() if REFUSED.match(l)))
    if refused:
        problems.append("a scripted input was refused: " + "; ".join(refused[:3]))
    if args.strict and r["complaints"]:
        problems.append(f"{len(r['complaints'])} unexplained complaints: " + ", ".join(repr(c[:100]) for c in r["complaints"][:3]))
    if code != 0:
        problems.append(f"exit {code}")
    if code != "timeout":
        # a run that stopped short proves nothing about the time after it stopped
        if not m:
            problems.append("no end-of-run line in the log")
        elif r["emulated"] < p["seconds"] - 0.0015:
            problems.append(f"stopped at {r['emulated']:.3f} s of {p['seconds']} s")
    faults = list(dict.fromkeys(f.group(0).strip() for f in FAULT.finditer(log)))
    if faults:
        problems.append("emulator fault: " + "; ".join(faults[:3]))
    crashes = list(dict.fromkeys(c.group(0) for c in CRASH.finditer(guest)))
    if crashes:
        problems.append("the firmware crashed: " + ", ".join(repr(c) for c in crashes))
    # a chip reset the proof does not expect (a watchdog, a panic's reboot) is a run gone wrong
    if m and r["resets"] != p.get("resets", 0):
        problems.append(f"{r['resets']} chip resets, {p.get('resets', 0)} expected")
    # what the firmware printed, never what the emulator printed about the script's inputs
    missing = [s for s in p.get("console", []) if s not in guest]
    if missing:
        problems.append("console lacks " + ", ".join(repr(s) for s in missing))
    observed = "".join(line for line in log.splitlines(True) if not line.startswith("[script]"))
    missing = [s for s in p.get("log", []) if s not in observed]
    if missing:
        problems.append("log lacks " + ", ".join(repr(s) for s in missing))
    present = [s for s in p.get("absent", []) if s in guest or s in observed]
    if present:
        problems.append("output has " + ", ".join(repr(s) for s in present))
    if p.get("screen", True) and code != "timeout":
        golden = GOLDEN / p["device"] / f"{p['name']}.png"
        if not shot.exists():
            problems.append("no screenshot")
        elif "qr" in p and p["qr"] not in (codes := qr.read(read_png(shot))):
            problems.append(f"the screen has no QR code {p['qr']!r}" + (f" but {codes}" if codes else ""))
        elif args.update:
            # a run that failed otherwise does not become the expected picture
            if not problems:
                write_png(golden, *thumbnail(*read_png(shot)))
        elif not golden.exists():
            problems.append(f"no golden (--update writes {golden.relative_to(ROOT)})")
        else:
            got = thumbnail(*read_png(shot))
            write_png(out / f"{p['name']}.thumb.png", *got)
            bad, diff = verdict(got, read_png(golden), p)
            r["blind"] = blind_to(read_png(golden), p)
            # a dead screen has nothing that scrolls, and a run that went wrong otherwise fails anyway
            if bad and diff and p.get("scroll") and not problems and content(got) >= CONTENT:
                left = None
                for pics in later(p, args, v):
                    left, apart, whole = scrolled([got] + pics, read_png(golden), p)
                    if left == []:
                        break
                if left == []:
                    write_png(out / f"{p['name']}.thumb.png", *whole)
                    bad, diff, r["scrolled"] = [], apart, True
                elif left:
                    bad.append("nor does it as its lines scroll on: " + "; ".join(left))
            problems += bad
            r["diff"] = diff
    if problems:
        r["status"], r["why"] = "FAIL", "; ".join(problems)
    return r


def later(p, args, v):
    """The screen (as thumbnails) at the moments after a proof's end, a growing list: its run once
    more, saved there, and a branch of it for every moment. Whoever has seen enough stops it."""
    images, _ = image_args(p)
    with tempfile.TemporaryDirectory(prefix="m5emu-regress-") as tmp:
        tmp = pathlib.Path(tmp)
        script = []
        if p.get("script"):
            (tmp / "script").write_text(p["script"])
            script = ["--script", str(tmp / "script")]
        ends = [p["seconds"] + SCROLL_STEP * k for k in range(1, round(SCROLL_FOR / SCROLL_STEP) + 1)]
        (tmp / "branches").write_text("".join(json.dumps({"name": str(k), "seconds": round(end, 3), "stdout": str(tmp / "out"),
            "stderr": str(tmp / "err"), "screenshot": str(tmp / f"{k}.png")}) + "\n" for k, end in enumerate(ends)))
        base = base_cmd(args, p["device"], v)
        run = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL, "cwd": ROOT, "env": v.environ()}
        try:
            if subprocess.run(base + ["--seconds", str(p["seconds"]), "--save-snapshot", str(tmp / "end")] + script + images, timeout=args.timeout, **run).returncode != 0:
                return
        except subprocess.TimeoutExpired:
            return
        pics, until = [], time.monotonic() + args.timeout
        proc = subprocess.Popen(base + ["--load-snapshot", str(tmp / "end"), "--branches", str(tmp / "branches"), "--branch-jobs", "1"] + images, **run)
        try:
            while len(pics) < len(ends) and time.monotonic() < until:
                # one branch at a time, in order: a picture is whole once the next one's branch began
                over = proc.poll() is not None
                while len(pics) < len(ends) and (tmp / f"{len(pics)}.png").exists() and (over or (tmp / f"{len(pics) + 1}.png").exists()):
                    pics.append(thumbnail(*read_png(tmp / f"{len(pics)}.png")))
                    if len(pics) % 50 == 0:
                        yield pics
                if over:
                    break
                time.sleep(0.05)
            yield pics
        finally:
            proc.kill()
            proc.wait()


def prepare(p, args, v):
    """The result record of a proof and its output directory, with last run's files gone."""
    r = dict(p, status="pass", why="", wall=0.0, emulated=0.0, mips=0.0, resets=0, branched=False, snapshot=False, code=None, variant=v.label)
    out = v.out / p["device"]
    out.mkdir(parents=True, exist_ok=True)
    for ext in ("png", "coverage.json", "out", "err"):
        (out / f"{p['name']}.{ext}").unlink(missing_ok=True)
    return r, out


def keep(out, name, stdout, stderr):
    """A run's raw stdout and stderr beside its log, for --twice to compare."""
    (out / f"{name}.out").write_bytes(stdout)
    (out / f"{name}.err").write_bytes(stderr)


# --- boots kept as snapshots (--snapshots) ---------------------------------------------------

DIGESTS = {}
LOCKS = {}
LOCKS_LOCK = threading.Lock()
MARGIN = 0.001        # a snapshot is saved this long before a proof's first input or end (s)


def digest(path):
    path = str(path)
    if path not in DIGESTS:
        h = hashlib.sha256()
        with open(path, "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                h.update(block)
        DIGESTS[path] = h.hexdigest()
    return DIGESTS[path]


def boot_snapshot(group, args):
    """The snapshot a group of proofs starts from, and the log of the boot that saved it: saved
    now when the directory does not have it. None when there is no boot to keep, or saving fails."""
    if not args.snapshots:
        return None
    # before every proof's first input (a `boot` after it is a branch point, not a boot) and end
    times = [t for p in group for t in [branch_point(p), p["seconds"]] + [float(m.group(1)) for m in re.finditer(r"^\s*(\d+(?:\.\d*)?)\s", p.get("script", ""), re.M)]]
    at = round(min(times) - MARGIN, 6)
    images, _ = image_args(group[0])
    if at <= 0 or images is None:
        return None
    # what the boot depends on: the binary, the device, every file named and the options
    named = [f"{a}={digest(a.split(':', 1)[-1])}" if pathlib.Path(a.split(':', 1)[-1]).is_file() else a for a in images]
    key = hashlib.sha256(json.dumps([digest(args.bin), group[0]["device"], named, at, SEED, EPOCH]).encode()).hexdigest()[:20]
    snap = pathlib.Path(args.snapshots) / f"{group[0]['device']}-{key}.snap"
    log, out = snap.with_suffix(".log"), snap.with_suffix(".out")
    with LOCKS_LOCK:
        lock = LOCKS.setdefault(key, threading.Lock())
    with lock:
        if snap.exists() and log.exists() and out.exists():
            return snap, out.read_text(), log.read_text(), 0.0
        snap.parent.mkdir(parents=True, exist_ok=True)
        cmd = base_cmd(args, group[0]["device"]) + ["--seconds", str(at), "--save-snapshot", f"{at}:{snap}"] + images
        start = time.monotonic()
        try:
            proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout, cwd=ROOT)
        except subprocess.TimeoutExpired:
            return None
        text = proc.stderr.decode(errors="replace")
        if proc.returncode != 0 or not snap.exists():
            print(f"  (no snapshot of {group[0]['device']}: {text.strip()[-200:]})", flush=True)
            return None
        out.write_text(proc.stdout.decode(errors="replace"))
        log.write_text(f"$ {' '.join(cmd)}\n{text}")
        return snap, out.read_text(), log.read_text(), time.monotonic() - start


def unrated(r):
    """A run from a snapshot emulated less than its log's totals say: no rate for it."""
    if r.get("snapshot"):
        r["mips"] = 0.0
    return r


def run_proof(p, args, v):
    """Run one proof on its own; returns the proof with its result."""
    r, out = prepare(p, args, v)
    images, why = image_args(p)
    if images is None:
        return dict(r, status="FAIL" if args.strict else "missing", why=why)
    booted = boot_snapshot([p], args)
    cmd = base_cmd(args, p["device"], v) + ["--seconds", str(p["seconds"])]
    if booted:
        cmd += ["--load-snapshot", str(booted[0])]
    if p.get("screen", True):
        cmd += ["--screenshot", str(out / f"{p['name']}.png")]
    cmd += ["--coverage", str(out / f"{p['name']}.coverage.json")]
    script = None
    if p.get("script"):
        script = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
        script.write(p["script"])
        script.close()
        cmd += ["--script", script.name]
    cmd += images
    start = time.monotonic()
    try:
        proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout, cwd=ROOT, env=v.environ())
        streams, code = (proc.stdout, proc.stderr), proc.returncode
    except subprocess.TimeoutExpired as e:
        streams, code = (e.stdout or b"", e.stderr or b""), "timeout"
    finally:
        if script:
            os.unlink(script.name)
    keep(out, p["name"], *streams)
    run = {"out": streams[0].decode(errors="replace"), "err": streams[1].decode(errors="replace")}
    r["wall"], r["code"] = time.monotonic() - start + (booted[3] if booted else 0.0), code
    return unrated(check(p, args, record(p, out, cmd, run, booted, r), code, out, r, v))


def record(p, out, cmd, run, booted, r, head=""):
    """Write a proof's log (its console, then the emulator's log) and add the boot it was
    loaded from to its streams."""
    run["end"] = run["err"]
    if booted:
        run["out"] = booted[1] + run["out"]
        run["err"] += f"\n# the boot, from {booted[0].name}:\n{booted[2]}"
        r["snapshot"] = True
    (out / f"{p['name']}.log").write_text(f"$ {' '.join(cmd)}\n{head}# console\n{run['out']}\n# emulator\n{run['err']}")
    return run


def script_times(p):
    """The times of a proof's scripted inputs, in seconds."""
    return [float(m.group(1)) for m in re.finditer(r"^\s*(\d+(?:\.\d*)?)\s", p.get("script", ""), re.M)]


def branch_point(p):
    """Where a proof leaves the boot it shares: its `boot`, else its first scripted input or its end."""
    if "boot" in p:
        return p["boot"]
    return min(script_times(p) + [p["seconds"]])


def branchable(p):
    """Whether a proof can leave a trunk: its point is after the start and before its first
    scripted action (a script that acts at 0 s cannot, nor a `boot` at or after an action)."""
    times = [float(m.group(1)) for m in re.finditer(r"^\s*(\d+(?:\.\d*)?)\s", p.get("script", ""), re.M)]
    first = min(times + [p["seconds"]])
    # m5emu leaves the trunk at `boot` only before the first action, by default 1 ms before it
    return 0 < branch_point(p) < first if "boot" in p else first > 0.001


def run_group(group, args, jobs, v):
    """Run the proofs of one firmware as branches of one m5emu run (`--branches`): the boot is
    emulated once, and each proof is forked from it. Returns their results."""
    results, ready = [], []
    for p in group:
        r, out = prepare(p, args, v)
        images, why = image_args(p)
        if images is None:
            results.append(dict(r, status="FAIL" if args.strict else "missing", why=why))
        else:
            ready.append((p, r, out))
    if not ready:
        return results
    booted = boot_snapshot([p for p, _, _ in ready], args)
    with tempfile.TemporaryDirectory(prefix="m5emu-regress-") as tmp:
        tmp = pathlib.Path(tmp)
        lines = []
        for k, (p, r, out) in enumerate(ready):
            spec = {"name": p["name"], "seconds": p["seconds"], "stdout": str(tmp / f"{k}.out"), "stderr": str(tmp / f"{k}.err"),
                    "coverage": str(out / f"{p['name']}.coverage.json")}
            if p.get("screen", True):
                spec["screenshot"] = str(out / f"{p['name']}.png")
            if p.get("script"):
                (tmp / f"{k}.txt").write_text(p["script"])
                spec["script"] = str(tmp / f"{k}.txt")
            if "boot" in p:
                spec["at"] = p["boot"]
            lines.append((branch_point(p), json.dumps(spec)))
        # the trunk only runs forward: the branches in the order they leave it
        (tmp / "branches").write_text("".join(line + "\n" for _, line in sorted(lines, key=lambda x: x[0])))
        cmd = base_cmd(args, ready[0][0]["device"], v) + ["--branches", str(tmp / "branches"), "--branch-jobs", str(jobs)] + image_args(ready[0][0])[0]
        if booted:
            cmd += ["--load-snapshot", str(booted[0])]
        start, started = time.monotonic(), time.time()
        try:
            proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout * len(ready), cwd=ROOT, env=v.environ())
            trunk, status = proc.stderr.decode(errors="replace"), proc.returncode
        except subprocess.TimeoutExpired as e:
            trunk, status = (e.stderr or b"").decode(errors="replace"), "timeout"
        wall = time.monotonic() - start
        exits = dict(re.findall(r"^\[branch\] (.+?): (exit \d+|signal \d+)$", trunk, re.M))
        for k, (p, r, out) in enumerate(ready):
            logs = [tmp / f"{k}.out", tmp / f"{k}.err"]
            # as bytes: the console's \r\n must reach the checks as a single run's pipe gives it
            raw = [f.read_bytes() if f.exists() else b"" for f in logs]
            keep(out, p["name"], *raw)
            run = dict(zip(("out", "err"), (b.decode(errors="replace") for b in raw)))
            how = exits.get(p["name"])
            code = 0 if how == "exit 0" else int(how.split()[1]) if how and how.startswith("exit") else (status if status == "timeout" else how or "no branch")
            r["code"] = code
            # the wall time of a branch: from the trunk's start until its output was last written
            ends = [f.stat().st_mtime for f in logs if f.exists()]
            r.update(branched=True, wall=(max(ends) - started if ends else wall) + (booted[3] if booted else 0.0))
            head = f"# branch {p['name']}{' (trunk: ' + trunk.strip()[-300:] + ')' if code != 0 else ''}\n"
            results.append(unrated(check(p, args, record(p, out, cmd, run, booted, r, head), code, out, r, v)))
    return results


def coverage_entry(path):
    """What a run's coverage file says, as docs/coverage.json keeps it: the parts reached and,
    per SoC, the register blocks reached through a model and those that fell back to register RAM."""
    c = json.loads(pathlib.Path(path).read_text())
    blocks = {soc: sorted(b for b, how in bs.items() if how != "ram") for soc, bs in c["blocks"].items()}
    ram = {soc: sorted(b for b, how in bs.items() if how != "model") for soc, bs in c["blocks"].items()}
    return {"parts": sorted(c["parts"]), "blocks": {s: b for s, b in blocks.items() if b}, "unmodelled": {s: b for s, b in ram.items() if b}}


def write_coverage(results, out, path=COVERAGE):
    """Merge the coverage of the proofs that passed into `path`, one proof per line; drop proofs
    that no longer exist. Returns the proofs whose coverage stays as it was (failed, or no file)."""
    known = {f"{p['device']}/{p['name']}" for p in proofs()}
    old = json.loads(path.read_text())["proofs"] if path.exists() else {}
    entries, kept = {k: v for k, v in old.items() if k in known}, []
    for r in results:
        f = pathlib.Path(out) / r["device"] / f"{r['name']}.coverage.json"
        if r["status"] == "pass" and f.exists():
            entries[f"{r['device']}/{r['name']}"] = coverage_entry(f)
        else:
            kept.append(f"{r['device']}/{r['name']}")
    lines = [f"  {json.dumps(k)}: {json.dumps(entries[k], sort_keys=True)}" for k in sorted(entries)]
    path.write_text("{\n \"schema\": 1,\n \"generated_by\": \"python3 scripts/regress.py --coverage\",\n"
                    " \"about\": \"per proof: the board parts its run reached (chip model types, panel:NAME), and per SoC the register "
                    "blocks reached through a model (blocks) and those that fell back to register RAM (unmodelled)\",\n"
                    " \"proofs\": {\n" + ",\n".join(lines) + "\n }\n}\n")
    return kept


# --- runs compared (--twice) -----------------------------------------------------------------

SNAPSHOT_REFUSES = ("--sd", "--flash", "--record", "--replay")


def snapshot_time(p, args, k):
    """The k-th random time of a proof's snapshot round trip: seeded by --twice-seed and the
    proof, at least 50 ms from either end, rounded to the millisecond."""
    rng = random.Random(f"{args.twice_seed}:{p['device']}/{p['name']}:{k}")
    return round(rng.uniform(0.05, max(0.05, p["seconds"] - 0.05)), 3)


def run_snapshot(p, args, v):
    """A proof's run in two processes: the first runs it (with its script) to a random time and
    saves the machine there, the second loads that and runs on to the end. Its files are the
    second's output; the log judged is both."""
    r, out = prepare(p, args, v)
    images, why = image_args(p)
    if images is None:
        return dict(r, status="FAIL" if args.strict else "missing", why=why)
    if any(a in SNAPSHOT_REFUSES for a in p.get("args", [])):
        return dict(r, status="pass", code="no snapshot", why="its options cannot be saved in a snapshot")
    at = snapshot_time(p, args, v.point)
    r["at"] = at
    with tempfile.TemporaryDirectory(prefix="m5emu-regress-") as tmp:
        tmp = pathlib.Path(tmp)
        snap = tmp / "state.snap"
        save = base_cmd(args, p["device"], v) + ["--seconds", str(at), "--save-snapshot", f"{at}:{snap}"]
        if p.get("script"):
            (tmp / "script.txt").write_text(p["script"])
            save += ["--script", str(tmp / "script.txt")]
        save += images
        # the script went into the snapshot with the machine
        load = base_cmd(args, p["device"], v) + ["--seconds", str(p["seconds"]), "--load-snapshot", str(snap)]
        if p.get("screen", True):
            load += ["--screenshot", str(out / f"{p['name']}.png")]
        load += images
        start = time.monotonic()
        stdout = stderr = b""
        code = None
        try:
            first = subprocess.run(save, capture_output=True, timeout=args.timeout, cwd=ROOT, env=v.environ())
            if first.returncode != 0 or not snap.exists():
                code, stderr = f"save exit {first.returncode}", first.stderr
            else:
                proc = subprocess.run(load, capture_output=True, timeout=args.timeout, cwd=ROOT, env=v.environ())
                stdout, stderr, code = proc.stdout, proc.stderr, proc.returncode
        except subprocess.TimeoutExpired as e:
            stdout, stderr, code = e.stdout or b"", e.stderr or b"", "timeout"
            first = None
    keep(out, p["name"], stdout, stderr)
    # judged on both processes' output; the end of run is the loading one's
    run = {"out": ((first.stdout if first else b"") + stdout).decode(errors="replace"),
           "err": ((first.stderr if first else b"") + stderr).decode(errors="replace"), "end": stderr.decode(errors="replace")}
    (out / f"{p['name']}.log").write_text(f"$ {' '.join(save)}\n$ {' '.join(load)}\n# console\n{run['out']}\n# emulator\n{run['err']}")
    r.update(wall=time.monotonic() - start, code=code, snapshot=True)
    return unrated(check(p, args, run, code, out, r))


def jit_free(err):
    """The emulator's log without what depends on compiled code, which a snapshot does not hold."""
    return b"".join(l for l in err.splitlines(keepends=True) if not l.startswith(b"[emu] jit:"))


def first_difference(a, b):
    at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return f"from byte {at} ({len(a)} and {len(b)} bytes)"


def differences(first, second, v):
    """How the second run of a proof differs from the first, as messages; [] when identical."""
    if second.get("code") == "no snapshot":
        return []
    found = []
    if first.get("code") != second.get("code"):
        found.append(f"exit {first.get('code')} and {second.get('code')}")
    base, other = first["_out"], second["_out"]
    name = first["name"]
    read = lambda d, ext: (d / f"{name}.{ext}").read_bytes() if (d / f"{name}.{ext}").exists() else None
    if v.point is None:
        for ext, what in (("out", "console"), ("err", "log"), ("png", "screenshot")):
            a, b = read(base, ext), read(other, ext)
            if v.env and ext == "err" and a is not None and b is not None:
                # the knob's own line, and compiled code, which a knob of the JIT changes
                a, b = (b"".join(l for l in jit_free(x).splitlines(keepends=True) if not l.startswith(b"[emu] environment:")) for x in (a, b))
            if a != b:
                found.append(f"{what} {'missing in one run' if a is None or b is None else first_difference(a, b)}")
        return found
    # a snapshot round trip: the loaded run's output is the end of the straight run's
    a_out, b_out = read(base, "out") or b"", read(other, "out") or b""
    if not a_out.endswith(b_out):
        found.append(f"console after loading at {second['at']} s is not the end of the straight run's")
    a_err, b_err = jit_free(read(base, "err") or b""), jit_free(read(other, "err") or b"")
    marker = b"the machine as it was at"
    tail = b_err.split(marker, 1)[1].split(b"\n", 1)[-1] if marker in b_err else b""
    if not tail.strip():
        found.append(f"no log after loading at {second['at']} s")
    elif not a_err.endswith(tail):
        found.append(f"log after loading at {second['at']} s is not the end of the straight run's")
    a_png, b_png = read(base, "png"), read(other, "png")
    if a_png != b_png:
        found.append(f"screenshot after loading at {second['at']} s differs")
    return found


class Tokens:
    """The runs allowed at once (-j), shared by every worker; a branched group takes several."""
    def __init__(self, n):
        self.free, self.cond = n, threading.Condition()

    def take(self, n):
        with self.cond:
            self.cond.wait_for(lambda: self.free >= n)
            self.free -= n

    def give(self, n):
        with self.cond:
            self.free += n
            self.cond.notify_all()


def select(all_proofs, args):
    def hit(p, pats):
        return any(fnmatch.fnmatch(k, pat) for pat in pats for k in (p["device"], p["family"], p["vendor"], f"{p['device']}/{p['name']}"))
    out = []
    for p in all_proofs:
        if args.what and not hit(p, args.what):
            continue
        if args.soc and p["soc"] not in args.soc:
            continue
        if args.name and not any(fnmatch.fnmatch(p["name"], n) for n in args.name):
            continue
        out.append(p)
    return out


def variants(args):
    """The passes over the proofs: one, or a first and those compared with it (--twice)."""
    if not args.twice:
        return [Variant(args.out, args.branch)], None
    modes, extra = args.twice.split("+"), ["--dump-regs"]
    first = Variant(args.out, "never" if "branch" in modes else args.branch, extra=extra, label="first")
    others = []
    for mode in modes:
        if mode == "same":
            others.append(Variant(args.out + "-twice", first.branch, extra=extra, label="second"))
        elif mode == "branch":
            others.append(Variant(args.out + "-branched", "always", extra=extra, label="branched"))
        elif mode == "snapshot":
            others += [Variant(f"{args.out}-snapshot{k}", "never", extra=extra, point=k, label=f"snapshot{k}") for k in range(args.points)]
        elif mode.startswith("env:"):
            env = dict(kv.split("=", 1) for kv in mode[4:].split(",") if "=" in kv)
            if not env:
                sys.exit(f"--twice {mode}: expected env:NAME=VALUE[,NAME=VALUE]")
            tag = "-".join(f"{k}={v}" for k, v in env.items())
            others.append(Variant(f"{args.out}-{tag}", first.branch, env=env, extra=extra, label=mode))
        else:
            sys.exit(f"--twice {mode}: the modes are same, branch, snapshot and env:NAME=VALUE, joined by +")
    return [first] + others, first


def tasks_of(chosen, args, v):
    """(emulated seconds, slots, job) for every run of one pass."""
    if v.point is not None:
        return [(p["seconds"], 1, lambda p=p: [run_snapshot(p, args, v)]) for p in chosen]
    groups = {}
    for p in chosen:
        # a proof that cannot leave a trunk runs on its own
        groups.setdefault(group_key(p) if branchable(p) else (id(p),), []).append(p)
    tasks = []
    branching = [g for g in groups.values() if all(branchable(p) for p in g) and (v.branch == "always" or (v.branch == "auto" and len(g) > 1))]
    # A group's trunk and branches take one slot and run one after the other, which spends no
    # slot idle while the trunk boots; slots no other run wants go to the branches.
    spare = max(1, args.jobs // max(1, sum(len(g) for g in groups.values() if g not in branching) + len(branching)))
    for group in groups.values():
        if group in branching:
            n = min(len(group), spare)
            # the emulated time of the trunk and of every branch after its point
            work = max(branch_point(p) for p in group) + sum(p["seconds"] - branch_point(p) for p in group)
            tasks.append((work, n, lambda g=group, n=n: run_group(g, args, n, v)))
        else:
            tasks.extend((p["seconds"], 1, lambda p=p: [run_proof(p, args, v)]) for p in group)
    return tasks


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", nargs="*", help="device ids, families or vendors (shell patterns; device/name selects one proof)")
    ap.add_argument("--soc", action="append", help="only devices on this SoC (esp32, esp32s3, ...); repeatable")
    ap.add_argument("--name", action="append", help="only proofs of this name (pattern); repeatable")
    ap.add_argument("-j", "--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2), help="runs at a time (default: cores / 2)")
    ap.add_argument("--bin", type=pathlib.Path, default=None, help="the m5emu binary")
    ap.add_argument("--out", default=str(ROOT / "target/regress"), help="where screenshots and logs go")
    ap.add_argument("--timeout", type=float, default=900, help="wall seconds a run may take (default 900)")
    ap.add_argument("--update", action="store_true", help="write the goldens of the selected proofs from this run (those that pass otherwise)")
    ap.add_argument("--strict", action="store_true", help="a proof whose firmware is missing, or whose firmware complains of something unexplained, fails")
    ap.add_argument("--list", action="store_true", help="list the selected proofs and their firmware, and exit")
    ap.add_argument("--blind", action="store_true", help="list the selected proofs whose golden is the same mirrored, upside down, turned, "
                    "shifted or with red and blue swapped, so that they do not prove it, and exit")
    ap.add_argument("--branch", choices=("auto", "always", "never"), default="auto",
                    help="boot a firmware's proofs once and branch them (auto: where it has more than one; always; never)")
    ap.add_argument("--snapshots", metavar="DIR", help="keep each firmware's boot as a snapshot in DIR and start from it when this binary has saved it")
    ap.add_argument("--coverage", action="store_true", help=f"write what the passing proofs reached into {COVERAGE.relative_to(ROOT)}")
    ap.add_argument("--mutate", metavar="KIND", help="run with this m5emu --mutate fault: the proofs that notice it fail")
    ap.add_argument("--twice", nargs="?", const="same", metavar="MODE",
                    help="run every proof again and compare the runs byte for byte: same, branch, snapshot, env:NAME=VALUE, or several joined by +")
    ap.add_argument("--points", type=int, default=1, help="with --twice snapshot: random snapshot times per proof (default 1)")
    ap.add_argument("--twice-seed", default="1", help="with --twice snapshot: the seed of the random times (default 1)")
    args = ap.parse_args()
    if args.blind and args.update:
        sys.exit("--blind runs nothing: not with --update")
    if args.coverage and (args.snapshots or args.mutate or args.twice):
        sys.exit("--coverage needs whole runs: not with --snapshots, --mutate or --twice")
    if args.twice and (args.update or args.snapshots):
        sys.exit("--twice compares runs: not with --update or --snapshots")

    chosen = select(list(proofs()), args)
    if not chosen:
        sys.exit("no proof matches")
    if args.list:
        for p in chosen:
            have = "" if image_path(p["vendor"], p["family"], p["file"], p["format"]).exists() else "  (firmware missing)"
            print(f"{p['device']:32} {p['name']:16} {p['seconds']:>5}s  {p['firmware']}{have}")
        return
    if args.blind:
        found = [(p, GOLDEN / p["device"] / f"{p['name']}.png") for p in chosen if p.get("screen", True)]
        found = [(p, blind_to(read_png(golden), p)) for p, golden in found if golden.exists()]
        for p, names in found:
            if names:
                print(f"{p['device']}/{p['name']}: {', '.join(names)}")
        print("\n" + "\n".join(blindness([(p["device"], names) for p, names in found])))
        return
    args.bin = args.bin or find_bin()
    if not args.bin or not args.bin.exists():
        sys.exit("no m5emu binary: cargo build --profile fast -p m5emu, or --bin PATH")
    passes, first = variants(args)
    # the passes interleaved, so that both runs of a proof meet a different load on the host
    tasks = sorted(((w, n, job) for v in passes for w, n, job in tasks_of(chosen, args, v)), key=lambda t: -t[0])
    print(f"{len(chosen)} proofs{' x ' + str(len(passes)) + ' passes (--twice ' + args.twice + ')' if first else ''}, {args.jobs} at a time, with {args.bin}", flush=True)
    start = time.monotonic()
    results = []
    tokens = Tokens(args.jobs)

    def run(n, job):
        tokens.take(n)
        try:
            return job()
        finally:
            tokens.give(n)

    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        # the longest runs first, so that the pool ends together
        futures = [pool.submit(run, n, job) for _, n, job in tasks]
        for f in concurrent.futures.as_completed(futures):
            for r in f.result():
                results.append(r)
                tag = f"[{r['variant']}] " if first else ""
                print(f"  {r['status']:7} {tag}{r['device']}/{r['name']} ({r['wall']:.0f} s{', branched' if r['branched'] else ''}{', from a snapshot' if r['snapshot'] else ''}{', scrolled' if r.get('scrolled') else ''}){'  ' + r['why'] if r['why'] else ''}", flush=True)
    for r in results:
        r["_out"] = next(v.out for v in passes if v.label == r["variant"]) / r["device"]
    for r in results:
        r["_out"] = next(v.out for v in passes if v.label == r["variant"]) / r["device"]
    results.sort(key=lambda r: (r["vendor"], r["device"], r["name"], r["variant"]))
    wd = max(len(r["device"]) for r in results)
    wf = min(48, max(len(f"{r['name']}: {r['firmware']}") for r in results))
    print(f"\n{'device':{wd}}  {'proof: firmware':{wf}}  {'result':7}  {'wall s':>6}  {'emu s':>5}  {'MIPS':>5}  {'resets':>6}  why")
    for r in results:
        fw = f"{r['name']}: {r['firmware']}" + (f" [{r['variant']}]" if first else "")
        print(f"{r['device']:{wd}}  {fw[:wf]:{wf}}  {r['status']:7}  {r['wall']:6.1f}  {r['emulated']:5.1f}  {r['mips']:5.0f}  {r['resets']:6}  {r['why']}")
    counts = {s: sum(1 for r in results if r["status"] == s) for s in ("pass", "FAIL", "missing")}
    # for tools: every result of this run
    (pathlib.Path(args.out) / "results.json").write_text(json.dumps(
        [{k: r[k] for k in ("device", "name", "soc", "status", "why", "wall", "emulated", "resets", "variant")} for r in results], indent=1) + "\n")
    kinds = {}
    for r in results:
        for c in r.get("complaints", []):
            kinds.setdefault(complaints.alike(c), []).append(f"{r['device']}/{r['name']}")
    if kinds:
        print(f"\n{len(kinds)} complaints not explained in {complaints.LIST.relative_to(ROOT)}:")
        for c, where in sorted(kinds.items(), key=lambda x: -len(x[1])):
            print(f"  {len(where):4}  {c}  [{where[0]}]")
    if blind := blindness([(r["device"], r["blind"]) for r in results if "blind" in r]):
        print("\nwhat these proofs do not tell (--blind lists them):\n  " + "\n  ".join(blind))
    print(f"\n{counts['pass']} passed, {counts['FAIL']} failed, {counts['missing']} skipped (firmware missing); "
          f"{time.monotonic() - start:.0f} s wall, {sum(r['wall'] for r in results):.0f} s of runs"
          + ("; goldens updated" if args.update else ""))
    if args.coverage:
        kept = write_coverage(results, args.out)
        print(f"wrote {COVERAGE.relative_to(ROOT)}" + (f"; kept the old coverage of {len(kept)} proofs that did not pass: {', '.join(kept)}" if kept else ""))
    differ = 0
    if first:
        by = {(r["device"], r["name"], r["variant"]): r for r in results}
        same = skipped = 0
        for p in chosen:
            a = by.get((p["device"], p["name"], first.label))
            for v in passes[1:]:
                b = by.get((p["device"], p["name"], v.label))
                if not a or not b or "missing" in (a["status"], b["status"]):
                    continue
                if b.get("code") == "no snapshot":
                    skipped += 1
                    continue
                found = differences(a, b, v)
                if found:
                    differ += 1
                    print(f"  DIFFERS {p['device']}/{p['name']} [{v.label}]: {'; '.join(found)}")
                else:
                    same += 1
        print(f"--twice {args.twice}: {same} identical, {differ} different{f', {skipped} not snapshot-able' if skipped else ''}"
              f" (files in {first.out} and beside it)")
    sys.exit(1 if counts["FAIL"] or differ else 0)


if __name__ == "__main__":
    main()
