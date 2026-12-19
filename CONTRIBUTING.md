# Contributing

## Build, test, run

```sh
sh scripts/fetch-rom.sh rom                      # the mask ROMs (ESP32, S3, C3, C5, C6, P4, S31), once
sh scripts/fetch-firmware.sh cores3              # official firmware of a device, into firmware/
cargo test --release --workspace
cargo run --release -p m5emu -- firmware.bin     # the page on http://127.0.0.1:8080
docker build -t m5emu .                          # the image, compiled from this checkout
```

The release profile links with fat LTO into one code unit, which is slow to build. For
iterating there is the `fast` profile: thin LTO, 16 code units, incremental, line tables only —
the same optimisation level, a fraction of the link time, and a binary nearly as fast:

```sh
cargo build --profile fast -p m5emu              # target/fast/m5emu
cargo test --profile fast --workspace
```

`fetch-firmware.sh` takes a vendor, family, device id or firmware kind (`m5stack`, `core2`,
`fire`, `uiflow2`), `-n` lists instead of downloading; `M5EMU_FIRMWARE_DIR=<dir>` downloads into
`<dir>/<vendor>/<family>/` instead of `firmware/` and skips files already there with the right
SHA-256, so a download cache can be shared between checkouts. `python3 scripts/catalog.py`
regenerates `docs/catalog.md` from the device and firmware files, the READMEs of the families
and chips that are only documented, and the chip and SoC directories, and the firmware catalog
`docs/firmware.md` and `docs/firmware.json` (schema in `devices/README.md`); run it after
changing any of them. `--check` fails when a catalog is out of date, a file breaks the schema, or a relative
link in a Markdown file leads nowhere.

A model is finished when real firmware runs on it. Without the browser:

```sh
m5emu --device fire --no-web --fast --seconds 10 --screenshot out.png firmware.bin
m5emu --script input.txt …            # timed input: `5.0 touch 108 212 1`, `2.5 serial print(1)`, `2.0 key \x03`,
                                      # `1.0 mic 1000 5` (a 1 kHz tone for the microphones, 5 s),
                                      # `1.0 micwav speech.wav 0.5` (a recording, 16-bit PCM WAV, at half its level),
                                      # `3.0 board {"t":"key","name":"a","down":true}` (a board command, as the page sends it)
                                      # `4.0 bt connect`, `6.0 bt play tone 1000 3` (the world's Bluetooth phone: `bt inquire [S]`,
                                      # `bt connect [ADDR]`, `bt pin DIGITS`, `bt spp`, `bt send TEXT`, `bt a2dp`, `bt stop`, `bt disconnect`)
m5emu --debug wifi,i2c,spi3,net …     # what the models do (`bt`: the ESP32's BR/EDR frames and the phone's packets; `usb_otg`: the OTG core and the USB host; `clock`: each change of the
                                      # CPU clock); `mmio` prints every register access, `camera` each VSYNC and where the frame went
m5emu --log-periph …                  # the first access to each register nothing models
m5emu --dump-regs --disasm 0x400d1234,20 …   # CPU registers and a disassembly when the run ends
m5emu --debug irq,pcs,coproc …        # interrupts taken per CPU line and source; the hottest code; a co-processor's registers and hot code
M5EMU_TRACE=0 m5emu --no-jit …       # every instruction (from the Nth on) with registers, to stderr
M5EMU_DUMP=0x4ff00000:0xc0000:l2.bin m5emu …   # memory as the CPU sees it, into a file, when the run ends (ADDR:LEN:FILE, comma-separated)
M5EMU_TRACE_FN='send_ap_probe$,cnx_' m5emu --elf app.elf …   # print each call of these functions
```

A script's `serial` (a line) and `key` (bytes, with `\r`, `\n`, `\xNN` escapes) type into the
console on the USB connector: UART0 on the ESP32, USB Serial/JTAG on the S3, C3 and C6 — or on
the S3 the CDC-ACM port of a device the firmware builds on the OTG controller, when the
connector is switched to it. `uart0` types into UART0.

Emulated time counts at 240 MHz (`Soc::CPU_HZ`); the cores count CPU cycles at the clock the
firmware selects (`Peripherals::cpu_hz` on the ESP32, `cache::cpu_hz` on the S3), the bus turns
them into time when it ticks, and the scheduler turns time left until an event into CPU cycles
(`esp_soc::cpu_clock`).

