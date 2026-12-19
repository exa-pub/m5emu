# Audit plan: methods and work packages

Phase 2 of the audit. Each package works from the [risk register](risks.md) and the
[evidence map](evidence.md), runs on its own (its own worktree and `CARGO_TARGET_DIR`), and ends
by updating the `## Correctness` sections of the READMEs it touched, the evidence map and the
risk register (closing or re-ranking entries). Costs are agent-hours of a single agent and the
host CPU they take. Firmware cache: `M5EMU_FIRMWARE_DIR` with all 480 proofs' images; ROMs from
`scripts/fetch-rom.sh`.

## Methods

| Method | Finds | Cost | Risk entries |
| --- | --- | --- | --- |
| Register truth: reset values and access types (RO, W1C, W1TS/W1TC, WT) of every register a model handles, compared with Espressif's SVDs ([esp-pacs](https://github.com/esp-rs/esp-pacs)) and ESP-IDF's `soc/*_reg.h`/`*_struct.h` at a pinned commit; a generated test per SoC writes all-ones/all-zeros to each register through the bus and checks what reads back | wrong reset values, W1C written through, read-only bits that keep writes | 1 day per SoC family, light CPU | R6, R7, R8 |
| Unmodelled-access census: extend `--log-periph` to offsets that a modelled device sends to its own `RegRam` fallback, run all 480 proofs with it, rank (block, offset) by how many proofs touch it and whether the value read decides a branch (`--debug mmio` + the PC) | registers that silently read 0 or what was written and steer firmware | half a day to instrument, one suite run | R8 |
| Overflow build: a `[profile.audit]` (the `fast` profile plus `overflow-checks` and `debug-assertions`) and the whole suite on it | integer wraps in release that a test build would catch; 13 proofs on all seven SoCs passed it in phase 1 | 1 h to add, one suite run (about 3x slower) | R18 |
| Instruction oracle: QEMU as a differential reference. Espressif's QEMU (`espressif/idf:v5.5` image: `qemu-system-xtensa -M esp32/esp32s3`, `qemu-system-riscv32 -M esp32c3`) single-steps random instruction words from random register state through its gdbstub; the same state runs through `exec_insn`; registers and touched memory compared. RISC-V can also use `qemu-riscv32` user mode on generated ELFs | instruction semantics both our interpreter and JIT share (parity tests cannot see them), FPU corner cases, Xtensa windowing and loops, exceptions | 3-4 days (harness, state injection), moderate CPU | R3 |
| Decoder fuzz: random 16/24/32-bit words through our decoder and `xtensa-esp32s3-elf-objdump` / `riscv32-esp-elf-objdump` (same image), beyond the checked-in corpus; include PIE | decode mismatches outside the corpus | 1 day | R3 |
| Lockstep and branch tests in CI: a nightly job with the ROMs and a cached firmware set runs `lockstep` (with `M5EMU_LOCKSTEP_EAGER=1`), `tests/branch.rs`, `tests/snapshot.rs` and `tests/stress.rs` on one image per SoC and the co-processor board | regressions of the strongest oracles, which are manual today | 1 day to set up; 30-60 min CPU nightly | R2, R12 |
| JIT edge tests: targeted parity cases for an exception in the middle of a block (load fault, window overflow, illegal instruction), self-modifying and cross-core modifying code, DMA into code pages, MMU remaps under compiled code, stores across page boundaries, interrupts arriving inside a linked chain, LBEG/LEND/LCOUNT changes inside a loop body | invalidation and precise-exception holes | 2 days | R10 |
| Determinism and snapshots: run every proof twice and compare console logs byte for byte and screenshots exactly; branch vs straight on every proof (`--branch always` against `never`); save a snapshot at random times, load it and compare the rest of the run with the straight one; grep audit of host time, `HashMap` iteration that reaches guest-visible state, threads | nondeterminism, snapshot gaps (`#[snap(skip)]` state that is guest-visible) | 1-2 days, two suite runs | R9, R11, R12 |
| Proof mutation: does a proof fail when the thing it claims breaks? (a) its golden against a flat screen of its dominant colour and an all-black one (phase 1: 139 of 391 goldens cannot tell a flat screen, 22 a black one); (b) console checks matched only against the guest console, not the emulator's stderr; (c) mutate the model (stub out a chip's answers, drop an interrupt) and confirm the proofs that claim it fail; (d) per-proof coverage: which chips, I2C/SPI addresses and register blocks a proof actually touches | vacuous or weak proofs; real per-module E4 instead of "devices that carry it" | 2-3 days, a few suite runs | R1 |
| DMA and input fuzzing: random descriptor graphs (cycles, size 0, length > size, CPU-owned, addresses at the top of memory) for every DMA engine with a step bound; malformed frames from the guest into the world's network stack, DHCP, DNS, BLE and BR/EDR parsers; the HTTP API's JSON and scripts (`cargo fuzz` or proptest) | hangs, panics, unbounded allocation | 2-3 days | R4, R5, R13, R14, R19 |
| Soak: hour-long runs of a WiFi streaming proof, a BLE link and a co-processor board with RSS, queue lengths and log sizes sampled | leaks and unbounded queues | half a day, 3-4 long runs | R15 |
| Architecture checks in CI: `catalog.py --check` (or a test) fails when `crates/soc/*/src` names a board, when `board-kit` or `web/` names a device id or vendor, or when a chip names a board | rule violations creeping back | half a day | R16, R20 |

