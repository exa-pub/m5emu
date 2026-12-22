#!/usr/bin/env python3
"""What firmware complains about on its console, and whether each complaint is explained.

    python3 scripts/complaints.py [DIR ...]      # consoles regress.py kept (default target/regress)
    python3 scripts/complaints.py --class gap    # the lines of one class, with their reasons
    python3 scripts/complaints.py --unused       # entries of the list that matched nothing

Real firmware says when the hardware misbehaves: a calibration that does not end, a chip that does
not answer, a crash. A complaint is a console line of level E or W (ESP-IDF, Arduino, ESPHome and
the C++ logging libraries of vendor demos), a crash or a reset, and any other line that says error
or failed. scripts/complaints.toml explains them by message, never by device:

    [[complaint]]
    class = "silicon"        # a real board prints it too
          | "environment"    # it follows from what we gave the board: no card, no saved Wi-Fi, no camera
          | "gap"            # our model is known to be short here (its README says so)
    match = ["regex", ...]   # searched for in the line without its colour codes and time stamp
    why = "..."              # the condition in the source, or the log of a real board, with a link

scripts/regress.py reports the lines no entry explains and fails on them with --strict. For such a
line, look up its condition in the firmware's source and the logs of real boards. Fix the model when
it is wrong; add an entry when it is not.
"""
import argparse
import collections
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
LIST = ROOT / "scripts/complaints.toml"
CLASSES = ("silicon", "environment", "gap")
ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
# A level and what follows it, wherever it starts: two cores' lines can run into each other.
LEVEL = re.compile(r"""(?:\b(?P<idf>[EW])\ \(\d[\d:.]*\)\ |                # ESP-IDF: E (123) tag:
                       \[\s*\d+\]\[(?P<arduino>[EW])\]|                   # Arduino: [  123][E][file:line]
                       \[(?P<esphome>[EW])\]\[|                           # ESPHome: [E][component:123]:
                       \[\d\d:\d\d:\d\d\]\ \[(?P<short>[EW])\]\ |         # spdlog, short
                       \[(?P<word>warn|error|critical|WARN|ERROR|Warning|Error)\]) # spdlog, Brookesia, LILYGO
                       \s*(?P<text>.*)""", re.X)
# Without a level: ESP-IDF's early log ("W MSPI Timing: ..."), crashes, resets, and any line that
# says so. The mask ROM's first line names the reset's cause: power-on (1) is none.
EARLY = re.compile(r"^(?:\[uart\d\] )?[EW] [A-Za-z_][\w .-]*: ")
CRASH = re.compile(r"Guru Meditation|panic'ed|assert failed|abort\(\) was called|Backtrace:|Traceback|Rebooting\.\.\.|\brst:0x(?!1 )[0-9a-f]+ ")
SAYS = re.compile(r"\berrors?\b(?! < )|\bfail(?:ed|ure|s)?\b|\bno done\b|\bFail\b|\bnot detected\b", re.I)
FINE = re.compile(r"\b0 failed\b|\bfail(?:ed|ure)?s?[:=] *0\b|\berrors?[:=] *0\b", re.I)


def complaints(console):
    """The complaints of a console, one each as text without colours, time stamps and level."""
    found = {}
    for line in re.split(r"[\r\n]+", ANSI.sub("", console)):
        line = line.strip()
        hits = list(LEVEL.finditer(line))
        if hits:
            # a line that ran into another: each from its level on
            for m in hits:
                found.setdefault(m["text"].strip() or line)
        elif EARLY.match(line) or CRASH.search(line) or (SAYS.search(line) and not FINE.search(line)):
            found.setdefault(re.sub(r"^(\[uart\d\] )?[IDV] \(\d+\) ", r"\1", line))
    return list(found)


def alike(line):
    """A complaint without its numbers, to count the distinct ones."""
    line = re.sub(r"0x[0-9a-fA-F]+|\b[0-9a-f]{2}(?::[0-9a-f]{2}){5}\b", "#", line)
    return re.sub(r"\d+", "#", line)[:160]


def entries(path=LIST):
    """The list's entries, their patterns compiled; ValueError names a mistake in it."""
    out = []
    for n, e in enumerate(tomllib.loads(path.read_text()).get("complaint", []), 1):
        where = f"{path.name}: complaint {n} ({(e.get('match') or ['?'])[0]})"
        if set(e) != {"class", "match", "why"} or e["class"] not in CLASSES or not e["match"] or not e["why"].strip():
            raise ValueError(f"{where}: needs class ({', '.join(CLASSES)}), match and why, and nothing else")
        out.append({**e, "patterns": [re.compile(m) for m in e["match"]]})
    return out


def explain(line, known):
    """The entry that explains a complaint, or None."""
    return next((e for e in known if any(p.search(line) for p in e["patterns"])), None)


def unexplained(console, known):
    """The complaints of a console no entry explains, one of each kind."""
    return list({alike(c): c for c in complaints(console) if not explain(c, known)}.values())


def console_of(log):
    """The guest's console in a log regress.py wrote."""
    return log.split("# console\n", 1)[-1].split("\n# emulator\n", 1)[0]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dirs", nargs="*", default=[str(ROOT / "target/regress")], help="directories of <device>/<proof>.log")
    ap.add_argument("--class", dest="kind", choices=CLASSES, help="list the complaints of this class")
    ap.add_argument("--unused", action="store_true", help="list the entries that matched nothing")
    args = ap.parse_args()
    known, seen, proofs, used = entries(), collections.defaultdict(set), 0, collections.Counter()
    for log in sorted(p for d in args.dirs for p in pathlib.Path(d).glob("*/*.log")):
        proofs += 1
        for c in complaints(console_of(log.read_text(errors="replace"))):
            e = explain(c, known)
            seen[(known.index(e) if e else -1, alike(c))].add(f"{log.parent.name}/{log.stem}")
            used[known.index(e) if e else -1] += 1
    count = collections.Counter(known[k]["class"] if k >= 0 else "unexplained" for k, _ in seen)
    print(f"{proofs} consoles, {len(seen)} distinct complaints: " + ", ".join(f"{count[c]} {c}" for c in (*CLASSES, "unexplained")))
    if args.unused:
        for n, e in enumerate(known):
            if not used[n]:
                print(f"  unused: {e['match']}")
    for (k, line), where in sorted(seen.items(), key=lambda x: (x[0][0], -len(x[1]))):
        if (k < 0 and not args.kind) or (k >= 0 and known[k]["class"] == args.kind):
            print(f"  {len(where):4}  {line}  [{sorted(where)[0]}]" + (f"\n        {known[k]['why']}" if k >= 0 else ""))
    sys.exit(1 if count["unexplained"] else 0)


if __name__ == "__main__":
    main()
