#!/usr/bin/env python3
"""Shared pins: every SoC pin a device's wiring gives more than one use, and why that is so.

    python3 scripts/pinshare.py                 # the report: every shared pin of every device
    python3 scripts/pinshare.py core2 cardputer # these devices or families only
    python3 scripts/pinshare.py --summary       # the classes, with how many pins and devices
    python3 scripts/pinshare.py --check         # exit 1 on a pin no class explains

A pin's uses come from the resolved `wiring` (buses, parts, lines, keys, strips, pulls, inputs,
the battery pad), the `expansion` headers and the look's ports, and the SoC itself: its strapping
pins and the pins its package gives to flash and PSRAM. Uses that are one signal count once: a
named line every part reads, an I2C bus with several chips (a bus is one use of its pins).

Each pin with two uses or more gets a class from `CLASSES`; the class says why the sharing is
there and what it means (`benign`: the board is built so; `modelled`: the parts see what is on
the pin, which the board kit and the SoC model; `error`: probably a mistake in the data). A pin
no rule explains is `unclassified`; `--check` fails on it and on `error`, so a new sharing is
looked at once. `scripts/catalog.py` puts each family's shared pins into its README.
"""
import argparse
import collections
import pathlib
import re
import sys
import tomllib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import catalog  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Why a pin has more than one use, by class: (verdict, the reason). The allow-list of the check:
# a class is allowed for every device, its reason stands for all of them.
CLASSES = {
    "header-bus": ("benign", "a bus brought out to a connector: what is plugged in joins the bus"),
    "header-line": ("benign", "the connector brings out a pin the board also uses: the vendor documents it as shared"),
    "pull-up": ("benign", "a resistor on an open-drain line (I2C, an interrupt) or a key"),
    "one-net": ("benign", "one SoC output drives the same control line of several parts (a common reset or enable)"),
    "line-sense": ("benign", "a level on a line the SoC also drives, which firmware reads back to tell the board "
                   "(a panel's pull-up on its reset, an LED driver's pull-down)"),
    "shared-mclk": ("benign", "one master clock feeds several converters: they run from the same SoC output"),
    "i2s-duplex": ("modelled", "one BCLK and WS clock a part that plays and one that records: each hears the frames "
                   "of the unit whose clocks the GPIO matrix puts on the pins"),
    "pdm-on-ws": ("modelled", "a PDM microphone's clock is the I2S LRCK of a part that plays: the microphone runs only "
                  "while the pin carries a PDM clock, the amplifier only while it carries a word clock"),
    "i2s-pair": ("benign", "two parts of one direction on one clock (a stereo pair, two microphones by their L/R "
                 "select): they take turns in each frame"),
    "dc-on-miso": ("benign", "a write-only display's D/C is the SPI MISO of another part: the SoC drives it while the "
                   "display is selected and reads it while the other part is"),
    "strap-key": ("benign", "a key on a strapping pin: holding it at reset selects the boot mode, as on the real board"),
    "key-on-clock": ("benign", "a BOOT key on the pin that carries the I2S bit or master clock once the audio runs: "
                     "the key is read only at reset (holding it later would stop the clock)"),
    "strap-output": ("benign", "a strapping pin the SoC drives once it runs: nothing on the board holds it at reset"),
    "strap-released": ("benign", "a part's output on a strapping pin that drives nothing at reset: an open-drain "
                       "interrupt, a data output that is high impedance until clocked or selected"),
    "strap-camera": ("benign", "a camera's output (pixel clock, syncs, data) on a strapping pin: a DVP sensor drives "
                     "its port only while it runs, clocked, powered up and out of reset, which firmware "
                     "starts after the straps are latched"),
    "strap-sd": ("benign", "an SD card's line on a strapping pin: the boards leave the lines' pull-ups to the SoC's "
                 "internal ones, which the SD driver turns on after boot, so at reset only a card's own pull-up "
                 "on DAT3 (its select) can lift the strap; check the schematic where the strap picks the flash "
                 "voltage (S3 GPIO45, ESP32 GPIO12)"),
    "strap-jtag": ("benign", "a strap that selects the JTAG source, which the chip ignores while its eFuses are at "
                   "their default"),
    "strap-held": ("error", "something on the board holds a strapping pin at a level at reset (a resistor, a "
                   "divider, a driven input): check that it holds the level the boot needs"),
    "flash-dual": ("benign", "the flash's WP or HD line, free while the flash runs in dual mode, as the board's "
                   "firmware sets it"),
    "flash-pin": ("error", "a pin the package gives to its flash or PSRAM is wired to something else"),
    "unclassified": ("error", "no rule explains the sharing: check the data against the schematic"),
}

