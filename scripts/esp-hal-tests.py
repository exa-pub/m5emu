#!/usr/bin/env python3
"""Run esp-hal's own on-target tests (its hil-test, which its CI runs on real chips) on the
emulator: the register sequences of Rust firmware, which ESP-IDF's tests never make. A test that
fails here is a bug of ours unless scripts/esp-hal-tests/expected.toml says why.

    python3 scripts/esp-hal-tests.py esp32s3                  # every test for the S3
    python3 scripts/esp-hal-tests.py esp32c6 gpio i2c         # the binaries whose name contains these
    python3 scripts/esp-hal-tests.py esp32p4 i2s -t 'loopback'  # the tests whose name matches
    python3 scripts/esp-hal-tests.py esp32 --list             # the tests, and run nothing

Build. The tests of the pinned commit (ESP_HAL) are built for a chip all at once by esp-hal's own
xtask, in a container made from scripts/esp-hal-tests/Dockerfile, with the dependency versions of
the Cargo.lock files beside it. The ELFs and their merged flash images stay in --cache/<commit>/<chip>/
(default target/esp-hal-tests-cache); --rebuild builds them anew.

Runs. Each test is a run of its own from power-on, as probe-rs resets the chip before each. The
emulator's debugger (m5emu --debugger) takes the place of the probe: the test asks it by
semihosting which test to run and reports its exit status there. The tests that no probe can run
(sleep) report on UART0. The boards are those of esp-hal's runners, with their connected pads:
scripts/esp-hal-tests/boards.toml.

Verdict. PASS, FAIL (its message, from semihosting or its defmt log), CRASH (the chip reset or the
core halted) or TIMEOUT (the test's own limit of emulated time, 60 s when it names none; 5 s for a
test that is listed as failing, so one that would pass later than that is not noticed). Exits
non-zero when a test not listed in expected.toml does not pass, or a listed one does; an entry with
`either = true` takes both, for a test that times what takes no time here. Logs go to --out
(default target/esp-hal-tests/<chip>/<binary>/), with results.json beside them.
"""
import argparse, json, os, re, shutil, struct, subprocess, sys, tempfile, time, tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "scripts" / "esp-hal-tests"
# main of 2026-12-24, between esp-hal 1.3.0 and the next release
ESP_HAL = "4ea7589fcc31ac4e4c3a359a088ac199695900e1"
IMAGE = "m5emu-esp-hal-tests"
FLASH = {"esp32": "4mb", "esp32c3": "4mb", "esp32p4": "16mb", "esp32s31": "16mb"}

BUILD = r"""
exec > /w/build.log 2>&1
set -e
git init -q /tmp/esp-hal && cd /tmp/esp-hal
git fetch -q --depth 1 https://github.com/esp-rs/esp-hal "$COMMIT" && git checkout -q FETCH_HEAD
cp /data/xtask.lock Cargo.lock; cp /data/hil-test.lock hil-test/Cargo.lock
cargo xtask build tests "$CHIP"
mkdir /w/out
cd "target/tests/$CHIP"
cp serial-tests.json /w/out 2>/dev/null || true
for elf in $(find . -maxdepth 1 -type f ! -name '*.json' -printf '%f\n'); do
  espflash save-image --skip-update-check --chip "$CHIP" --merge --skip-padding --flash-size "$FLASH" "$elf" "/w/out/$elf.bin"
  cp "$elf" "/w/out/$elf.elf"
done
"""


