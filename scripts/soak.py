#!/usr/bin/env python3
"""Long runs of proofs, watching the emulator's memory: each named proof runs as regress.py runs
it (same seed, epoch, script and options), but for --minutes of emulated time, while its
resident set size (VmRSS) is sampled. A model that keeps something per event without bound
shows as growth over the second half of the run.

    python3 scripts/soak.py core2-v1.3/uplink cores3/xiaozhi --minutes 10 -j 2

Prints, per run, the RSS after a tenth, half and all of the wall time, the growth over the
second half per emulated minute, and how much native code the JIT compiled (its code caches,
256 MiB per Xtensa core and 128 MiB per RISC-V core, are flushed when full, so that part is
bounded); the samples go to --out/<device>-<name>.rss (wall seconds, KiB). Linux only (/proc).
The firmware and the binary are found as regress.py finds them.
"""
import argparse
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import regress  # noqa: E402


def rss_kib(pid):
    try:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    except OSError:
        pass
    return None


def soak(p, args):
    images, why = regress.image_args(p)
    if images is None:
        return f"{p['device']}/{p['name']}: skipped, {why}"
    seconds = args.minutes * 60
    cmd = regress.base_cmd(args, p["device"]) + ["--seconds", str(seconds)]
    script = None
    if p.get("script"):
        script = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
        script.write(p["script"])
        script.close()
        cmd += ["--script", script.name]
    cmd += images
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    samples = []
    start = time.monotonic()
    with open(out / f"{p['device']}-{p['name']}.err", "wb") as err:
        proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=err, cwd=regress.ROOT)
        while proc.poll() is None:
            kib = rss_kib(proc.pid)
            if kib:
                samples.append((time.monotonic() - start, kib))
            time.sleep(args.interval)
    if script:
        os.unlink(script.name)
    (out / f"{p['device']}-{p['name']}.rss").write_text("".join(f"{t:.1f} {k}\n" for t, k in samples))
    log = (out / f"{p['device']}-{p['name']}.err").read_text(errors="replace")
    m = re.search(r"\[emu\] ([\d.]+) s emulated", log)
    emulated = float(m.group(1)) if m else 0.0
    if proc.returncode != 0 or len(samples) < 4:
        return f"{p['device']}/{p['name']}: exit {proc.returncode}, {emulated:.0f} s emulated, {len(samples)} samples"
    wall = samples[-1][0]
    at = lambda share: next(k for t, k in samples if t >= share * wall)
    tenth, half, end = at(0.1), at(0.5), samples[-1][1]
    growth = (end - half) / 1024 / max(emulated / 2 / 60, 1e-9)
    # compiled code is most of what grows: the code caches are bounded and flushed when full
    jit = re.search(r"\[emu\] jit: \d+ blocks compiled, (\d+) KiB of code, (\d+) flushes", log)
    code = f"; {int(jit.group(1)) / 1024:.0f} MiB of code compiled, {jit.group(2)} flushes" if jit else ""
    return (f"{p['device']}/{p['name']}: {emulated:.0f} s emulated in {wall:.0f} s; RSS {tenth / 1024:.0f} / {half / 1024:.0f} / "
            f"{end / 1024:.0f} MiB at a tenth / half / end; {growth:+.2f} MiB per emulated minute over the second half{code}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("what", nargs="+", help="proofs as device/name (shell patterns, as regress.py takes them)")
    ap.add_argument("--minutes", type=float, default=10, help="emulated minutes per run (default 10)")
    ap.add_argument("--interval", type=float, default=2, help="wall seconds between samples (default 2)")
    ap.add_argument("-j", "--jobs", type=int, default=2)
    ap.add_argument("--bin", type=pathlib.Path)
    ap.add_argument("--out", default=str(regress.ROOT / "target/soak"))
    args = ap.parse_args()
    args.soc = args.name = None
    chosen = regress.select(list(regress.proofs()), args)
    if not chosen:
        sys.exit("no proof matches")
    args.bin = args.bin or regress.find_bin()
    if not args.bin or not args.bin.exists():
        sys.exit("no m5emu binary: cargo build --profile fast -p m5emu, or --bin PATH")
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for line in pool.map(lambda p: soak(p, args), chosen):
            print(line, flush=True)


if __name__ == "__main__":
    main()
