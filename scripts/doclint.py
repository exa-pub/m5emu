#!/usr/bin/env python3
"""Size guidance for the repository's Markdown: each file has a size class by its path, and its
text should stay within the class's usual limit, rarely up to its upper one.

    python3 scripts/doclint.py            # every Markdown file of the repository
    python3 scripts/doclint.py FILE...    # these files only
    python3 scripts/doclint.py --table    # the size of every file, largest first

Size is counted in characters of text, as a reader sees it: link URLs, bare URLs, table pipes,
emphasis and heading markers, code fences and Mermaid diagrams do not count, and every run of
whitespace counts as one character, so joining lines changes nothing. Parts that
scripts/catalog.py writes (a `## Correctness` section it counts, a SoC's `- E4:` line) do not
count either.

Lines should be at most 100 characters, rarely 200 (URLs do not count, since they cannot be
broken): a line over 200 fails, and so does nothing else about line length; a file where many lines
exceed 100 gets a note.

Between the usual and the upper limit a file gets a note; over the upper limit it fails (exit 1).
"""
import fnmatch
import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Size classes: (usual, rare upper) characters of text.
CLASSES = {"S": (1000, 2000), "M": (2000, 3000), "L": (3000, 5000)}

# The class of a file: the first pattern its path (relative to the root) matches. `*` does not
# cross a `/`, `**/` stands for any number of directories.
PATTERNS = [
    ("CLAUDE.md", "S"),
    ("README.md", "M"),
    ("CONTRIBUTING.md", "L"),
    ("docs/*.md", "L"),
    ("crates/chips/src/*/*/README.md", "M"),
    ("devices/*/src/*/README.md", "M"),
    ("tests/**/README.md", "S"),
    ("**/README.md", "L"),
    ("**/*.md", "L"),
]

# Generated files, and texts that are not ours to shape.
EXCLUDED = ["docs/catalog.md", "docs/firmware.md", "THIRD_PARTY.md", "licenses/**"]

SKIP_DIRS = {".git", "target", "firmware", "ai.tmp", "node_modules", ".claude"}

LONG, TOO_LONG = 100, 200
# a file gets a note when more than this share of its lines (and more than MANY_MIN) exceed LONG
MANY_SHARE, MANY_MIN = 0.10, 3

REMEDY = ("The fix is to restructure: move facts next to the code they describe and remove what no "
          "reader needs. Do not compress the wording or join lines.")


def match(path, pattern):
    """fnmatch where `*` stays within a directory and `**/` matches any number of them."""
    regex = re.escape(pattern).replace(r"\*\*/", "(?:.*/)?").replace(r"\*", "[^/]*")
    return re.fullmatch(regex, path) is not None


def size_class(rel):
    if any(match(rel, p) for p in EXCLUDED):
        return None
    return next((c for p, c in PATTERNS if match(rel, p)), None)


URL = r"(?:https?|ftp)://[^\s)>\]]+"


def without_generated(text):
    """The text without what scripts/catalog.py writes: a `## Correctness` section whose first
    line says it is counted by the script, and the `- E4:` lines it writes from the coverage."""
    def section(m):
        body = m.group(2).lstrip("\n")
        return "" if "counted by `scripts/catalog.py`" in body.split("\n", 1)[0] else m.group(0)
    text = re.sub(r"^(## Correctness\n)(.*?)(?=^## |\Z)", section, text, flags=re.M | re.S)
    return re.sub(r"^- E4: .*`scripts/regress\.py --coverage`.*\n", "", text, flags=re.M)


def lines_outside_mermaid(text):
    """(line, in_code) for every line, Mermaid diagrams and fence lines left out."""
    out, fence, mermaid = [], None, False
    for line in text.splitlines():
        m = re.match(r"^\s*(```+|~~~+)\s*(\w*)", line)
        if fence is None and m:
            fence, mermaid = m.group(1), m.group(2) == "mermaid"
            continue
        if fence is not None and line.strip().startswith(fence):
            fence, mermaid = None, False
            continue
        if not mermaid:
            out.append((line, fence is not None))
    return out


def plain(line, code):
    """What a reader sees of a line of Markdown."""
    if code:
        return re.sub(URL, "", line)
    line = re.sub(r"<!--.*?-->", "", line)
    if re.match(r"^\s*\|?\s*:?-{3,}", line) and set(line.strip()) <= set("|-: "):
        return ""                                            # a table's separator row
    if re.match(r"^\s*\[[^\]]+\]:\s*\S+", line):
        return ""                                            # a link reference definition
    line = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", line)   # links and images: their text
    line = re.sub(r"\[([^\]]*)\]\[[^\]]*\]", r"\1", line)    # reference links
    line = re.sub(r"<" + URL + ">", "", line)                # autolinks
    line = re.sub(URL, "", line)                             # bare URLs
    line = re.sub(r"^\s*(#+|>|[-*+]|\d+\.)\s+", "", line)    # heading, quote and list markers
    line = line.replace("|", " ").replace("`", "")
    line = re.sub(r"(\*\*|__|\*|(?<!\w)_|_(?!\w))", "", line)  # emphasis
    return line


def measure(text):
    """(characters of text, [(line number, length)] of lines over LONG, number of lines)."""
    raw = text.splitlines()
    kept = lines_outside_mermaid(without_generated(text))
    words = " ".join(plain(l, code) for l, code in kept).split()
    chars = len(" ".join(words))
    generated = set(without_generated(text).splitlines())
    long_lines, counted = [], 0
    for n, line in enumerate(raw, 1):
        if not line.strip() or line not in generated:
            continue
        counted += 1
        length = len(re.sub(URL, "", line))
        if length > LONG:
            long_lines.append((n, length))
    return chars, long_lines, counted


def files(args):
    if args:
        return [pathlib.Path(a).resolve() for a in args]
    found = []
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        found += [pathlib.Path(top) / n for n in sorted(names) if n.endswith(".md")]
    return found


def lint(paths):
    """([notes], [failures]) for the files."""
    notes, failures = [], []
    for path in paths:
        rel = path.relative_to(ROOT).as_posix()
        cls = size_class(rel)
        if cls is None:
            continue
        usual, upper = CLASSES[cls]
        chars, long_lines, counted = measure(path.read_text())
        if chars > upper:
            failures.append(f"{rel}: {chars} characters of text, over the upper limit {upper} of class {cls} "
                            f"(usual {usual}).")
        elif chars > usual:
            notes.append(f"{rel}: {chars} characters of text, over the usual {usual} of class {cls} "
                         f"(upper {upper}).")
        for n, length in long_lines:
            if length > TOO_LONG:
                failures.append(f"{rel}:{n}: a line of {length} characters, over {TOO_LONG}.")
        if len(long_lines) > MANY_MIN and len(long_lines) > MANY_SHARE * counted:
            notes.append(f"{rel}: {len(long_lines)} of {counted} lines exceed {LONG} characters.")
    return notes, failures


def main(argv):
    args = [a for a in argv if not a.startswith("--")]
    paths = files(args)
    if "--table" in argv:
        rows = []
        for path in paths:
            rel = path.relative_to(ROOT).as_posix()
            cls = size_class(rel)
            if cls:
                rows.append((measure(path.read_text())[0], cls, rel))
        for chars, cls, rel in sorted(rows, reverse=True):
            print(f"{chars:7} {cls} {'!' if chars > CLASSES[cls][1] else '+' if chars > CLASSES[cls][0] else ' '} {rel}")
        return 0
    notes, failures = lint(paths)
    for line in notes:
        print(f"note: {line}")
    for line in failures:
        print(f"fail: {line}")
    if notes or failures:
        print(REMEDY)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
