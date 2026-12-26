#!/usr/bin/env python3
"""Write docs/catalog.md from every devices/*/src/*/device.toml, firmware.toml and README.md, the
chip directories crates/chips/src/<function>/<chip>/ and the SoC directories crates/soc/<soc>/:
which device is built from which chips, which of those are modelled, which firmware each device
has, and which boards, chips and SoCs are documented (a README, no model) but not emulated yet.
Also writes the firmware catalog, docs/firmware.md and docs/firmware.json: every image of every
firmware.toml, where it comes from and what it was proven to do in the emulator (the JSON's
schema is described at `firmware_docs`). Also checks the files for mistakes (the proofs of a
firmware.toml with scripts/regress.py's rules: every emulated device has one, and every golden
picture belongs to one), and that every relative link in a Markdown file resolves.

    python3 scripts/catalog.py           # writes docs/catalog.md, docs/firmware.md, docs/firmware.json
    python3 scripts/catalog.py --check   # fails if any of them is not up to date

Needs Python 3.11 or later (tomllib).
"""
import functools
import json
import os
import pathlib
import re
import sys
import tomllib
import urllib.parse

import regress

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHIPS = ROOT / "crates/chips/src"
SOCS = ROOT / "crates/soc"
OUT = ROOT / "docs/catalog.md"
FW_MD = ROOT / "docs/firmware.md"
FW_JSON = ROOT / "docs/firmware.json"
COVERAGE = ROOT / "docs/coverage.json"
EVIDENCE = "CONTRIBUTING.md#evidence-levels"
FW_SCHEMA = 1
FIELDS = {"name", "devices", "kind", "format", "offset", "url", "build", "file", "sha256", "size", "notes", "proof",
          "parts", "members", "version", "chip", "source", "status", "status_notes", "status_link"}
FORMATS = {"merged-bin", "app-bin", "elf", "zip"}
# what `status` may say of the devices of an image that no proof covers
STATES = {"partial", "firmware-bug", "not-run"}
# addresses on GitHub whose file stays: a commit's, and a release's assets
PINNED = re.compile(r"https://(raw\.githubusercontent\.com/[^/]+/[^/]+/[0-9a-f]{40}/"
                    r"|github\.com/[^/]+/[^/]+/(raw/[0-9a-f]{40}/|releases/download/))")
errors = []


def merge(base, over, wiring=False):
    """`over` laid onto `base` as board-kit does: tables member by member, other values replaced;
    within `wiring`, lists of tables with an `id` merged by id (`omit = true` removes one) and
    each named line replaced whole."""
    out = dict(base)
    by_id = lambda a: isinstance(a, list) and all(isinstance(e, dict) and "id" in e for e in a)
    for k, v in over.items():
        inner = wiring or k == "wiring"
        if wiring and k == "lines" and isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = {**out[k], **v}
        elif isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = merge(out[k], v, inner)
        elif inner and wiring and by_id(v) and by_id(out.get(k)):
            items = [dict(e) for e in out[k]]
            for e in v:
                e = dict(e)
                omit = e.pop("omit", False)
                at = next((i for i, x in enumerate(items) if x["id"] == e["id"]), None)
                if at is not None and omit:
                    del items[at]
                elif at is not None:
                    items[at] = merge(items[at], e, True)
                elif not omit:
                    items.append(e)
            out[k] = items
        else:
            out[k] = v
    return out


def chip_dirs():
    """{chip: (function, path, model)} for every crates/chips/src/<function>/<chip>/ with a mod.rs
    or a README.md; model is "yes", "stub" or None (documented only)."""
    found = {}
    for dir in sorted(d for d in CHIPS.glob("*/*") if d.is_dir()):
        function, chip = dir.parent.name, dir.name
        mod = dir / "mod.rs"
        if mod.exists():
            doc = "\n".join(l[3:].strip() for l in mod.read_text().splitlines() if l.startswith("//!"))
            model = "stub" if doc.lower().startswith("stub") else "yes"
        elif (dir / "README.md").exists():
            model = None
        else:
            continue
        if chip in found:
            errors.append(f"{dir}: chip {chip} is also under {found[chip][0]}/")
        found[chip] = (function, dir, model)
    return found


@functools.cache
def soc_dirs():
    """{soc: (path, modelled)} for every crates/soc/<soc>/ with a Cargo.toml or a README.md."""
    return {d.name: (d, (d / "Cargo.toml").exists()) for d in sorted(SOCS.iterdir())
            if (d / "Cargo.toml").exists() or (d / "README.md").exists()}


def url_mistake(url):
    """What is wrong with the address of a firmware image, or None. A branch of a repository moves,
    and with it the file: an address on GitHub names a commit or a release. (A tag in place of the
    commit is refused too: nothing in the address tells it from a branch.) Characters no URL may
    have (RFC 3986: spaces, brackets in a path) make curl refuse the address."""
    if not re.fullmatch(r"https?://[A-Za-z0-9._~:/?#@!$&'()*+,;=%-]+", url):
        return "has characters that must be percent-encoded"
    if re.match(r"https?://([\w-]+\.)*(github|githubusercontent)\.com/", url, re.I) and not PINNED.match(url):
        return "names no commit: pin it to the full hash of one whose file has the sha256 (or to a release)"
    return None


def check_firmware(fw_path, firmware, ids):
    for fw in firmware:
        for at in [fw, *fw.get("parts", [])]:
            if "url" in at and (why := url_mistake(at["url"])):
                errors.append(f"{fw_path}: {fw.get('name', '?')}: url {at['url']} {why}")
        for key in ("name", "kind", "format"):
            if key not in fw:
                errors.append(f"{fw_path}: {fw.get('name', '?')} has no {key}")
        # an image is downloaded from its url, or built by a script of this repository
        if ("url" in fw) == ("build" in fw):
            errors.append(f"{fw_path}: {fw.get('name', '?')} needs either a url or a build")
        if "build" in fw and ("file" not in fw or not (ROOT / fw["build"].split()[0]).is_file()):
            errors.append(f"{fw_path}: {fw.get('name', '?')}: a build needs a file and a script of this repository")
        for key in sorted(set(fw) - FIELDS):
            errors.append(f"{fw_path}: {fw.get('name', '?')} has {key}, which is not a firmware field")
        if fw.get("format") not in FORMATS:
            errors.append(f"{fw_path}: {fw.get('name', '?')} has format {fw.get('format')!r}, not one of {sorted(FORMATS)}")
        for part in fw.get("parts", []):
            for key in sorted(set(part) - {"offset", "url", "file", "sha256"}):
                errors.append(f"{fw_path}: {fw.get('name', '?')}: a part has {key}, which is not a part field")
            if "offset" not in part or "url" not in part:
                errors.append(f"{fw_path}: {fw.get('name', '?')}: a part needs an offset and a url")
        # a zip archive of several images: the members flashed together, at their offsets
        for member in fw.get("members", []):
            if set(member) != {"offset", "file"}:
                errors.append(f"{fw_path}: {fw.get('name', '?')}: a member needs an offset and a file, nothing else")
        if "members" in fw and fw.get("format") != "zip":
            errors.append(f"{fw_path}: {fw.get('name', '?')}: members belong to a zip archive")
        for d in fw.get("devices", []):
            if d not in ids:
                errors.append(f"{fw_path}: {fw.get('name')} names {d}, which device.toml does not have")
        where = f"{fw_path}: {fw.get('name', '?')}"
        if "size" in fw and (not isinstance(fw["size"], int) or isinstance(fw["size"], bool) or fw["size"] <= 0):
            errors.append(f"{where}: size must be a positive number of bytes")
        for key in ("version", "source", "status_notes", "status_link", "notes"):
            if key in fw and not isinstance(fw[key], str):
                errors.append(f"{where}: {key} must be a string")
        if "build" in fw and not fw.get("source"):
            errors.append(f"{where}: a build needs a source (what the build is pinned to)")
        if "chip" in fw and fw["chip"] not in soc_dirs():
            errors.append(f"{where}: chip {fw['chip']!r} is not a directory of crates/soc")
        if fw.get("kind") == "coprocessor" and "chip" not in fw:
            errors.append(f"{where}: a coprocessor image needs a chip (the SoC it runs on)")
        if "status" in fw and fw["status"] not in STATES:
            errors.append(f"{where}: status {fw['status']!r} is not one of {sorted(STATES)}")
        if ("status" in fw) != ("status_notes" in fw):
            errors.append(f"{where}: status and status_notes go together")
        if "status_link" in fw:
            if "status" not in fw:
                errors.append(f"{where}: a status_link needs a status")
            target = fw["status_link"]
            path, _, anchor = target.partition("#")
            if not re.match(r"^https?://", target) and not (ROOT / path).exists():
                errors.append(f"{where}: status_link {target} is neither a URL nor a path of this repository")
            elif anchor and path.endswith(".md") and not re.match(r"^https?://", target) and anchor not in anchors(ROOT / path):
                errors.append(f"{where}: status_link {target}: {path} has no such heading")


