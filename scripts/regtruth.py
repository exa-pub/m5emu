#!/usr/bin/env python3
"""Register truth: what every peripheral register of a SoC is at reset and what a write does to
each of its bits, from Espressif's own descriptions at pinned commits, written as the table the
SoC crates compile in (crates/soc/<soc>/src/regspec.txt).

Two sources are joined:
- the SVD files of esp-pacs (addresses, register and field names, reset values, read-only /
  write-only / read-write per field), https://github.com/esp-rs/esp-pacs at PACS_COMMIT;
- ESP-IDF's generated register headers (components/soc/<chip>/{register,include}/soc/*_reg.h)
  at IDF_COMMIT, whose field comments carry the finer access types the TRMs define: RO, R/W, WT
  (write trigger, reads 0), R/W/SC (self-clearing), R/W/SS, R/WTC/SS (set by hardware, cleared by
  a write of 1), and so on. A header's fields are matched to the SVD's by register offset, bit
  range and name; where no header field matches, the SVD's access type stands.

Every register becomes one line of the table, with its bits sorted into five classes:

    rw    read-write: a write stores, a read returns what was stored
    ro    read-only: a write leaves it as it is
    wo    write-only or write-trigger (WT, WO, WS): reads 0
    vol   changed by the hardware too (SC, SS, WTC, WTS, W1C...): its value after a write is not
          fixed by the write alone
    (none of them) reserved: reads 0

A mask after the name, sc, has the bits of vol that software sets and the hardware clears when it is done
(R/W/SC, R/W/SS/SC, R/WS/SC): drivers spin on them.

    python3 scripts/regtruth.py               # write crates/soc/*/src/regspec.txt
    python3 scripts/regtruth.py --check       # fail if a table is not what the sources give
    python3 scripts/regtruth.py --soc esp32c3 # only this SoC
    python3 scripts/regtruth.py --annotate    # give the known differences their reasons

The SoC crates' `tests/regtruth.rs` compare the models with the table (esp_periph::regcheck) and
keep the differences that stay in `tests/regtruth.known`, rewritten by
`REGTRUTH_BLESS=1 cargo test -p <soc> --test regtruth`. `--annotate` gives each entry without a
reason the first that applies: a rule of scripts/regtruth-rules.txt (`soc kind name-regex |
reason`, `*` for any soc or kind), or, for a register no proof reads (target/census/census.json
from `scripts/census.py report`), that it is not read. It also writes a summary of the reasons by
SoC and kind to target/regtruth/summary.md.

The SVDs are downloaded into $M5EMU_SVD_DIR (default target/regtruth/) at the pinned commit; the
IDF headers are read from $M5EMU_IDF_DIR (a checkout of IDF_COMMIT, sparse with components/soc is
enough) or downloaded likewise. Needs Python 3.11 or later; nothing outside the standard library.
"""
import argparse
import json
import os
import pathlib
import re
import sys
import urllib.request
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
PACS_COMMIT = "dbb9d24c9a1165e9e913a52c20c00f5eaf9b5619"   # esp-rs/esp-pacs, 2026-12-18
IDF_COMMIT = "2ef4b3a9efb42740056f535aa2ff3312f8434c38"    # espressif/esp-idf master, 2026-12
SOCS = ["esp32", "esp32s3", "esp32c3", "esp32c5", "esp32c6", "esp32p4", "esp32s31"]
# IDF header directories per chip, in order of preference (the P4 has two silicon versions; the
# SVD describes the first, which the emulated P4 boards are)
IDF_DIRS = {"esp32p4": ["register/hw_ver1/soc", "include/soc"]}
# access types the TRM gives and the header has wrong: (soc, peripheral, register, field): access
TRM_ACCESS = {
    # ESP32-C3 TRM v1.4 register 26.33: "This bit is cleared by hardware after synchronization is
    # done. (R/W/SC)"; ESP-IDF's uart_reg.h has R/W
    ("esp32c3", "UART0", "ID", "REG_UPDATE"): "R/W/SC",
    ("esp32c3", "UART1", "ID", "REG_UPDATE"): "R/W/SC",
}
CACHE = pathlib.Path(os.environ.get("M5EMU_SVD_DIR", ROOT / "target/regtruth"))


