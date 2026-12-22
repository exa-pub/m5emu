#!/bin/sh
# Fetch the pinned release of Espressif's QEMU, and write the launchers the CPU crates'
# differential tests use: QEMU, and objdump/as from the pinned ESP-IDF image. How the tests
# work and how to triage a difference: crates/core/xtensa-lx7/README.md#qemu-oracle.
#
#   sh scripts/qemu-oracle.sh setup [DIR]      fetch, verify and write launchers into DIR
#   sh scripts/qemu-oracle.sh test [DIR]       setup, then run the QEMU and objdump tests of
#                                              xtensa-lx7 and riscv-rv32
#
# DIR defaults to $M5EMU_QEMU or ~/.cache/m5emu/qemu-oracle; the tests read M5EMU_QEMU=DIR, so
# after a setup one test runs alone as
#   M5EMU_QEMU=DIR QEMU_DIFF_INSNS=100000 cargo test --release -p xtensa-lx7 --test qemu_diff -- --ignored --nocapture
#
# QEMU runs natively when the host has its libraries (pixman, SDL2, slirp, ...), otherwise in the
# ESP-IDF v5.5 image (pinned by digest, which has them) on the host's network so that the tests
# reach its GDB stub. objdump and as (esp-14.2.0_20241119) always come from that image.
set -eu

# The release's source is tag commit d671194196679aed9aa97a7bc1f4aa99ba01dd7c of espressif/qemu. Its
# Xtensa cores are Tensilica's configuration overlays of the ESP32 and S3 (target/xtensa/core-esp32*,
# also the source of binutils' tables); its RISC-V machines esp32c3 and esp32p4 are Espressif's.
TAG=esp-develop-9.2.2-20261109
VER=esp_develop_9.2.2_20261109
BASE=https://github.com/espressif/qemu/releases/download/$TAG
# sha256 of the x86_64 Linux assets, as in the release's qemu-$VER-checksum.sha256
SUM_XTENSA=fbc3bffa9fa71192847969a627a584aabe2e86d85bed4902a096ff06c2b8a815
SUM_RISCV=afa59465495295b8aa4f804768983fa30b0bbf33d0f68a047f9caa436b9164c0
IMAGE=espressif/idf@sha256:00e94c6ff8bc1f7bd22b234ff43db3f3056cb33dedac6819df9fbedbcb5c6ebb
XBIN=/opt/esp/tools/xtensa-esp-elf/esp-14.2.0_20241119/xtensa-esp-elf/bin
RBIN=/opt/esp/tools/riscv32-esp-elf/esp-14.2.0_20241119/riscv32-esp-elf/bin

cmd=${1:-setup}
DIR=${2:-${M5EMU_QEMU:-$HOME/.cache/m5emu/qemu-oracle}}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)

[ "$(uname -m)" = x86_64 ] || { echo "the pinned sums are for x86_64 Linux; add the other host's from the release" >&2; exit 1; }

fetch() { # arch sum
    f=qemu-$1-softmmu-$VER-x86_64-linux-gnu.tar.xz
    if [ ! -x "$DIR/$1/qemu/bin/qemu-system-$1" ]; then
        curl -sSL -o "$DIR/$f" "$BASE/$f"
        echo "$2  $DIR/$f" | sha256sum -c - >/dev/null || { echo "checksum mismatch: $f" >&2; rm -f "$DIR/$f"; exit 1; }
        mkdir -p "$DIR/$1" && tar -C "$DIR/$1" -xf "$DIR/$f" && rm -f "$DIR/$f"
    fi
}

launcher() { # arch
    bin="$DIR/$1/qemu/bin/qemu-system-$1"
    out="$DIR/qemu-system-$1"
    if ldd "$bin" 2>/dev/null | grep -q "not found"; then
        {
            echo '#!/bin/sh'
            echo '# QEMU in the ESP-IDF image: the host lacks some of its libraries.'
            echo 'name=${M5EMU_QEMU_NAME:-m5emu-oracle-$$}'
            echo 'trap '"'"'docker kill "$name" >/dev/null 2>&1'"'"' TERM INT'
            echo "docker run --rm --network host --name \"\$name\" -v \"$DIR:$DIR:ro\" --entrypoint \"$bin\" $IMAGE \"\$@\" &"
            echo 'wait $!'
        } > "$out"
    else
        printf '#!/bin/sh\nexec "%s" "$@"\n' "$bin" > "$out"
    fi
    chmod +x "$out"
}

tool() { # name, directory in the image
    {
        echo '#!/bin/sh'
        echo "# $1 from the ESP-IDF image; the files it reads and writes are in the last argument's directory."
        echo 'for f; do :; done'
        echo 'd=$(cd "$(dirname "$f")" && pwd)'
        echo "exec docker run --rm -u \"\$(id -u):\$(id -g)\" -v \"\$d:\$d\" -w \"\$d\" --entrypoint $2/$1 $IMAGE \"\$@\""
    } > "$DIR/$1"
    chmod +x "$DIR/$1"
}

setup() {
    fetch xtensa $SUM_XTENSA
    fetch riscv32 $SUM_RISCV
    launcher xtensa
    launcher riscv32
    for t in xtensa-esp32-elf-objdump xtensa-esp32s3-elf-objdump xtensa-esp32-elf-as xtensa-esp32s3-elf-as; do tool $t $XBIN; done
    for t in riscv32-esp-elf-objdump riscv32-esp-elf-as; do tool $t $RBIN; done
    echo "M5EMU_QEMU=$DIR"
}

case $cmd in
    setup) setup ;;
    test)
        setup
        export M5EMU_QEMU="$DIR"
        cargo test --release -p xtensa-lx7 --test qemu_diff -- --ignored --nocapture
        cargo test --release -p xtensa-lx7 --test qemu_cases match_qemu -- --ignored --nocapture
        cargo test --release -p riscv-rv32 --test qemu_diff -- --ignored --nocapture
        cargo test --release -p riscv-rv32 --test qemu_fp -- --ignored --nocapture
        cargo test --release -p xtensa-lx7 --test objdump_diff fuzz -- --ignored --nocapture
        cargo test --release -p riscv-rv32 --test objdump_diff fuzz -- --ignored --nocapture
        ;;
    *) echo "usage: $0 setup|test [DIR]  (see crates/core/xtensa-lx7/README.md#qemu-oracle)" >&2; exit 2 ;;
esac