# Strapping pins (sampled at reset), from each datasheet's section 3 "Boot Configurations",
# Table 3-1 (documentation.espressif.com/<chip>_datasheet_en.pdf; read 2026-12-20: ESP32 v5.3,
# S3 v2.2, C3 v2.5, C5 v1.5, C6 v1.6, P4 v0.7, S31 v0.6). MTMS / MTDI are GPIO2 / 3 on the C5 and
# GPIO4 / 5 on the C6 (their Table 2-3, 2-4); MTDI / MTDO are GPIO12 / 15 on the ESP32.
STRAPS = {
    "esp32": {0, 2, 5, 12, 15},
    "esp32s3": {0, 3, 45, 46},
    "esp32c3": {2, 8, 9},
    "esp32c5": {2, 3, 7, 25, 26, 27, 28},
    "esp32c6": {4, 5, 8, 9, 15},
    "esp32p4": {34, 35, 36, 37, 38},
    "esp32s31": {36, 37, 60, 61},
}
# Straps that select the JTAG source and are ignored unless an eFuse enables them (the
# datasheets' section 3.4, "JTAG Signal Source Control": ignored with the eFuses at their default)
JTAG_STRAPS = {"esp32s3": {3}, "esp32c6": {15}, "esp32p4": {34}, "esp32s31": {37}}

# The pins of the SPI flash and PSRAM in the package or module, from the same datasheets'
# section 2.6 ("Pin Mapping Between Chip and Flash/PSRAM"): the clock, chip select and the two
# data lines every mode uses, and apart (`FLASH_QUAD`) the WP and HD lines (SD2 / SD3 on the
# ESP32), which a flash in dual mode leaves free. The P4 and S31 have dedicated flash pins.
FLASH = {
    "esp32": {6, 7, 8, 11},
    "esp32s3": {26, 29, 30, 31, 32},
    "esp32c3": {14, 15, 16, 17},
    "esp32c5": {15, 16, 17, 21, 22},
    "esp32c6": {24, 25, 29, 30},
}
FLASH_QUAD = {"esp32": {9, 10}, "esp32s3": {27, 28}, "esp32c3": {12, 13}, "esp32c5": {18, 20}, "esp32c6": {26, 28}}
# octal PSRAM or flash takes GPIO33..37 (S3 datasheet Table 2-14; R8, R8V, R16V carry octal
# PSRAM, Table 1-1); `chip.psram = "quad"` says a board's PSRAM is quad all the same
OCTAL = re.compile(r"ESP32-S3(?:R8|R16|N\d+R8|N\d+R16)|ESP32-S3-PICO-1-N8R8|WROOM-[12]-N\d+R(?:8|16)")

# The direction of a bus pin as the SoC sees it: driven by the SoC, by a part, or both.
BUS_DIR = {"sda": "io", "scl": "io", "sclk": "out", "mosi": "out", "miso": "in", "mclk": "out", "bclk": "out",
           "ws": "out", "dout": "out", "din": "in", "tx": "out", "rx": "in", "clk": "out", "cmd": "io", "wr": "out",
           "xclk": "out", "pclk": "in", "vsync": "in", "href": "in"}
