#!/bin/sh
# Espressif's own tests of its vector code: esp-nn and esp-dsp hold each kernel in C and in S3 or
# P4 assembly, and their test apps compare the two. The C runs on instructions QEMU has checked, so a
# difference is the vector unit's (PIE), the hardware loops' or the JIT's.
#
#   sh scripts/simd-libs.sh [-o CACHE] [nn-s3|nn-p4|nn-p4v1|dsp-s3|dsp-p4 ...]     default: all
#
# Each app is built once in the ESP-IDF Docker image into CACHE (default ai.tmp/simd-libs), at the
# commits below, and run compiled and with --no-jit. Needs Docker, a built emulator (M5EMU, default
# target/fast/m5emu) and the mask ROMs (M5EMU_ROM). SECONDS_MAX bounds a run in guest time.
set -eu
NN=52d274223e3df576a56d97846bb851ad4cd43633      # github.com/espressif/esp-nn, 2026-12-11
DSP=84c1e1abdc8cac1e72d788c7a21c4cb5817b04c4     # github.com/espressif/esp-dsp, 2026-12-09
ROOT=$(cd "$(dirname "$0")/.." && pwd)
M5EMU=${M5EMU:-$ROOT/target/fast/m5emu}
CACHE=$ROOT/ai.tmp/simd-libs
[ "${1:-}" = -o ] && { CACHE=$2; shift 2; }
mkdir -p "$CACHE" && CACHE=$(cd "$CACHE" && pwd)

source_of() { # name commit
    [ -d "$CACHE/$1" ] && return
    git init -q "$CACHE/$1"
    git -C "$CACHE/$1" fetch -q --depth 1 "https://github.com/espressif/$1" "$2"
    git -C "$CACHE/$1" checkout -q FETCH_HEAD
}

build() { # app library chip idf-tag [sdkconfig defaults]
    [ -f "$CACHE/$1.bin" ] && return
    docker run --rm -v "$CACHE:/w" -u "$(id -u):$(id -g)" -e HOME=/tmp "espressif/idf:$4" sh -c "
        cd /w/$2/test_app && idf.py -B /tmp/b -DSDKCONFIG=/tmp/sdkconfig -DIDF_TARGET=$3 ${5:+-DSDKCONFIG_DEFAULTS='$5'} build > /w/$1.log 2>&1 &&
        cd /tmp/b && esptool.py --chip $3 merge_bin -o /w/$1.bin @flash_args >> /w/$1.log 2>&1" >/dev/null 2>&1 || { echo "$1: the build failed: $CACHE/$1.log"; exit 1; }
}

run() { # app device what the app prints last, what a failure looks like
    for jit in "" --no-jit; do
        out=$CACHE/$1${jit:+.nojit}.out
        "$M5EMU" --device "$2" --no-web --fast --no-internet --seconds "${SECONDS_MAX:-600}" --script "$CACHE/$1.script" $jit "$CACHE/$1.bin" > "$out" 2>&1 || true
        summary=$(grep -aoE "TEST_SUMMARY: passed=[0-9]+, failed=[0-9]+|[0-9]+ Tests [0-9]+ Failures" "$out" | tail -1)
        if ! grep -aqF "$3" "$out" || grep -aqE "failed=[1-9]|[1-9][0-9]* Failures|:FAIL|Guru Meditation|not implemented" "$out"; then
            echo "$1${jit:+ $jit}: FAIL (${summary:-did not finish}): $out"; status=1
        else echo "$1${jit:+ $jit}: ok, $summary"; fi
    done
}

status=0
[ $# -gt 0 ] || set -- nn-s3 nn-p4 nn-p4v1 dsp-s3 dsp-p4
for app; do
    case $app in
        nn-*) source_of esp-nn $NN; lib=esp-nn; end="TEST_RESULT: " ;;
        dsp-*)
            source_of esp-dsp $DSP; lib=esp-dsp; end="ALL TESTS RUN"
            # every test at once, where the app would show Unity's menu
            sed -i 's/^\( *\)unity_run_menu();/\1UNITY_BEGIN(); unity_run_all_tests(); UNITY_END(); printf("ALL TESTS RUN\\n");/' "$CACHE/esp-dsp/test_app/main/"*.c ;;
        *) echo "unknown app $app" >&2; exit 2 ;;
    esac
    echo "0.01 waituart0 ${SECONDS_MAX:-600} $end
0.02 stop" > "$CACHE/$app.script"
    case $app in
        *-s3) build "$app" $lib esp32s3 v5.5; run "$app" esp32-s3-korvo-2 "$end" ;;
        *-p4) build "$app" $lib esp32p4 v6.1; run "$app" corep4x "$end" ;;
        # silicon before v3 has the older PIE, xespv2p1. Not with ESP-IDF v5.5: its context switch
        # (portasm.S `pie_save_regs`) leaves out q3 and swaps SAR and FFT_BIT_WIDTH, so the app's
        # two tasks that preempt each other spoil each other's vectors
        nn-p4v1)
            build "$app" $lib esp32p4 v6.1 "sdkconfig.defaults;sdkconfig.defaults.esp32p4;sdkconfig.ci.p4_rev_lt_v3"; run "$app" tab5 "$end" ;;
    esac
done
exit $status
