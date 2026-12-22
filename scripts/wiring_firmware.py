#!/usr/bin/env python3
"""Does firmware use the pins our wiring gives them? Compare each proof's run with the wiring.

    python3 scripts/wiring_firmware.py DIR --run [what..]  # the first seconds of every firmware
    python3 scripts/wiring_firmware.py DIR             # what differs, by device
    python3 scripts/wiring_firmware.py DIR --untouched # wired pins no run of the device used
    python3 scripts/wiring_firmware.py DIR --i2c       # addresses called that nothing answers

The firmware was built for the real board, so the pins it hands to its peripherals are the
board's: the signals a run routed through the GPIO matrix (I2S data, SPI clock, camera data ...),
the outputs it drove and the I2C addresses it called are compared with the device's wiring in
the vocabulary of scripts/wiring_sources.py. A signal on a pin we wire to something else, or
beside the pin we give that signal, is a wiring error, a firmware for several boards probing, or
a pin the firmware leaves unused. DIR may also be the --out of scripts/regress.py. Run by hand: it needs the firmware. The signal numbers are in
tests/wiring/signals.json, read from ESP-IDF's gpio_sig_map.h with `--signals ESP_IDF`. Pins the
firmware takes through the IO MUX (an SPI or SD host on its native pins) do not show.
"""
import argparse
import collections
import concurrent.futures
import json
import pathlib
import re
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pinshare  # noqa: E402
import regress  # noqa: E402
from wiring_sources import Fact, judge, ours  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
SIGNALS = ROOT / "tests/wiring/signals.json"
PADS = {"esp32p4": "55", "esp32s31": "62"}      # by how many pads m5emu tells the matrices apart
PINS = {"esp32": 40, "esp32s3": 49, "esp32c3": 22, "esp32c5": 29, "esp32c6": 31, "esp32p4": 55, "esp32s31": 62}  # above: constants

# ESP-IDF's names of a peripheral's signals -> our roles; `io` where the pin carries both ways
NAMES = [(re.compile(p + "$"), way, r) for p, way, r in [
    (r"I2S\d?[OI]?_?(?:O_|I_)?BCK(?:_PAD)?_OUT", "out", "i2s.bclk"), (r"I2S\d?[OI]?_?(?:O_|I_)?BCK(?:_PAD)?_IN", "in", "i2s.bclk"),
    (r"I2S\d?[OI]?_?(?:O_|I_)?WS(?:_PAD)?_OUT", "out", "i2s.ws"), (r"I2S\d?[OI]?_?(?:O_|I_)?WS(?:_PAD)?_IN", "in", "i2s.ws"),
    (r"I2S\d?_MCLK(?:_PAD)?_OUT", "out", "i2s.mclk"),
    (r"I2S\d?O?_?(?:O_)?SD\d?(?:_PAD)?_OUT|I2S0O_DATA_OUT23|I2S1O_DATA_OUT23", "out", "i2s.dout"),
    (r"I2S\d?I?_?(?:I_)?SD\d?(?:_PAD)?_IN|I2S[01]I_DATA_IN(?:15|0)", "in", "i2s.din"),
    (r"(?:LP_)?I2C(?:EXT)?\d?_SDA(?:_PAD)?_OUT", "out", "i2c.sda"), (r"(?:LP_)?I2C(?:EXT)?\d?_SCL(?:_PAD)?_OUT", "out", "i2c.scl"),
    (r"(?:FSPI|HSPI|VSPI)CLK_OUT|SPI[23]_(?:CLK|CK)(?:_PAD)?_OUT", "out", "spi.sclk"),
    (r"(?:FSPI|HSPI|VSPI)D_OUT|SPI[23]_D(?:_PAD)?_OUT", "out", "spi.mosi"),
    (r"(?:FSPI|HSPI|VSPI)Q_IN|SPI[23]_Q(?:_PAD)?_IN", "in", "spi.miso"),
    (r"(?:FSPI|HSPI|VSPI)CS\d_OUT|SPI[23]_CS\d?(?:_PAD)?_OUT", "out", "spi.cs"),
    (r"SDHOST_CCLK_OUT_[12]|SD_CARD_CCLK_[12]_PAD_OUT", "out", "sd.clk"), (r"SDHOST_CCMD_OUT_[12]|SD_CARD_CCMD_[12]_PAD_OUT", "out", "sd.cmd"),
    *[(rf"SDHOST_CDATA_IN_[12]{i}|SD_CARD_CDATA{i}_[12]_PAD_IN", "in", f"sd.d{i}") for i in range(4)],
    (r"LEDC_(?:LS|HS)_SIG_OUT(?:_PAD_OUT)?\d", "out", "led.pwm"), (r"PWM\d_(?:OUT|CH)\d_?[AB](?:_PAD_OUT)?", "out", "led.pwm"),
    (r"RMT_SIG_(?:PAD_)?OUT\d", "out", "led"),
    (r"CAM_CLK(?:_PAD_OUT)?", "out", "cam.xclk"), (r"CAM_PCLK(?:_PAD_IN)?", "in", "cam.pclk"),
    (r"CAM_V_SYNC(?:_PAD_IN)?", "in", "cam.vsync"), (r"CAM_H_ENABLE(?:_PAD_IN)?", "in", "cam.href"),
    *[(rf"CAM_DATA_IN(?:_PAD_IN)?{i}", "in", f"cam.d{i}") for i in range(8)],
    (r"LCD_PCLK(?:_PAD_OUT)?", "out", "lcd.wr"), (r"LCD_DC(?:_PAD_OUT)?", "out", "lcd.dc"), (r"LCD_CS(?:_PAD_OUT)?", "out", "lcd.cs"),
    *[(rf"LCD_DATA_OUT(?:_PAD_OUT)?{i}", "out", f"lcd.d{i}") for i in range(8)],
    (r"U[12]TXD_OUT|UART[1-4]_TXD_PAD_OUT", "out", "modem.tx"), (r"U[12]RXD_IN|UART[1-4]_RXD_PAD_IN", "in", "modem.rx"),
]]