def build(chip, args):
    """The directory of a chip's built tests, or None when the build fails."""
    done = args.cache / ESP_HAL[:8] / chip
    if done.exists() and not args.rebuild: return done
    if args.no_build:
        print(f"{chip}: not in the cache"); return None
    args.cache.mkdir(parents=True, exist_ok=True)
    started = time.time()
    r = subprocess.run(["docker", "build", "-q", "-t", IMAGE, str(DATA)], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if r.returncode != 0:
        print(f"the build image failed:\n{r.stderr.strip()[-3000:]}"); return None
    with tempfile.TemporaryDirectory(dir=args.cache) as work:
        cmd = ["docker", "run", "--rm", f"--cpus={args.build_cpus}", "-v", f"{work}:/w", "-v", f"{DATA}:/data:ro",
               "-e", f"CHIP={chip}", "-e", f"COMMIT={ESP_HAL}", "-e", f"FLASH={FLASH.get(chip, '8mb')}"]
        r = subprocess.run(cmd + [IMAGE, "bash", "-c", f"({BUILD}); r=$?; chown -R {os.getuid()}:{os.getgid()} /w; exit $r"])
        if r.returncode != 0:
            kept = args.cache / f"{chip}.build.log"
            shutil.copy(Path(work, "build.log"), kept)
            print(f"{chip}: the build failed: {kept}"); return None
        shutil.rmtree(done, ignore_errors=True)
        done.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(Path(work, "out"), done)
    print(f"{chip}: built in {time.time() - started:.0f} s")
    return done


class Elf:
    """What the runner needs of a 32-bit little-endian ELF: sections, symbols, memory."""
    def __init__(self, path):
        self.data = d = path.read_bytes()
        phoff, shoff = struct.unpack_from("<II", d, 28)
        phsize, phnum, shsize, shnum, shstr = struct.unpack_from("<HHHHH", d, 42)
        self.segments = [struct.unpack_from("<IIIII", d, phoff + i * phsize) for i in range(phnum)]
        heads = [struct.unpack_from("<IIIIIIII", d, shoff + i * shsize) for i in range(shnum)]
        self.sections = [(self.text(heads[shstr][4] + h[0]), *h[1:]) for h in heads]

    def text(self, at): return self.data[at:self.data.index(b"\0", at)].decode(errors="replace")

    def symbols(self, section):
        """(name, address) of the symbols in the section of this name."""
        index = next((i for i, s in enumerate(self.sections) if s[0] == section), None)
        table = next((s for s in self.sections if s[1] == 2), None)
        if index is None or table is None: return
        names = self.sections[table[6]][4]
        for at in range(table[4], table[4] + table[5], 16):
            name, value, _, _, shndx = struct.unpack_from("<IIIHH", self.data, at)
            if shndx == index: yield self.text(names + name), value

    def section_word(self, section, address, n):
        s = next(s for s in self.sections if s[0] == section)
        return struct.unpack_from(f"<{n}I", self.data, s[4] + address - s[3])

    def memory(self, address, size):
        for kind, offset, vaddr, _, filesz in self.segments:
            if kind == 1 and vaddr <= address and address + size <= vaddr + filesz: return self.data[offset + address - vaddr:][:size]
        return b""


def tests_of(elf):
    """embedded-test's cases: symbols of .embedded_test whose name is JSON, each a (function, module path)."""
    found = []
    for name, address in elf.symbols(".embedded_test"):
        if not name.startswith("{"): continue
        case = json.loads(name)
        function, module, length = elf.section_word(".embedded_test", address, 3)
        module = elf.memory(module, length).decode(errors="replace").partition("::")[2]
        case.update(address=function, name=f"{module}::{case['name']}" if module not in ("", "tests") else case["name"])
        found.append(case)
    return sorted(found, key=lambda c: c["name"])


def rzcobs(frame):
    """The bytes of a reverse-zero-compressing COBS frame, as defmt sends them (https://crates.io/crates/rzcobs)."""
    out, data = bytearray(), iter(reversed(frame))
    try:
        for x in data:
            if x < 0x80: out += bytes(0 if x >> (6 - i) & 1 else next(data) for i in range(7))
            elif x < 0xff:
                out.append(0); out += bytes(next(data) for _ in range((x & 0x7f) + 7))
            else: out += bytes(next(data) for _ in range(134))
    except (StopIteration, RuntimeError): pass
    return bytes(reversed(out))


class Defmt:
    """The format strings of a defmt log, without their arguments: enough for a verdict. `full` asks
    defmt-print of the build image, where that is there, for the whole text."""
    # esp-log's mark, defmt's own zero, the frame
    FRAME = re.compile(rb"\xff\0\0*([^\0]+)\0")

    def __init__(self, elf, path):
        self.path = path
        self.strings = {}
        for name, address in elf.symbols(".defmt"):
            if name.startswith("{"):
                entry = json.loads(name)
                self.strings[address & 0xffff] = (entry["tag"].removeprefix("defmt_"), entry["data"])

    def frames(self, raw): return self.FRAME.findall(raw)

    def lines(self, raw):
        for frame in self.frames(raw):
            data = rzcobs(frame)
            if len(data) >= 2 and (known := self.strings.get(data[0] | data[1] << 8)): yield known

    def full(self, raw):
        cmd = ["docker", "run", "--rm", "-i", "--pull=never", "--network=none", "-v", f"{self.path}:/elf:ro", IMAGE, "defmt-print", "-e", "/elf"]
        try: r = subprocess.run(cmd, input=b"".join(f + b"\0" for f in self.frames(raw)), capture_output=True)
        except OSError: r = None
        if r is None or r.returncode != 0: return "".join(f"{tag:5} {text}\n" for tag, text in self.lines(raw))
        return r.stdout.decode(errors="replace")


# emulated seconds for a test that is known to fail: many wait for ever, and none needs longer to pass
KNOWN_LIMIT = 5
# a test that reports on UART0 says itself nothing of its limit, and its run goes on after the verdict
SERIAL_LIMIT = 20
RESET = re.compile(r"^\[emu\] chip reset, cause (\d+)", re.M)


def run(case, chip, image, defmt, out, args):
    """One test, from power-on: (result, message, seconds of wall time)."""
    base = out / re.sub(r"[^\w.-]", "_", case["name"])
    seconds = min(case.get("timeout", 60), args.timeout, KNOWN_LIMIT if case["listed"] else 60)
    cmd = [str(args.bin), "--device", f"{DATA / 'boards.toml'}:{chip}", "--no-web", "--fast", "--no-internet", "--seed", "1", "--epoch", "1700000000", "--seconds", str(seconds)]
    # the log is on the USB serial port where the chip has one; a serial test's is on UART0
    serial = case.get("serial")
    cmd += ["--console", "uart0" if serial or chip == "esp32" else "usb"]
    if not serial: cmd += ["--debugger", f"run_addr {case['address']}"]
    started = time.time()
    r = subprocess.run(cmd + args.emu_arg + [str(image)], capture_output=True)
    took = time.time() - started
    err = r.stderr.decode(errors="replace")
    base.with_suffix(".out").write_bytes(r.stdout); base.with_suffix(".err").write_text(err)
    log = list(defmt.lines(r.stdout))
    if serial:
        said = next((text for _, text in log if text.startswith("HIL-TEST-RESULT:")), None)
        result = {"HIL-TEST-RESULT: PASS": "PASS", "HIL-TEST-RESULT: FAIL": "FAIL"}.get(said, "TIMEOUT")
    elif m := re.search(r"semihosting exit (-?\d+)", err): result = "PASS" if (m[1] == "0") != case["should_panic"] else "FAIL"
    # the bootloader's reset of the other core and the ROM's do not show here: a test does not reset the chip
    elif RESET.search(err) or "stopped:" in err or r.returncode != 0: result = "CRASH"
    else: result = "TIMEOUT"
    if result == "PASS": return result, "", took
    text = defmt.full(r.stdout) if log else ""
    if text: base.with_suffix(".log").write_text(text)
    return result, message(err, text)[:300], took


def message(err, log):
    """What a failed test said: the panic on the semihosting console, or the one defmt logged with
    the lines that belong to it (defmt-print starts each entry with its level)."""
    if m := re.search(r"^(?:\S+ +)?ERROR +(.*?)(?=^(?:\S+ +)?(?:ERROR|WARN|INFO|DEBUG|TRACE) |\Z)", log, re.M | re.S): said = m[1]
    elif m := re.search(r"panicked at (.*?)(?=^\[emu\])", err, re.M | re.S): said = m[1]
    else: said = m[0] if (m := re.search(r"stopped: .*|chip reset, cause \d+", err)) else ""
    return " ".join(said.split())


def run_binary(name, chip, built, serial, args, expected):
    path = built / f"{name}.elf"
    elf = Elf(path)
    cases = [{"name": "main", "serial": True, "should_panic": False, "ignored": False, "timeout": SERIAL_LIMIT}] if name in serial else tests_of(elf)
    if args.test: cases = [c for c in cases if re.search(args.test, c["name"])]
    if args.list:
        for c in cases: print(f"{name}  {c['name']}{'  [ignored]' if c['ignored'] else ''}")
        return []
    ignored = [c for c in cases if c["ignored"]]
    cases = [c for c in cases if not c["ignored"]]
    listed = [e for e in expected if covers(e, name, chip)]
    for c in cases:
        entry = next((e for e in listed if any(re.fullmatch(t, c["name"]) for t in e["tests"])), {})
        c["listed"], c["either"] = entry.get("reason"), entry.get("either", False)
    out = args.out / chip / name
    shutil.rmtree(out, ignore_errors=True); out.mkdir(parents=True)
    defmt = Defmt(elf, path.resolve())
    started = time.time()
    with ThreadPoolExecutor(args.jobs) as pool:
        found = list(pool.map(lambda c: run(c, chip, built / f"{name}.bin", defmt, out, args), cases))
    results = []
    for c, (result, message, took) in zip(cases, found):
        results.append({"binary": name, "test": c["name"], "result": result, "message": message, "wall": round(took, 1), "reason": c["listed"], "ok": c["either"] or (result == "PASS") != bool(c["listed"])})
    print(f"{name}: {sum(r['result'] == 'PASS' for r in results)} pass, {sum(not r['ok'] for r in results)} wrong, {sum(bool(r['reason']) and r['result'] != 'PASS' for r in results)} expected failures"
          + (f", {len(ignored)} [ignore]" if ignored else "") + f" ({time.time() - started:.0f} s)")
    for r in results:
        if not r["ok"]: print(f"  {r['result']:7} {r['test']}: " + (f"passes, but is listed: {r['reason']}" if r["reason"] else r["message"]))
    if not args.test:
        for t in {t for e in listed for t in e["tests"] if not any(re.fullmatch(t, c["name"]) for c in cases)}: print(f"  expected.toml lists {t}: no such test for the {chip}")
    return results


def covers(entry, binary, chip): return re.fullmatch(entry["binary"], binary) is not None and chip in entry.get("targets", [chip])


def main():
    sys.stdout.reconfigure(line_buffering=True)
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("chip"); a.add_argument("binaries", nargs="*")
    a.add_argument("-t", "--test", help="only tests whose name matches this regular expression")
    a.add_argument("--list", action="store_true", help="print the tests and run nothing")
    a.add_argument("--cache", type=Path, default=ROOT / "target" / "esp-hal-tests-cache", help="where built tests stay")
    a.add_argument("--rebuild", action="store_true"); a.add_argument("--no-build", action="store_true", help="run only what the cache has")
    a.add_argument("--build-only", action="store_true")
    a.add_argument("--build-cpus", default="4", help="processors a build may use (default 4)")
    a.add_argument("-j", "--jobs", type=int, default=2, help="tests at once (default 2)")
    a.add_argument("--timeout", type=float, default=60, help="emulated seconds a test may take at most (default 60)")
    a.add_argument("--bin", type=Path, help="the emulator (default: target/fast or target/release, the newer)")
    a.add_argument("--out", type=Path, default=ROOT / "target" / "esp-hal-tests")
    a.add_argument("--emu-arg", action="append", default=[], help="another option for m5emu (repeatable)")
    args = a.parse_intermixed_args()
    args.cache = args.cache.resolve(); args.out = args.out.resolve()
    if args.bin is None:
        built = [p for p in (ROOT / "target/fast/m5emu", ROOT / "target/release/m5emu") if p.exists()]
        if not built and not (args.build_only or args.list): sys.exit("no m5emu in target/: cargo build --profile fast -p m5emu")
        args.bin = max(built, key=lambda p: p.stat().st_mtime, default=None)
    built = build(args.chip, args)
    if built is None: sys.exit(1)
    if args.build_only: return
    names = sorted(p.stem for p in built.glob("*.elf") if not args.binaries or any(b in p.stem for b in args.binaries))
    if not names: sys.exit(f"no test binary for {args.chip} matches")
    serial = json.loads((built / "serial-tests.json").read_text()) if (built / "serial-tests.json").exists() else []
    expected = tomllib.loads((DATA / "expected.toml").read_text()).get("expected", [])
    results = [r for name in names for r in run_binary(name, args.chip, built, serial, args, expected)]
    if args.list: return
    (args.out / args.chip / "results.json").write_text(json.dumps(results, indent=1))
    wrong = sum(not r["ok"] for r in results)
    print(f"{args.chip}: {len(names)} binaries, {len(results)} tests: {sum(r['result'] == 'PASS' for r in results)} pass, {sum(bool(r['reason']) and r['result'] != 'PASS' for r in results)} known to fail, {wrong} wrong")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
