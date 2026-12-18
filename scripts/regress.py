#!/usr/bin/env python3
"""Run every device's proofs: the firmware runs that show a device works, as its firmware.toml
lists them (`[[firmware.proof]]`, described in devices/README.md), headless and in parallel,
and compare each run with its expected result: a small picture of the screen in
tests/golden/<device>/<name>.png and the console lines it must print.

    python3 scripts/regress.py                     # every proof
    python3 scripts/regress.py core2 cores3        # proofs of these devices, families or vendors
    python3 scripts/regress.py --soc esp32s3 -j 2  # by SoC, two runs at a time
    python3 scripts/regress.py --update core2-v1.3 # write the goldens of these proofs anew
    python3 scripts/regress.py --list              # what would run

The firmware is looked for in $M5EMU_FIRMWARE_DIR (default firmware/) as
<vendor>/<family>/<file>, where scripts/fetch-firmware.sh puts it; a zip archive is run as the
.bin unpacked beside it. A proof whose firmware is missing is reported and skipped (--strict
makes it a failure). The emulator is target/fast/m5emu or target/release/m5emu, whichever is
newer, unless --bin names one. Every run starts from the same seed and epoch without access to
the host's network, so that it repeats. Its screenshot and console go to --out (default
target/regress/<device>/). Exits non-zero when a proof fails.

Proofs of the same firmware on the same device (and with the same options) boot once: m5emu
runs them as branches of one run (`--branches`), forked from it just before each proof's first
scripted input or its end, or at its `boot` time; each branch repeats its own uninterrupted run
exactly (docs/snapshots.md). --branch never runs every proof on its own, --branch always
branches even a firmware's only proof (to check the branches against the goldens).

--snapshots DIR keeps each firmware's boot as a snapshot file (`--save-snapshot`), named by the
m5emu binary, the firmware and the options: a later run of the same binary loads it
(`--load-snapshot`) and emulates only what comes after. A proof's log is then its run's log
followed by that of the boot. Another binary never loads it; old files are not removed.

Needs Python 3.11 or later (tomllib); nothing outside the standard library.
"""
import argparse
import concurrent.futures
import fnmatch
import hashlib
import json
import os
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "tests/golden"
THUMB = 96            # the longer side of a golden picture, in pixels
TOLERANCE = 8.0       # mean difference allowed per channel (0..255) between the pictures
PIXELS = 0.08         # share of the picture's pixels allowed to differ by more than DIFF
DIFF = 64             # what counts as a differing pixel (largest channel difference)
SEED = "1"
EPOCH = "1767225600"  # 2026-01-01 00:00:00 UTC
PROOF_FIELDS = {"device", "name", "seconds", "boot", "script", "args", "coprocessor", "elf", "console", "absent",
                "screen", "tolerance", "pixels", "notes"}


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
            for key in ("console", "absent", "args"):
                if not all(isinstance(s, str) for s in p.get(key, [])):
                    errors.append(f"{where}: {key} must be a list of strings")
            if "coprocessor" in p and p["coprocessor"] not in {f.get("file") or f.get("url", "").rsplit("/", 1)[-1] for f in firmware}:
                errors.append(f"{where}: coprocessor {p['coprocessor']} is not a file of this firmware.toml")
            if p.get("screen", True) and not (GOLDEN / dev / f"{p.get('name')}.png").exists():
                errors.append(f"{where}: no golden tests/golden/{dev}/{p.get('name')}.png (python3 scripts/regress.py --update {dev})")
            if not p.get("screen", True) and not p.get("console"):
                errors.append(f"{where} checks nothing: no screen and no console lines")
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


def base_cmd(args, device):
    return [str(args.bin), "--device", device, "--no-web", "--fast", "--seed", SEED, "--epoch", EPOCH, "--no-internet"]