## Work packages

### WP1: register truth and unmodelled accesses

Scope: `esp-periph` and every SoC crate. Method: register truth against SVD and IDF headers;
the unmodelled-access census over all proofs; one sub-word write policy for every SoC (decide
from the TRM what a byte store to a register does, then one helper for all buses); the TIMG and
SYSTIMER alarm semantics settled against the TRM and made the same on every SoC. Done when:
each SoC has a generated register test whose expectations cite the SVD/header commit; the
census table (top 50 registers by proofs) is in this directory with each entry modelled,
documented as harmless, or in the README's known discrepancies; R6, R7, R8, R17 closed or re-ranked.

### WP2: CPU and JIT against an independent oracle

Status: done; results in [oracle.md](oracle.md); [R3](risks.md#r3) closed for what QEMU models,
[R2](risks.md#r2) and [R10](risks.md#r10) re-ranked.

Scope: `xtensa-lx7`, `riscv-rv32`, `emu-core` (JIT, pagemap, blocks). Method: QEMU
single-step differential for both ISAs (base, FPU, Xtensa windows and loops, PIE where QEMU
has it), decoder fuzz against objdump, the JIT edge tests, and the lockstep job in CI. Done
when: a reproducible harness (`scripts/` or an ignored test) runs at least 10^6 random
instructions per ISA against QEMU with all differences triaged (ours, QEMU's, or
undocumented); lockstep runs nightly and an arm64 job runs the tests; R2, R3, R10 closed or re-ranked.

### WP3: determinism, snapshots and long runs

Scope: `esp-soc` machine, `emu-snap`, `m5emu` (branch, snapshot, record/replay), `world`
time and RNG. Method: double runs of all proofs, branch vs straight and snapshot round trips at
random points, the host-time and `HashMap` audit, soak runs. Done when: `regress.py` has a
`--twice` mode (or a CI job) and every proof is byte-identical across two runs and across
branch/straight; snapshot round trip passes at 3 random points per SoC; soak shows bounded
memory or the leaks are filed; R9, R11, R12, R15 closed.

### WP4: the proofs prove what they claim

Status: done; results in [evidence.md](evidence.md#proof-strength-wp4), [R1](risks.md#r1) closed.

Scope: `scripts/regress.py`, `scripts/catalog.py`, `firmware.toml` proofs, `tests/golden`.
Method: proof mutation (flat and black screens, console vs stderr, model mutation), per-proof
coverage (`--debug i2c,spi` or a new counter of chip transactions) written into
`docs/firmware.json`, then the chip READMEs' E4 lines generated from it. Done when:
`catalog.py --check` rejects a golden that a flat screen passes (or the proof gets a console
check or a tighter tolerance); every chip's E4 line counts proofs that addressed it; R1
closed.

### WP5: robustness and architecture

Scope: DMA engines (`sdmmc`, `sdio_slave`, the RISC-V GDMA/AHB/AXI walkers, the ESP32
lldesc), the world's parsers, the HTTP API and scripts, the architecture rules. Method: the
overflow build over the whole suite, DMA and input fuzzing, the CI architecture checks, moving
the board models out of `crates/soc/esp32s3/src/board` and `crates/soc/esp32c6/src/board.rs`.
Done when: no fuzz target finds a panic or hang in an hour; the overflow suite passes;
the architecture check runs in `catalog.py --check`; R4, R5, R13, R14, R16, R18, R19, R20
closed.

## Order

WP4 first if only one runs: it tells how much the 480 proofs, the base of every E4 claim, are
worth. WP1 and WP2 are the largest; WP3 and WP5 are mostly automation that keeps paying in CI.