REGISTRY = ROOT / "crates/board-kit/src/data/registry.rs"
# the PDM microphones, whose clock is their bus's WS pin: the board kit's list
PDM = set(re.findall(r'"([^"]+)"', re.search(r"PDM_MICROPHONES: &\[&str\] = &\[([^\]]*)\]", REGISTRY.read_text()).group(1)))

# `card`: a line of an SD card (an SD bus, a card's select, an SPI bus only cards are on)
Use = collections.namedtuple("Use", "kind who role drive takers card", defaults=((), False))


def taker(part, clock):
    """What an I2S part takes from its bus's clock pin `clock`: (part, `pdm` for a PDM
    microphone's clock, `std` for a word, bit or master clock, `in`/`out`/`both` its direction);
    None when it takes nothing from it (a PDM microphone has no BCLK or MCLK)."""
    pdm = part.get("chip") in PDM
    if pdm and clock != "ws":
        return None
    way = "both" if part.get("din") and part.get("dout") else "in" if part.get("din") else "out" if part.get("dout") or part.get("chip") else None
    return (part["id"], "pdm" if pdm else "std", way) if way else None


def gpio_pins(line, lines, seen=()):
    """The SoC pins a line reads: through named lines, `all`, `any`, `gate`."""
    if isinstance(line, int):
        return {line}
    if isinstance(line, str):
        if line in lines and line not in seen:
            return gpio_pins(lines[line], lines, seen + (line,))
        m = re.fullmatch(r"gpio(\d+)", line)
        return {int(m.group(1))} if m else set()
    if isinstance(line, dict):
        out = set()
        for sub in [line.get("from")] + line.get("all", []) + line.get("any", []) + [line.get("gate")]:
            if sub is not None:
                out |= gpio_pins(sub, lines, seen)
        return out
    return set()


def net_name(line, lines):
    """One signal however many parts read it: a named line by its name (else None: the pin)."""
    if isinstance(line, str) and line in lines:
        return line
    return None