Timing is the machine's approximate mode: the CPU core prices control flow, and the caches in
front of flash and PSRAM price loads, stores and (on the S3) instruction fetch —
`crates/soc/esp32/src/cache.rs` on the ESP32, `crates/soc/esp32s3/src/cache.rs` (geometry and
prices from the EXTMEM and SPI0 registers) with `approximate_cache.rs` and the CPU's shared
fetch cache on the S3. Every run ends with lines of cache statistics; `--debug cache` prints
each change of the S3's cache configuration; `--timing ideal` turns the model off, which is the
first thing to try when firmware behaves differently than expected.

The Xtensa cores compile blocks to native code on x86-64 and AArch64 hosts, the RISC-V cores (C5,
C6, P4, S31, and a board's co-processor) on x86-64; `--no-jit` runs the interpreter, the oracle the JIT
is tested against and the first thing to try when bisecting. A host that refuses executable
memory gets the interpreter, with a line saying so. After a change to a CPU core, its JIT or a
bus's memory map (the RISC-V buses keep a software TLB and code-page versions, `emu_core::pagemap`,
which every write that can change code must move), run the lockstep test on a few firmware
images (it compares a JIT machine with an interpreting one every million instructions; a third
field is the image of the board's co-processor; with `M5EMU_LOCKSTEP_EAGER=1` the interpreting
machine also delivers device time at every round instead of lazily, which checks the RISC-V
buses' lazy device time too; see [docs/jit.md](docs/jit.md)):

```sh
M5EMU_ROM=$PWD/rom M5EMU_LOCKSTEP=core2-v1.3:$PWD/fw.bin,cores3:$PWD/s3.bin,esp32-p4-wifi6-touch-lcd-4b:$PWD/p4.bin:$PWD/c6.bin \
    cargo test --release -p m5emu --bin m5emu lockstep -- --ignored --nocapture
```

After a change to an instruction's semantics or to a decoder, run the CPU crates against
Espressif's QEMU and binutils ([docs/audit/oracle.md](docs/audit/oracle.md); the nightly
workflow runs the same): `sh scripts/qemu-oracle.sh test` fetches the pinned QEMU release and
runs the differential tests, or, once set up, `M5EMU_QEMU=<dir> QEMU_DIFF_INSNS=100000 cargo
test --release -p xtensa-lx7 --test qemu_diff -- --ignored --nocapture` (`riscv-rv32` alike;
`fuzz` of `objdump_diff` for the decoders). A difference that is not a bug of ours gets a rule
in the test's `triage`, with its source.

A run that a signal ends (SIGSEGV, SIGBUS, SIGILL) is a bug in unsafe code: the JIT's code memory and
the host pointers generated code is handed, the DMA models' raw copies, the descriptors moved
around `fork` for `--branches`. Such a crash may show once in many runs, with another seed or a
busier host; the stress test runs images many at a time, each with its own seed and every other
one as branches, and names the command line of any run a signal ended. Such a run prints a
crash report before it dies (`crates/m5emu/src/crash.rs`): where the instruction pointer was
(generated code or m5emu), the registers, and the bytes of generated code around it. A firmware
that restarts over and over (xiaozhi's LCD EV Board 2 build on the v1.4 sub-board: 150 restarts
and 9 code-cache flushes in 15 s) exercises the code cache:

```sh
M5EMU_ROM=$PWD/rom M5EMU_STRESS='esp32-s3-lcd-ev-board-v1.4:ev2.bin;esp32-s3-lcd-ev-board-v1.4:ev1p4.bin' \
    M5EMU_STRESS_RUNS=64 M5EMU_STRESS_JOBS=16 M5EMU_STRESS_BRANCHES=1 \
    cargo test --profile fast -p m5emu --test stress -- --ignored --nocapture
```

