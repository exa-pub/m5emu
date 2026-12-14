#!/bin/sh
# Download the official firmware every device's firmware.toml lists, into firmware/ (ignored by
# git): firmware/<vendor>/<family>/<file>. An entry with a sha256 is checked against it.
#   scripts/fetch-firmware.sh [-n] [WHAT ...]
# WHAT selects by vendor, family, device id or firmware kind (m5stack, core2, fire, uiflow2);
# without it everything is fetched. -n lists what would be fetched. Needs python3 (3.11 or
# later, for its TOML reader) and curl.
set -e
cd "$(dirname "$0")/.."
DRY=
[ "$1" = "-n" ] && { DRY=1; shift; }

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1"
  else openssl dgst -sha256 -r < "$1"; fi | cut -d' ' -f1
}

# one line per entry: directory, file name, sha256 (or -), url
python3 -I - "$@" <<'PY' > "${TMPDIR:-/tmp}/m5emu-firmware.$$"
import pathlib, sys, tomllib
want = [w.lower() for w in sys.argv[1:]]
for path in sorted(pathlib.Path("devices").glob("*/src/*/firmware.toml")):
    vendor, family = path.parts[1], path.parts[3]
    device = tomllib.loads((path.parent / "device.toml").read_text())
    ids = [d["id"] for d in device.get("device", [])]
    for fw in tomllib.loads(path.read_text()).get("firmware", []):
        keys = {vendor, family, fw.get("kind", "")} | set(fw.get("devices", ids))
        if want and not any(w in keys for w in want):
            continue
        url = fw["url"]
        name = fw.get("file") or url.rsplit("/", 1)[-1]
        print(f"firmware/{vendor}/{family}\t{name}\t{fw.get('sha256') or '-'}\t{url}")
PY
list="${TMPDIR:-/tmp}/m5emu-firmware.$$"
trap 'rm -f "$list"' EXIT
[ -s "$list" ] || { echo "no firmware matches: $*" >&2; exit 1; }

tab=$(printf '\t')
status=0
while IFS="$tab" read -r dir name sha url; do
  out="$dir/$name"
  if [ -n "$DRY" ]; then echo "$out <- $url"; continue; fi
  if [ -f "$out" ] && { [ "$sha" = "-" ] || [ "$(sha256_of "$out")" = "$sha" ]; }; then echo "have $out"; continue; fi
  mkdir -p "$dir"
  echo "fetching $out"
  if ! curl -fsSL --retry 3 "$url" -o "$out.part"; then echo "$url: download failed" >&2; rm -f "$out.part"; status=1; continue; fi
  if [ "$sha" != "-" ] && [ "$(sha256_of "$out.part")" != "$sha" ]; then
    echo "$url: SHA-256 is $(sha256_of "$out.part"), expected $sha" >&2; rm -f "$out.part"; status=1; continue
  fi
  mv "$out.part" "$out"
done < "$list"
exit $status
