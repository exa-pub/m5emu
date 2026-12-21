#!/bin/sh
# Vendor and reference drivers, compiled natively, against the chip models
# (tests/driver-oracle/README.md).
#
#   sh scripts/driver-oracle.sh [program ...]     build and run them (default: all of cpp/*.cpp)
#   sh scripts/driver-oracle.sh fetch             only fetch the sources
#
# The drivers' sources are fetched at the commits of tests/driver-oracle/sources.txt into
# $DRIVER_SRC (default target/driver-src), and are not part of this repository. The programs are
# built with $CXX (default g++), or in the Docker image gcc:15 when there is no C++ compiler.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
here=$root/tests/driver-oracle
src=${DRIVER_SRC:-$root/target/driver-src}
out=$root/target/driver-oracle
mkdir -p "$out"

fetch() {
    grep -v '^#' "$here/sources.txt" | while read -r dir url commit paths; do
        [ -n "$dir" ] || continue
        [ "$(git -C "$src/$dir" rev-parse HEAD 2>/dev/null)" = "$commit" ] && continue
        [ -d "$src/$dir" ] && ! [ -d "$src/$dir/.git" ] && continue
        echo "fetching $dir at $commit"
        git init -q "$src/$dir"
        # shellcheck disable=SC2086 # the paths are separate words
        [ -z "$paths" ] || git -C "$src/$dir" sparse-checkout set --no-cone $paths
        git -C "$src/$dir" fetch -q --depth 1 --filter=blob:none "$url" "$commit"
        git -C "$src/$dir" checkout -q FETCH_HEAD
    done
}
fetch
[ "${1:-}" = fetch ] && exit 0

(cd "$root" && cargo build --profile fast -p driver-oracle ${CARGO_JOBS:+-j "$CARGO_JOBS"})
cp "$root/target/fast/libdriver_oracle.so" "$out/"

if [ $# -eq 0 ]; then set -- $(cd "$here/cpp" && ls ./*.cpp | sed 's|^\./||; s|\.cpp$||'); fi
cxx=${CXX:-g++}
if command -v "$cxx" >/dev/null; then
    exec sh "$here/build.sh" "$here" "$src" "$out" "$cxx" "$@"
fi
exec docker run --rm --user "$(id -u):$(id -g)" ${ORACLE_TRACE:+-e ORACLE_TRACE=1} -v "$here:$here:ro" -v "$src:$src:ro" -v "$out:$out" \
    gcc:15 sh "$here/build.sh" "$here" "$src" "$out" g++ "$@"
