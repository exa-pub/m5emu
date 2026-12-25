#!/usr/bin/env python3
"""Flash emulated boards over their USB ports with the real esptool, and run what was flashed.

    python3 scripts/flash-check.py                      # every case of CASES
    python3 scripts/flash-check.py cores3 xmini-c3      # these devices' cases
    python3 scripts/flash-check.py --no-stub xmini-c3   # through the mask ROM alone

A case is a proof's firmware (devices/README.md) on a device and one of its serial ports, one for
each chip and kind of port. It starts from an erased flash:

    1. m5emu serves the port as RFC 2217 (`--serial-port`) in the time of a real board;
    2. `esptool write-flash` resets the board into the mask ROM's download mode over DTR and RTS
       and writes the image, `verify-flash` compares it on the chip; both leave the chip in the
       bootloader, so that the firmware does not run before step 3;
    3. m5emu's flash file must hold the image byte for byte and be erased elsewhere;
    4. esptool resets the board, which must start its flash;
    5. a run from that flash file and a run of the image given to m5emu directly, both without a
       computer on the port, must print the same console and show the same screen (if it has one).

Needs esptool ESPTOOL (`--esptool` names the command; default `esptool`), the mask ROMs and the
firmware (scripts/regress.py). esptool is always told its port, on 127.0.0.1: it never looks for
one, and no serial port of the computer is opened. Exits non-zero when a case fails.
"""
import argparse
import concurrent.futures
import pathlib
import re
import shutil
import subprocess
import sys
import time

import regress

ESPTOOL = "5.7.0"
# device, proof, serial port, how esptool resets it: the auto-reset circuit or the SoC's own USB
CASES = [
    ("core2-v1.3", "microstation", "usb", "default-reset"),
    ("cores3", "microstation", "usb", "usb-reset"),
    ("esp32-s3-touch-lcd-4b", "screen", "uart", "default-reset"),
    ("xmini-c3", "xiaozhi", "usb", "usb-reset"),
    ("esp-spot", "xiaozhi", "usb", "usb-reset"),
    ("esp32-c6-lcd-0.85", "factory", "usb", "usb-reset"),
    ("esp32-p4-function-ev-board", "chatbot", "usb", "default-reset"),
    ("tab5-p4x", "xiaozhi", "usb", "usb-reset"),
    ("esp-mosaico", "xiaozhi", "usb", "usb-reset"),
    ("esp32-s31-function-coreboard-1", "xiaozhi", "usb", "default-reset"),
]
BAUD = "921600"
LIVE = 1800           # the longest the flashed board runs, in seconds
BOOTED = re.compile(r"SPI_FAST_FLASH_BOOT")


class Failed(Exception):
    pass


def wait(what, seconds, check):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if (found := check()):
            return found
        time.sleep(0.2)
    raise Failed(f"{what}: not within {seconds} s")


def parts_of(p):
    """What goes into the flash: (offset, file)."""
    files = [(o, regress.image_path(p["vendor"], p["family"], f, "app-bin")) for o, f in p["parts"]]
    return files + [(p["offset"], regress.image_path(p["vendor"], p["family"], p["file"], p["format"]))]


def holds(flash, parts):
    """What is wrong with the flash's contents, or None."""
    data = bytearray(flash.read_bytes())
    for offset, file in parts:
        want = file.read_bytes()
        got = bytes(data[offset:offset + len(want)])
        if got != want:
            at = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), len(got))
            return f"differs from {file.name} at {offset + at:#x}"
        data[offset:offset + len(want)] = b"\xff" * len(want)
    if data.strip(b"\xff"):
        return f"is not erased at {next(i for i, b in enumerate(data) if b != 0xff):#x}"
    return None


def esptool(args, port, log, before, after, *command):
    """One esptool call. Each resets the board itself (`before`): the stub of 5.7.0 does not go back
    to the ROM after `--after no-reset` but stays at the baud rate it was told
    (https://github.com/espressif/esp-flasher-stub/blob/v2.0.0/src/command_handler.c, s_flash_end),
    where a later call without a reset does not find it."""
    cmd = [args.esptool, "--port", f"rfc2217://127.0.0.1:{port}", "--baud", BAUD, "--before", before, "--after", after,
           "--connect-attempts", "30"] + (["--no-stub"] if args.no_stub else []) + list(command)
    with open(log, "a") as f:
        f.write(f"\n$ {' '.join(cmd)}\n")
        f.flush()
        try:
            code = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=args.timeout).returncode
        except subprocess.TimeoutExpired:
            code = f"no end within {args.timeout} s"
    if code != 0:
        raise Failed(f"esptool {command[0]}: {code}, see {log}")


def run(args, p, out, name, image):
    """A run without a computer on the port: its console and its screen."""
    shot = out / f"{name}.png"
    screen = p.get("screen", True)
    cmd = regress.base_cmd(args, p["device"]) + ["--seconds", str(p["seconds"])] + (["--screenshot", str(shot)] if screen else []) + image
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=args.timeout)
    (out / f"{name}.log").write_bytes(r.stdout + r.stderr)
    if r.returncode != 0:
        raise Failed(f"the run of {name}: exit {r.returncode}, see {out / name}.log")
    return r.stdout, shot.read_bytes() if screen else b""


