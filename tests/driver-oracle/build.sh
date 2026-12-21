#!/bin/sh
# Build and run the programs of cpp/ (called by scripts/driver-oracle.sh).
#   build.sh <this directory> <driver sources> <output> <C++ compiler> <program> ...
# A program's first lines say what it is built with:
#   // sources: files of the driver sources to compile with it
#   // include: include directories in the driver sources
#   // flags: further compiler flags
set -eu
here=$1 src=$2 out=$3 cxx=$4
shift 4
if [ $# -gt 1 ]; then
    # one that does not build does not keep the others from running
    status=0
    for p in "$@"; do sh "$here/build.sh" "$here" "$src" "$out" "$cxx" "$p" || { echo "$p: FAILED"; status=1; }; done
    exit $status
fi
p=$1
cc=${CC:-$(dirname "$(command -v "$cxx")")/gcc}
f=$here/cpp/$p.cpp
field() { sed -n "s|^// $1: ||p" "$f" | tr '\n' ' '; }
inc="-I$here/cpp"
for i in $(field include); do case $i in shim*) inc="$inc -I$here/cpp/$i" ;; *) inc="$inc -I$src/$i" ;; esac; done
flags="-O1 -w $(field flags)"
objs=
mkdir -p "$out/$p"
rm -f "$out/$p/$p"
for s in $(field sources); do
    o=$out/$p/$(echo "$s" | tr '/' '_').o
    objs="$objs $o"
    [ -e "$o" ] && [ "$o" -nt "$src/$s" ] && [ "$o" -nt "$f" ] && continue
    # shellcheck disable=SC2086 # flags are separate words
    case $s in
        *.c) "$cc" -std=gnu17 $flags $inc -c "$src/$s" -o "$o" ;;
        *) "$cxx" -std=gnu++20 -fpermissive $flags $inc -c "$src/$s" -o "$o" ;;
    esac
done
# shellcheck disable=SC2086
"$cxx" -std=gnu++20 -fpermissive $flags $inc "$f" $objs -L"$out" -ldriver_oracle -Wl,-rpath,"$out" -o "$out/$p/$p"
"$out/$p/$p"