def readme_links(readme):
    """The repository paths a README links to, relative to the root."""
    out = set()
    for target in re.findall(r"\]\(([^)\s]+)\)", readme.read_text()):
        if re.match(r"^[a-zA-Z][a-zA-Z+.-]*:", target) or target.startswith("#"):
            continue
        path = (readme.parent / target.split("#", 1)[0]).resolve()
        if path.is_relative_to(ROOT):
            out.add(path.relative_to(ROOT).as_posix().removesuffix("/README.md"))
    return out


def first_clause(text):
    """`text` up to its first semicolon outside parentheses."""
    depth = 0
    for i, ch in enumerate(text):
        depth += {"(": 1, ")": -1}.get(ch, 0)
        if ch == ";" and depth <= 0:
            return text[:i].strip()
    return text.strip()


@functools.cache
def anchors(md):
    """The anchors GitHub gives a Markdown file's headings (lower case, punctuation dropped, spaces
    as hyphens, `-1`, `-2` for repeats), and those of explicit `<a id>` or `<a name>` tags."""
    out, seen = set(), {}
    text = re.sub(r"```.*?```", "", md.read_text(), flags=re.S)
    for heading in re.findall(r"^#{1,6} +(.*?) *#*$", text, re.M):
        heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)
        slug = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        n = seen.get(slug, 0)
        seen[slug] = n + 1
        out.add(slug if n == 0 else f"{slug}-{n}")
    out |= set(re.findall(r"<a (?:id|name)=\"([^\"]+)\"", text))
    return out


def check_links():
    """Every relative link in the repository's Markdown files must name a file or directory, and
    an anchor in a Markdown file must name one of its headings."""
    skip = {".git", "target", "firmware", "ai.tmp", "node_modules", ".claude"}
    for top, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in skip]
        for f in files:
            if not f.endswith(".md"):
                continue
            md = pathlib.Path(top) / f
            if md in (OUT, FW_MD):
                continue    # generated: their links come from files checked here and in check_firmware
            text = re.sub(r"```.*?```", "", md.read_text(), flags=re.S)
            for target in re.findall(r"\]\(([^)\s]+)\)", text):
                if re.match(r"^[a-zA-Z][a-zA-Z+.-]*:", target) or target.startswith("<"):
                    continue
                path, _, anchor = target.partition("#")
                dest = md.parent / path if path else md
                if not dest.exists():
                    errors.append(f"{md.relative_to(ROOT)}: link to {target}, which does not exist")
                elif anchor and dest.is_file() and dest.suffix == ".md" and anchor not in anchors(dest):
                    errors.append(f"{md.relative_to(ROOT)}: link to {target}, a heading {dest.name} does not have")


def check_correctness():
    """Every crate and SoC README says how its model is known to work: a `## Correctness` section
    linking the evidence levels of CONTRIBUTING.md (format there too). The sections
    of the chip and device family READMEs are written by `correctness_sections`; every chip model
    needs a README to hold it."""
    readmes = {d / "README.md" for d in (p.parent for p in ROOT.glob("crates/**/Cargo.toml") if "target" not in p.parts)}
    readmes = {r for r in readmes if CHIPS not in r.parents} | set(SOCS.glob("*/README.md"))
    for mod in sorted(CHIPS.glob("*/*/mod.rs")):
        if not (mod.parent / "README.md").exists():
            errors.append(f"{mod.parent.relative_to(ROOT)}: a chip model without a README.md (its sources and its ## Correctness section)")
    for readme in sorted(readmes):
        where = readme.relative_to(ROOT)
        if not readme.exists():
            errors.append(f"{where.parent}: a crate without a README.md (it needs at least its ## Correctness section)")
            continue
        m = re.search(r"^## Correctness\n(.*?)(?=^## |\Z)", readme.read_text(), re.M | re.S)
        if not m:
            errors.append(f"{where}: no ## Correctness section (see CONTRIBUTING.md, Evidence levels)")
        elif EVIDENCE not in m.group(1) or not re.search(r"^- E[0-5]", m.group(1), re.M):
            errors.append(f"{where}: its ## Correctness section needs evidence lines (- E0..E5) and a link to {EVIDENCE}")


# --- what the proofs reached (docs/coverage.json, written by scripts/regress.py --coverage) ----

def load_coverage(path=COVERAGE):
    """{"device/name": {"parts": [...], "blocks": {soc: [...]}, "unmodelled": {soc: [...]}}}."""
    return json.loads(path.read_text())["proofs"] if path.exists() else {}


@functools.cache
def chip_source(dir):
    return "".join(f.read_text() for f in sorted(pathlib.Path(dir).glob("*.rs")))


def chips_of(part, components, chips):
    """The chip directories a coverage entry stands for. A model is named by its type
    (`chips::<function>::<module>::Type`, inside whatever wrapper carries it), a panel by its spec's
    name (`panel:NAME`, defined as a string in one display directory). A chip directory that only
    re-exports a shared model (`super::<module>::`) stands for the model where the device carries
    it rather than the model's own directory."""
    if part.startswith("panel:"):
        # the spec's name is defined in the chip's directory, or is the controller's name with the
        # module's after it (`ILI9341V-ES3C28P`, a spec a device derives); else the device's only display
        name = part[6:]
        token = re.sub(r"[^a-z0-9]", "", re.split(r"[-_ ]", name.lower())[0])
        shown = [c for c in components if c in chips and chips[c][0] == "display" and chips[c][2]]
        found = {c for c, (function, dir, model) in chips.items() if function == "display" and model and f'"{name}"' in chip_source(dir)}
        found |= {c for c in shown if token.startswith(c)}
        if not found & set(components) and len(shown) == 1:
            found = set(shown)
    else:
        found = set()
        for function, module in re.findall(r"chips::(\w+)::(\w+)::", part):
            if module in chips and chips[module][0] == function and chips[module][2]:
                found.add(module)
            found |= {c for c in components if c in chips and chips[c][2] and c != module
                      and re.search(rf"\b{module}::", chip_source(chips[c][1]))}
    carried = found & set(components)
    return carried or found


def proof_reach(coverage, devices, chips):
    """{(device, proof): set of chip directories its run reached} from the coverage record."""
    out = {}
    for key, entry in coverage.items():
        device, name = key.split("/", 1)
        components = devices.get(device, {}).get("components", [])
        out[(device, name)] = set().union(*[chips_of(part, components, chips) for part in entry.get("parts", [])])
    return out


def plural(n, word, words=None):
    return f"{n} {word if n == 1 else words or word + 's'}"