def fetch(url, dest):
    dest = pathlib.Path(dest)
    if dest.exists() and dest.stat().st_size > 0:
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(url, timeout=120) as r:
        data = r.read()
    tmp = dest.with_suffix(dest.suffix + ".part")
    tmp.write_bytes(data)
    tmp.replace(dest)
    return dest


def svd_path(soc):
    url = f"https://raw.githubusercontent.com/esp-rs/esp-pacs/{PACS_COMMIT}/{soc}/svd/{soc}.base.svd"
    return fetch(url, CACHE / PACS_COMMIT[:8] / f"{soc}.base.svd")


def idf_headers(soc):
    """Paths of the chip's *_reg.h files at IDF_COMMIT."""
    dirs = IDF_DIRS.get(soc, ["register/soc", "include/soc"])
    local = os.environ.get("M5EMU_IDF_DIR")
    if local:
        base = pathlib.Path(local) / "components/soc" / soc
        return [p for d in dirs for p in sorted((base / d).glob("*_reg.h"))]
    out = []
    listing = CACHE / IDF_COMMIT[:8] / soc / "listing.json"
    if not listing.exists():
        files = []
        for d in dirs:
            url = f"https://api.github.com/repos/espressif/esp-idf/contents/components/soc/{soc}/{d}?ref={IDF_COMMIT}"
            with urllib.request.urlopen(url, timeout=120) as r:
                files += [f"{d}/{e['name']}" for e in json.load(r) if e["name"].endswith("_reg.h")]
        listing.parent.mkdir(parents=True, exist_ok=True)
        listing.write_text(json.dumps(files))
    for f in json.loads(listing.read_text()):
        url = f"https://raw.githubusercontent.com/espressif/esp-idf/{IDF_COMMIT}/components/soc/{soc}/{f}"
        out.append(fetch(url, CACHE / IDF_COMMIT[:8] / soc / f))
    return out


# --- the SVD ---------------------------------------------------------------------------------

def num(s):
    s = s.strip().lower()
    return int(s, 16) if s.startswith("0x") else int(s, 0)


def text(e, tag, default=None):
    c = e.find(tag)
    return c.text.strip() if c is not None and c.text is not None else default


def expand_dim(e, inherited):
    """(name, offset delta) of each element of a <dim> array, or one plain element."""
    name = text(e, "name")
    dim = text(e, "dim")
    if dim is None:
        return [(name, 0)]
    n, inc = num(dim), num(text(e, "dimIncrement"))
    idx = text(e, "dimIndex")
    if idx:
        if "-" in idx and "," not in idx:
            a, b = idx.split("-")
            names = [str(i) for i in range(int(a), int(b) + 1)]
        else:
            names = idx.split(",")
    else:
        names = [str(i) for i in range(n)]
    return [(name.replace("[%s]", names[i]).replace("%s", names[i]), i * inc) for i in range(n)]


