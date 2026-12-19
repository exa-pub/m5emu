#!/usr/bin/env python3
"""The unmodelled-register census: every proof of scripts/regress.py run with `--log-periph`, and
the registers no model handles ranked per SoC by how many proofs touch them, written to
docs/audit/census.md. `--log-periph` reports the first read and the first write of each register
of a block nothing models and of each offset a modelled device sends to its fallback storage
("in model"); each register is named and classed from the SoC's register description
(crates/soc/<soc>/src/regspec.txt, scripts/regtruth.py).

    python3 scripts/census.py run -j 4             # run the proofs (regress.py's arguments follow)
    python3 scripts/census.py report               # rank what the last run logged
    python3 scripts/census.py report --top 50

`run` puts a wrapper around the m5emu binary that adds --log-periph and keeps each process's
stderr (a branched run's boot, which regress.py does not keep) under target/census/, and the
proofs' logs under target/census/out/. Needs Python 3.11 or later.
"""
import argparse
import collections
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "target/census"
TOUCH = re.compile(r"^\[periph-touch\] ([RW]) (0x[0-9a-f]+)$", re.M)
LINE = re.compile(r"^\[periph\] ([RW]) (\S+)\+0x([0-9a-f]+) \((0x[0-9a-f]+)\) (?:->|=) (0x[0-9a-f]+) (in model )?pc=(0x[0-9a-f]+)", re.M)
SOCS = ["esp32", "esp32s3", "esp32c3", "esp32c5", "esp32c6", "esp32p4", "esp32s31"]


def newest_bin():
    cands = [ROOT / "target/fast/m5emu", ROOT / "target/release/m5emu"]
    tdir = os.environ.get("CARGO_TARGET_DIR")
    if tdir:
        cands += [pathlib.Path(tdir) / "fast/m5emu", pathlib.Path(tdir) / "release/m5emu"]
    cands = [c for c in cands if c.exists()]
    return max(cands, key=lambda c: c.stat().st_mtime) if cands else None


def run(rest):
    WORK.mkdir(parents=True, exist_ok=True)
    trunks = WORK / "trunks"
    trunks.mkdir(exist_ok=True)
    for f in trunks.glob("*.err"):
        f.unlink()
    binary = None
    if "--bin" in rest:
        i = rest.index("--bin")
        binary = pathlib.Path(rest[i + 1]).resolve()
        del rest[i:i + 2]
    binary = binary or newest_bin()
    if not binary:
        sys.exit("no m5emu binary: build one or pass --bin")
    wrapper = WORK / "m5emu-census"
    wrapper.write_text(
        "#!/bin/sh\n"
        f"f={shlex.quote(str(trunks))}/$$.err\n"
        "printf '%s\\n' \"$*\" > \"$f\"\n"
        f"exec {shlex.quote(str(binary))} --log-periph-touch \"$@\" 2> >(tee -a \"$f\" >&2)\n".replace("#!/bin/sh", "#!/bin/bash"))
    wrapper.chmod(0o755)
    cmd = [sys.executable, str(ROOT / "scripts/regress.py"), "--bin", str(wrapper), "--out", str(WORK / "out")] + rest
    print("$", " ".join(cmd), flush=True)
    return subprocess.call(cmd)


def regspec(soc):
    out = {}
    path = ROOT / "crates/soc" / soc / "src/regspec.txt"
    for line in path.read_text().splitlines():
        if line.startswith("#") or not line.strip():
            continue
        a, reset, rw, ro, wo, vol, name = line.split(None, 6)
        out[int(a, 16)] = dict(reset=int(reset, 16), rw=int(rw, 16), ro=int(ro, 16), wo=int(wo, 16), vol=int(vol, 16), name=name)
    return out


def klass(spec):
    """What fallback storage does to the register, by its description."""
    if spec is None:
        return "undescribed"
    if spec["vol"]:
        return "hardware-changed bits"
    if spec["ro"] and not spec["rw"]:
        return "read-only"
    if spec["ro"]:
        return "mixed read-only"
    if spec["wo"] and not spec["rw"]:
        return "write-only"
    return "read-write"


def device_soc():
    """{device id: soc} from the proofs regress.py knows."""
    sys.path.insert(0, str(ROOT / "scripts"))
    import regress
    return {p["device"]: p["soc"] for p in regress.proofs()}