def check(p, args, log, code, out, r):
    """Judge a finished run by its log, exit code and screenshot; returns the result."""
    shot = out / f"{p['name']}.png"
    m = re.search(r"\[emu\] ([\d.]+) s emulated, (\d+) instructions", log)
    if m and r["wall"] > 0:
        r["emulated"], r["mips"] = float(m.group(1)), int(m.group(2)) / r["wall"] / 1e6
    problems = []
    if code != 0:
        problems.append(f"exit {code}")
    missing = [s for s in p.get("console", []) if s not in log]
    if missing:
        problems.append("console lacks " + ", ".join(repr(s) for s in missing))
    present = [s for s in p.get("absent", []) if s in log]
    if present:
        problems.append("console has " + ", ".join(repr(s) for s in present))
    if p.get("screen", True) and code != "timeout":
        golden = GOLDEN / p["device"] / f"{p['name']}.png"
        if not shot.exists():
            problems.append("no screenshot")
        elif args.update:
            # a run that failed otherwise does not become the expected picture
            if not problems:
                write_png(golden, *thumbnail(*read_png(shot)))
        elif not golden.exists():
            problems.append(f"no golden (--update writes {golden.relative_to(ROOT)})")
        else:
            got = thumbnail(*read_png(shot))
            write_png(out / f"{p['name']}.thumb.png", *got)
            diff = compare(got, read_png(golden))
            tol, pix = p.get("tolerance", TOLERANCE), p.get("pixels", PIXELS)
            if diff is None:
                problems.append(f"screen is {got[0]}x{got[1]}, golden is not")
            elif diff[0] > tol or diff[1] > pix:
                problems.append(f"screen differs: mean {diff[0]:.1f} (max {tol}), {diff[1]:.1%} of pixels (max {pix:.0%})")
            r["diff"] = diff
    if problems:
        r["status"], r["why"] = "FAIL", "; ".join(problems)
    return r


def prepare(p, args):
    """The result record of a proof and its output directory, with last run's files gone."""
    r = dict(p, status="pass", why="", wall=0.0, emulated=0.0, mips=0.0, branched=False, snapshot=False)
    out = pathlib.Path(args.out) / p["device"]
    out.mkdir(parents=True, exist_ok=True)
    (out / f"{p['name']}.png").unlink(missing_ok=True)
    return r, out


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
    log = snap.with_suffix(".log")
    with LOCKS_LOCK:
        lock = LOCKS.setdefault(key, threading.Lock())
    with lock:
        if snap.exists() and log.exists():
            return snap, log.read_text(), 0.0
        snap.parent.mkdir(parents=True, exist_ok=True)
        cmd = base_cmd(args, group[0]["device"]) + ["--seconds", str(at), "--save-snapshot", f"{at}:{snap}"] + images
        start = time.monotonic()
        try:
            proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout, cwd=ROOT)
        except subprocess.TimeoutExpired:
            return None
        text = proc.stdout.decode(errors="replace") + proc.stderr.decode(errors="replace")
        if proc.returncode != 0 or not snap.exists():
            print(f"  (no snapshot of {group[0]['device']}: {text.strip()[-200:]})", flush=True)
            return None
        log.write_text(f"$ {' '.join(cmd)}\n{text}")
        return snap, log.read_text(), time.monotonic() - start


def unrated(r):
    """A run from a snapshot emulated less than its log's totals say: no rate for it."""
    if r.get("snapshot"):
        r["mips"] = 0.0
    return r


def run_proof(p, args):
    """Run one proof on its own; returns the proof with its result."""
    r, out = prepare(p, args)
    images, why = image_args(p)
    if images is None:
        return dict(r, status="FAIL" if args.strict else "missing", why=why)
    booted = boot_snapshot([p], args)
    cmd = base_cmd(args, p["device"]) + ["--seconds", str(p["seconds"])]
    if booted:
        cmd += ["--load-snapshot", str(booted[0])]
    if p.get("screen", True):
        cmd += ["--screenshot", str(out / f"{p['name']}.png")]
    script = None
    if p.get("script"):
        script = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
        script.write(p["script"])
        script.close()
        cmd += ["--script", script.name]
    cmd += images
    start = time.monotonic()
    try:
        proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout, cwd=ROOT)
        log = proc.stdout.decode(errors="replace") + proc.stderr.decode(errors="replace")
        code = proc.returncode
    except subprocess.TimeoutExpired as e:
        log = (e.stdout or b"").decode(errors="replace") + (e.stderr or b"").decode(errors="replace")
        code = "timeout"
    finally:
        if script:
            os.unlink(script.name)
    r["wall"] = time.monotonic() - start + (booted[2] if booted else 0.0)
    if booted:
        log += f"\n# the boot, from {booted[0].name}:\n{booted[1]}"
        r["snapshot"] = True
    (out / f"{p['name']}.log").write_text(f"$ {' '.join(cmd)}\n{log}")
    return unrated(check(p, args, log, code, out, r))