def uses(dev):
    """{pin: [Use]} of one resolved device."""
    w = dev.get("wiring", {})
    lines = w.get("lines", {})
    out = collections.defaultdict(list)

    def put(pin, use):
        if pin is not None and pin != 255 and use not in out[pin]:
            out[pin].append(use)

    parts = {p["id"]: p for p in w.get("part", [])}
    cards = {p["id"] for p in w.get("part", []) if p.get("chip") == "sdcard" or p.get("part") == "microSD"}
    for b in w.get("bus", []):
        members = [p for p in w.get("part", []) if b["id"] in (p.get("bus"), p.get("i2s"), p.get("spi"))]
        card = b["kind"] == "sdmmc" or (bool(members) and all(p["id"] in cards for p in members))
        named = {n: b[n] for n in BUS_DIR if n in b}
        for name, pin in named.items():
            takers = ()
            if b["kind"] == "i2s" and name in ("ws", "bclk", "mclk"):
                takers = tuple(t for t in (taker(p, name) for p in members) if t)
            put(pin, Use("bus", b["id"], f"{b['kind']}.{name}", BUS_DIR[name], takers, card))
        for name, line in b.get("lines", {}).items():
            for pin in gpio_pins(line, lines):
                put(pin, Use("bus", b["id"], f"{b['kind']}.{name}", BUS_DIR.get(name, "out"), (), card))
        names = {"i80": [f"d{i}" for i in range(8)], "dvp": [f"d{i}" for i in range(8)],
                 "hub75": "r1 g1 b1 r2 g2 b2 a b c d e lat oe clk".split()}.get(b["kind"])
        for i, pin in enumerate(b.get("data", [])):
            put(pin, Use("bus", b["id"], f"{b['kind']}.{names[i] if names and i < len(names) else f'dat{i}'}",
                         {"dvp": "in", "sdmmc": "io"}.get(b["kind"], "out"), (), card))
    for p in w.get("part", []):
        for key in ("cs", "reset", "supply", "analog_supply", "enable", "backlight", "pwdn"):
            if key in p:
                name = net_name(p[key], lines)
                for pin in gpio_pins(p[key], lines):
                    put(pin, Use("net", name or f"gpio{pin}", f"{p['id']}.{key}", "out", (), key == "cs" and p["id"] in cards))
        for key, line in p.get("chip_inputs", {}).items():
            for pin in gpio_pins(line, lines):
                put(pin, Use("net", net_name(line, lines) or f"gpio{pin}", f"{p['id']}.{key}", "out"))
        for key, drive in (("dc", "out"), ("busy", "in"), ("te", "in"), ("int", "in")):
            if key in p:
                put(p[key], Use("part", p["id"], key, drive))
        for l in p.get("uart_lines", []):
            put(l["pin"], Use("part", p["id"], l["name"], "in" if l.get("by") == "part" else "out"))
    for name, line in lines.items():
        for pin in gpio_pins(line, lines):
            if not any(u.kind == "net" and u.who == name for u in out[pin]):
                put(pin, Use("net", name, name, "out"))
    for k in w.get("key", []):
        if "pin" in k:
            put(k["pin"], Use("key", k["id"], "key", "in"))
        for pin in k.get("encoder", []):
            put(pin, Use("key", k["id"], "encoder", "in"))
    for l in w.get("ladder", []):
        put(l["pin"], Use("key", "ladder", "ladder", "in"))
    for s in w.get("strip", []):
        put(s["pin"], Use("strip", s["id"], "strip", "out"))
    for p in w.get("pull", []):
        put(p["pin"], Use("pull", p["level"], "pull", "pull"))
    for i in w.get("input", []):
        if i["to"].startswith("gpio"):
            src = i["from"] if isinstance(i["from"], str) else ""
            put(int(i["to"][4:]), Use("input", src.split(".")[0], "input", "in"))
    for pins in w.get("wire", []):
        for p in pins:
            put(p, Use("input", "wire", "wire", "in"))
    for a in w.get("analog", []):
        put(a["pin"], Use("input", str(a["from"]).split(".")[0], "analog", "in"))
    if "battery" in w:
        put(w["battery"]["pin"], Use("battery", "battery", "battery", "in"))
    if "speaker" in w:
        put(w["speaker"], Use("speaker", "speaker", "speaker", "out"))
    if "coprocessor" in w:
        for pin in gpio_pins(w["coprocessor"]["enable"], lines):
            put(pin, Use("net", "coprocessor", "coprocessor.enable", "out"))
    headers = {pin: name for pin, name in dev.get("expansion", [])}
    for port in dev.get("look", {}).get("ports", []):
        for pin, name in port.get("pins", []):
            headers.setdefault(pin, f"{port.get('label', port['id'])} {name}")
    for pin, name in headers.items():
        put(pin, Use("header", name, "header", "passive"))
    chip = dev.get("chip", {})
    soc = chip.get("soc", "")
    for pin in STRAPS.get(soc, ()):
        if pin in out:
            put(pin, Use("strap", soc, "jtag" if pin in JTAG_STRAPS.get(soc, ()) else "strap", "passive"))
    flash = set(FLASH.get(soc, ()))
    if soc == "esp32s3" and chip.get("psram") != "quad" and OCTAL.search(chip.get("package", "") + " " + chip.get("module", "")):
        flash |= set(range(33, 38))
    if soc == "esp32" and chip.get("psram_mb"):
        flash |= {16, 17}    # PSRAM CE# and (WROVER) SCLK, ESP32 datasheet Tables 2-5, 2-6
    for pin in flash:
        if pin in out:
            put(pin, Use("flash", chip.get("package", soc), "flash", "passive"))
    for pin in FLASH_QUAD.get(soc, ()):
        if pin in out:
            put(pin, Use("flash", chip.get("package", soc), "flash-quad", "passive"))
    return out


