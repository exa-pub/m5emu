#!/bin/sh
# Fetch the mask ROMs the emulator boots from, published by Espressif (Apache-2.0) in
# github.com/espressif/esp-rom-elfs: one ELF per SoC. The release tarball and every ROM taken
# from it are pinned by SHA-256.
#   scripts/fetch-rom.sh [DIR]        (default: rom/)
set -e
DIR=${1:-rom}
RELEASE=20260528
TARBALL_SHA=caa463d3cbef2430a5a35847c1d9f2f152403b17a802050927ff60c8da54fe46
URL=https://github.com/espressif/esp-rom-elfs/releases/download/$RELEASE/esp-rom-elfs-$RELEASE.tar.gz
# name and SHA-256 of each ROM the emulator's SoCs boot (`Soc::ROM_ELF`)
ROMS="esp32_rev300_rom.elf:920b70635440517866aab2230964a570d2cf2b676658d93c52fbac108c1cca31
esp32s3_rev0_rom.elf:c0ce0f338d1de1bdc6efbef1591779a2a42c1ab7d759d3c6ae8ae63a7dd34cfd
esp32c3_rev3_rom.elf:19ac22e08707df926fb0cf4c54795d4067b983fae8635f396ded173a6d78fc3c
esp32c6_rev0_rom.elf:788e1d38724aeb8fd974fa10c4a7b089c02627d35342ce84b9e0b12b239f3551
esp32c5_rev100_rom.elf:49693d745eb4b4e6e6c77be4f5213765d545d8c7a1d9742a8a619bf596c4e27a
esp32p4_rev0_rom.elf:948f2c7d108d04a9c3a982f9c1c498fb17f2c4a68abc51f87782592034d7ce44
esp32p4_rev300_rom.elf:90e723f71fe4701adee7e40bfab6971d8ecf5e356f4d5a81e77743248abc3a97
esp32s31_rev0_rom.elf:a52ad7513deb656a910a5740125f1cce2c7941f11ce57213b7b43aea93d5ab87"

# The digest is computed and compared here rather than with `-c`: check mode differs between
# the GNU tool and the BSD one that macOS ships, reading a file from standard input does not.
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1"
  else openssl dgst -sha256 -r < "$1"; fi | cut -d' ' -f1
}
sha256_ok() { [ -f "$1" ] && [ "$(sha256_of "$1")" = "$2" ]; }

mkdir -p "$DIR"
missing=""
for entry in $ROMS; do
  name=${entry%%:*}; sha=${entry#*:}
  sha256_ok "$DIR/$name" "$sha" || missing="$missing $entry"
done
if [ -z "$missing" ]; then echo "mask ROMs already in $DIR"; exit 0; fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "fetching $URL"
curl -fsSL --retry 3 "$URL" -o "$tmp/rom.tar.gz"
sha256_ok "$tmp/rom.tar.gz" "$TARBALL_SHA" || { echo "$URL: SHA-256 is $(sha256_of "$tmp/rom.tar.gz"), expected $TARBALL_SHA" >&2; exit 1; }
mkdir "$tmp/x"
tar -xzf "$tmp/rom.tar.gz" -C "$tmp/x"
for entry in $missing; do
  name=${entry%%:*}; sha=${entry#*:}
  f=$(find "$tmp/x" -name "$name" | head -n 1)
  [ -n "$f" ] || { echo "$name is not in the release" >&2; exit 1; }
  sha256_ok "$f" "$sha" || { echo "$name: SHA-256 is $(sha256_of "$f"), expected $sha" >&2; exit 1; }
  cp "$f" "$DIR/$name"
  echo "mask ROM in $DIR/$name"
done
