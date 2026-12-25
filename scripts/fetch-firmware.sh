#!/bin/sh
# Download the official firmware every device's firmware.toml lists, into firmware/ (ignored by
# git): firmware/<vendor>/<family>/<file>. An entry with a sha256 is checked against it, and a
# file already there with the right sha256 is not fetched again. A zip archive (format "zip")
# is kept, and the one .bin image in it is written next to it as <archive name>.bin; an archive
# of several images lists them as `members`, which are laid at their offsets into one merged
# image there (the gaps erased flash, 0xFF).
#   scripts/fetch-firmware.sh [-n] [WHAT ...]
# WHAT selects by vendor, family, device id, firmware kind or file name (m5stack, core2, fire,
# uiflow2, core2-v13-0.5.0-full.bin); without it everything is fetched. An entry with `build` instead of `url` (an image no vendor
# publishes) is built by that script of this repository, which gets the output path as its last
# argument (scripts/esp-hosted/build.sh needs docker); what it leaves beside the image (the ELF a
# proof names) comes along, and an image whose ELF is missing is built again. -n lists what would be fetched. M5EMU_FIRMWARE_DIR puts
# the files somewhere else than firmware/ (an existing download cache, for instance). Needs
# python3 (3.11 or later, for its TOML reader) and curl.
set -e
cd "$(dirname "$0")/.."
DEST="${M5EMU_FIRMWARE_DIR:-firmware}"
DRY=
[ "$1" = "-n" ] && { DRY=1; shift; }

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1"
  else openssl dgst -sha256 -r < "$1"; fi | cut -d' ' -f1
}

# one line per entry: directory, file name, sha256 (or -), format, url, members (offset=file,...),
# the ELFs its proofs need beside it (or -)
python3 -I - "$DEST" "$@" <<'PY' > "${TMPDIR:-/tmp}/m5emu-firmware.$$"
import pathlib, sys, tomllib
dest = sys.argv[1]
want = [w.lower() for w in sys.argv[2:]]
for path in sorted(pathlib.Path("devices").glob("*/src/*/firmware.toml")):
    vendor, family = path.parts[1], path.parts[3]
    # a family that is documented but not emulated yet has no device.toml
    device_toml = path.parent / "device.toml"
    device = tomllib.loads(device_toml.read_text()) if device_toml.exists() else {}
    ids = [d["id"] for d in device.get("device", [])]
    for fw in tomllib.loads(path.read_text()).get("firmware", []):
        url = fw.get("url") or "build:" + fw["build"]
        name = fw.get("file") or url.rsplit("/", 1)[-1]
        keys = {vendor, family, fw.get("kind", ""), name.lower()} | set(fw.get("devices", ids))
        if want and not any(w in keys for w in want):
            continue
        members = ",".join(f"{m['offset']}={m['file']}" for m in fw.get("members", [])) or "-"
        elfs = " ".join(sorted({p["elf"] for p in fw.get("proof", []) if "elf" in p})) or "-"
        print(f"{dest}/{vendor}/{family}\t{name}\t{fw.get('sha256') or '-'}\t{fw['format']}\t{url}\t{members}\t{elfs}")
        # the other images of a split image, flashed with it at their offsets
        for part in fw.get("parts", []):
            pname = part.get("file") or part["url"].rsplit("/", 1)[-1]
            print(f"{dest}/{vendor}/{family}\t{pname}\t{part.get('sha256') or '-'}\tpart\t{part['url']}\t-\t-")
PY
list="${TMPDIR:-/tmp}/m5emu-firmware.$$"
trap 'rm -f "$list"' EXIT
[ -s "$list" ] || { echo "no firmware matches: $*" >&2; exit 1; }

tab=$(printf '\t')
status=0
# The one .bin image of a zip archive, written next to it as <archive>.bin; or, given its members
# (offset=file,...), those laid at their offsets into one merged image.
unzip_image() {
  python3 -I - "$1" "${1%.zip}.bin" "$2" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    if sys.argv[3] != "-":
        image = bytearray()
        for member in sys.argv[3].split(","):
            offset, name = member.split("=", 1)
            offset, data = int(offset), z.read(name)
            if len(image) < offset + len(data):
                image += b"\xff" * (offset + len(data) - len(image))
            image[offset:offset + len(data)] = data
        data = bytes(image)
    else:
        bins = [n for n in z.namelist() if n.endswith(".bin")]
        if len(bins) != 1:
            sys.exit(f"{sys.argv[1]}: {len(bins)} .bin images inside and no members listed, not unpacked")
        data = z.read(bins[0])
    with open(sys.argv[2], "wb") as out:
        out.write(data)
PY
}

# Whether every ELF the proofs of an image name is beside it.
have_elfs() {
  [ "$2" = "-" ] && return 0
  for elf in $2; do [ -f "$1/$elf" ] || return 1; done
}

while IFS="$tab" read -r dir name sha format url members elfs; do
  out="$dir/$name"
  if [ -n "$DRY" ]; then echo "$out <- $url"; continue; fi
  if [ -f "$out" ] && { [ "$sha" = "-" ] || [ "$(sha256_of "$out")" = "$sha" ]; } && have_elfs "$dir" "$elfs"; then
    echo "have $out"
    if [ "$format" = zip ] && [ ! -f "${out%.zip}.bin" ]; then unzip_image "$out" "$members" || status=1; fi
    continue
  fi
  mkdir -p "$dir"
  case "$url" in build:*)
    echo "building $out"
    # in a directory of its own under its real name, so that the files beside it keep theirs
    rm -rf "$out.part"; mkdir "$out.part"
    # the build command's words are split on purpose: a script and its arguments
    # shellcheck disable=SC2086
    if ! sh ${url#build:} "$out.part/$name"; then echo "${url#build:}: build failed" >&2; rm -rf "$out.part"; status=1; continue; fi
    if ! have_elfs "$out.part" "$elfs"; then echo "${url#build:}: left no $elfs beside $name" >&2; rm -rf "$out.part"; status=1; continue; fi
    mv "$out.part"/* "$dir/"; rmdir "$out.part"
    continue;;
  esac
  echo "fetching $out"
  if ! curl -fsSL --retry 3 "$url" -o "$out.part"; then echo "$url: download failed" >&2; rm -f "$out.part"; status=1; continue; fi
  if [ "$sha" != "-" ] && [ "$(sha256_of "$out.part")" != "$sha" ]; then
    echo "$url: not the recorded image, not kept: SHA-256 is $(sha256_of "$out.part"), firmware.toml has $sha." >&2
    echo "  The file at this address was replaced. Pin the url to the commit or release that has the recorded one; if the address is rolling, the vendor published a new build: prove it, then record its sha256." >&2
    rm -f "$out.part"; status=1; continue
  fi
  mv "$out.part" "$out"
  if [ "$format" = zip ]; then unzip_image "$out" "$members" || status=1; fi
done < "$list"
exit $status
