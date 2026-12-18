#!/bin/sh
# Build one board of xiaozhi-esp32 (78/xiaozhi-esp32 or a fork of it) as the merged image its
# release would hold (bootloader, partition table, app and assets at their offsets, flashed at 0x0),
# for boards whose firmware is published as source only:
#   scripts/xiaozhi/build.sh IDF OWNER/REPO@REF[+OWNER/REPO@REF...] BOARD NAME [CONFIG=VALUE ...] OUT
# e.g. scripts/xiaozhi/build.sh v6.1 78/xiaozhi-esp32@v2.6.0 labplus/mpython-v3 labplus-mpython-v3 \
#        CONFIG_SPIRAM_MODE_QUAD=y mpython-v3.bin
# IDF is the tag of the Docker image espressif/idf:IDF (the one the source's CI uses); REF a tag or
# a full commit, fetched as GitHub's archive of it (a source whose components point at a checkout
# beside it, `path: ../../<repo>`, names that repository after a `+`: it is fetched next to the
# source under its own name); BOARD the directory under main/boards; NAME the
# build of its config.json to make (one is added when the file has none of that name, as for
# boards whose config.json lists no builds). The CONFIG lines are appended to that build's
# `sdkconfig_append`, the way the source's own variants differ. The build is the source's own
# tool: `scripts/build.py BOARD --name NAME` where there is one (xiaozhi 2.2 and later: language
# en-US and its default wake word, as the release CI), else the steps of the older
# `scripts/release.py` (set-target, the board's CONFIG_BOARD_TYPE_* and sdkconfig_append, build with
# BOARD_NAME and BOARD_TYPE, merge-bin), without its check that NAME begins with BOARD, which one
# fork's own config fails. With XIAOZHI_KEEP=DIR the ELF and sdkconfig are copied there too.
# Needs docker and curl.
set -e
[ $# -ge 5 ] || { echo "usage: $0 IDF OWNER/REPO@REF[+OWNER/REPO@REF...] BOARD NAME [CONFIG=VALUE ...] OUT" >&2; exit 2; }
IDF=$1 SRC=$2 BOARD=$3 NAME=$4
shift 4
MAIN=${SRC%%+*}
REPO=${MAIN%@*} REF=${MAIN#*@}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
: > "$WORK/append"
while [ $# -gt 1 ]; do printf '%s\n' "$1" >> "$WORK/append"; shift; done
OUT_ABS=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir "$WORK/src"
curl -fsSL --retry 3 "https://codeload.github.com/$REPO/tar.gz/$REF" | tar xz -C "$WORK/src" --strip-components=1
REST=${SRC#"$MAIN"}
for s in $(echo "$REST" | tr '+' ' '); do
  d="$WORK/$(basename "${s%@*}")"; mkdir "$d"
  curl -fsSL --retry 3 "https://codeload.github.com/${s%@*}/tar.gz/${s#*@}" | tar xz -C "$d" --strip-components=1
done
CFG="$WORK/src/main/boards/$BOARD/config.json"
[ -f "$CFG" ] || { echo "$REPO@$REF has no main/boards/$BOARD/config.json" >&2; exit 1; }
python3 - "$CFG" "$NAME" "$WORK/append" <<'EOF'
import json, sys
path, name, append = sys.argv[1:]
cfg = json.load(open(path, encoding="utf-8"))
builds = cfg.setdefault("builds", [])
build = next((b for b in builds if b["name"] == name), None)
if build is None:
    build = {"name": name, "sdkconfig_append": []}
    builds.append(build)
build.setdefault("sdkconfig_append", []).extend(l for l in open(append).read().splitlines() if l)
json.dump(cfg, open(path, "w", encoding="utf-8"), indent=4)
EOF
# as root: the release-vX.Y images keep the component manager's cache under /opt/esp; the files
# are handed back to the caller at the end
docker run --rm -e OWNER="$(id -u):$(id -g)" -e BOARD="$BOARD" -e NAME="$NAME" \
  -v "$WORK:/w" -w /w/src "espressif/idf:$IDF" bash -c '
  trap "chown -R \$OWNER /w" EXIT
  . "$IDF_PATH/export.sh" >/dev/null 2>&1
  if [ -f scripts/build.py ]; then
    python scripts/build.py "$BOARD" --name "$NAME" >/tmp/build.log 2>&1 ||
      { tail -20 /tmp/build.log; grep -h -A12 -i "error" build/log/idf_py_stderr_output_* 2>/dev/null | head -40; exit 1; }
  else
    eval "$(python3 - <<EOF
import json, re
cfg = json.load(open("main/boards/$BOARD/config.json"))
build = next(b for b in cfg["builds"] if b["name"] == "$NAME")
cmake = open("main/CMakeLists.txt").read().splitlines()
sym = next(l.split("if(")[1].split(")")[0] for i, l in enumerate(cmake)
           if "if(CONFIG_BOARD_TYPE_" in l and cmake[i + 1].strip() == "set(BOARD_TYPE \"$BOARD\")")
open("/tmp/append", "w").write("\n".join([sym + "=y"] + build.get("sdkconfig_append", [])) + "\n")
print("TARGET=" + cfg["target"])
EOF
)"
    { idf.py set-target "$TARGET" && printf "\n# Append by release.py\n" >> sdkconfig && cat /tmp/append >> sdkconfig &&
      idf.py -DBOARD_NAME="$NAME" -DBOARD_TYPE="$BOARD" build && idf.py merge-bin; } >/tmp/build.log 2>&1 ||
      { tail -20 /tmp/build.log; grep -h -A12 -i "error" build/log/idf_py_stderr_output_* 2>/dev/null | head -40; exit 1; }
  fi'
cp "$WORK/src/build/merged-binary.bin" "$OUT_ABS"
if [ -n "$XIAOZHI_KEEP" ]; then
  mkdir -p "$XIAOZHI_KEEP" && cp "$WORK"/src/build/*.elf "$WORK/src/sdkconfig" "$XIAOZHI_KEEP/"
fi
echo "built $OUT_ABS"
