#!/bin/sh
# Fetch one file of a Guition (jczn1688) board package: the vendor publishes each package as a zip
# behind its "GUITION-DISK" page (https://pan.jczn1688.com/directlink/1/<dir>/<zip>), which a
# browser downloads in 48 MB shards listed by a manifest (`/api/manifest/<dir>/<zip>`: each shard's
# URL and SHA-256) and joins. This does the same without a browser and takes one file out:
#   scripts/guition/fetch.sh 'HMI display/JC1060P470C_I_W.zip' \
#        'JC1060P470C_I_W/8-Burn operation/Burn files/JC1060P470_P4-V1.5.bin' OUT
# Every shard is checked against the manifest's SHA-256. The words of the paths are joined with
# spaces where fetch-firmware.sh splits them: give the arguments with `%20` for spaces. Needs
# curl, python3 and unzip.
set -e
[ $# -eq 3 ] || { echo "usage: $0 DIR/ZIP PATH-IN-ZIP OUT" >&2; exit 2; }
ZIP=$(printf '%s' "$1" | sed 's/%20/ /g') MEMBER=$(printf '%s' "$2" | sed 's/%20/ /g') OUT=$3
OUT_ABS=$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
python3 - "$ZIP" "$WORK/pkg.zip" <<'EOF'
import hashlib, json, sys, urllib.parse, urllib.request
zip_path, out = sys.argv[1:]
url = "https://pan.jczn1688.com/api/manifest/" + urllib.parse.quote(zip_path)
manifest = json.load(urllib.request.urlopen(url, timeout=60))
with open(out, "wb") as f:
    for shard in sorted(manifest["shards"], key=lambda s: s["seq"]):
        for attempt in range(5):
            try:
                data = urllib.request.urlopen(shard["url"], timeout=300).read()
                break
            except OSError:
                if attempt == 4: raise
        if hashlib.sha256(data).hexdigest() != shard["sha256"]:
            sys.exit(f"shard {shard['seq']}: SHA-256 mismatch")
        f.write(data)
EOF
unzip -p "$WORK/pkg.zip" "$MEMBER" > "$OUT_ABS"
[ -s "$OUT_ABS" ] || { echo "$ZIP has no $MEMBER" >&2; exit 1; }
echo "fetched $OUT_ABS"