def svd_registers(path):
    """{address: register} for every register of every peripheral."""
    root = ET.parse(path).getroot()
    dev_reset = num(text(root, "resetValue", "0"))
    dev_size = num(text(root, "size", "32"))
    periphs = {text(p, "name"): p for p in root.find("peripherals")}
    regs = {}
    for pname, p in periphs.items():
        src = periphs[p.get("derivedFrom")] if p.get("derivedFrom") else p
        base = num(text(p, "baseAddress"))
        p_reset = num(text(src, "resetValue", hex(dev_reset)))
        container = src.find("registers")
        if container is None:
            continue
        for r in container.iter("register"):
            for rname, delta in expand_dim(r, None):
                off = num(text(r, "addressOffset")) + delta
                size = num(text(r, "size", hex(dev_size)))
                if size != 32:
                    continue
                reset = num(text(r, "resetValue", hex(p_reset)))
                racc = text(r, "access", "read-write")
                fields = []
                fs = r.find("fields")
                for f in (fs if fs is not None else []):
                    for fname, fdelta in expand_dim(f, None):
                        if text(f, "bitOffset") is not None:
                            lo, w = num(text(f, "bitOffset")) + fdelta, num(text(f, "bitWidth"))
                        elif text(f, "bitRange") is not None:
                            hi_, lo_ = text(f, "bitRange").strip("[]").split(":")
                            lo, w = int(lo_) + fdelta, int(hi_) - int(lo_) + 1
                        else:
                            lo, w = num(text(f, "lsb")) + fdelta, num(text(f, "msb")) - num(text(f, "lsb")) + 1
                        acc = text(f, "access", racc)
                        if text(f, "modifiedWriteValues") == "oneToClear":
                            acc = "w1c"
                        fields.append({"name": fname, "lo": lo, "w": w, "svd": acc})
                if not fields:  # a register without fields is one field of its own access
                    fields.append({"name": rname, "lo": 0, "w": 32, "svd": racc})
                addr = (base + off) & 0xffff_ffff
                regs[addr] = {"periph": pname, "name": rname, "off": off, "reset": reset, "fields": fields}
    return regs


# --- the IDF headers -------------------------------------------------------------------------

REG_RE = re.compile(r"#define\s+(\w+)_REG(?:\(\w+\))?\s+\((.*)\)\s*$")
OFF_RE = re.compile(r"\+\s*\(?\s*(0x[0-9a-fA-F]+|\d+)\s*\)?\s*$")
# new style: /** UART_RXFIFO_FULL_INT_CLR : WT; bitpos: [0]; default: 0;
# old style: /* UART_AT_CMD_CHAR_DET_INT_CLR : WO ;bitpos:[18] ;default: 1'b0 ; */
FIELD_RE = re.compile(r"/\*\*?\s*(\w+)\s*:\s*([A-Za-z/]+)\s*;\s*bitpos\s*:\s*\[(\d+)(?::(\d+))?\]")


def idf_fields(path):
    """{reg offset: [(field macro name, lo, hi, access)]} of one header."""
    out = {}
    cur = None
    for line in path.read_text(errors="replace").splitlines():
        m = REG_RE.match(line.strip())
        if m:
            o = OFF_RE.search(m.group(2))
            cur = num(o.group(1)) if o else 0
            out.setdefault(cur, [])
            continue
        m = FIELD_RE.search(line)
        if m and cur is not None:
            a, b = int(m.group(3)), int(m.group(4)) if m.group(4) else int(m.group(3))
            out[cur].append((m.group(1), min(a, b), max(a, b), m.group(2).upper()))
    return out


def same_field(macro, field):
    """Whether an IDF field macro (UART_RXFIFO_FULL_INT_CLR, GDMA_IN_RST_CH0) names an SVD field
    (RXFIFO_FULL, IN_RST): the macro carries a peripheral prefix and sometimes a channel suffix."""
    m, f = "_" + macro + "_", "_" + field + "_"
    return f in m or f.replace("_CH_", "_") in m


def match_score(periph_regs, hdr):
    """How many SVD fields of a peripheral one header describes at the same offset and bits."""
    n = 0
    for r in periph_regs:
        cands = hdr.get(r["off"])
        if not cands:
            continue
        for f in r["fields"]:
            for (name, lo, hi, _) in cands:
                if lo == f["lo"] and hi == f["lo"] + f["w"] - 1 and same_field(name, f["name"]):
                    n += 1
                    break
    return n