def functions(us):
    """The uses of a pin that are distinct signals: all `net` uses of one name are one."""
    seen, out = set(), []
    for u in us:
        key = (u.kind, u.who) if u.kind in ("net", "bus") else u
        if key not in seen:
            seen.add(key)
            out.append(u)
    return out


def i2s_clock_class(us):
    """The class of an I2S clock pin several parts take their clock from, if any: a PDM
    microphone's clock that is also a word clock, a master clock of several converters, or a
    bit or word clock of a part that plays and another that records."""
    takers = {}
    for u in us:
        if u.kind == "bus" and u.role.startswith("i2s."):
            for part, kind, way in u.takers:
                takers[part] = (kind, way, u.role.split(".")[1])
    if len(takers) < 2:
        return None
    kinds = {k for k, _, _ in takers.values()}
    ways = {w for _, w, _ in takers.values()}
    if kinds == {"pdm", "std"}:
        return "pdm-on-ws"
    if all(c == "mclk" for _, _, c in takers.values()):
        return "shared-mclk"
    if "both" in ways or ways >= {"in", "out"}:
        return "i2s-duplex"
    return "i2s-pair"


def classify(us):
    """The classes that explain a pin's uses, or None when it has one use only."""
    fs = functions(us)
    nets = [u for u in us if u.kind == "net"]
    clocks = i2s_clock_class(us)
    if len(fs) < 2 and len(nets) < 2:
        return [clocks] if clocks else None
    classes, rest = [], list(fs)

    def take(cls, pred):
        nonlocal rest
        hit = [u for u in rest if pred(u)]
        if hit:
            classes.append(cls)
            rest = [u for u in rest if not pred(u)]
        return hit

    take("flash-pin", lambda u: u.kind == "flash" and u.role == "flash")
    take("flash-dual", lambda u: u.kind == "flash")
    straps = [u for u in rest if u.kind == "strap"]
    if straps:
        rest = [u for u in rest if u.kind != "strap"]
        others = [u for u in rest if u.kind != "header"]
        if straps[0].role == "jtag":
            classes.append("strap-jtag")
        elif any(u.kind == "key" and u.role == "key" for u in others):
            classes.append("strap-key")
        elif any(u.drive == "pull" or u.kind in ("input", "battery") or (u.kind == "key" and u.role != "key") for u in others):
            classes.append("strap-held")
        elif others and all(u.kind == "bus" and u.role.startswith("dvp.") and u.drive == "in" for u in others):
            classes.append("strap-camera")
        elif others and all(u.card for u in others):
            classes.append("strap-sd")
        elif any(u.drive == "in" for u in others):
            classes.append("strap-released")
        else:
            classes.append("strap-output")
    i2s = [u for u in rest if u.kind == "bus" and u.role.startswith("i2s.")]
    if clocks:
        classes.append(clocks)
        rest = [u for u in rest if u not in i2s] + i2s[:1]
        if len(rest) == 1:
            rest = []
    elif len(i2s) > 1:
        # two I2S buses on one pin that no part takes as a shared clock
        rest = [u for u in rest if u not in i2s] + [i2s[0], i2s[1]]
    headers = [u for u in rest if u.kind == "header"]
    if headers and len(rest) > len(headers):
        others = [u for u in rest if u.kind != "header"]
        if all(u.kind == "bus" and u.role.split(".")[0] in ("i2c", "spi", "uart") for u in others):
            classes.append("header-bus")
        else:
            classes.append("header-line")
        rest = others if len(others) > 1 else []
    pulls = [u for u in rest if u.kind == "pull"]
    if pulls:
        others = [u for u in rest if u.kind != "pull"]
        if all((u.kind == "bus" and u.role.startswith("i2c.")) or (u.kind == "part" and u.role == "int") or u.kind == "key" for u in others):
            classes.append("pull-up")
            rest = others if len(others) > 1 else []
    if any(u.kind == "part" and u.role == "dc" for u in rest) and any(u.kind == "bus" and u.role == "spi.miso" for u in rest):
        take("dc-on-miso", lambda u: (u.kind == "part" and u.role == "dc") or (u.kind == "bus" and u.role == "spi.miso"))
    sensed = [u for u in rest if u.kind in ("input", "pull")]
    if sensed and all(u.kind in ("input", "pull", "net", "strip") for u in rest) and any(u.kind in ("net", "strip") for u in rest):
        classes.append("line-sense")
        rest = []
    if len(rest) == 2 and "strap-key" in classes and any(u.kind == "bus" and u.role in ("i2s.bclk", "i2s.mclk") for u in rest):
        classes.append("key-on-clock")
        rest = []
    if len({u.role for u in nets}) > 1 and all(u.kind == "net" for u in rest):
        classes.append("one-net")
        rest = []
    if len(rest) > 1:
        classes.append("unclassified")
    return classes or None


