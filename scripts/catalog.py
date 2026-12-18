#!/usr/bin/env python3
"""Write docs/catalog.md from every devices/*/src/*/device.toml, firmware.toml and README.md, the
chip directories crates/chips/src/<function>/<chip>/ and the SoC directories crates/soc/<soc>/:
which device is built from which chips, which of those are modelled, which firmware each device
has, and which boards, chips and SoCs are documented (a README, no model) but not emulated yet.
Also checks the files for mistakes (the proofs of a firmware.toml with scripts/regress.py's
rules: every emulated device has one, and every golden picture belongs to one), and that every
relative link in a Markdown file resolves.

    python3 scripts/catalog.py           # writes docs/catalog.md
    python3 scripts/catalog.py --check   # fails if docs/catalog.md is not up to date

Needs Python 3.11 or later (tomllib).
"""
import os
import pathlib
import re
import sys
import tomllib

import regress

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHIPS = ROOT / "crates/chips/src"
SOCS = ROOT / "crates/soc"
OUT = ROOT / "docs/catalog.md"
FIELDS = {"name", "devices", "kind", "format", "offset", "url", "build", "file", "sha256", "notes", "proof", "parts"}
FORMATS = {"merged-bin", "app-bin", "elf", "zip"}
errors = []


def merge(base, over):
    """`over` laid onto `base` as board-kit does: tables member by member, other values replaced."""
    out = dict(base)
    for k, v in over.items():
        out[k] = merge(out[k], v) if isinstance(v, dict) and isinstance(out.get(k), dict) else v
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


def soc_dirs():
    """{soc: (path, modelled)} for every crates/soc/<soc>/ with a Cargo.toml or a README.md."""
    return {d.name: (d, (d / "Cargo.toml").exists()) for d in sorted(SOCS.iterdir())
            if (d / "Cargo.toml").exists() or (d / "README.md").exists()}


def check_firmware(fw_path, firmware, ids):
    for fw in firmware:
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
        for d in fw.get("devices", []):
            if d not in ids:
                errors.append(f"{fw_path}: {fw.get('name')} names {d}, which device.toml does not have")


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


def check_links():
    """Every relative link in the repository's Markdown files must name a file or directory."""
    skip = {".git", "target", "firmware", "ai.tmp", "node_modules", ".claude"}
    for top, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in skip]
        for f in files:
            if not f.endswith(".md"):
                continue
            md = pathlib.Path(top) / f
            text = re.sub(r"```.*?```", "", md.read_text(), flags=re.S)
            for target in re.findall(r"\]\(([^)\s]+)\)", text):
                if re.match(r"^[a-zA-Z][a-zA-Z+.-]*:", target) or target.startswith(("#", "<")):
                    continue
                if not (md.parent / target.split("#", 1)[0]).exists():
                    errors.append(f"{md.relative_to(ROOT)}: link to {target}, which does not exist")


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


def main():
    check_links()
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
    lines += ["", "## Firmware", "",
              "`sh scripts/fetch-firmware.sh [WHAT]` downloads these into `firmware/`; it fetches the firmware of",
              "the documented boards (counted in their table) the same way.", "",
              "| Family | Firmware | Kind | Format | Devices |", "| --- | --- | --- | --- | --- |"]
    for vendor, family, info, devices, firmware, dir in fams:
        for fw in firmware:
            devs = fw.get("devices", [d["id"] for d in devices])
            lines.append(f"| {vendor}/{family} | [{fw.get('name')}]({fw.get('url') or '../' + fw['build'].split()[0]}) | {fw.get('kind')} | {fw.get('format')} | {', '.join(devs)} |")
    text = "\n".join(lines) + "\n"
    if errors:
        print("\n".join(errors), file=sys.stderr)
        sys.exit(1)
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text() != text:
            print(f"{OUT.relative_to(ROOT)} is out of date: run python3 scripts/catalog.py", file=sys.stderr)
            sys.exit(1)
        return
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
