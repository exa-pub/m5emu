#!/bin/sh
# Build Espressif's ESP-Hosted-MCU slave (the co-processor side) for boards whose vendor does not
# publish the co-processor image, as a merged image (bootloader, partition table, OTA data and the
# network adapter at their offsets):
#   scripts/esp-hosted/build.sh VERSION TARGET OUT
# e.g. scripts/esp-hosted/build.sh 1.4.7 esp32c6 esp-hosted-c6-1.4.7.bin
# The source is the `espressif/esp_hosted` component of that version from the ESP Component
# Registry (its `slave/` directory, with the example's own sdkconfig defaults: SDIO, streaming
# mode, BLE over the same SDIO), built with the Docker image espressif/idf:v5.5. A file
# scripts/esp-hosted/VERSION.patch, if there is one, is applied first: it fixes the build with that
# ESP-IDF and changes nothing else (see its header). Needs docker, curl, unzip and patch.
set -e
[ $# -eq 3 ] || { echo "usage: $0 VERSION TARGET OUT" >&2; exit 2; }
VERSION=$1 TARGET=$2 OUT=$3
HERE=$(cd "$(dirname "$0")" && pwd)
OUT_ABS=$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
curl -fsSL --retry 3 -o "$WORK/src.zip" \
  "https://components-file.espressif.com/components/espressif/esp_hosted/$VERSION/espressif__esp_hosted-v$VERSION.zip"
mkdir "$WORK/src" && (cd "$WORK/src" && unzip -q ../src.zip)
[ -f "$HERE/$VERSION.patch" ] && (cd "$WORK/src" && patch -p1 < "$HERE/$VERSION.patch")
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$WORK/src:/proj" -w /proj/slave espressif/idf:v5.5 \
  sh -c "idf.py set-target $TARGET >/dev/null && idf.py build >/dev/null && cd build && esptool.py --chip $TARGET merge_bin -o merged.bin @flash_args >/dev/null"
cp "$WORK/src/slave/build/merged.bin" "$OUT_ABS"
echo "built $OUT_ABS"
