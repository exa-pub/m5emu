#!/bin/sh
# Fetch the ESP32 mask ROM the emulator boots from: esp32_rev300_rom.elf, published by Espressif
# (Apache-2.0) in github.com/espressif/esp-rom-elfs. The release tarball is pinned by SHA-256.
#   scripts/fetch-rom.sh [DIR]        (default: rom/)
set -e
DIR=${1:-rom}
RELEASE=20260528
TARBALL_SHA=caa463d3cbef2430a5a35847c1d9f2f152403b17a802050927ff60c8da54fe46
NAME=esp32_rev300_rom.elf
ROM_SHA=920b70635440517866aab2230964a570d2cf2b676658d93c52fbac108c1cca31
URL=https://github.com/espressif/esp-rom-elfs/releases/download/$RELEASE/esp-rom-elfs-$RELEASE.tar.gz

# The digest is computed and compared here rather than with `-c`: check mode differs between
# the GNU tool and the BSD one that macOS ships, reading a file from standard input does not.
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1"
  else openssl dgst -sha256 -r < "$1"; fi | cut -d' ' -f1
}
sha256_ok() { [ -f "$1" ] && [ "$(sha256_of "$1")" = "$2" ]; }

mkdir -p "$DIR"
if sha256_ok "$DIR/$NAME" "$ROM_SHA"; then echo "mask ROM already in $DIR"; exit 0; fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "fetching $URL"
curl -fsSL --retry 3 "$URL" -o "$tmp/rom.tar.gz"
sha256_ok "$tmp/rom.tar.gz" "$TARBALL_SHA" || { echo "$URL: SHA-256 is $(sha256_of "$tmp/rom.tar.gz"), expected $TARBALL_SHA" >&2; exit 1; }
mkdir "$tmp/x"
tar -xzf "$tmp/rom.tar.gz" -C "$tmp/x"
f=$(find "$tmp/x" -name "$NAME" | head -n 1)
[ -n "$f" ] || { echo "$NAME is not in the release" >&2; exit 1; }
sha256_ok "$f" "$ROM_SHA" || { echo "$NAME: SHA-256 is $(sha256_of "$f"), expected $ROM_SHA" >&2; exit 1; }
cp "$f" "$DIR/$NAME"
echo "mask ROM in $DIR/$NAME"
