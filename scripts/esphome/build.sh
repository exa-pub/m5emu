#!/bin/sh
# Build an ESPHome configuration published for a board as source only, as the factory image
# ESPHome makes of it (bootloader, partition table, OTA data and app at their offsets, flashed at
# 0x0):
#   scripts/esphome/build.sh ESPHOME OWNER/REPO@REF YAML [SUBSTITUTION=VALUE ...] OUT
# e.g. scripts/esphome/build.sh 2026.12.1 tetele/onju-voice-satellite@e890b26... \
#        esphome/onju-voice-microwakeword.yaml onju-voice.bin
# ESPHOME is the tag of the Docker image esphome/esphome:ESPHOME; REF a tag or a full commit of the
# GitHub repository, fetched as GitHub's archive of it; YAML the configuration's path in it. The
# SUBSTITUTION=VALUE pairs are passed as `-s` (the configuration's own knobs, e.g. a board
# revision). Remote packages the configuration takes from its own repository (`url:` that
# repository, `ref:` a branch) are taken at REF instead, so the build is the pinned source's.
# Every `!secret` the repository's YAML files name is given a value: wifi_ssid
# "M5EMU" and wifi_password "m5emu-wifi" (the access point m5emu's world offers), keys an all-zero
# 32-byte base64 key, anything else "m5emu". Remote packages and files the configuration fetches
# at compile time are whatever their own references pin. With ESPHOME_CACHE=DIR the toolchains are
# kept there between builds. Needs docker and curl.
set -e
[ $# -ge 4 ] || { echo "usage: $0 ESPHOME OWNER/REPO@REF YAML [SUBSTITUTION=VALUE ...] OUT" >&2; exit 2; }
VER=$1 SRC=$2 YAML=$3
shift 3
REPO=${SRC%@*} REF=${SRC#*@}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
SUBS=""
while [ $# -gt 1 ]; do SUBS="$SUBS -s ${1%%=*} ${1#*=}"; shift; done
OUT_ABS=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir "$WORK/src"
curl -fsSL --retry 3 "https://codeload.github.com/$REPO/tar.gz/$REF" | tar xz -C "$WORK/src" --strip-components=1
[ -f "$WORK/src/$YAML" ] || { echo "$REPO@$REF has no $YAML" >&2; exit 1; }
python3 - "$WORK/src" "$REPO" "$REF" <<'EOF'
import pathlib, re, sys
root, repo, ref = sys.argv[1:]
url = re.compile(r"^(\s*)url:\s*https://github.com/" + re.escape(repo) + r"(?:\.git)?\s*$", re.I)
for p in list(pathlib.Path(root).rglob("*.yaml")) + list(pathlib.Path(root).rglob("*.yml")):
    out, pending = [], None
    for line in p.read_text().splitlines(True):
        m = url.match(line)
        if m:
            pending = m.group(1)
        elif pending is not None and re.match(pending + "ref:", line):
            line, pending = pending + "ref: " + ref + "\n", None
        out.append(line)
    p.write_text("".join(out))
EOF
SECRETS="$(dirname "$WORK/src/$YAML")/secrets.yaml"
grep -rhoE '!secret +[A-Za-z0-9_]+' "$WORK/src" --include='*.yaml' --include='*.yml' | awk '{print $2}' | sort -u |
  while read -r k; do
    case "$k" in
      wifi_ssid) echo "$k: \"M5EMU\"" ;;
      wifi_password) echo "$k: \"m5emu-wifi\"" ;;
      *key*) echo "$k: \"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"" ;;
      *) echo "$k: \"m5emu\"" ;;
    esac
  done > "$SECRETS"
CACHE=""
[ -n "$ESPHOME_CACHE" ] && mkdir -p "$ESPHOME_CACHE" && CACHE="-v $(cd "$ESPHOME_CACHE" && pwd):/cache"
# shellcheck disable=SC2086
# as root (older images keep PlatformIO's libraries under /piolibs, writable by root only); the
# files are handed back to the caller at the end
docker run --rm --entrypoint sh -e OWNER="$(id -u):$(id -g)" $CACHE -v "$WORK/src:/config" "esphome/esphome:$VER" \
  -c 'rc=0; /entrypoint.sh "$@" || rc=$?; chown -R "$OWNER" /config; [ -d /cache ] && chown -R "$OWNER" /cache; exit $rc' \
  sh $SUBS compile "/config/$YAML" > "$WORK/build.log" 2>&1 ||
  { grep -m 20 -A4 "error:\|ERROR" "$WORK/build.log" || true; tail -5 "$WORK/build.log"; exit 1; }
BIN=$(find "$WORK/src" -path '*/.esphome/build/*' -name firmware.factory.bin | head -1)
[ -n "$BIN" ] || { tail -20 "$WORK/build.log"; echo "no firmware.factory.bin" >&2; exit 1; }
cp "$BIN" "$OUT_ABS"
if [ -n "$ESPHOME_KEEP" ]; then
  mkdir -p "$ESPHOME_KEEP" && cp "$(dirname "$BIN")/firmware.elf" "$ESPHOME_KEEP/" && tail -60 "$WORK/build.log" > "$ESPHOME_KEEP/build.log"
fi
echo "built $OUT_ABS"