That is how the one such crash so far was found. With 16 runs of the image above at a time on
an 8-thread KVM guest, about one run of the EV Board 2 build in fifteen died of SIGSEGV or SIGILL
in generated code, never the same seed twice, and the bytes at the instruction pointer could not
have faulted the way the report said: the CPU had run the code that was there before the code
cache was reset and the place written again. Code written on one CPU and run on another is
cross-modifying code, which x86 runs reliably only after a serializing instruction on the CPU
that runs it; a thread can move between CPUs between the two (and a vCPU between host cores), and
a return to user mode through SYSRET does not serialize. `CodeCache::write` now ends with
`sync_core` (SERIALIZE, or IRET to the next instruction; see docs/jit.md). MFENCE in its place
did not help. `M5EMU_JIT_FLUSH_EVERY=200` flushes the block caches every 200 builds, which writes
the code cache over and over; without the fix every such run of that image died within seconds.

To see where the host time of a run goes, build with the `profile` feature and pass
`--profile-jit`. The run then reports its time by phase of the run loop (machine, block lookup,
generated code, helpers, device time) and the samples of generated code by guest op:

```sh
cargo build --release -p m5emu --features profile
target/release/m5emu --device core2 --no-web --fast --seconds 10 --profile-jit fw.bin
```

## Regression suite

Unit tests do not show that a device still runs its firmware; the proofs do. Each device's
`firmware.toml` names the firmware that proves it, the input to drive it, the emulated seconds
and the expected result (schema in [devices/README.md](devices/README.md)): a small picture of
the screen in `tests/golden/<device>/` and console lines. `scripts/regress.py` runs them
headless (`--no-web --fast`, a fixed seed and epoch, no host network), several at a time, and
prints a table of device, firmware, result, wall time and emulated MIPS:

```sh
cargo build --profile fast -p m5emu
M5EMU_FIRMWARE_DIR=<cache> sh scripts/fetch-firmware.sh <family>   # the firmware the proofs need
M5EMU_FIRMWARE_DIR=<cache> python3 scripts/regress.py               # every proof, cores / 2 at a time
python3 scripts/regress.py cores3 'waveshare' --soc esp32s3 -j 2    # by device, family, vendor, SoC
python3 scripts/regress.py --update esp32-s3-box-3/xiaozhi          # write a golden anew
```