def devices(targets=()):
    """(vendor/family, resolved device) of the tree, or of the families or devices named."""
    for path in sorted(ROOT.glob("devices/*/src/*/device.toml")):
        doc = tomllib.loads(path.read_text())
        family = f"{path.parts[-4]}/{path.parts[-2]}"
        for d in doc.get("device", []):
            d = catalog.merge(doc.get("common", {}), d)
            if not targets or any(t in (d["id"], family, path.parts[-2]) or t in d.get("aliases", []) for t in targets):
                yield family, d


def shared(dev):
    """[(pin, [classes], [Use])] of a device's pins with more than one use."""
    out = []
    for pin, us in sorted(uses(dev).items()):
        cls = classify(us)
        if cls:
            out.append((pin, cls, us))
    return out


def describe(u):
    """A use in words."""
    if u.kind == "bus":
        return f"{u.role.split('+')[0].replace('pdm-clk', 'PDM clock')} of `{u.who}`".replace("ws", "WS")
    if u.kind == "net":
        return f"`{u.who}`" if u.who == u.role or u.who.startswith("gpio") and "." not in u.role else f"`{u.who}` ({u.role})"
    if u.kind == "part":
        return f"{u.who} {u.role.upper()}"
    if u.kind in ("strap", "flash"):
        return u.kind
    if u.kind == "header":
        return f"header {u.who}"
    return f"{u.kind} {u.who}" if u.who != u.kind else u.kind


def report(targets=()):
    lines = []
    for family, d in devices(targets):
        for pin, cls, us in shared(d):
            lines.append(f"{d['id']:32} GPIO{pin:<3} {', '.join(cls):24} {'; '.join(describe(u) for u in functions(us))}")
    return lines


def summary(targets=()):
    """{class: [(device, pin)]}."""
    out = collections.defaultdict(list)
    for family, d in devices(targets):
        for pin, cls, us in shared(d):
            for c in cls:
                out[c].append((d["id"], pin))
    return out


def check(targets=()):
    """Errors: pins of a class that is `error` (unclassified, a probable wiring error)."""
    errs = []
    for family, d in devices(targets):
        for pin, cls, us in shared(d):
            bad = [c for c in cls if CLASSES[c][0] == "error"]
            if bad:
                errs.append(f"devices/{family}: {d['id']} GPIO{pin}: {', '.join(bad)} "
                            f"({'; '.join(describe(u) for u in functions(us))}): {CLASSES[bad[0]][1]}")
    return errs


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("targets", nargs="*")
    ap.add_argument("--summary", action="store_true")
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    if a.check:
        errs = check(a.targets)
        print("\n".join(errs) or "no unexplained shared pins", file=sys.stderr if errs else sys.stdout)
        sys.exit(1 if errs else 0)
    if a.summary:
        for c, hits in sorted(summary(a.targets).items(), key=lambda kv: -len(kv[1])):
            devs = sorted({d for d, _ in hits})
            print(f"{c:14} {CLASSES[c][0]:9} {len(hits):4} pins {len(devs):4} devices  e.g. {', '.join(devs[:4])}")
        return
    print("\n".join(report(a.targets)))


if __name__ == "__main__":
    main()