def join_idf(regs, headers):
    """Give each SVD field the IDF access type of the best-matching header's field."""
    by_periph = {}
    for r in regs.values():
        by_periph.setdefault(r["periph"], []).append(r)
    parsed = [(h, idf_fields(h)) for h in headers]
    chosen = {}
    for pname, prs in by_periph.items():
        total = sum(len(r["fields"]) for r in prs)
        best = max(((match_score(prs, hdr), h.name, hdr) for h, hdr in parsed), key=lambda t: t[0], default=(0, None, None))
        if best[0] * 4 >= total and best[0] > 0:  # a quarter of the fields at least
            chosen[pname] = best[1]
            hdr = best[2]
            for r in prs:
                cands = hdr.get(r["off"], [])
                for f in r["fields"]:
                    for (name, lo, hi, acc) in cands:
                        if lo == f["lo"] and hi == f["lo"] + f["w"] - 1 and same_field(name, f["name"]):
                            f["idf"] = acc
                            break
    return chosen


# --- classes ---------------------------------------------------------------------------------

def bit_class(f):
    """rw, ro, wo or vol for one field."""
    acc = f.get("idf")
    if acc:
        parts = set(acc.split("/"))
        if parts & {"SC", "SS", "WTC", "WTS", "WC", "W1C", "W1S", "W1T"} or (parts & {"WS"} and len(parts) > 1):
            return "vol"
        if acc in ("RO", "R", "HRO", "RO/SS"):
            return "ro"
        if acc in ("WT", "WO", "WS", "WOD", "W"):
            return "wo"
        if acc in ("R/W", "RW", "W/R"):
            return "rw"
        return "vol"   # anything else the TRM tables name is a mix; do not fix its value
    return {"read-only": "ro", "write-only": "wo", "read-write": "rw", "w1c": "vol",
            "writeOnce": "rw", "read-writeOnce": "rw"}.get(f["svd"], "rw")


def masks(r):
    m = {"rw": 0, "ro": 0, "wo": 0, "vol": 0, "sc": 0}
    for f in r["fields"]:
        bits = ((1 << f["w"]) - 1) << f["lo"] & 0xffff_ffff
        m[bit_class(f)] |= bits
        if f.get("idf") in ("R/W/SC", "R/W/SS/SC", "R/WS/SC"):
            m["sc"] |= bits
    # overlapping field descriptions: the most volatile wins
    m["ro"] &= ~m["vol"]
    m["rw"] &= ~(m["vol"] | m["ro"])
    m["wo"] &= ~(m["vol"] | m["ro"] | m["rw"])
    return m


def table(soc):
    regs = svd_registers(svd_path(soc))
    chosen = join_idf(regs, idf_headers(soc))
    for r in regs.values():
        for f in r["fields"]:
            f["idf"] = TRM_ACCESS.get((soc, r["periph"], r["name"], f["name"].removeprefix("UART_")), f.get("idf"))
    lines = [
        f"# Register truth of the {soc}, generated by scripts/regtruth.py: do not edit.",
        f"# SVD: https://github.com/esp-rs/esp-pacs/blob/{PACS_COMMIT}/{soc}/svd/{soc}.base.svd",
        f"# access types: https://github.com/espressif/esp-idf/tree/{IDF_COMMIT}/components/soc/{soc}",
        "# address reset rw ro wo vol name [self-clearing bits of vol] (masks of bits per class; bits in none of them are reserved)",
    ]
    for p, h in sorted(chosen.items()):
        lines.append(f"# header {p} {h}")
    for addr in sorted(regs):
        r = regs[addr]
        m = masks(r)
        defined = m["rw"] | m["ro"] | m["wo"] | m["vol"]
        reset = r["reset"] & defined
        sc = f" {m['sc']:08x}" if m["sc"] else ""
        lines.append(f"{addr:08x} {reset:08x} {m['rw']:08x} {m['ro']:08x} {m['wo']:08x} {m['vol']:08x} {r['periph']}.{r['name']}{sc}")
    return "\n".join(lines) + "\n"