Screenshots and logs of the last run are in `target/regress/<device>/` (each log is the guest's
console, then the emulator's log), with `results.json` for tools; a failing proof leaves
`<name>.thumb.png` there to put beside its golden.

A proof must fail when what it claims breaks, so the verdict is strict (fields in
[devices/README.md](devices/README.md)):

- The run must reach its `seconds`: m5emu exits non-zero when a headless run stops early (an
  unimplemented instruction, an exception it cannot take, no firmware), and the suite fails a
  run whose end-of-run line falls short or whose log has a fault (a co-processor that stopped,
  a panic).
- `console` lines are the firmware's: they are looked for in the guest's console (m5emu's
  stdout) only. What the world or a model observed (a peer's GATT discovery, the access
  point's rate statistics) goes in `log`, matched against the emulator's log without the echo of
  the script. A console line must not be text the script types (a REPL echoes it): print it
  computed (`print('SCAN' + 'NING')`).
- A golden must tell a working screen from a dead one. A screenshot may differ from the golden
  in at most half the pixels in which the golden differs from its own dominant colour or from
  black, so a screen of the background colour or a black one never passes; `catalog.py
  --check` refuses a golden that is blank itself (under 0.5 % of its pixels differ from one
  colour) unless the proof says `blank = true` and has console or log lines. Rather than
  declaring a blank screen, script the moment that shows something (open the page, draw on the
  touch test, click to the next tile).
- Scripted inputs come at or after the proof's `boot`.

Do not weaken a check to make a proof pass: a proof that fails strictly is a model bug to fix or
a proof to strengthen. `scripts/test_scripts.py` tests these rules
(`python3 -m unittest discover -s scripts -p 'test_*.py'`, run in CI).

Two instruments show what a proof is worth. `python3 scripts/regress.py --coverage` records what
each passing proof's run reached into [docs/coverage.json](docs/coverage.json): the board parts
(the I2C chips that acknowledged a transfer, SPI devices, panels that were switched on or drawn
to, cards that took commands, UART, USB, audio and camera parts that moved data) and, per SoC,
the register blocks reached through a model and those that fell back to register RAM (m5emu
`--coverage FILE`). `catalog.py` writes the `- E4:` line of every chip and SoC README from it,
and `--check` fails when a proof has no coverage; run it after adding or changing a proof.
`python3 scripts/regress.py --mutate KIND` runs proofs with one kind of hardware broken on
purpose (m5emu `--mutate`: `i2c-corrupt`, `i2c-absent`, `gpio-irq`, `display-blank`,
`touch-dead`, `keys-dead`, `wifi-off`): the proofs that claim it should fail, and
[docs/audit/evidence.md](docs/audit/evidence.md) records which did. A proof whose firmware is not
downloaded is skipped (`--strict` fails it). Before delivering a change to the emulator core, a
SoC, a chip or a device, build and run the whole suite, or at least the SoC and the devices the
change touches, and say in the delivery what failed. A change that is meant to alter a picture
(a fixed colour, a panel turned the right way) comes with its golden, written with `--update`
and looked at. A new device comes with a proof; `scripts/catalog.py --check` fails without one.

Most of a proof's time is the boot. Proofs of the same firmware on the same device (with the
same `args` and co-processor) boot once: the suite runs them as branches of one m5emu run
(`--branches`), each forked from the booted machine just before its first scripted input or
its end, or at its `boot` time, and each repeats its own uninterrupted run byte for byte
([docs/snapshots.md](docs/snapshots.md)). So a second scenario of a firmware that has a proof
costs only its time after the boot: add one rather than lengthening a script. `--branch never`
runs every proof on its own, `--branch always` branches even a firmware's only proof. A change
to the run loop or the scheduler (`Machine::run`, `pause_at`) is checked with the branch test,
`crates/m5emu/tests/branch.rs`, which compares branches with uninterrupted runs on every SoC.
`--snapshots DIR` keeps each firmware's boot as a file and, while the binary stays the same,
starts its proofs from it. Every model's state is saved by `#[derive(emu_snap::Snap)]`: a new
field is saved unless it is marked `#[snap(skip)]` (a cache, a host handle), and a new chip or
board trait object must derive it too; a change to the models or the scheduler is checked with
`crates/m5emu/tests/snapshot.rs` ([docs/snapshots.md](docs/snapshots.md#serialized-snapshots)).

## Determinism

A run repeats byte for byte when its binary, options, seed, epoch and firmware repeat: the
console, the emulator's log, the screenshot and every core's registers at the end. No model reads
the host's clock or random numbers (a clock chip starts at 2000-01-01 and the board sets it to the
epoch), maps reach the guest or a snapshot in key order, and the only threads are the web
server's and the NAT's, both behind the boundaries of [docs/world.md](docs/world.md#determinism-and-the-real-network-boundary).
`regress.py --twice` holds the suite to it: every proof runs again and the runs are compared
byte for byte (`--dump-regs` added to both).

```sh
python3 scripts/regress.py -j 4 --twice                          # the same run twice
python3 scripts/regress.py -j 4 --twice same+branch+snapshot     # also --branch always against never, and a
                                                                 # snapshot saved at a random time and loaded
python3 scripts/regress.py --soc esp32c6 --twice env:M5EMU_EAGER_DEVICES=1   # a knob that claims exactness
python3 scripts/soak.py core2-v1.3/uplink --minutes 10           # a long run, its memory sampled
```

The environment variables below are the run's only other inputs (`esp_soc::knobs`;
`crates/m5emu/tests/knobs.rs` fails when the source reads one that is not listed). A run logs
those that may change what it computes (`[emu] environment: ...`), and a snapshot's header holds
them, so a run with other values refuses to load it.

| Variable | Effect | What it does |
| --- | --- | --- |
| `ESP_EMU_FAKE_READ` | results | S3: `ADDR:OR[:AND],...` applied to register reads (an experiment hook) |
| `ESP32SIM_VQ_NATIVE` | results | S3: deferred device accesses on a native host; exact only with `--no-jit` |
| `ESP32SIM_VQ`, `ESP32SIM_BB` | exact | most quanta one core runs alone, most rounds batched (`1` turns either off) |
| `M5EMU_EAGER_DEVICES` | exact | device time delivered at every round instead of lazily |
| `M5EMU_INTERPRET_BLOCKS`, `M5EMU_JIT_FLUSH_EVERY` | exact | RISC-V blocks without native code; flush the block caches every N builds |
| `ESP_EMU_DEBUG`, `ESP_EMU_RT_LOG`, `ESP_EMU_LOG_ALL`, `MINSTREL_TRACE`, `M5EMU_TRACE`, `M5EMU_TRACE_FN`, `M5EMU_DUMP` | output | what `--debug` and the traces print, memory dumps |
| `M5EMU_ROM`, `HOME` | output | where the mask ROMs are found (a snapshot names the ROM's digest) |

"Exact" is a claim that `--twice env:NAME=VALUE` checks (lines of compiled-code statistics
aside). Variables read at build time (`ESP32SIM_VQ_BUILD`, `ESP32SIM_BB_BUILD`,
`ESP32SIM_DEFER_BUILD`, `ESP32SIM_VQ_STRICT`, `M5EMU_VERSION`) are part of the binary, which a
snapshot's header names.

## Input from the guest

Firmware and the network are untrusted input: whatever a firmware writes to a register, puts in
a DMA descriptor or sends over a bus or the air must not panic or hang the emulator. Model what
the hardware does with it (an error bit, a dropped frame, an address that wraps at 32 bits), or
stop the machine with a diagnostic; never index, slice, divide or allocate by a guest value
unchecked. Integer arithmetic on guest values says how it overflows: `wrapping_*` where the
hardware's adder wraps, `saturating_*` for a deadline that is merely far away. DMA walkers are
bounded per call (`esp_periph::gdma::DESCRIPTOR_BUDGET`, the SD host's 65,536 descriptors a run)
and follow the owner bit as the TRM says (`GdmaOutCh::pull`, `GdmaInCh::push`).

The checks for it run in `cargo test` and scale up for a campaign:

```sh
cargo build --profile regress-checked -p m5emu      # overflow checks and debug assertions on
python3 scripts/regress.py -j 4 --bin target/regress-checked/m5emu   # the proofs on it
PROPTEST_CASES=100000 cargo test --profile regress-checked -p world -p chips --test fuzz
M5EMU_REGFUZZ_SEEDS=300 M5EMU_REGFUZZ_OPS=50000 cargo test -p esp32c6 --test register_fuzz
M5EMU_USBFUZZ_DEVICES=10000 cargo test -p esp-soc --test usb_host_fuzz
M5EMU_BLEFUZZ_RUNS=2000 cargo test -p esp-soc --test ble_peer_fuzz
```

`crates/world/tests/fuzz.rs` drives the access point, the network behind it, the BLE and BR/EDR
peers with random and protocol-shaped frames; `crates/chips/tests/fuzz.rs` every I2C chip, display
controller, SPI part and modem; `crates/soc/tests/register_fuzz.rs` (included by every SoC crate)
random register traffic into the peripherals. A new parser, chip or peripheral goes into them.

## How we know a model works

Every crate, SoC, chip and device family README has a `## Correctness` section: a few lines, one per evidence
level that applies, each naming what proves it, with the levels of
[docs/audit/evidence.md](docs/audit/evidence.md#levels) (E5 a differential test against an
independent oracle, E4 firmware proofs, E3 unit tests, E2 behaviour cited to a datasheet, TRM or
driver, E1 a guess, E0 nothing). Name the tests, proofs or oracle; link the known discrepancies
instead of repeating them; say where the evidence is circular (a golden recorded from the
emulator) or manual (an oracle test that is `#[ignore]`d and not run in CI). For example:

```markdown
## Correctness

Evidence by [level](../../docs/audit/evidence.md#levels):

- E5: `objdump_diff` decodes the checked-in corpus like binutils; JIT and interpreter in lockstep (manual).
- E4: every proof of the ESP32 and S3 (docs/firmware.md).
- E1: the FFT instructions' rounding: [README](../../README.md#known-discrepancies).
```

A new crate or SoC comes with the section, and a change that adds or removes evidence (a new
oracle test, a proof, a guess resolved) updates it. Some of it is counted, not written:
`scripts/catalog.py` writes the `- E4:` line of a SoC README from
[docs/coverage.json](docs/coverage.json), and the whole section of every chip and device family
README: the proofs whose runs reached the model, the tests in its directory (or of the shared
model a variant re-exports) and in `crates/chips/tests/fuzz.rs`, the cited links under *For the
model*, the entries under *Known discrepancies* or the guesses in the code. A bullet it does not
write (an E5 against a capture, a datasheet vector) is kept after the counted ones.
`scripts/catalog.py --check` fails when a section is stale or missing, when a chip model has no
README, and when a chip that takes I2C, SPI or UART input is not in the property tests. [docs/audit/](docs/audit/map.md) is the aggregate: the module map, the
evidence per module, the risk register and the audit plan; [summary.md](docs/audit/summary.md)
what the audit found and how to rerun each check.

## Where things go

The layout and its rules are in [CLAUDE.md](CLAUDE.md); `crates/m5emu/tests/architecture.rs` checks
them on every `cargo test`: which layers each crate may depend on, that no core or SoC crate
implements a board, and that neither they, the board kit nor the page name a device or vendor
outside comments. A SoC's tests drive generic stand-in boards (`esp32s3/tests/support/boards.rs`),
not a device. An exception goes into the test's `ALLOWED` list with its reason. Adding a device or a chip is described
in [devices/README.md](devices/README.md); which devices and chips exist is in
[docs/catalog.md](docs/catalog.md). The computer on the other end of a USB cable is `crates/core/esp-soc/src/usb_host.rs`: it
enumerates whatever device controller model implements `esp_periph::UsbPort` and binds class
drivers to the functions it finds — CDC-ACM and the video class (`usb_host/uvc.rs`) now, HID or mass storage go there too. The
other way round, a USB device a board has on the SoC's pins (`Board::with_usb`, a
`chips::radio::UsbPart`) is driven by the OTG controller in host mode (`esp-periph/src/dwc2/host.rs`);
`esp_periph::usb::ControlPipe` answers a device model's standard requests. The world around a device (the access point and the network
behind it, the NAT to the host, the seed and the epoch) is `crates/world`; it knows no chip, and a
chip's WiFi MAC model talks to it only through its `Air` trait ([docs/world.md](docs/world.md)).
A new SoC is a crate in `crates/soc`, an `impl Chip` in
`crates/m5emu/src/chip.rs`, an arm in `run` of `main.rs`, and its ROM in `scripts/fetch-rom.sh`
and `crates/m5emu/build.rs`. The protocol between the page and the emulator is
documented at the top of `crates/core/esp-soc/src/machine/web.rs`; the HTTP API accepts the same
messages and is described in `api/openapi.yaml`. Keep that file in step with the code: a new
message, endpoint or member of the state belongs in it, and `crates/m5emu/src/api_spec.rs`
fails until it is there (it compares the file with `esp_soc::web::ROUTES`,
`esp_soc::protocol::MESSAGES`, `board_kit::BOARD_COMMANDS`, and the state and description every
device writes). A message kind is added to `MESSAGES` with the members it requires, a board
command to `BOARD_COMMANDS`. A board command member named `path` is a file on the host: from
the page or the API it is confined to `--files DIR` (`Machine::confine_paths`).

## Where the core came from

The CPUs, the bus, the shared Espressif peripherals, the machine around a chip and the ESP32-S3,
C3 and C6 models (`crates/core`, `crates/soc/esp32s3`, `esp32c3`, `esp32c6`) began as
[esp32sim](https://github.com/joakimeriksson/esp32sim-dev) (MIT) at commit `2f9443a`. They are
part of this project now and are changed here directly; their `LICENSE` files and the entry in
`THIRD_PARTY.md` stay. `crates/soc/tests` holds test sources the three chips share.

The PIE opcode tables (`pie_table.rs` of `riscv-rv32` and `xtensa-lx7`) are generated from
Espressif's LLVM at a pinned commit: `python3 scripts/piegen.py --fetch <dir>` downloads its
TableGen files, `python3 scripts/piegen.py <dir>` writes both tables. Moving the commit: change
`LLVM_COMMIT`, regenerate, and check the decoding against objdump (`RISCV_DIS_FILES`/`RISCV_PIE`
and `XTENSA_DIS_FILES` of the `objdump_diff` tests).

## Releases

CI (`.github/workflows/ci.yml`) derives the version from the latest `vX.Y.Z` tag and the
[Conventional Commits](https://www.conventionalcommits.org) subjects since it: `feat:` bumps the
minor version, `type!:` the major one, anything else the patch. A pull request builds as
`<version>-g<sha>` and is never released. A push to `main` that passes the tests creates the tag
and a release with static binaries for Linux and macOS, and pushes the multi-architecture Docker
image to `ghcr.io`. The mask ROM is built into both (`--features embed-rom`), and the version is
compiled in (`m5emu --version`).