def collect():
    """{soc: {(addr, block, off, in_model): {"proofs": set, "R": bool, "W": bool, "values": set}}}"""
    trunks = {}
    for f in (WORK / "trunks").glob("*.err"):
        text = f.read_text(errors="replace")
        argv, _, body = text.partition("\n")
        m = re.search(r"--branches (\S+)", argv)
        if m:
            trunks[m.group(1)] = body
    socs = device_soc()
    table = collections.defaultdict(dict)
    touched = collections.defaultdict(lambda: collections.defaultdict(set))
    n_proofs = collections.Counter()
    for log in sorted((WORK / "out").glob("*/*.log")):
        device, name = log.parent.name, log.stem
        text = log.read_text(errors="replace")
        m = re.search(r"--branches (\S+)", text.partition("\n")[0])
        if m and m.group(1) in trunks:
            text += trunks[m.group(1)]
        soc = socs.get(device, "?")
        n_proofs[soc] += 1
        proof = f"{device}/{name}"
        for rw, addr in TOUCH.findall(text):
            touched[soc][(int(addr, 16), rw)].add(proof)
        for rw, block, off, addr, val, in_model, pc in LINE.findall(text):
            a = int(addr, 16)
            k = (a, block, int(off, 16), bool(in_model))
            e = table[soc].setdefault(k, {"proofs": set(), "R": False, "W": False, "values": set()})
            e["proofs"].add(proof)
            e[rw] = True
            if rw == "R":
                e["values"].add(val)
    return table, n_proofs, touched


def report(top):
    table, n_proofs, touched = collect()
    lines = [
        "# Unmodelled-register census",
        "",
        "Generated by `python3 scripts/census.py report` from a run of every proof with `--log-periph`",
        "(`scripts/census.py run`): per SoC, the registers that no model handles, ranked by how many proofs",
        "touch them. *Block* is a block without a model; *in model* an offset a modelled device sends to",
        "its fallback storage. Names and classes come from the SoC's register description",
        "(`crates/soc/<soc>/src/regspec.txt`): fallback storage answers a register with its reset value until",
        "written and keeps read-only bits at reset (`esp_periph::mmio`), which is faithful for *read-write*",
        "registers; *read-only* and *hardware-changed* registers are where firmware can wait for something",
        "nothing models. The status column is kept by hand in [census-status.md](census-status.md).",
        "",
    ]
    data = {}
    for soc in SOCS:
        if soc not in table:
            continue
        spec = regspec(soc)
        # by proofs, then what can steer firmware first: a read of a register whose value is not
        # what was written (read-only, hardware-changed, undescribed), then other reads, then writes
        def weight(k, e):
            c = klass(spec.get(k[0] & ~3))
            return 0 if e["R"] and c in ("read-only", "mixed read-only", "hardware-changed bits", "undescribed") else 1 if e["R"] else 2
        rows = sorted(table[soc].items(), key=lambda kv: (-len(kv[1]["proofs"]), weight(*kv), kv[0][0]))
        lines += [f"## {soc}", "", f"{n_proofs[soc]} proofs, {len(rows)} registers.", "",
                  "| Proofs | Address | Register | Where | Access | Class | Values read |", "| ---: | --- | --- | --- | --- | --- | --- |"]
        data[soc] = {}
        for (a, block, off, in_model), e in rows[:top]:
            s = spec.get(a & ~3)
            name = s["name"] if s else f"{block}+0x{off:03x}"
            vals = sorted(e["values"], key=lambda v: int(v, 16))
            vtxt = ", ".join(vals[:3]) + (f" (+{len(vals) - 3})" if len(vals) > 3 else "")
            acc = ("R" if e["R"] else "") + ("W" if e["W"] else "")
            lines.append(f"| {len(e['proofs'])} | `{a:08x}` | {name} | {'in model' if in_model else 'block'} | {acc} | {klass(s)} | {vtxt} |")
        for (a, block, off, in_model), e in rows:
            # address: proofs, R/W, in model (m) or block (b)
            data[soc][f"{a:08x}"] = f"{len(e['proofs'])} {'R' if e['R'] else ''}{'W' if e['W'] else ''} {'m' if in_model else 'b'}"
        lines.append("")
    out = ROOT / "docs/audit/census.md"
    out.write_text("\n".join(lines))
    # how many proofs read each register a register-truth difference is kept for
    known = {soc: {line.split()[0] for line in (ROOT / "crates/soc" / soc / "tests/regtruth.known").read_text().splitlines() if line and not line.startswith("#")}
             for soc in SOCS if (ROOT / "crates/soc" / soc / "tests/regtruth.known").exists()}
    reads = {soc: {f"{a:08x}": len(p) for (a, rw), p in sorted(t.items()) if rw == "R" and f"{a:08x}" in known.get(soc, ())} for soc, t in touched.items()}
    (ROOT / "docs/audit/census.json").write_text(json.dumps({"proofs": dict(n_proofs), "unmodelled": data, "read_by": reads}, sort_keys=True, separators=(",", ":")).replace('},"', '},\n"') + "\n")
    print(f"{out.relative_to(ROOT)}: {sum(len(v) for v in data.values())} registers over {sum(n_proofs.values())} proofs")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("what", choices=["run", "report"])
    ap.add_argument("--top", type=int, default=50, help="registers per SoC in the table (default 50)")
    args, rest = ap.parse_known_args()
    if args.what == "run":
        sys.exit(run(rest))
    report(args.top)


if __name__ == "__main__":
    main()
