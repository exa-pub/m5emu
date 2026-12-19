# Audit evidence: how each module is known to work

Phase 1 (2026-12-19). The aggregate of the `## Correctness` sections next to the code (format in
[CONTRIBUTING](../../CONTRIBUTING.md#how-we-know-a-model-works)); the modules are those of the
[map](map.md). Counts are from grep and `docs/firmware.json` at `c56f1c93`.

## Levels

| Level | Meaning |
| --- | --- |
| **E5** | Differential against an independent oracle: GNU binutils (decoder, encoder), the interpreter (JIT parity, lockstep), the uninterrupted run (branch, snapshot), a capture from real hardware. |
| **E4** | Real firmware proofs (`firmware.toml`, `scripts/regress.py`) with console checks or a golden picture. |
| **E3** | Unit tests. Note whether the expected values come from a datasheet, TRM, spec or reference driver, or from the model itself. |
| **E2** | Behaviour cited to a pinned source (datasheet, TRM, ESP-IDF, Linux driver) without a test. |
| **E1** | A guess, documented in a comment and in the README's [known discrepancies](../../README.md#what-is-emulated). |
| **E0** | Nothing. |

Two qualifiers: **(manual)**, when the oracle test is `#[ignore]`d and needs ROMs and firmware,
so CI never runs it; **(circular)**, when the expected value was recorded from the emulator
itself.

## What the evidence rests on

- **CI** (`.github/workflows/ci.yml`) runs `cargo test --release --workspace` (1455 `#[test]`s)
  and `catalog.py --check` on x86-64 Linux, without mask ROMs and without firmware. No proof,
  lockstep, branch, snapshot or stress test runs in CI. The AArch64 binaries and image ship
  after a 2-second smoke run without firmware.
- **The proofs** (480 main + 26 co-processor roles on 252 devices) run by hand before a
  delivery. 391 check a golden picture (154 of them nothing else), 326 console lines
  (substrings of stdout + stderr), 38 absent lines. Every golden was written from the emulator's output by `regress.py --update`
  and looked at by a person: **circular** for the pixels, though not for what they show. Phase
  1 found the verdicts weaker than they look ([risks](risks.md#r1)): 139 of the 391 goldens
  also accept a flat screen of their own dominant colour, 22 an all-black screen (6 of those
  proofs check nothing else), a run that stops early exits 0, and a console string can match
  the emulator's own echo of the script.
- **Hardware cross-checks**: the WiFi access point profiles against MicroStation's capture of
  a real Keenetic router ([world.md](../world.md#validation-case-microstations-full-ring)); a
  few known-discrepancy entries that cite a measured board. Nothing else in the repository was
  compared with a real device.
- **Determinism** (phase 1): 12 proofs (ESP32, S3, C6, five Tab5 variants) run twice gave
  identical screenshots and console logs; 13 proofs on all seven SoCs passed with overflow
  checks and debug assertions on.

## Per module

Confidence: **high** (an automated E5 in CI plus E4), **medium** (E4 with E3, or E5 only by
hand), **low** (E4 alone, or mostly E1/E2).

| Module | Evidence | Confidence | Gaps |
| --- | --- | --- | --- |
| Xtensa decoder | E5 `objdump_diff` (checked-in corpus of an app and the ROM; full listings manual), `operands` against GNU as | high | encodings outside the corpus; PIE decode against objdump is manual |
| Xtensa interpreter | E3 `semantics`, `isa_regressions`, `pie` tests (hand-written vectors); E4 the 368 ESP32 and S3 proofs | medium | no independent oracle for semantics (the JIT is compared with this interpreter, so a shared mistake is invisible); FFT rounding E1; PS.EXCM and loop-back, alignment exception causes unverified |
| Xtensa JIT x86-64 | E5 `jit_parity` (20,000 random programs per CI run); E5 (manual) lockstep on 9 ESP32/S3 images | high | parity misses L32R literals, the CCOMPARE chain deadline, interrupt lines, stores into code, and does not compare INTERRUPT, INTENABLE, CCOMPARE, EXCSAVE, CPENABLE or PIE state |
| Xtensa JIT AArch64 | E5 (manual) claimed on Apple hosts; the encoder test compiles only on aarch64 | low | parity is x86-only; CI never runs a test on arm64 yet ships arm64 binaries |
| Xtensa JIT WASM | none: compiled only for `wasm32`, which nothing builds | E0 | about 9k lines of unbuilt code |
| RISC-V decoder | E5 `objdump_diff` (C3 and C6 ROM and app corpora); PIE tables generated from Espressif LLVM | high | PIE v2/v3 against objdump manual (`RISCV_PIE`) |
| RISC-V interpreter | E3 `semantics` (CLIC, Zcmp, atomics, FPU), `fpu`, `core` tests; E4 the 112 C3/C5/C6/P4/S31 proofs (and 26 co-processor roles) | medium | no independent oracle; CSR side effects beyond the tested set |
| RISC-V JIT x86-64 | E5 `jit_parity` (20,000 programs per CI run, incl. hardware loops, device window, store into its own block); E5 (manual) lockstep eager on C5, P4, P4X, two co-processor pairs, four C3 boards | high | parity never raises `cpu.irq`; MIE, MTVEC, CLIC levels, JVT, PIE and `csr_other` not compared |
| `emu-core` encoder, code cache | E5 x86 encodings against a GNU as fixture (CI); stress test (manual) for cross-modifying code | high | RWX memory; AArch64 encoder untested in CI |
| `emu-core` pagemap, block tables | E3 one pagemap test; E5 indirectly through parity and lockstep | medium | u32 versions wrap (ABA); insert bounds checked only by `debug_assert`; the ESP32/S3 buses keep their own version table with different reset rules |
| Lazy device time (`devtime`) | E5 (manual) lockstep with `M5EMU_LOCKSTEP_EAGER=1` on the RISC-V images above; E3 counter test | medium | a late deadline in any device is silent without the manual test; Xtensa buses deliver per tick |
| Scheduler (`esp_soc::Machine`) | E5 (manual) `tests/branch.rs` on ten configurations, one per SoC and both co-processor pairs; E4 every proof | medium | virtual quanta and round batching claimed bit-exact, never compared with plain rounds; environment knobs (`ESP32SIM_VQ`, `ESP32SIM_BB`, `M5EMU_EAGER_DEVICES`, ...) not in the log or the snapshot identity |
| Snapshots (`emu-snap`) | E5 (manual) `tests/snapshot.rs` on the same ten configurations; E4 regress with `--snapshots`; E3 three unit tests | medium | two checks of the snapshot test pass on empty output; 25 skipped fields never audited for guest-visible state; configuration saved as state (`DeviceTime.lazy`) |
| Co-processor link | E4 26 co-processor proofs; E5 (manual) branch and snapshot tests with P4+C6 and P4+C5 | medium | the 100 µs turn and the partition table are E1; catch-up silently stops after 1000 yields |
| `esp-periph` | E3 register truth (WP1): every register a model handles on all seven SoCs probed against the SVDs of esp-pacs `dbb9d24c` with ESP-IDF `2ef4b3a9` access types, the differences that stay listed with reasons ([regtruth.md](regtruth.md)); E3 timer alarms against the TRMs' trigger tables, the RTC and timer-group watchdogs, sub-word accesses; E4 through every proof | medium | `gdma` and the dispatch tables thinly tested; most kept differences are reserved bits that keep written ones; the watchdogs' flash-boot mode and the super watchdog unmodelled |
| ESP32 | E4 59 proofs; E3 60 tests; E5 (manual) lockstep on 9 images; 25 guesses in code | medium | BT core 20 guesses (E1); unmodelled registers answer from the register description (WP1) |
| ESP32-S3 | E4 309 proofs; E3 218 tests (DMA tests cite registers) | medium-high | 116 proofs golden-only; board models in the SoC crate |
| ESP32-C3 | E4 12 proofs; E3 41 tests | medium | |
| ESP32-C6 | E4 33 proofs and 24 co-processor roles; E3 61 tests; BLE baseband reverse-engineered (E1 list in its README) | medium | DMA walkers without owner checks |
| ESP32-C5 | E4 15 proofs and 2 co-processor roles; E3 3 tests; 8 guesses | low | CLIC and AHB/AXI DMA (shared with P4, S31) nearly untested |
| ESP32-P4 | E4 45 proofs (44 with console); E3 16 tests | medium-low | DSI, CSI, PPA, 2D-DMA without tests |
| ESP32-S31 | E4 7 proofs; E3 3 tests and the register truth test; WiFi offsets partly E1 | low | RTC_WDT modelled in WP1; TIMG T1/WDT source numbers guessed |
| WiFi MAC adapters + world WiFi | E4 159 proofs reach WiFi setup, 12 check traffic; E3 world tests; E5 the Keenetic capture (partial: the profile does not reproduce it) | medium | rate decode and PHY registers E1; queues partly unbounded |
| Net stack, NAT, boundary | E3 NAT and stack tests (NAT tests use real loopback and 1 s wall deadlines); E4 uplink/downlink proofs | medium | TCP drops partial overlaps; no backoff; process-global connect permits |
| BLE (world, cores) | E3 CSA #1/#2 against the Core spec's samples; E4 21 BLE proofs; E1 many | medium-low | the world central's anchor after 65,536 events; an empty channel map panics; no channel-map or encryption procedures |
| BR/EDR (ESP32 core, world phone) | E3 tests; E4 Atom Echo A2DP/SPP proofs; E1 many | low | a short LMP payload panics the world |
| chips (160 models, 7 stubs) | E4 proofs on devices that carry them (not instrumented); E3 256 tests, mostly replaying reference drivers' sequences, rarely datasheet vectors; E2 for 139 READMEs citing pinned sources; 171 guesses in code | medium-low per chip | 45 models without a test; 12 models on no proven device; whether a proof talks to a chip is unknown |
| board-kit | E3 20 tests; E4 every proof | medium | |
| devices (252) | E4 at least one proof each; 202 guesses in code | medium | proofs as weak as their checks |
| HTTP API, WebSocket | E3 11 web tests | low | no schema test against `api/openapi.yaml` (drift found); no fuzzing; origin check |
| Page (`web/`) | none | E0 | |
| `regress.py`, `catalog.py` | none: no tests of their own | E0 | the verdict holes above |

## Where the evidence is circular

- Goldens: all 391, written by `--update`. A golden shows what the emulator drew when someone
  last looked; a regression to another plausible picture passes or fails by tolerance, not by
  truth.
- Chip unit tests that replay a reference driver and assert the model's answers: the driver's
  sequence is real, the expected answers mostly the model's own.
- JIT parity and lockstep: the interpreter is the oracle, so they prove the JIT equals the
  interpreter, not that either equals the silicon.
- Proof console lines are the firmware's own output: not circular, but they show the firmware
  got there, not that a model behaved as the hardware.

## Gaps that would raise confidence most

1. Make the proof verdicts strict (early stop, guest-only console, golden vs flat screen):
   every E4 above depends on them ([plan WP4](plan.md#wp4-the-proofs-prove-what-they-claim)).
2. Run lockstep, branch and snapshot tests in CI on cached images (the strongest oracles exist
   and are manual).
3. An instruction-semantics oracle (QEMU) for both ISAs.
4. ~~Register truth from SVDs for `esp-periph` and the SoCs.~~ Done in WP1
   ([regtruth.md](regtruth.md), [census.md](census.md)).
5. Per-proof coverage of chips and peripherals, so E4 means "a proof exercised it".