def section(text, name):
    """The body of a README's `## name` section, or None."""
    m = re.search(rf"^## {re.escape(name)}\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    return m.group(1) if m else None


def count_tests(path):
    files = [path] if path.is_file() else sorted(path.rglob("*.rs"))
    return sum(f.read_text().count("#[test]") for f in files)


def count_guesses(dir):
    """Lines of the code that call something a guess (CONTRIBUTING: a guess says so in a comment),
    and the `guess` fields of a device.toml's wiring."""
    code = sum(1 for f in sorted(dir.rglob("*.rs")) for l in f.read_text().splitlines() if re.search(r"guess", l, re.I))
    toml = dir / "device.toml"
    return code + (len(re.findall(r"\bguess = ", toml.read_text())) if toml.exists() and "wiring" in toml.read_text() else 0)


# --- the wiring of a family built from data (device.toml's `wiring`) ---------------------------

def line_text(line):
    """A line of the wiring in words: its source, active level, pull, threshold, curve."""
    if isinstance(line, int):
        return f"GPIO{line}"
    if isinstance(line, str):
        return line
    if line.get("all") or line.get("any"):
        word = " and " if line.get("all") else " or "
        text = "(" + word.join(line_text(x) for x in line.get("all") or line.get("any")) + ")"
    else:
        text = line.get("from", "?")
    if line.get("active") == "low":
        text += ", active low"
    if line.get("pull"):
        text += f", pulled {'up' if line['pull'] in ('up', 'high') else 'down'}"
    if line.get("min_mv"):
        text += f", on from {line['min_mv']} mV"
    if line.get("curve"):
        c = dict(line["curve"])
        text += f", {c.pop('name')} curve (" + ", ".join(f"{k} {v}" for k, v in c.items()) + ")"
    if line.get("gate") is not None:
        text += f", while {line_text(line['gate'])}"
    return text


def gpio_of(line):
    """The SoC pin a line is, when it is a plain pin."""
    if isinstance(line, int):
        return line
    src = line if isinstance(line, str) else line.get("from", "") if isinstance(line, dict) else ""
    m = re.fullmatch(r"gpio(\d+)", src or "")
    return int(m.group(1)) if m else None


def wiring_rows(w):
    """{GPIO: [what it is wired to]} and {line: text} of one device's wiring."""
    pins = {}
    put = lambda pin, text: pin == 255 or pins.setdefault(pin, []).append(text)  # 255: no pin
    for b in w.get("bus", []):
        for name in ("sda", "scl", "sclk", "mosi", "miso", "mclk", "bclk", "ws", "dout", "din", "tx", "rx", "clk", "cmd", "wr",
                     "xclk", "pclk", "vsync", "href"):
            if name in b:
                put(b[name], f"{b['kind'].upper()} `{b['id']}` {name.upper()}")
        for name, l in b.get("lines", {}).items():
            pin = gpio_of(l)
            if pin is not None:
                put(pin, f"{b['kind'].upper()} `{b['id']}` {name.upper()}")
        names = {"i80": [f"D{i}" for i in range(8)], "dvp": [f"D{i}" for i in range(8)],
                 "hub75": "R1 G1 B1 R2 G2 B2 A B C D E LAT OE CLK".split()}.get(b["kind"])
        for i, d in enumerate(b.get("data", [])):
            if d != 255:
                put(d, f"{b['kind'].upper()} `{b['id']}` {names[i] if names and i < len(names) else f'DAT{i}'}")
    lines = w.get("lines", {})
    for p in w.get("part", []):
        name = f"{p['id']} ({p.get('chip') or p.get('part') or p.get('hook')})"
        for key in ("cs", "reset", "supply", "analog_supply", "enable", "backlight", "pwdn"):
            if key in p:
                pin = gpio_of(p[key]) if not isinstance(p[key], str) or p[key] not in lines else gpio_of(lines[p[key]])
                if pin is not None:
                    put(pin, f"{name} {key.upper() if key in ('cs', 'pwdn') else key.replace('_', ' ')}")
        for key, word in (("dc", "D/C"), ("busy", "BUSY"), ("int", "INT"), ("te", "TE")):
            if key in p:
                put(p[key], f"{name} {word}")
        for key, word in (("din", "data out to the SoC"), ("dout", "data in from the SoC")):
            if key in p:
                put(p[key], f"{name} {word}")
        for l in p.get("uart_lines", []):
            put(l["pin"], f"{name} {l['name'].upper()}" + (" (from the part)" if l.get("by") == "part" else ""))
    for n, l in lines.items():
        pin = gpio_of(l)
        if pin is not None:
            put(pin, f"line `{n}`")
    for k in w.get("key", []):
        if "pin" in k:
            put(k["pin"], f"key `{k['id']}`" + (" (high while held)" if k.get("active") == "high" else ""))
        if "encoder" in k:
            put(k["encoder"][0], f"encoder `{k['id']}` CLK")
            put(k["encoder"][1], f"encoder `{k['id']}` DT")
    for l in w.get("ladder", []):
        keys = ", ".join(f"{k['id']} {k['volts']} V" for k in w.get("key", []) if k.get("ladder") == l["pin"])
        put(l["pin"], f"key ladder ({keys}; idle {l['idle_v']} V)")
    for s in w.get("strip", []):
        put(s["pin"], f"LED strip `{s['id']}` ({s['leds']})")
    for p in w.get("pull", []):
        put(p["pin"], f"pulled {p['level']}")
    for i in w.get("input", []):
        if i["to"].startswith("gpio"):
            put(int(i["to"][4:]), f"driven from {line_text(i['from'])}")
    for pins in w.get("wire", []):
        for p in pins:
            put(p, "wired to " + ", ".join(f"GPIO{q}" for q in pins if q != p))
    for a in w.get("analog", []):
        put(a["pin"], f"analog, {line_text(a['from'])}")
    if "battery" in w:
        put(w["battery"]["pin"], f"battery / {round(1 / w['battery']['ratio'], 2)}")
    if "coprocessor" in w:
        cp = w["coprocessor"]
        pin = gpio_of(cp["enable"]) if not isinstance(cp["enable"], str) or cp["enable"] not in lines else gpio_of(lines[cp["enable"]])
        if pin is not None:
            put(pin, f"co-processor ({cp['soc']}) enable")
    texts = {n: line_text(l) for n, l in lines.items()}
    parts = {}
    for p in w.get("part", []):
        where = [f"0x{p['address']:02x}"] if "address" in p else []
        if p.get("addresses"):
            where.append(" / ".join(f"0x{a:02x}" for a in p["addresses"]))
        if p.get("behind"):
            where.append(f"behind {p['behind']}")
        if "cs" in p:
            where.append(f"CS {line_text(p['cs'])}" if gpio_of(p["cs"]) is None else f"CS GPIO{gpio_of(p['cs'])}")
        if "after" in p:
            where.append(f"after {p['after']}")
        wired = []
        for key in ("reset", "supply", "analog_supply", "enable", "backlight", "pwdn"):
            if key in p:
                what = key.replace("_", " ")
                wired.append(f"{what} `{p[key]}`" if isinstance(p[key], str) and p[key] in lines else f"{what} {line_text(p[key])}")
        if p.get("echo_of"):
            wired.append(f"echo reference: inputs {', '.join(map(str, p.get('echo_inputs', [])))} hear {p['echo_of']}")
        if p.get("measures"):
            wired.append("measures " + ", ".join(p["measures"]))
        chip = p.get("chip") or "—"
        if p.get("part"):
            chip += f" ({p['part']})"
        if p.get("hook"):
            chip = f"hook `{p['hook']}`"
        parts[p["id"]] = f"{chip} | {p.get('bus') or p.get('i2s') or ''} | {', '.join(where)} | {'; '.join(wired)}"
    return {pin: "; ".join(t) for pin, t in pins.items()}, texts, parts


def wiring_section(devs):
    """The body of a family README's `## Wiring` section, from its devices' wiring: a table of the
    SoC's pins and a list of the lines, each marked with the devices it is on when not on all."""
    wired = [d for d in devs if d.get("wiring")]
    if not wired:
        return None
    ids = [d["id"] for d in wired]
    def collect(index):
        rows = {}
        for d in wired:
            for key, text in wiring_rows(d["wiring"])[index].items():
                rows.setdefault(key, {}).setdefault(text, []).append(d["id"])
        return rows
    def cell(variants):
        if len(variants) == 1 and len(next(iter(variants.values()))) == len(ids):
            return next(iter(variants))
        return "; ".join(f"{t} ({', '.join(v)})" if len(v) < len(ids) else t for t, v in variants.items())
    lines = ["", "Generated by `scripts/catalog.py` from the `wiring` of [device.toml](device.toml);",
             "`m5emu --wiring <device>` prints it as JSON.", "", "| GPIO | wired to |", "| --- | --- |"]
    pins = collect(0)
    lines += [f"| {pin} | {cell(pins[pin])} |" for pin in sorted(pins)]
    import pinshare
    share = {}
    for d in wired:
        for pin, cls, us in pinshare.shared(d):
            text = f"{', '.join(cls)} | {'; '.join(pinshare.describe(u) for u in pinshare.functions(us))}"
            share.setdefault(pin, {}).setdefault(text, []).append(d["id"])
    if share:
        lines += ["", "Pins with more than one use, by the class of `scripts/pinshare.py` that explains each "
                  "(its `CLASSES` say why):", "", "| GPIO | class | uses |", "| --- | --- | --- |"]
        for pin in sorted(share):
            for text, on in share[pin].items():
                lines.append(f"| {pin}{'' if len(on) == len(ids) else ' (' + ', '.join(on) + ')'} | {text} |")
    parts = collect(2)
    lines += ["", "| Part | Chip | Bus | Address, select | Lines |", "| --- | --- | --- | --- | --- |"]
    for part in parts:
        for text, on in parts[part].items():
            lines.append(f"| {part}{'' if len(on) == len(ids) else ' (' + ', '.join(on) + ')'} | {text} |")
    named = collect(1)
    if named:
        lines += ["", "Lines (asserted when the source is high, or a rail is on, unless marked):", ""]
        lines += [f"- `{n}`: {cell(named[n])}" for n in sorted(named)]
    def tables(w):
        yield from w.get("part", []) + w.get("key", []) + w.get("bus", []) + w.get("ladder", []) + w.get("input", []) + w.get("analog", [])
        yield from (l for l in w.get("lines", {}).values() if isinstance(l, dict))
        yield w.get("load", {})
        yield w.get("coprocessor", {})
    guesses = sorted({t["guess"] for d in wired for t in tables(d["wiring"]) if t.get("guess")})
    if guesses:
        lines += ["", "Guesses marked in the data:", ""] + [f"- {g}" for g in guesses]
    assumed = sorted({t["assumed"] for d in wired for t in tables(d["wiring"]) if t.get("assumed")})
    if assumed:
        lines += ["", "The state the model shows the board in:", ""] + [f"- {a}" for a in assumed]
    return "\n".join(lines) + "\n\n"


@functools.cache
def fuzzed():
    """{chip module: what crates/chips/tests/fuzz.rs feeds it}, and the panel spec constants it
    feeds as display command streams."""
    text = (ROOT / "crates/chips/tests/fuzz.rs").read_text()
    out = {}
    for fn, what in (("i2c_chip", "any I2C transaction"), ("spi_part", "any SPI transfer"), ("modem", "any AT command line")):
        body = re.search(rf"^fn {fn}\(.*?^}}", text, re.M | re.S)
        if not body:
            errors.append(f"crates/chips/tests/fuzz.rs: no fn {fn} (scripts/catalog.py reads which chips it feeds)")
            continue
        for module in re.findall(r"chips::\w+::(\w+)::", body.group(0)):
            out.setdefault(module, what)
    specs = re.search(r"^pub fn specs\(\).*?^}", (CHIPS / "display/mod.rs").read_text(), re.M | re.S)
    specs = specs.group(0) if specs else ""
    stream = "any command and data stream"
    for module in re.findall(r"(\w+)::SPECS", specs):
        out.setdefault(module, stream)
    return out, set(re.findall(r"\b([A-Z][A-Z0-9_]+)\b", specs)), stream


# Bullets of a chip's Correctness section that scripts/catalog.py writes; any other bullet is kept.
GENERATED_CHIP_LINE = re.compile(r"^- (E4:|E3: (no unit tests\.|\d+ unit tests? (here|of the shared model))|"
                                 r"E3 \(robustness\): `tests/fuzz\.rs` (feeds|sends)|E2: the facts under \*For the model\*|"
                                 r"E1: \d+ (entr|guess)|E0: not modelled|The model is a stub|\d+ proofs? runs? on devices)")


def chip_correctness(c, function, dir, model, carriers, reached, kinds, up):
    """The body of a chip README's `## Correctness` section: E4 from the proofs' coverage, E3 from
    the tests in its directory (or of the shared model it re-exports) and crates/chips/tests/fuzz.rs,
    E2 from the links under *For the model*, E1 from Known discrepancies or the guesses in the code.
    Bullets written by hand that are none of these are kept after them."""
    text = (dir / "README.md").read_text()
    old = section(text, "Correctness") or ""
    kept, keep = [], False
    for line in old.splitlines():
        if line.startswith("- "):
            keep = not GENERATED_CHIP_LINE.match(line)
        elif not line.startswith("  "):
            keep = False
        if keep:
            kept.append(line)
    lines = []
    if not model:
        lines.append("- E0: not modelled; this directory documents the part for a future model.")
        if carriers:
            n = len(carriers)
            lines.append(f"- {n} {'proof runs' if n == 1 else 'proofs run'} on devices that carry it without a model "
                         f"([catalog]({up}docs/catalog.md#chips)): they show only that firmware gets by without it.")
    else:
        if reached:
            con, gold = kinds(reached)
            lines.append(f"- E4: {plural(len(reached), 'proof')} reached it ({con} with console checks, {gold} with a golden picture) on "
                         f"{plural(len({k[0] for k in reached}), 'device')}, of {len(carriers | reached)} on devices that carry it "
                         f"([coverage]({up}docs/coverage.json)).")
        else:
            lines.append(f"- E4: none: {'no proof runs on a device that carries it' if not carriers else plural(len(carriers), 'proof') + ' on devices that carry it, and none reached it'} "
                         f"([coverage]({up}docs/coverage.json)).")
        source = chip_source(dir)
        # a variant re-exports a model of another directory, or of a file beside the directories
        shared = []
        for module in dict.fromkeys(re.findall(r"(?:super|crate::\w+)::(\w+)::", source)):
            path = CHIPS / function / module
            path = path if path.is_dir() else path.with_suffix(".rs")
            if module != c and path.exists() and module not in ("mod",):
                shared.append((module, path))
        tests = count_tests(dir)
        if tests:
            lines.append(f"- E3: {plural(tests, 'unit test')} here; not reviewed whether their expected values come from the datasheet "
                         "or from the model.")
        else:
            of = next(((m, p, n) for m, p in shared if (n := count_tests(p))), None)
            lines.append(f"- E3: {plural(of[2], 'unit test')} of the shared model ([{of[0]}](../{of[1].name})); none for this variant."
                         if of else "- E3: no unit tests.")
        feeds, consts, stream = fuzzed()
        if re.search(r"impl (\w+::)*(I2cDevice|SpiDevice|UartPart) for", source) and c not in feeds:
            errors.append(f"crates/chips/tests/fuzz.rs: {c} takes input from the guest (I2C, SPI or UART) but no property test feeds it")
        what = feeds.get(c) or (stream if function == "display" and set(re.findall(r"pub const (\w+)", source)) & consts else None)
        if what:
            lines.append(f"- E3 (robustness): `tests/fuzz.rs` sends it {what} without a panic.")
        else:
            via = next(((m, p) for m, p in shared if m in feeds), None)
            if via:
                lines.append(f"- E3 (robustness): `tests/fuzz.rs` sends the shared model ([{via[0]}](../{via[1].name})) "
                             f"{feeds[via[0]]} without a panic.")
        model_facts = section(text, "For the model") or ""
        if "](http" in model_facts or "<http" in model_facts:
            lines.append("- E2: the facts under *For the model* cite pinned drivers or datasheets.")
        known = section(text, "Known discrepancies")
        n = len(re.findall(r"^- ", known, re.M)) if known else 0
        g = count_guesses(dir)
        if n:
            lines.append(f"- E1: {plural(n, 'entry', 'entries')} under [Known discrepancies](#known-discrepancies).")
        elif g:
            lines.append(f"- E1: {plural(g, 'guess', 'guesses')} marked in the code; none listed under Known discrepancies yet.")
        if model == "stub":
            lines.append("- The model is a stub: it answers enough for firmware to go on, nothing more.")
    head = f"[Evidence]({up}{EVIDENCE}) counted by `scripts/catalog.py` (other bullets are kept):"
    return "\n" + head + "\n\n" + "\n".join(lines + kept) + "\n\n"


def family_correctness(dir, devs, proofs, reach, chips, kinds, up):
    """The body of a device family README's `## Correctness` section: its proofs, the modelled
    parts their runs reached, the tests and guesses in its code."""
    ids = {d["id"] for d in devs}
    mine = {k for k in proofs if k[0] in ids}
    con, gold = kinds(mine)
    parts = {c for d in devs for c in d.get("components", []) + d.get("passive", []) if c in chips and chips[c][2]}
    reached = set().union(*[reach.get(k, set()) for k in mine]) & parts
    missed = sorted(parts - reached)
    lines = [f"- E4: {plural(len(mine), 'proof')} on {len({k[0] for k in mine})} of {plural(len(devs), 'device')} "
             f"([firmware.toml](firmware.toml)), {con} with console checks, {gold} with a golden (recorded here); "
             f"they reached {len(reached)} of {plural(len(parts), 'modelled part')}" + (f", not {', '.join(missed)}" if missed else "")
             + f" ([coverage]({up}docs/coverage.json))."]
    tests = count_tests(dir)
    lines.append(f"- E3: {plural(tests, 'unit test')}." if tests else "- E3: no unit tests.")
    g = count_guesses(dir)
    if g:
        lines.append(f"- E1: {plural(g, 'guess', 'guesses')} marked in the code.")
    head = f"[Evidence]({up}{EVIDENCE}) counted by `scripts/catalog.py` (chips: their READMEs):"
    return "\n" + head + "\n\n" + "\n".join(lines) + "\n"


def correctness_sections(fams, chips, socs, coverage=None):
    """The generated parts of the `## Correctness` sections: the whole section of every chip and
    device family README, the `- E4:` line of every SoC README, from what each proof's run reached
    and the code: {README path: its new text}."""
    coverage = load_coverage() if coverage is None else coverage
    devices = {d["id"]: d for f in fams for d in f[3]}
    every = {(p["device"], p["name"]): p for p in regress.proofs()}
    for key in sorted(set(every) - {tuple(k.split("/", 1)) for k in coverage}):
        errors.append(f"{COVERAGE.relative_to(ROOT)}: no coverage of {key[0]}/{key[1]} (python3 scripts/regress.py --coverage {key[0]}/{key[1]})")
    for key in sorted(k for k in coverage if tuple(k.split("/", 1)) not in every):
        errors.append(f"{COVERAGE.relative_to(ROOT)}: {key} is no proof (python3 scripts/regress.py --coverage drops it)")
    reach = proof_reach(coverage, devices, chips)
    def kinds(keys):
        ps = [every[k] for k in keys if k in every]
        return sum(1 for p in ps if p.get("console") or p.get("log")), sum(1 for p in ps if p.get("screen", True))
    link = "docs/coverage.json"
    out = {}
    def put(readme, body):
        """Replace the section's body, or add the section at the end."""
        text = out.get(readme) or readme.read_text()
        m = re.search(r"^## Correctness\n(.*?)(?=^## |\Z)", text, re.M | re.S)
        if m and m.end(1) == len(text):
            body = body.rstrip("\n") + "\n"
        new = text[:m.start(1)] + body + text[m.end(1):] if m else text.rstrip("\n") + "\n\n## Correctness\n" + body
        if new != readme.read_text():
            out[readme] = new
    def replace(readme, up, line):
        text = readme.read_text()
        m = re.search(r"^## Correctness\n(.*?)(?=^## |\Z)", text, re.M | re.S)
        if not m:
            return
        body = m.group(1)
        new = re.sub(r"^- E4:.*$", lambda _: line.replace("UP/", up), body, count=1, flags=re.M) if re.search(r"^- E4:", body, re.M) else \
            re.sub(r"^(- E[0-5])", lambda g: line.replace("UP/", up) + "\n" + g.group(1), body, count=1, flags=re.M)
        if new != body:
            out[readme] = text[:m.start(1)] + new + text[m.end(1):]
    for c, (function, dir, model) in chips.items():
        readme = dir / "README.md"
        if not readme.exists():
            continue
        carriers = {k for k in every if c in devices.get(k[0], {}).get("components", []) + devices.get(k[0], {}).get("passive", [])}
        reached = {k for k, cs in reach.items() if c in cs and k in every}
        up = "../" * len(readme.parent.relative_to(ROOT).parts)
        put(readme, chip_correctness(c, function, dir, model, carriers, reached, kinds, up))
    def put_wiring(readme, body):
        """Replace the `## Wiring` section's body, or add the section before `## Correctness`."""
        text = out.get(readme) or readme.read_text()
        m = re.search(r"^## Wiring\n(.*?)(?=^## |\Z)", text, re.M | re.S)
        if m:
            new = text[:m.start(1)] + body + text[m.end(1):]
        else:
            at = re.search(r"^## Correctness\n", text, re.M)
            new = text[:at.start()] + "## Wiring\n" + body + text[at.start():] if at else text.rstrip("\n") + "\n\n## Wiring\n" + body
        if new != readme.read_text():
            out[readme] = new
    for vendor, family, info, devs, firmware, dir in fams:
        readme = dir / "README.md"
        wiring = wiring_section(devs)
        if readme.exists() and wiring:
            put_wiring(readme, wiring)
        if readme.exists():
            put(readme, family_correctness(dir, devs, every, reach, chips, kinds, "../" * len(dir.relative_to(ROOT).parts)))
    for soc, (dir, modelled) in socs.items():
        readme = dir / "README.md"
        if not modelled or not readme.exists():
            continue
        runs = {tuple(k.split("/", 1)): e for k, e in coverage.items() if soc in e.get("blocks", {}) and tuple(k.split("/", 1)) in every}
        if not runs:
            line = f"- E4: none: no proof runs on the {soc} ([coverage](UP/{link}))."
        else:
            con, gold = kinds(runs)
            main = sum(1 for k in runs if devices.get(k[0], {}).get("chip", {}).get("soc") == soc)
            count = {}
            for e in runs.values():
                for b in e["blocks"][soc]:
                    count[b] = count.get(b, 0) + 1
            ram = {}
            for e in runs.values():
                for b in e.get("unmodelled", {}).get(soc, []):
                    ram[b] = ram.get(b, 0) + 1
            ranked = lambda d: ", ".join(f"{b} {n}" for b, n in sorted(d.items(), key=lambda kv: (-kv[1], kv[0])))
            role = f", {len(runs) - main} of them as a co-processor" if len(runs) > main else ""
            line = (f"- E4: {plural(len(runs), 'proof')} ran on it{role} ({con} with console checks, {gold} with a golden picture). "
                    f"Blocks reached through a model (proofs): {ranked(count)}. "
                    + (f"Blocks without a model (register RAM): {ranked(ram)}. " if ram else "")
                    + f"Recorded by `scripts/regress.py --coverage` ([coverage](UP/{link})).")
        replace(readme, "../" * len(readme.parent.relative_to(ROOT).parts), line)
    return out


def documented():
    """Families with a README.md and firmware.toml but no device.toml: boards not emulated yet."""
    for readme in sorted(ROOT.glob("devices/*/src/*/README.md")):
        dir = readme.parent
        if (dir / "device.toml").exists():
            continue
        vendor, family = dir.parts[-3], dir.name
        text = readme.read_text()
        title = next((l[2:].strip() for l in text.splitlines() if l.startswith("# ")), family)
        summary = {}
        for key in ("Display", "Audio", "Camera"):
            m = re.search(rf"^- {key}: (.*)$", text, re.M)
            summary[key] = first_clause(m.group(1)).replace("|", "/") if m else ""
        fw_path = dir / "firmware.toml"
        firmware = tomllib.loads(fw_path.read_text()).get("firmware", []) if fw_path.exists() else []
        if not fw_path.exists():
            errors.append(f"{fw_path}: missing (an empty file says there is none)")
        check_firmware(fw_path, firmware, [])
        if any(fw.get("proof") for fw in firmware):
            errors.append(f"{fw_path}: a proof needs a device; this board is not emulated")
        yield vendor, family, title, summary, firmware, dir


def families():
    for path in sorted(ROOT.glob("devices/*/src/*/device.toml")):
        vendor, family = path.parts[-4], path.parts[-2]
        doc = tomllib.loads(path.read_text())
        common = doc.get("common", {})
        devices = [merge(common, d) for d in doc.get("device", [])]
        if not devices:
            errors.append(f"{path}: no [[device]]")
        fw_path = path.parent / "firmware.toml"
        firmware = tomllib.loads(fw_path.read_text()).get("firmware", []) if fw_path.exists() else []
        if not fw_path.exists():
            errors.append(f"{fw_path}: missing (an empty file says there is none)")
        check_firmware(fw_path, firmware, [d["id"] for d in devices])
        errors.extend(regress.check_proofs(fw_path.relative_to(ROOT), firmware, {d["id"]: d for d in devices}))
        proven = {regress.proof_device(p, fw, {d["id"]: d for d in devices}) for fw in firmware for p in fw.get("proof", [])}
        for d in devices:
            if d["id"] not in proven:
                errors.append(f"{fw_path.relative_to(ROOT)}: {d['id']} has no proof (a [[firmware.proof]] that runs on it)")
        yield vendor, family, doc.get("family", {}), devices, firmware, path.parent


def link(path):
    """A link from docs/catalog.md."""
    return "../" + path.relative_to(ROOT).as_posix()


# --- the firmware catalog: docs/firmware.md and docs/firmware.json ---------------------------

STATUS_ORDER = ["proven", "partial", "firmware-bug", "not-run", "not-emulated"]
STATUS_TEXT = {"proven": "proven", "partial": "partial", "firmware-bug": "firmware bug",
               "not-run": "not run", "not-emulated": "not emulated"}


def version_of(fw):
    """The image's version: its `version`, else one read from its name (v1.2.3, a bare 1.2.3 or a
    date such as _20261209, not inside parentheses, which name board revisions), else the tag of
    the GitHub release it is downloaded from."""
    if "version" in fw:
        return fw["version"]
    full = fw.get("name", "")
    name = re.sub(r"\([^)]*\)", "", full)
    for pattern, text in ((r"(?:^|[\s_-])[vV](\d+(?:\.\d+)+(?:-[a-z]+(?:\.\d+)*)?)(?![\w.])", name),
                          (r"(?:^|[\s_])(\d+\.\d+\.\d+)(?![\d.])", name),
                          (r"[\s_(,-]((?:20)?\d\d(?:0[1-9]|1[0-2])[0-3]\d)(?![\w.])", full)):
        m = re.search(pattern, text)
        if m:
            return m.group(1)
    m = re.match(r"https://github\.com/[^/]+/[^/]+/releases/download/([^/]+)/", fw.get("url", ""))
    return m.group(1).removeprefix("v") if m else ""


def origin_of(fw):
    """(where the image comes from, a page to look at or None) for an image with a url."""
    url = fw["url"]
    parts = urllib.parse.urlsplit(url)
    path = parts.path.strip("/").split("/")
    page = fw["source"] if re.match(r"^https?://", fw.get("source", "")) else None
    if parts.netloc == "github.com" and len(path) >= 5 and path[2:4] == ["releases", "download"]:
        return f"GitHub {path[0]}/{path[1]} release {urllib.parse.unquote(path[4])}", \
            page or f"https://github.com/{path[0]}/{path[1]}/releases/tag/{path[4]}"
    if parts.netloc == "github.com" and len(path) >= 2:
        return f"GitHub {path[0]}/{path[1]}", page or f"https://github.com/{path[0]}/{path[1]}"
    if parts.netloc == "raw.githubusercontent.com" and len(path) >= 2:
        return f"GitHub {path[0]}/{path[1]}", page or f"https://github.com/{path[0]}/{path[1]}"
    if parts.netloc.endswith(".github.io"):
        return f"GitHub Pages {parts.netloc}", page
    if parts.netloc == "m5burner-cdn.m5stack.com":
        return "M5Burner", page
    return parts.netloc, page


def file_of(fw):
    return fw.get("file") or fw.get("url", "").rsplit("/", 1)[-1]


def proof_checks(p):
    """What a proof checks, as short words, read from its screen, script, options and console
    lines: screen (the screen matches the golden picture), touch, keys, serial (scripted input),
    audio (the console shows the audio path at work), wifi (it joins the access point),
    wifi-setup (it reaches its Wi-Fi setup or soft-AP mode), cellular (a modem on the board joins
    its network), camera, ble, sensors (the world's values), coprocessor (a second SoC runs beside
    it), console (other console lines)."""
    console = " ".join(p.get("console", []) + p.get("log", []))
    verbs = {}
    for line in p.get("script", "").splitlines():
        words = line.split()
        if len(words) > 1:
            verbs.setdefault(words[1], []).append(words[2] if len(words) > 2 else "")
    args = p.get("args", [])
    out = []
    if p.get("screen", True):
        out.append("screen")
    if "touch" in verbs:
        out.append("touch")
    if "board" in verbs or "knob" in verbs:
        out.append("keys")
    if "serial" in verbs:
        out.append("serial")
    if "mic" in verbs or re.search(r"audio|volume|speaker|codec|Si5351|media player|output enable|wake.?word|MN: Command", console, re.I):
        out.append("audio")
    if "--wifi" in args or set(verbs.get("world", [])) & {"bss", "microwave"} or \
            re.search(r"got ip|connected with|sta ip|IP event", console, re.I):
        out.append("wifi")
    elif re.search(r"access point|config AP|beacon|Wi-?Fi Configuration Mode|WiFi config mode|WIFI:T:|wifi_configuring",
                   console, re.I):
        out.append("wifi-setup")
    if re.search(r"Detected modem|PDP Context|Cellular data link up|RNDIS connected success", console):
        out.append("cellular")
    if re.search(r"camera|sc2336|/9j/|take_photo|摄像头|uvc:", console, re.I):
        out.append("camera")
    if "ble" in verbs.get("world", []) or re.search(r"\bBLE\b|GATT", console):
        out.append("ble")
    if set(verbs.get("world", [])) & {"ambient", "pose", "battery"} or "adc" in verbs:
        out.append("sensors")
    if p.get("coprocessor"):
        out.append("coprocessor")
    if console and not set(out) - {"screen", "coprocessor"}:
        out.append("console")
    return out


def firmware_entries(fams, docs):
    """Every image as the catalog describes it, grouped as the families are."""
    socs = soc_dirs()
    vendor_names = {}
    for vendor, family, info, devices, firmware, dir in fams:
        vendor_names.setdefault(vendor, info.get("vendor", vendor))
    families, images, ids = [], [], set()
    rows = [(v, f, True, devices, fw, d) for v, f, info, devices, fw, d in fams] + \
           [(v, f, False, [], fw, d) for v, f, title, summary, fw, d in docs]
    for vendor, family, emulated, devices, firmware, dir in sorted(rows, key=lambda r: (r[0], r[1])):
        readme = dir / "README.md"
        text = readme.read_text() if readme.exists() else ""
        title = next((l[2:].strip() for l in text.splitlines() if l.startswith("# ")), family)
        by_id = {d["id"]: d for d in devices}
        board_socs = sorted({p.rsplit("/", 1)[-1] for p in readme_links(readme) if p.startswith("crates/soc/")}
                            & set(socs)) if readme.exists() else []
        families.append({
            "vendor": vendor, "vendor_name": vendor_names.get(vendor, vendor), "family": family,
            "title": title, "dir": dir.relative_to(ROOT).as_posix(),
            "readme": readme.relative_to(ROOT).as_posix() if readme.exists() else None,
            "emulated": emulated,
            "devices": [{"id": d["id"], "title": d.get("title", ""), "soc": d.get("chip", {}).get("soc")} for d in devices],
            "socs": sorted({d.get("chip", {}).get("soc") for d in devices}) if emulated else board_socs,
        })
        for fw in firmware:
            id = f"{vendor}/{family}/{file_of(fw)}"
            if id in ids:
                errors.append(f"{dir.relative_to(ROOT)}/firmware.toml: two images are saved as {file_of(fw)}")
            ids.add(id)
            devs = fw.get("devices", list(by_id)) if emulated else []
            proofs = []
            for p in fw.get("proof", []):
                proofs.append({"device": regress.proof_device(p, fw, by_id), "role": "main", **p})
            # an image another image's proof runs beside it, on a co-processor
            for other in firmware:
                for p in other.get("proof", []):
                    if p.get("coprocessor") == file_of(fw):
                        proofs.append({"device": regress.proof_device(p, other, by_id), "role": "coprocessor",
                                       "firmware": other["name"], **{k: v for k, v in p.items() if k != "coprocessor"}})
            proven = {p["device"] for p in proofs}
            if "status" in fw and emulated and all(d in proven for d in devs):
                errors.append(f"{dir.relative_to(ROOT)}/firmware.toml: {fw['name']}: status says what no proof shows, "
                              "but every device of the image has a proof")
            per_device = []
            for d in devs:
                if d in proven:
                    state = "proven"
                else:
                    state = fw.get("status", "not-run")
                per_device.append({"id": d, "status": state,
                                   "proofs": [p["name"] for p in proofs if p["device"] == d]})
            if proofs:
                overall = "proven"
            elif "status" in fw:
                overall = fw["status"]
            else:
                # an image for a board, or a variant of one (`devices = []`), not emulated yet
                overall = "not-run" if devs else "not-emulated"
            chips = [fw["chip"]] if "chip" in fw else \
                sorted({by_id[d].get("chip", {}).get("soc") for d in devs}) or families[-1]["socs"]
            if "url" in fw:
                origin, page = origin_of(fw)
            else:
                origin, page = "built by " + fw["build"].split()[0], None
            link_to = fw.get("status_link") or (readme.relative_to(ROOT).as_posix() if readme.exists() else None)
            images.append({
                "id": id, "vendor": vendor, "family": family, "name": fw.get("name"), "kind": fw.get("kind"),
                "version": version_of(fw), "chips": chips, "format": fw.get("format"), "offset": fw.get("offset", 0),
                "file": file_of(fw), "url": fw.get("url"), "build": fw.get("build"), "source": fw.get("source"),
                "origin": origin, "page": page, "sha256": fw.get("sha256"), "size": fw.get("size"),
                "parts": [{"offset": p["offset"], "url": p["url"], "file": p.get("file") or p["url"].rsplit("/", 1)[-1],
                           "sha256": p.get("sha256")} for p in fw.get("parts", [])],
                "members": [{"offset": m["offset"], "file": m["file"]} for m in fw.get("members", [])],
                "notes": fw.get("notes"),
                "status": overall,
                "status_notes": fw.get("status_notes"),
                "status_link": link_to if "status" in fw else None,
                "devices": per_device,
                "proofs": [{
                    "device": p["device"], "name": p.get("name"), "role": p["role"],
                    **({"firmware": p["firmware"]} if p["role"] == "coprocessor" else {}),
                    "seconds": p.get("seconds"), "checks": proof_checks(p),
                    "console": p.get("console", []), "log": p.get("log", []), "absent": p.get("absent", []),
                    "golden": f"tests/golden/{p['device']}/{p.get('name')}.png" if p.get("screen", True) else None,
                    "notes": p.get("notes"),
                } for p in proofs],
            })
    return families, images


def size_text(n):
    if not n:
        return ""
    return f"{n / 1048576:.1f} MB" if n >= 1048576 else f"{(n + 1023) // 1024} KB"


def cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def url(text):
    """A URL as a Markdown link target."""
    return text.replace(" ", "%20").replace("(", "%28").replace(")", "%29")


def anchor(text):
    """The anchor GitHub gives a heading."""
    return re.sub(r"[^\w\- ]", "", text.lower()).replace(" ", "-")


def status_cell(img, device=None):
    """What an image is proven to do (on one device, or on all of them)."""
    state = next((d["status"] for d in img["devices"] if d["id"] == device), img["status"]) if device else img["status"]
    out = f"**{STATUS_TEXT[state]}**"
    if state == "proven":
        proofs = [p for p in img["proofs"] if device is None or p["device"] == device]
        out += ": " + "; ".join(
            f"`{p['name']}`{'' if device else ' on `' + p['device'] + '`'}"
            f"{' (as co-processor of ' + p['firmware'] + ')' if p['role'] == 'coprocessor' else ''} "
            f"{', '.join(p['checks'])}, {p['seconds']:g} s" for p in proofs)
    elif img["status_notes"]:
        out += f": {cell(img['status_notes'])}"
        if img["status_link"]:
            target = img["status_link"] if re.match(r"^https?://", img["status_link"]) else "../" + img["status_link"]
            out += f" ([note]({target}))"
    return out


def firmware_docs(families, images):
    """docs/firmware.md and docs/firmware.json. The JSON's `schema` is FW_SCHEMA; a change that
    removes or renames a member raises it, members may be added without. It holds:

    - `summary`: `images`, `devices`, `families` (emulated), `boards_documented`, `status` (images
      by status), `soc` and `kind` (`{ images, proven, partial, firmware-bug, not-run,
      not-emulated }` by SoC and by kind).
    - `families[]`: `vendor` (directory), `vendor_name`, `family`, `title`, `dir`, `readme`,
      `emulated`, `devices[]` (`id`, `title`, `soc`) and `socs`.
    - `firmware[]`, one per `[[firmware]]` entry: `id` (`<vendor>/<family>/<file>`, unique),
      `vendor`, `family`, `name`, `kind`, `version` (its `version`, else read from the name or the
      GitHub release tag; may be empty), `chips` (SoCs it runs on), `format`, `offset`, `file`,
      `url` or `build` and `source`, `origin` (e.g. `GitHub 78/xiaozhi-esp32 release v2.6.0`,
      `M5Burner`), `page` (a release or vendor page, or null), `sha256`, `size` (bytes, or null),
      `parts[]`, `members[]` (`offset`, `file`), `notes`; `status` (`proven` when a proof runs
      it, else its `status`, else `not-run`, or `not-emulated` for a board or variant that is not
      emulated), `status_notes`, `status_link`, `devices[]` (`id`, `status` on that device,
      `proofs` by name) and `proofs[]` (`device`, `name`, `role`: `main`, or `coprocessor` with
      the `firmware` it runs beside, `seconds`, `checks`, `console`, `log`, `absent`, `golden`
      (picture or null), `notes`). `checks` are read from the proof: `screen`, `touch`, `keys`,
      `serial`, `audio`, `wifi`, `wifi-setup`, `cellular`, `camera`, `ble`, `sensors`,
      `coprocessor`, `console` (explained at the top of docs/firmware.md).
    """
    def count(rows, key):
        out = {}
        for img in rows:
            for k in key(img):
                c = out.setdefault(k, {"images": 0, **{s: 0 for s in STATUS_ORDER}})
                c["images"] += 1
                c[img["status"]] += 1
        return dict(sorted(out.items()))

    by_status = {s: sum(1 for i in images if i["status"] == s) for s in STATUS_ORDER}
    by_soc = count(images, lambda i: i["chips"] or ["?"])
    by_kind = count(images, lambda i: [i["kind"]])
    ndev = sum(len(f["devices"]) for f in families)
    summary = {"images": len(images), "devices": ndev, "families": sum(1 for f in families if f["emulated"]),
               "boards_documented": sum(1 for f in families if not f["emulated"]),
               "status": by_status, "soc": by_soc, "kind": by_kind}
    data = {"schema": FW_SCHEMA, "generated_by": "python3 scripts/catalog.py", "summary": summary,
            "families": families, "firmware": images}
    js = json.dumps(data, indent=1, ensure_ascii=False) + "\n"

    lines = ["# Firmware", "",
             "Generated by `python3 scripts/catalog.py` from the devices' `firmware.toml`, `device.toml` and",
             "`README.md`. Do not edit by hand. The same, for programs: [firmware.json](firmware.json), whose",
             "schema is described in [scripts/catalog.py](../scripts/catalog.py) (`firmware_docs`).",
             "`sh scripts/fetch-firmware.sh [WHAT]` downloads the images (by vendor, family, device or kind);",
             "`python3 scripts/regress.py` runs the proofs.", "",
             "What an image does in the emulator, on a device:", "",
             "- **proven**: a proof (`[[firmware.proof]]`) runs it and checks the result. Each proof is",
             "  given as its name, what it checks and the emulated seconds it runs: `screen` (the screen",
             "  matches its golden picture), `touch`, `keys`, `serial` (scripted input), `audio` (the console",
             "  shows the audio path or speech recognition at work), `wifi` (joins the access point), `wifi-setup` (reaches its",
             "  Wi-Fi setup or soft-AP mode), `cellular` (a modem on the board joins its network), `camera`, `ble`, `sensors`, `coprocessor` (a second SoC",
             "  runs beside it), `console` (other console lines). Read from the proof; its notes, in the",
             "  JSON, say more.",
             "- **partial**: it runs, but stops short in the emulator (where and why are given).",
             "- **firmware bug**: it fails because of the firmware itself, as it would on the board.",
             "- **not run**: no proof runs it (the reason is given where one is known).",
             "- **not emulated**: an image for a board that is documented but not emulated yet.", "",
             "## Summary", "",
             f"{len(images)} images for {ndev} devices in {summary['families']} families and for "
             f"{summary['boards_documented']} boards documented but not emulated yet: "
             + ", ".join(f"{by_status[s]} {STATUS_TEXT[s]}" for s in STATUS_ORDER) + ".", ""]
    head = "| {} | Images | " + " | ".join(STATUS_TEXT[s].capitalize() for s in STATUS_ORDER) + " |"
    rule = "| --- | --- | " + " | ".join("---" for _ in STATUS_ORDER) + " |"
    for title, table in (("SoC", by_soc), ("Kind", by_kind)):
        lines += [head.format(title), rule]
        for k, c in table.items():
            name = f"[{k}](#{anchor(k)})" if title == "Kind" else k
            lines.append(f"| {name} | {c['images']} | " + " | ".join(str(c[s] or "") for s in STATUS_ORDER) + " |")
        lines.append("")

    fam_anchor = {(f["vendor"], f["family"]): anchor(f"{f['vendor']}/{f['family']}") for f in families}
    lines += ["## By kind", "",
              "Every image of a kind, by SoC; the family links to the image's details below.", ""]
    for kind in by_kind:
        lines += [f"### {kind}", "", "| SoC | Firmware | Version | Family | Devices | Status |",
                  "| --- | --- | --- | --- | --- | --- |"]
        rows = sorted((i for i in images if i["kind"] == kind),
                      key=lambda i: (i["chips"], i["vendor"], i["family"], i["name"]))
        for i in rows:
            devs = ", ".join(f"`{d['id']}`" for d in i["devices"]) or "—"
            lines.append(f"| {', '.join(i['chips']) or '?'} | {cell(i['name'])} | {cell(i['version'])} | "
                         f"[{i['vendor']}/{i['family']}](#{fam_anchor[i['vendor'], i['family']]}) | {devs} | "
                         f"**{STATUS_TEXT[i['status']]}** |")
        lines.append("")

    def image_row(i, device=None):
        name = f"[{cell(i['name'])}]({url(i['url'])})" if i["url"] else f"{cell(i['name'])}"
        if i["url"]:
            source = f"[{cell(i['origin'])}]({url(i['page'])})" if i["page"] else cell(i["origin"])
        else:
            script, args = i["build"].split(" ", 1) if " " in i["build"] else (i["build"], "")
            source = f"built by [{script}](../{script}) `{cell(args)}`: {cell(i['source'])}"
        sha = f"`{i['sha256'][:12]}…`" if i["sha256"] else ""
        return (f"| {name} | {i['kind']} | {cell(i['version'])} | {', '.join(i['chips'])} | {i['format']} | "
                f"{size_text(i['size'])} | {sha} | {source} | {status_cell(i, device)} |")

    head = ("| Firmware | Kind | Version | Chip | Format | Size | SHA-256 | Source | Status |\n"
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    lines += ["## By vendor", "",
              "Vendor, family, device. The firmware name links to the download (or the build script), the",
              "source to the release or vendor page where there is one; the full SHA-256 is in the JSON and",
              "the family's `firmware.toml`.", ""]
    vendor = None
    for f in families:
        if f["vendor"] != vendor:
            vendor = f["vendor"]
            lines += [f"### {f['vendor_name']} (`{vendor}`)", ""]
        imgs = [i for i in images if (i["vendor"], i["family"]) == (f["vendor"], f["family"])]
        links = [f"[firmware.toml](../{f['dir']}/firmware.toml)"] + ([f"[README](../{f['readme']})"] if f["readme"] else [])
        lines += [f"#### {f['vendor']}/{f['family']}", "",
                  f"{cell(f['title'])}{'' if f['emulated'] else ' (documented, not emulated yet)'}: "
                  f"{', '.join(links)}.", ""]
        if not imgs:
            lines += ["No firmware can be downloaded for it.", ""]
            continue
        if not f["emulated"]:
            lines += [head] + [image_row(i) for i in imgs] + [""]
            continue
        for d in f["devices"]:
            mine = [i for i in imgs if any(x["id"] == d["id"] for x in i["devices"])]
            lines += [f"##### `{d['id']}` {cell(d['title'])} ({d['soc']})", ""]
            lines += [head] + [image_row(i, d["id"]) for i in mine] + [""] if mine else ["No firmware for it.", ""]
        other = [i for i in imgs if not i["devices"]]
        if other:
            lines += ["##### For a variant that is not emulated", "", head] + [image_row(i) for i in other] + [""]
    return "\n".join(lines) + "\n", js


def main():
    check_links()
    check_correctness()
    chips = chip_dirs()
    socs = soc_dirs()
    fams = list(families())
    proofs = {(p["device"], p["name"]) for p in regress.proofs()}
    for png in sorted(regress.GOLDEN.glob("*/*.png")):
        if (png.parent.name, png.stem) not in proofs:
            errors.append(f"{png.relative_to(ROOT)}: no proof of this name runs on {png.parent.name}")
    docs = list(documented())
    models = {c: v for c, v in chips.items() if v[2]}
    # which family READMEs link to a chip or SoC directory
    linked = {}
    for readme in sorted(ROOT.glob("devices/*/src/*/README.md")):
        family = f"{readme.parts[-4]}/{readme.parts[-2]}"
        for path in readme_links(readme):
            linked.setdefault(path, set()).add(family)
    def boards(dir):
        return len(linked.get(dir.relative_to(ROOT).as_posix(), ()))

    used = {}
    lines = ["# Catalog", "",
             "Generated by `python3 scripts/catalog.py` from the devices' `device.toml`, `firmware.toml` and",
             "`README.md`, the chip directories in `crates/chips/src` and the SoC directories in `crates/soc`.",
             "Do not edit by hand.", ""]
    total = sum(len(f[3]) for f in fams)
    lines += [f"{total} devices in {len(fams)} families; {len(models)} chip models on "
              f"{sum(1 for s in socs.values() if s[1])} SoCs. Documented but not emulated yet: {len(docs)} boards, "
              f"{len(chips) - len(models)} chips, {sum(1 for s in socs.values() if not s[1])} SoCs.", "",
              "## Devices", "",
              "| Device | Family | SoC | Flash / PSRAM | Chips (* = no model yet) | Firmware |",
              "| --- | --- | --- | --- | --- | --- |"]
    for vendor, family, info, devices, firmware, dir in fams:
        for d in devices:
            chip = d.get("chip", {})
            parts = []
            for c in d.get("components", []):
                used.setdefault(c, []).append(d["id"])
                parts.append(c if c in models and models[c][2] == "yes" else f"{c}*")
            for c in d.get("passive", []):
                used.setdefault(c, []).append(d["id"])
            n = sum(1 for fw in firmware if d["id"] in fw.get("devices", [x["id"] for x in devices]))
            soc = chip.get("soc", "?") + (f" ({chip['package']})" if chip.get("package") else "")
            if chip.get("soc") not in socs or not socs[chip["soc"]][1]:
                errors.append(f"{dir / 'device.toml'}: {d['id']} has soc {chip.get('soc')!r}, which crates/soc does not model")
            lines.append(f"| `{d['id']}` {d.get('title', '')} | [{vendor}/{family}]({link(dir)}) | {soc} | "
                         f"{chip.get('flash_mb', 0)} MB / {chip.get('psram_mb', 0)} MB | {', '.join(parts)} | {n} |")
    lines += ["", "## Boards documented, not emulated yet", "",
              "A family directory with a `README.md` (parts, looks, links) and a `firmware.toml` but no",
              "`device.toml`: what is known about the board, the starting point for adding it as a device.", "",
              "| Board | Family | SoC | Display | Audio | Camera | Firmware |", "| --- | --- | --- | --- | --- | --- | --- |"]
    for vendor, family, title, summary, firmware, dir in docs:
        soc = sorted(p.rsplit("/", 1)[-1] for p in readme_links(dir / "README.md") if p.startswith("crates/soc/"))
        lines.append(f"| {title.replace('|', '/')} | [{vendor}/{family}]({link(dir)}) | {', '.join(soc) or '?'} | "
                     f"{summary['Display']} | {summary['Audio']} | {summary['Camera']} | {len(firmware)} |")
    lines += ["", "## SoCs", "",
              "An SoC is modelled when `crates/soc/<soc>` is a crate; a directory with only a `README.md` holds",
              "notes for one that is not.", "",
              "| SoC | Model | Devices | Boards documented |", "| --- | --- | --- | --- |"]
    for s, (dir, modelled) in socs.items():
        name = f"[{s}]({link(dir / 'README.md')})" if (dir / "README.md").exists() else s
        model = f"[yes]({link(dir / 'src')})" if modelled else "—"
        devs = [d["id"] for f in fams for d in f[3] if d.get("chip", {}).get("soc") == s]
        lines.append(f"| {name} | {model} | {', '.join(f'`{d}`' for d in devs) or '—'} | {boards(dir)} |")
    lines += ["", "## Chips", "",
              "A chip is modelled when `crates/chips/src/<function>/<chip>/mod.rs` exists; a stub answers only",
              "what drivers need to start (its documentation begins with \"Stub\"). A directory with only a",
              "`README.md` holds notes for a chip that has no model yet. Boards documented counts the family",
              "READMEs that link to it.", "",
              "| Chip | Function | Model | Used by | Boards documented |", "| --- | --- | --- | --- | --- |"]
    for c, (function, dir, model) in sorted(chips.items(), key=lambda kv: (kv[1][0], kv[0])):
        readme = dir / "README.md"
        name = f"[{c}]({link(readme)})" if readme.exists() else c
        cell = f"[{model}]({link(dir / 'mod.rs')})" if model else "—"
        lines.append(f"| {name} | {function} | {cell} | {', '.join(f'`{u}`' for u in used.get(c, [])) or '—'} | {boards(dir)} |")
    missing = sorted(c for c in used if c not in models)
    passive = {c for f in fams for d in f[3] for c in d.get("passive", [])}
    lines += ["", "## On boards, without a model", "",
              "Passive parts have no control interface: what they do is covered by the SoC's model (an I2S",
              "amplifier plays what I2S sends, a PDM microphone is the browser's).", "",
              "| Part | Kind | Used by |", "| --- | --- | --- |"]
    for c in missing:
        name = f"[{c}]({link(chips[c][1] / 'README.md')})" if c in chips else c
        lines.append(f"| {name} | {'passive' if c in passive else 'needs a model'} | {', '.join(f'`{u}`' for u in used[c])} |")
    import pinshare
    hits = pinshare.summary()
    lines += ["", "## Shared pins", "",
              "SoC pins a device's wiring gives more than one use, by the class `scripts/pinshare.py` gives",
              "them: `benign` (built so), `modelled` (each part hears what the clocks on its pins let it,",
              "`crates/board-kit/src/audio_clock.rs`), `error` (fails `catalog.py --check`).", "",
              "| Class | Verdict | Pins | Devices | Why | For example |", "| --- | --- | --- | --- | --- | --- |"]
    for c, (verdict, why) in pinshare.CLASSES.items():
        devs = sorted({d for d, _ in hits.get(c, [])})
        if devs:
            lines.append(f"| {c} | {verdict} | {len(hits[c])} | {len(devs)} | {why} | {', '.join(f'`{d}`' for d in devs[:3])} |")
    errors.extend(pinshare.check())
    lines += ["", "## Firmware", "",
              "`sh scripts/fetch-firmware.sh [WHAT]` downloads these into `firmware/`; it fetches the firmware of",
              "the documented boards (counted in their table) the same way.", "",
              "| Family | Firmware | Kind | Format | Devices |", "| --- | --- | --- | --- | --- |"]
    for vendor, family, info, devices, firmware, dir in fams:
        for fw in firmware:
            devs = fw.get("devices", [d["id"] for d in devices])
            lines.append(f"| {vendor}/{family} | [{fw.get('name')}]({fw.get('url') or '../' + fw['build'].split()[0]}) | {fw.get('kind')} | {fw.get('format')} | {', '.join(devs)} |")
    text = "\n".join(lines) + "\n"
    entries = firmware_entries(fams, docs)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        sys.exit(1)
    fw_md, fw_json = firmware_docs(*entries)
    outputs = [(OUT, text), (FW_MD, fw_md), (FW_JSON, fw_json)] + sorted(correctness_sections(fams, chips, socs).items())
    if errors:
        print("\n".join(errors), file=sys.stderr)
        sys.exit(1)
    if "--check" in sys.argv:
        stale = [path for path, content in outputs if not path.exists() or path.read_text() != content]
        for path in stale:
            print(f"{path.relative_to(ROOT)} is out of date: run python3 scripts/catalog.py", file=sys.stderr)
        if stale:
            sys.exit(1)
        return
    for path, content in outputs:
        path.write_text(content)
        print(f"wrote {path.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
