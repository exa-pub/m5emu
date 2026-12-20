#!/bin/sh
# Build one of ESP-IDF's own examples as a merged image (bootloader, partition table and app at
# their offsets), for proofs of a SoC model where no vendor publishes a firmware that exercises it:
#   scripts/idf-example/build.sh IDF EXAMPLE TARGET [CONFIG=VALUE ...] OUT
# e.g. scripts/idf-example/build.sh v6.1 wifi/getting_started/station esp32s31 \
#        'CONFIG_ESP_WIFI_SSID="M5EMU"' 'CONFIG_ESP_WIFI_PASSWORD="qwertyui"' station.bin
# IDF is the tag of the Docker image espressif/idf:IDF; EXAMPLE a directory under its examples/,
# or a project of this repository (a path to a directory here, e.g. scripts/idf-example/coex_scan);
# the CONFIG lines become the example's sdkconfig.defaults (added to its own). Targets still in
# preview in that release (the ESP32-S31 in v6.1) are allowed. Needs docker.
set -e
[ $# -ge 4 ] || { echo "usage: $0 IDF EXAMPLE TARGET [CONFIG=VALUE ...] OUT" >&2; exit 2; }
IDF=$1 EXAMPLE=$2 TARGET=$3
shift 3
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
while [ $# -gt 1 ]; do printf '%s\n' "$1" >> "$WORK/defaults"; shift; done
OUT_ABS=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
touch "$WORK/defaults"
COPY="cp -r /opt/esp/idf/examples/$EXAMPLE /w/src"
if [ -d "$EXAMPLE" ]; then cp -r "$EXAMPLE" "$WORK/src"; COPY=true; fi
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$WORK:/w" "espressif/idf:$IDF" sh -c "
  . /opt/esp/idf/export.sh >/dev/null 2>&1 && $COPY && cd /w/src &&
  cat /w/defaults >> sdkconfig.defaults &&
  idf.py --preview set-target $TARGET >/dev/null && idf.py --preview build >/dev/null &&
  cd build && esptool.py --chip $TARGET merge_bin -o /w/merged.bin @flash_args >/dev/null"
cp "$WORK/merged.bin" "$OUT_ABS"
# the application's ELF beside it (its symbols, for `--elf`), named after the image
cp "$WORK"/src/build/*.elf "${OUT_ABS%.bin}.elf" 2>/dev/null || true
echo "built $OUT_ABS"