def read_signals(idf):
    """{soc: {"out"/"in": {signal: role}}} from ESP-IDF's headers."""
    table = {}
    for head in sorted(pathlib.Path(idf).glob("components/soc/esp32*/include/soc/gpio_sig_map.h")):
        soc = head.parts[-4]
        ways = {"out": {}, "in": {}}
        for name, n in re.findall(r"#define\s+(\w+)_IDX\s+(\d+)", head.read_text()):
            for pattern, way, r in NAMES:
                if pattern.match(name):
                    ways[way].setdefault(n, r)
        if soc in PINS:
            table[soc] = ways
    return table


def routed(run, soc, signals):
    """The Facts of a run: what it did with the pins of the main chip's matrix."""
    pins = run.get("pins", {}).get(PADS.get(soc, "49"), {})
    facts = set()
    for way, key in (("out", "outputs"), ("in", "inputs")):
        for pin, sig in pins.get(key, []):
            r = signals[soc][way].get(str(sig))
            if r and pin < PINS[soc]:
                facts.add(Fact(r, pin, "routed"))
    for pin, levels in pins.get("driven", {}).items():
        facts.add(Fact("driven", int(pin), {1: "low", 2: "high", 3: "low and high"}[levels]))
    return facts


def verdict(f, mine):
    if f.role == "driven":
        where = [f"{q} ({w[f.value]})" for q, w in mine.items() if q not in ("addr", "chip") and f.value in w]
        return ("agrees" if where else "not wired"), ", ".join(where)
    if f.role in ("i2s.bclk", "i2s.ws", "led.pwm", "led"):      # a PDM clock, a buzzer or a lamp on a timer
        for q in (f.role, "i2s.ws", "i2s.bclk", "lcd.backlight", "speaker", "led", "line", "cam.xclk", "amp.enable", "header", "i2s.mclk"):
            if f.value in mine.get(q, {}):
                return "agrees", f"{q} ({mine[q][f.value]})"
    return judge(f, mine)


