#!/usr/bin/env python3
"""Compare boards' fingerprints (`m5emu --probe`) with a baseline: the check that a family
moved from Rust to data (docs/wiring-recipe.md) behaves as before, in seconds.

    python3 scripts/wiring_probe.py core2 szpi_esp32_s3 chd-esp32s3-eye   # families or devices
    python3 scripts/wiring_probe.py all
    python3 scripts/wiring_probe.py --write all     # write the baseline instead
    python3 scripts/wiring_probe.py --kinds all     # how many devices differ in each kind of field

The binary reads every `device.toml` from `--devices` (this checkout's `devices/`) at run
time (`M5EMU_DEVICES_DIR`): a family still in Rust whose `device.toml` has a `wiring` is built
from that data, so editing the data needs no rebuild. Prints the first differences of each
device (the step, what it did, which field) and exits 1 when any device differs.
"""
import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent


def default_baseline():
    """`ai.tmp/wiring-probe/baseline` next to the main checkout's `.git`."""
    try:
        common = subprocess.run(["git", "rev-parse", "--git-common-dir"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
        main = (ROOT / common).resolve().parent
    except (OSError, subprocess.CalledProcessError):
        main = ROOT
    return main / "ai.tmp" / "wiring-probe" / "baseline"


def families(devices_dir):
    """{family directory: [device ids]} and {vendor/family: [...]} of the tree."""
    out = {}
    for toml in sorted(devices_dir.glob("*/src/*/device.toml")):
        with open(toml, "rb") as f:
            ids = [d["id"] for d in tomllib.load(f).get("device", [])]
        family, vendor = toml.parent.name, toml.parent.parent.parent.name
        out.setdefault(family, []).extend(ids)
        out[f"{vendor}/{family}"] = ids
    return out


def resolve(targets, devices_dir):
    """Device ids for families, devices or `all` (None: all)."""
    if "all" in targets:
        return None
    fam = families(devices_dir)
    ids = []
    for t in targets:
        ids.extend(fam.get(t.strip("/"), [t]))
    return list(dict.fromkeys(ids))


def probe(binary, ids, devices_dir, jobs):
    """{id: fingerprint} from the binary, `jobs` processes at once."""
    env = dict(os.environ, M5EMU_DEVICES_DIR=str(devices_dir))

    def run(chunk):
        r = subprocess.run([str(binary), "--probe", ",".join(chunk) if chunk else "all"], env=env, capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(f"{binary} --probe failed:\n{r.stderr.strip()}")
        return [json.loads(line) for line in r.stdout.splitlines() if line.strip()]

    if ids is None:
        r = subprocess.run([str(binary), "--list-devices"], env=env, capture_output=True, text=True, check=True)
        ids = [line.split()[0] for line in r.stdout.splitlines() if line.strip()]
    chunks = [ids[i::jobs] for i in range(jobs)] if len(ids) >= jobs else [ids]
    with ThreadPoolExecutor(jobs) as pool:
        return {fp["id"]: fp for part in pool.map(run, [c for c in chunks if c]) for fp in part}


def flat(value, path=""):
    """{dotted path: leaf} of a JSON value."""
    if isinstance(value, dict):
        out = {}
        for k, v in value.items():
            out.update(flat(v, f"{path}.{k}" if path else k))
        return out
    if isinstance(value, list) and value and all(isinstance(v, (dict, list)) for v in value):
        out = {}
        for i, v in enumerate(value):
            out.update(flat(v, f"{path}[{i}]"))
        return out
    return {path: value}


def short(v, n=90):
    s = json.dumps(v)
    return s if len(s) <= n else s[:n - 3] + "..."


def kinds(old, new):
    """{kind of field: an example} of the differences: a member of the structure (a panel spec's
    by its own members), the registers of a chip model at the start, and of each episode the
    fields of its first step that differs (what follows from it is not told apart)."""
    out = {}

    def note(kind, x, y):
        out.setdefault(kind, f"{short(x, 60)} -> {short(y, 60)}")

    a, b = flat(old.get("structure", {})), flat(new.get("structure", {}))
    for k in sorted(set(a) | set(b)):
        x, y = a.get(k), b.get(k)
        if x == y:
            continue
        if any(isinstance(v, str) and v.startswith("PanelSpec") for v in (x, y)):
            p, q = ({m: v.strip() for m, v in re.findall(r"(\w+): (\[[^\]]*\]|\w+\([^)]*\)|[^,}]+)", v or "")} for v in (x, y))
            for m in sorted(set(p) | set(q)):
                if p.get(m) != q.get(m):
                    note(f"panel.{m}", p.get(m), q.get(m))
        else:
            note("structure." + re.sub(r"\[\d+\]", "[]", k), x, y)
    model = {f"i2c{bus['sda']}/{bus['scl']}@{chip[0][2:]}": chip[1].split("::")[-1]
             for fp in (old, new) for bus in fp["structure"].get("i2c", []) for chip in bus["chips"]}
    for ea, eb in zip(old.get("episodes", []), new.get("episodes", [])):
        ra, rb = ea.get("registers_at_start", {}), eb.get("registers_at_start", {})
        for chip in sorted(set(ra) | set(rb)):
            if ra.get(chip) != rb.get(chip):
                note(f"registers.{model.get(chip, chip)}", ra.get(chip) and "", rb.get(chip) and "")
        la, lb = ({e["step"]: e["set"] for e in ep["log"]} for ep in (ea, eb))
        for step in sorted(set(la) | set(lb)):
            x, y = la.get(step, {}), lb.get(step, {})
            if x != y:
                for k in sorted(set(x) | set(y)):
                    if x.get(k) != y.get(k):
                        note("step." + k, x.get(k), y.get(k))
                break
    return out


def differences(old, new, limit):
    """Lines saying how fingerprint `new` differs from `old`, at most `limit` of each part."""
    lines = []
    a, b = flat(old.get("structure", {})), flat(new.get("structure", {}))
    keys = [k for k in sorted(set(a) | set(b)) if a.get(k) != b.get(k)]
    for k in keys[:limit]:
        lines.append(f"  structure {k}: {short(a.get(k))} -> {short(b.get(k))}")
    for n, (ea, eb) in enumerate(zip(old.get("episodes", []), new.get("episodes", []))):
        for part in ("registers_at_start", "registers_at_end"):
            ra, rb = ea.get(part, {}), eb.get(part, {})
            for chip in sorted(set(ra) | set(rb)):
                if ra.get(chip) != rb.get(chip):
                    x, y = ra.get(chip) or "", rb.get(chip) or ""
                    regs = [f"{i:#04x}" for i in range(256) if x[2 * i:2 * i + 2] != y[2 * i:2 * i + 2]]
                    lines.append(f"  episode {n} {part} {chip}: registers {', '.join(regs[:8])}{' ...' if len(regs) > 8 else ''} differ" if x and y else f"  episode {n} {part} {chip}: {'missing' if not y else 'new'}")
        la, lb = {e["step"]: e for e in ea["log"]}, {e["step"]: e for e in eb["log"]}
        sa, sb, before, shown = {}, {}, {}, 0
        for step in sorted(set(la) | set(lb)):
            for s, log in ((sa, la), (sb, lb)):
                if step in log:
                    s.update(log[step]["set"])
                    for k in log[step].get("unset", []):
                        s.pop(k, None)
            diff = {k: (sa.get(k), sb.get(k)) for k in sorted(set(sa) | set(sb)) if sa.get(k) != sb.get(k)}
            # a difference that only goes on is shown once, where it starts
            new = {k: v for k, v in diff.items() if before.get(k) != v}
            before = diff
            if not new:
                continue
            if shown == limit:
                lines.append(f"  episode {n}: more steps differ")
                break
            what = (lb.get(step) or la.get(step))["do"]
            lines.append(f"  episode {n} step {step} ({what}):")
            for k, (x, y) in list(new.items())[:6]:
                lines.append(f"    {k}: {short(x)} -> {short(y)}")
            shown += 1
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("targets", nargs="+", help="device ids, families (directory or vendor/directory) or all")
    ap.add_argument("--bin", default=str(ROOT / "target" / "fast" / "m5emu"))
    ap.add_argument("--devices", default=str(ROOT / "devices"), help="the devices tree whose device.toml files the binary reads")
    ap.add_argument("--baseline", default=str(default_baseline()))
    ap.add_argument("--write", action="store_true", help="write the fingerprints as the baseline")
    ap.add_argument("-j", "--jobs", type=int, default=1)
    ap.add_argument("--limit", type=int, default=5, help="differences shown per part of a device")
    ap.add_argument("--kinds", action="store_true", help="count the devices that differ by kind of field, with one of each and an example")
    a = ap.parse_args()
    devices_dir, baseline = pathlib.Path(a.devices).resolve(), pathlib.Path(a.baseline)
    got = probe(pathlib.Path(a.bin), resolve(a.targets, devices_dir), devices_dir, max(1, a.jobs))
    if a.write:
        baseline.mkdir(parents=True, exist_ok=True)
        for id_, fp in got.items():
            (baseline / f"{id_}.json").write_text(json.dumps(fp, indent=1, sort_keys=True) + "\n")
        print(f"wrote {len(got)} fingerprints to {baseline}")
        return 0
    if a.kinds:
        seen = {}
        for id_, fp in sorted(got.items()):
            path = baseline / f"{id_}.json"
            for kind, example in (kinds(json.loads(path.read_text()), fp) if path.exists() else {"no baseline": ""}).items():
                seen.setdefault(kind, []).append((id_, example))
        for kind, on in sorted(seen.items(), key=lambda k: -len(k[1])):
            print(f"{len(on):4} {kind}: {on[0][0]}: {on[0][1]}")
        return 1 if seen else 0
    failed = 0
    for id_, fp in sorted(got.items()):
        path = baseline / f"{id_}.json"
        if not path.exists():
            print(f"NEW  {id_}: no baseline ({path})")
            failed += 1
            continue
        lines = differences(json.loads(path.read_text()), fp, a.limit)
        if lines:
            failed += 1
            print(f"DIFF {id_}")
            print("\n".join(lines))
        else:
            print(f"ok   {id_}")
    print(f"{len(got) - failed} of {len(got)} as the baseline")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