def annotate(socs):
    rules = []
    path = ROOT / "scripts/regtruth-rules.txt"
    for line in path.read_text().splitlines() if path.exists() else []:
        if not line.strip() or line.startswith("#"):
            continue
        head, reason = line.split(" | ", 1)
        soc, kind, where, rx = head.split(None, 3)
        rules.append((soc, kind, where, re.compile(rx.strip() + "$"), reason.strip()))
    census = ROOT / "target/census/census.json"
    read_by = json.loads(census.read_text()).get("read_by", {}) if census.exists() else None
    summary = {}
    for soc in socs:
        known = ROOT / "crates/soc" / soc / "tests/regtruth.known"
        if not known.exists():
            continue
        out = []
        counts = {}
        kinds = summary.setdefault(soc, {})
        for line in known.read_text().splitlines():
            if line.startswith("#") or "  # " in line:
                out.append(line)
                continue
            addr, kind, where, name = line.split()[:4]
            reason = next((r for (sc, k, w, rx, r) in rules if sc in ("*", soc) and k in ("*", kind) and w in ("*", where) and rx.match(name)), None)
            if reason is None and read_by is not None and soc in read_by and addr not in read_by[soc]:
                reason = "not read by any proof (census.json of scripts/census.py)"
            counts[reason is not None] = counts.get(reason is not None, 0) + 1
            out.append(f"{line}  # {reason}" if reason else line)
        for line in out:
            if line.startswith("#"):
                continue
            _, kind, where = line.split()[:3]
            reason = line.split("  # ", 1)[1] if "  # " in line else "(none)"
            why = "class" if reason.startswith("class:") else "unread" if reason.startswith("not read") else "none" if reason == "(none)" else "reviewed"
            kinds[(kind, where, why)] = kinds.get((kind, where, why), 0) + 1
        known.write_text("\n".join(out) + "\n")
        print(f"{known.relative_to(ROOT)}: {counts.get(True, 0)} annotated, {counts.get(False, 0)} without a reason")
    if set(socs) == set(SOCS):
        lines = ["# Register truth: the differences that stay", "",
                 "Generated by `python3 scripts/regtruth.py --annotate` from `crates/soc/<soc>/tests/regtruth.known`:",
                 "per SoC, the differences between the models and their registers' descriptions",
                 "(`crates/soc/<soc>/src/regspec.txt`) that the tests keep, by kind, by where the model answered",
                 "(*in model*: the device's own code; *fallback*: its fallback storage) and by why they stay",
                 "(*class*: a rule for the whole kind in scripts/regtruth-rules.txt; *reviewed*: a rule",
                 "for the register; *unread*: no proof reads the register (census.json of scripts/census.py); *none*: open).", "",
                 "| SoC | Kind | Where | Class | Reviewed | Unread | Open |", "| --- | --- | --- | ---: | ---: | ---: | ---: |"]
        for soc in SOCS:
            rows = {}
            for (kind, where, why), n in summary.get(soc, {}).items():
                rows.setdefault((kind, where), {})[why] = n
            for (kind, where), r in sorted(rows.items()):
                lines.append(f"| {soc} | {kind} | {where} | {r.get('class', 0)} | {r.get('reviewed', 0)} | {r.get('unread', 0)} | {r.get('none', 0)} |")
        out = ROOT / "target/regtruth/summary.md"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text("\n".join(lines) + "\n")
        print(f"{out.relative_to(ROOT)}: the reasons by SoC and kind")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--soc", action="append", choices=SOCS)
    ap.add_argument("--check", action="store_true", help="fail if a table differs from what the sources give")
    ap.add_argument("--annotate", action="store_true", help="give the known differences their reasons")
    args = ap.parse_args()
    if args.annotate:
        annotate(args.soc or SOCS)
        return
    bad = 0
    for soc in args.soc or SOCS:
        out = ROOT / "crates/soc" / soc / "src/regspec.txt"
        t = table(soc)
        if args.check:
            if not out.exists() or out.read_text() != t:
                print(f"{out.relative_to(ROOT)} is not up to date", file=sys.stderr)
                bad += 1
        else:
            out.write_text(t)
            print(f"{out.relative_to(ROOT)}: {t.count(chr(10)) - 4} lines")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