def run_images(a):
    """The first `--seconds` of one proof of every firmware image, for the pins it sets up."""
    images = {}
    for p in regress.proofs():
        if not a.targets or any(t in (p["device"], p["family"], p["vendor"]) for t in a.targets):
            key = (p["device"], p["file"])
            if key not in images or p["seconds"] < images[key]["seconds"]:
                images[key] = p
    args = argparse.Namespace(bin=a.bin or regress.find_bin())

    def one(p):
        out = a.out / p["device"]
        out.mkdir(parents=True, exist_ok=True)
        path = out / f"{p['name']}.coverage.json"
        files, why = regress.image_args(p)
        if path.exists() or files is None:
            return f"{p['device']}/{p['name']}: {why or 'done'}"
        cmd = regress.base_cmd(args, p["device"]) + ["--seconds", str(min(a.seconds, p["seconds"])), "--coverage", str(path)] + files
        done = subprocess.run(cmd, capture_output=True, cwd=ROOT)
        return f"{p['device']}/{p['name']}: {'ran' if done.returncode == 0 else done.stderr.decode(errors='replace').strip()[-200:]}"

    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        for line in pool.map(one, images.values()):
            print(line, flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("out", type=pathlib.Path, nargs="?")
    ap.add_argument("targets", nargs="*")
    ap.add_argument("--signals", metavar="ESP_IDF")
    ap.add_argument("--untouched", action="store_true")
    ap.add_argument("--i2c", action="store_true")
    ap.add_argument("--run", action="store_true")
    ap.add_argument("--seconds", type=float, default=4)
    ap.add_argument("--bin")
    ap.add_argument("-j", "--jobs", type=int, default=2)
    a = ap.parse_intermixed_args()
    if a.run:
        return run_images(a)
    if a.signals:
        rows = [f" {json.dumps(soc)}: {json.dumps(ways)}" for soc, ways in sorted(read_signals(a.signals).items())]
        SIGNALS.write_text("{\n" + ",\n".join(rows) + "\n}\n")
        return
    signals = json.loads(SIGNALS.read_text())
    tally = collections.Counter()
    for family, dev in pinshare.devices(a.targets):
        runs = sorted((a.out / dev["id"]).glob("*.coverage.json"))
        if not runs:
            tally["devices without a run"] += 1
            continue
        mine, soc = ours(dev), dev["chip"]["soc"]
        seen, calls = collections.defaultdict(list), {}
        for path in runs:
            run = json.loads(path.read_text())
            for f in routed(run, soc, signals):
                if f.role.startswith("sd.") and "coprocessor" in dev["wiring"] and f.value not in mine.get(f.role, {}):
                    continue                        # the SDIO of the co-processor, on its own slot
                seen[f].append(path.name.removesuffix(".coverage.json"))
            if len(run.get("i2c", [])) > 40:        # a scan of the whole bus says nothing
                continue
            for pins, address, ack, nack in run.get("i2c", []):
                was = calls.get(address, (0, set()))
                calls[address] = (was[0] + ack, was[1] | {path.name.removesuffix(".coverage.json")})
        for f in sorted(seen):
            v, what = verdict(f, mine)
            tally[v] += 1
            if v != "agrees" and not a.untouched and not a.i2c:
                print(f"{v:9} {dev['id']:30} {f.role:10} GPIO{f.value:<3} {f.name if f.role == 'driven' else '':13} {','.join(seen[f])[:40]:40} {what}")
        if a.i2c:
            for address, (ack, who) in sorted(calls.items()):
                if not ack:
                    print(f"{dev['id']:30} {address:#04x} never acknowledged ({', '.join(sorted(who))}); wired: {', '.join(mine['addr'].get(address, ['nothing']))}")
            for address, chips in sorted(mine["addr"].items()):
                if address not in calls:
                    print(f"{dev['id']:30} {address:#04x} never called: {', '.join(map(str, chips))}")
        if a.untouched:
            used = {f.value for f in seen}
            for r, pins in mine.items():
                if r in ("addr", "chip", "header", "line", "reset", "key", "adc", "input") or r.startswith("spi.") or r.startswith("hub75."):
                    continue
                for p, what in pins.items():
                    if p not in used:
                        print(f"untouched {dev['id']:30} {r:14} GPIO{p:<3} {what}")
    print(", ".join(f"{n} {v}" for v, n in tally.most_common()))


if __name__ == "__main__":
    main()