def branch_point(p):
    """Where a proof leaves the boot it shares: its `boot`, else its first scripted input or its end."""
    if "boot" in p:
        return p["boot"]
    times = [float(m.group(1)) for m in re.finditer(r"^\s*(\d+(?:\.\d*)?)\s", p.get("script", ""), re.M)]
    return min(times + [p["seconds"]])


def run_group(group, args, jobs):
    """Run the proofs of one firmware as branches of one m5emu run (`--branches`): the boot is
    emulated once, and each proof is forked from it. Returns their results."""
    results, ready = [], []
    for p in group:
        r, out = prepare(p, args)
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
            spec = {"name": p["name"], "seconds": p["seconds"], "stdout": str(tmp / f"{k}.out"), "stderr": str(tmp / f"{k}.err")}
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
        cmd = base_cmd(args, ready[0][0]["device"]) + ["--branches", str(tmp / "branches"), "--branch-jobs", str(jobs)] + image_args(ready[0][0])[0]
        if booted:
            cmd += ["--load-snapshot", str(booted[0])]
        start, started = time.monotonic(), time.time()
        try:
            proc = subprocess.run(cmd, capture_output=True, timeout=args.timeout * len(ready), cwd=ROOT)
            trunk, status = proc.stderr.decode(errors="replace"), proc.returncode
        except subprocess.TimeoutExpired as e:
            trunk, status = (e.stderr or b"").decode(errors="replace"), "timeout"
        wall = time.monotonic() - start
        exits = dict(re.findall(r"^\[branch\] (.+?): (exit \d+|signal \d+)$", trunk, re.M))
        for k, (p, r, out) in enumerate(ready):
            logs = [tmp / f"{k}.out", tmp / f"{k}.err"]
            # as bytes: the console's \r\n must reach the checks as a single run's pipe gives it
            log = "".join(f.read_bytes().decode(errors="replace") for f in logs if f.exists())
            how = exits.get(p["name"])
            code = 0 if how == "exit 0" else int(how.split()[1]) if how and how.startswith("exit") else (status if status == "timeout" else how or "no branch")
            # the wall time of a branch: from the trunk's start until its output was last written
            ends = [f.stat().st_mtime for f in logs if f.exists()]
            r.update(branched=True, wall=(max(ends) - started if ends else wall) + (booted[2] if booted else 0.0))
            if booted:
                log += f"\n# the boot, from {booted[0].name}:\n{booted[1]}"
                r["snapshot"] = True
            (out / f"{p['name']}.log").write_text(f"$ {' '.join(cmd)}\n# branch {p['name']}{' (trunk: ' + trunk.strip()[-300:] + ')' if code != 0 else ''}\n{log}")
            results.append(unrated(check(p, args, log, code, out, r)))
    return results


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


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", nargs="*", help="device ids, families or vendors (shell patterns; device/name selects one proof)")
    ap.add_argument("--soc", action="append", help="only devices on this SoC (esp32, esp32s3, ...); repeatable")
    ap.add_argument("--name", action="append", help="only proofs of this name (pattern); repeatable")
    ap.add_argument("-j", "--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2), help="runs at a time (default: cores / 2)")
    ap.add_argument("--bin", type=pathlib.Path, default=None, help="the m5emu binary")
    ap.add_argument("--out", default=str(ROOT / "target/regress"), help="where screenshots and logs go")
    ap.add_argument("--timeout", type=float, default=900, help="wall seconds a run may take (default 900)")
    ap.add_argument("--update", action="store_true", help="write the goldens of the selected proofs from this run (those that pass otherwise)")
    ap.add_argument("--strict", action="store_true", help="a proof whose firmware is missing fails")
    ap.add_argument("--list", action="store_true", help="list the selected proofs and their firmware, and exit")
    ap.add_argument("--branch", choices=("auto", "always", "never"), default="auto",
                    help="boot a firmware's proofs once and branch them (auto: where it has more than one; always; never)")
    ap.add_argument("--snapshots", metavar="DIR", help="keep each firmware's boot as a snapshot in DIR and start from it when this binary has saved it")
    args = ap.parse_args()

    chosen = select(list(proofs()), args)
    if not chosen:
        sys.exit("no proof matches")
    if args.list:
        for p in chosen:
            have = "" if image_path(p["vendor"], p["family"], p["file"], p["format"]).exists() else "  (firmware missing)"
            print(f"{p['device']:32} {p['name']:16} {p['seconds']:>5}s  {p['firmware']}{have}")
        return
    args.bin = args.bin or find_bin()
    if not args.bin or not args.bin.exists():
        sys.exit("no m5emu binary: cargo build --profile fast -p m5emu, or --bin PATH")
    groups = {}
    for p in chosen:
        groups.setdefault(group_key(p), []).append(p)
    tasks = []
    branching = [g for g in groups.values() if args.branch == "always" or (args.branch == "auto" and len(g) > 1)]
    # A group's trunk and branches take one slot and run one after the other, which spends no
    # slot idle while the trunk boots; slots no other run wants go to the branches.
    spare = max(1, args.jobs // max(1, sum(len(g) for g in groups.values() if g not in branching) + len(branching)))
    for group in groups.values():
        if group in branching:
            n = min(len(group), spare)
            # the emulated time of the trunk and of every branch after its point
            work = max(branch_point(p) for p in group) + sum(p["seconds"] - branch_point(p) for p in group)
            tasks.append((work, n, lambda g=group, n=n: run_group(g, args, n)))
        else:
            tasks.extend((p["seconds"], 1, lambda p=p: [run_proof(p, args)]) for p in group)
    branched = sum(len(g) for g in branching)
    print(f"{len(chosen)} proofs ({branched} of them branched from a shared boot), {args.jobs} at a time, with {args.bin}", flush=True)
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
        futures = [pool.submit(run, n, job) for _, n, job in sorted(tasks, key=lambda t: -t[0])]
        for f in concurrent.futures.as_completed(futures):
            for r in f.result():
                results.append(r)
                print(f"  {r['status']:7} {r['device']}/{r['name']} ({r['wall']:.0f} s{', branched' if r['branched'] else ''}{', from a snapshot' if r['snapshot'] else ''}){'  ' + r['why'] if r['why'] else ''}", flush=True)
    results.sort(key=lambda r: (r["vendor"], r["device"], r["name"]))
    wd = max(len(r["device"]) for r in results)
    wf = min(48, max(len(f"{r['name']}: {r['firmware']}") for r in results))
    print(f"\n{'device':{wd}}  {'proof: firmware':{wf}}  {'result':7}  {'wall s':>6}  {'emu s':>5}  {'MIPS':>5}  why")
    for r in results:
        fw = f"{r['name']}: {r['firmware']}"
        print(f"{r['device']:{wd}}  {fw[:wf]:{wf}}  {r['status']:7}  {r['wall']:6.1f}  {r['emulated']:5.1f}  {r['mips']:5.0f}  {r['why']}")
    counts = {s: sum(1 for r in results if r["status"] == s) for s in ("pass", "FAIL", "missing")}
    print(f"\n{counts['pass']} passed, {counts['FAIL']} failed, {counts['missing']} skipped (firmware missing); "
          f"{time.monotonic() - start:.0f} s wall, {sum(r['wall'] for r in results):.0f} s of runs"
          + ("; goldens updated" if args.update else ""))
    sys.exit(1 if counts["FAIL"] else 0)


if __name__ == "__main__":
    main()