def flash_case(args, p, port_id, before):
    out = args.out / f"{p['device']}-{port_id}"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    image, why = regress.image_args(p)
    if image is None:
        raise Failed(why)
    parts = parts_of(p)
    # the co-processor and the options stay, the image itself goes in over the port
    options = image[:len(image) - len(parts)]
    flash, log = out / "flash.bin", out / "esptool.log"
    console, errors = out / "live.out", out / "live.err"
    with open(console, "wb") as o, open(errors, "wb") as e:
        emu = subprocess.Popen([str(args.bin), "--device", p["device"], "--no-web", "--no-internet", "--seconds", str(LIVE), "--flash", str(flash),
                                "--serial-port", f"{port_id}=0"] + options, stdout=o, stderr=e, stdin=subprocess.DEVNULL)
    try:
        def served():
            if emu.poll() is not None:
                raise Failed(f"m5emu ended with {emu.returncode}, see {errors}")
            return re.search(r"rfc2217://127\.0\.0\.1:(\d+)", errors.read_text(errors="replace"))
        port = wait("the serial port", 30, served).group(1)
        files = [x for offset, file in parts for x in (f"{offset:#x}", str(file))]
        began = time.monotonic()
        esptool(args, port, log, before, "no-reset", "write-flash", *files)
        took = time.monotonic() - began
        esptool(args, port, log, before, "no-reset", "verify-flash", *files)
        # m5emu writes the file every few seconds
        try:
            wait("the flash", 20, lambda: flash.exists() and holds(flash, parts) is None)
        except Failed:
            raise Failed(f"the flash {holds(flash, parts) if flash.exists() else 'was not written'}") from None
        shutil.copyfile(flash, out / "flashed.bin")
        # what the board prints from here on
        seen = console.stat().st_size
        esptool(args, port, log, before, "hard-reset", "flash-id")
        wait("the start of the flashed firmware", 20, lambda: BOOTED.search(console.read_bytes()[seen:].decode(errors="replace")))
    finally:
        emu.kill()
        emu.wait()
    want = run(args, p, out, "image", image)
    got = run(args, p, out, "flashed", options + ["--flash", str(out / "flashed.bin")])
    if got[0] != want[0]:
        raise Failed(f"the flashed firmware prints something else than the image: {out}/flashed.log, image.log")
    if got[1] != want[1]:
        raise Failed(f"the flashed firmware shows something else than the image: {out}/flashed.png, image.png")
    return f"{sum(f.stat().st_size for _, f in parts) >> 10} KB written in {took:.0f} s"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("device", nargs="*", help="only the cases of these devices")
    ap.add_argument("--bin", type=pathlib.Path, help="the m5emu to run (default: the newer of target/fast and target/release)")
    ap.add_argument("--esptool", default="esptool", help="the esptool command")
    ap.add_argument("--no-stub", action="store_true", help="without esptool's stub loader: the mask ROM does the work")
    ap.add_argument("--out", type=pathlib.Path, default=regress.ROOT / "target/flash-check", help="logs, flash contents and screens")
    ap.add_argument("--timeout", type=float, help="the longest one command may take, in seconds (default 900, without the stub 3600: "
                    "the ROM takes blocks of 1 KB, and pyserial's RFC 2217 port waits 50 ms at every change of its timeout)")
    ap.add_argument("-j", "--jobs", type=int, default=2, help="boards at a time")
    ap.add_argument("--list-files", action="store_true", help="print the firmware files of the cases, for scripts/fetch-firmware.sh")
    args = ap.parse_args()
    args.timeout = args.timeout or (3600 if args.no_stub else 900)
    proofs = {(p["device"], p["name"]): p for p in regress.proofs()}
    if args.list_files:
        print(*sorted({f for c in CASES for f in (proofs[c[:2]]["file"], proofs[c[:2]].get("coprocessor")) if f}))
        return
    args.bin = (args.bin or regress.find_bin() or sys.exit("no m5emu: cargo build --release -p m5emu")).resolve()
    args.out = args.out.resolve()
    try:
        version = subprocess.run([args.esptool, "version"], capture_output=True, text=True).stdout.split()
    except OSError as e:
        sys.exit(f"{args.esptool}: {e} (pip install esptool=={ESPTOOL})")
    if ESPTOOL not in version:
        sys.exit(f"{args.esptool} is {' '.join(version) or 'something else'}, not esptool {ESPTOOL}")
    if unknown := set(args.device) - {c[0] for c in CASES}:
        sys.exit(f"no case for {', '.join(sorted(unknown))}")
    chosen = [c for c in CASES if not args.device or c[0] in args.device]

    def one(case):
        device, proof, port, before = case
        try:
            return True, flash_case(args, proofs[device, proof], port, before)
        except (Failed, subprocess.TimeoutExpired) as e:
            return False, str(e)
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for case, (ok, what) in zip(chosen, pool.map(one, chosen)):
            failed += not ok
            print(f"  {'pass' if ok else 'FAIL'}  {case[0]}:{case[2]} ({proofs[case[0], case[1]]['soc']}, {case[3]}): {what}", flush=True)
    print(f"{len(chosen) - failed} of {len(chosen)} passed")
    sys.exit(failed != 0)


if __name__ == "__main__":
    main()
