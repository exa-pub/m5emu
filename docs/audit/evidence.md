# Audit evidence: how each module is known to work

Phase 1 (2026-12-19). The aggregate of the `## Correctness` sections next to the code (format in
[CONTRIBUTING](../../CONTRIBUTING.md#how-we-know-a-model-works)); the modules are those of the
[map](map.md). Counts were taken from grep and `docs/firmware.json` at `c56f1c93` and brought up
to date after phase 2 ([summary](summary.md)); the chip and device family sections are counted by
`scripts/catalog.py`.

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

- **CI** (`.github/workflows/ci.yml`) runs `cargo test --release --workspace` (1548 tests, 17 of them `#[ignore]`d)
  and `catalog.py --check` on x86-64 Linux, without mask ROMs and without firmware. No proof,
  lockstep, branch, snapshot or stress test runs in CI. Written in WP2, not run yet (not
  pushed): `.github/workflows/nightly.yml` (lockstep, round trips, stress and strict proofs on one
  image per SoC, the QEMU oracle) and a `test-arm64` job; until it runs, the AArch64 binaries and
  image ship after a 2-second smoke run without firmware.
- **The proofs** (480 main + 26 co-processor roles on 252 devices) run by hand before a
  delivery. 391 check a golden picture, console lines of the guest (stdout) or `log` lines of
  the emulator (world and model observations), and absent lines. Every golden was written from
  the emulator's output by `regress.py --update` and looked at by a person: **circular** for the
  pixels, though not for what they show. Phase 1 found the verdicts weaker than they looked;
  since WP4 they are strict (early stop, emulator fault, firmware crash, unexpected reset,
  guest-only console, no golden that a flat or black screen passes: [risks](risks.md#r1)), and
  [what a proof can notice](#proof-strength-wp4) has been measured.
- **Hardware cross-checks**: the WiFi access point profiles against MicroStation's capture of
  a real Keenetic router ([world.md](../world.md#validation-case-microstations-full-ring)); a
  few known-discrepancy entries that cite a measured board. Nothing else in the repository was
  compared with a real device.
- **Determinism** (WP3): `regress.py --twice same+branch+snapshot` ran every proof four times
  (straight, straight again, as a branch, and saved at a seeded random time and loaded in a new
  process) and compared console, log with every core's registers, screenshot and exit byte for
  byte: 1,440 of 1,440 comparisons identical over the 480 proofs, all of which passed (December 2026, 66 min at `-j 4`). Knobs that claim exactness were compared the same way (`ESP32SIM_VQ=1`, `ESP32SIM_BB=1`, `M5EMU_EAGER_DEVICES=1`, `M5EMU_JIT_FLUSH_EVERY=200` and `M5EMU_INTERPRET_BLOCKS=1` each on 24 proofs on all seven SoCs, the P4 with its C6 co-processor among them: 120 of 120 identical (the last after a misleading log line was fixed)).
  By hand, not in CI. 13 proofs on all seven SoCs passed with overflow checks and debug
  assertions on (phase 1).

## Per module

Confidence: **high** (an automated E5 in CI plus E4), **medium** (E4 with E3, or E5 only by
hand), **low** (E4 alone, or mostly E1/E2).

| Module | Evidence | Confidence | Gaps |
| --- | --- | --- | --- |
| Xtensa decoder | E5 `objdump_diff` (checked-in corpus of an app and the ROM; full listings manual), `operands` against GNU as; E5 (manual, nightly) 10^6 random words against the S3's objdump, PIE included (WP2) | high | the ESP32's own extras (DFP accelerator, EXPSTATE) outside the corpus: its objdump gave no usable fuzz listing |
| Xtensa interpreter | E5 (manual, nightly) against Espressif's QEMU, 10^6 instructions per core ([oracle.md](oracle.md), WP2); E3 `semantics`, `isa_regressions`, `pie` tests; E4 the 368 ESP32 and S3 proofs | high | the S3's FPU and PIE and interrupts have no oracle; FPU rounding modes and flags, region protection, FFT rounding E1 |
| Xtensa JIT x86-64 | E5 `jit_parity` (20,000 random programs per CI run), `jit_edges` (stores into the running block, code changed between dispatches, page-straddling instructions, loop edges, faults mid-block, a timer interrupt in a chained loop; CI); E5 (manual, nightly) the QEMU streams; E5 (manual) lockstep on 9 ESP32/S3 images | high | L32R literals and PIE under the JIT only through lockstep |
| Xtensa JIT AArch64 | E5 (manual) claimed on Apple hosts; `test-arm64` CI job runs `jit_edges` and the encoder test (WP2, not run yet) | low | parity is x86-only; WP2's changes to it type-checked only |
| RISC-V decoder | E5 `objdump_diff` (C3 and C6 ROM and app corpora); E5 (manual, nightly) 10^6 random words with the P4's extensions (WP2); PIE tables generated from Espressif LLVM | high | PIE v2/v3 against objdump manual (`RISCV_PIE`); Zcmt and cm.mva01s/mvsa01 not in binutils 2.43 |
| RISC-V interpreter | E5 (manual, nightly) against Espressif's QEMU on the C3 and P4, 10^6 instructions per core, and a census of every CSR ([oracle.md](oracle.md), WP2); E3 `semantics`, `fpu`, `core` tests; E4 the 112 C3/C5/C6/P4/S31 proofs (and 26 co-processor roles) | high | no oracle for Zcmp, Zcmt, the PIE, hardware loops, interrupts and the C5/C6; unknown CSRs read back (E1) |
| RISC-V JIT x86-64 | E5 `jit_parity` (20,000 programs per CI run, incl. hardware loops, device window, store into its own block); E5 (manual) lockstep eager on C5, P4, P4X, two co-processor pairs, four C3 boards | high | parity never raises `cpu.irq`; MIE, MTVEC, CLIC levels, JVT, PIE and `csr_other` not compared |
| `emu-core` encoder, code cache | E5 x86 encodings against a GNU as fixture (CI); stress test (manual) for cross-modifying code | high | RWX memory; AArch64 encoder untested in CI |
| `emu-core` pagemap, block tables | E3 one pagemap test; E5 indirectly through parity and lockstep | medium | u32 versions wrap (ABA); insert bounds checked only by `debug_assert`; the ESP32/S3 buses keep their own version table with different reset rules |
| Lazy device time (`devtime`) | E5 (manual) lockstep with `M5EMU_LOCKSTEP_EAGER=1` on the RISC-V images above; E3 counter test | medium | a late deadline in any device is silent without the manual test; Xtensa buses deliver per tick |
| Scheduler (`esp_soc::Machine`) | E5 (manual) every proof straight against branched (`regress.py --twice branch`) and with virtual quanta, round batching and lazy device time off (`--twice env:...`, 24 proofs); `tests/branch.rs`; E4 every proof | medium | the comparisons are by hand, not in CI |
| Snapshots (`emu-snap`) | E5 (manual) every proof saved at a seeded random time and loaded in a new process against the straight run (`regress.py --twice snapshot`); `tests/snapshot.rs` at three points per image on every SoC, files byte-identical between processes; E4 regress with `--snapshots`; E3 unit tests | medium | by hand, not in CI |
| Co-processor link | E4 26 co-processor proofs; E5 (manual) branch and snapshot round trips of every co-processor proof (`--twice`) | medium | the 100 µs turn and the partition table are E1; a turn that ends short is counted in the summary, not prevented |
| `esp-periph` | E3 register truth (WP1): every register a model handles on all seven SoCs probed against the SVDs of esp-pacs `dbb9d24c` with ESP-IDF `2ef4b3a9` access types, the differences that stay listed with reasons ([regtruth.md](regtruth.md)); E3 timer alarms against the TRMs' trigger tables, the RTC and timer-group watchdogs, sub-word accesses; E3 the GDMA walk, SDMMC and SDIO robustness tests and every SoC's register fuzz test (WP5); E4 through every proof | medium | `gdma` and the dispatch tables thinly tested; most kept differences are reserved bits that keep written ones; the watchdogs' flash-boot mode and the super watchdog unmodelled; OUT_LINK RESTART reloads the head |
| ESP32 | E4 59 proofs; E3 64 tests; E5 (manual) lockstep on 9 images and the Core2 factory test, QEMU (nightly); E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz; 25 guesses in code | medium | BT core 20 guesses (E1); unmodelled registers answer from the register description (WP1) |
| ESP32-S3 | E4 309 proofs; E3 207 tests (DMA tests cite registers); E5 (manual) lockstep, QEMU without FPU and PIE (nightly); E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz | medium-high | 115 proofs golden-only |
| ESP32-C3 | E4 12 proofs; E3 51 tests; E5 (manual) lockstep on four boards, QEMU (nightly); E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz | medium | |
| ESP32-C6 | E4 33 proofs and 24 co-processor roles; E3 69 tests; E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz; BLE baseband reverse-engineered (E1 list in its README) | medium | |
| ESP32-C5 | E4 15 proofs and 2 co-processor roles; E3 6 tests; E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz; 8 guesses | low | CLIC nearly untested |
| ESP32-P4 | E4 45 proofs (44 with console); E3 21 tests; E5 (manual) lockstep, QEMU without Zcmp, Zcmt, PIE and loops (nightly); E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz | medium-low | DSI, CSI, PPA, 2D-DMA have two to four tests each |
| ESP32-S31 | E4 7 proofs; E3 5 tests; E5 (manual) lockstep on two images; E5 (manual) every proof again, branched and from a snapshot (`--twice`); E3 register truth and register fuzz; WiFi offsets partly E1 | low | RTC_WDT modelled in WP1; TIMG T1/WDT source numbers guessed |
| WiFi MAC adapters + world WiFi | E4 159 proofs reach WiFi setup, 12 check traffic; E3 world tests; E5 the Keenetic capture (partial: the profile does not reproduce it) | medium | rate decode and PHY registers E1; queues partly unbounded |
| Net stack, NAT, boundary | E3 NAT and stack tests (NAT tests use real loopback and 1 s wall deadlines), property tests over any Ethernet frame (`tests/fuzz.rs`); E4 uplink/downlink proofs | medium | TCP drops partial overlaps; no backoff (documented); process-global connect permits |
| BLE (world, cores) | E3 CSA #1/#2 against the Core spec's samples, links past the event counter wrap and through a channel map update, property tests over any PDU; E4 21 BLE proofs; E1 many | medium-low | no PHY update or encryption procedures in the world |
| BR/EDR (ESP32 core, world phone) | E3 tests, property tests over any baseband packet and L2CAP frame; E4 Atom Echo A2DP/SPP proofs; E1 many | low | |
| chips (160 models, 7 stubs) | E4 proofs whose runs reached the model (per-proof coverage, [below](#proof-strength-wp4)); E3 259 tests in 115 chip directories, mostly replaying reference drivers' sequences, rarely datasheet vectors; E3 property tests feeding 76 I2C models, every display spec, the SPI parts and the modems (`crates/chips/tests/fuzz.rs`); E2 for 140 READMEs citing pinned sources; 245 known-discrepancy entries, 180 lines naming a guess | medium-low per chip | 45 models without a test of their own (9 without any); 12 models on no proven device; 10 models on proven devices that no proof reaches (see below); corrupted I2C reads go unnoticed by most proofs |
| board-kit | E3 21 tests; E4 every proof | medium | |
| devices (252 in 182 families) | E4 at least one proof each; each family README counts its proofs and the modelled parts their runs reached; E3 288 tests in the device crates (`check_family` checks every description); 202 lines naming a guess | medium | proofs as weak as their checks |
| HTTP API, WebSocket | E3 15 web tests (Host and origin checks, command answers, every route), the protocol's rules, `m5emu/src/api_spec.rs` (the OpenAPI file against the code, both ways) | medium | no fuzzing |
| Page (`web/`) | none | E0 | |
| `regress.py`, `catalog.py` | E3 `scripts/test_scripts.py` (verdicts, golden limits, proof fields, coverage mapping; CI); the verdicts' sensitivity measured by model mutation | medium | per-proof coverage needs a suite run (`--coverage`) to stay current |

## Proof strength (WP4)

Strict verdicts, run over all 480 proofs (`regress.py --strict`, at `wp4-merge`), failed 53
proofs that had passed; none of them was an early stop or an emulator fault (no proof had been
passing on a run that never reached its end), but:

- 26 proofs checked world or model observations (a peer's GATT discovery, BLE air decodes, the
  access point's rate statistics, UVC frames, audio levels) as console lines: now `log` lines.
  `cores3/coex` matched `SCANNING` in the echo of its own script: it prints it computed now.
- 27 goldens no longer passed once a screenshot must get more than half of the golden's content
  right: 22 xiaozhi pages whose goldens were stale by the scroll position of their marquee (the
  8 % tolerance had hidden it; rewritten after looking at each pair), and the 5 proofs below.
- 10 goldens were blank at 96 pixels. Four touch-test proofs now draw two strokes on the canvas;
  the S3-LCD-0.85 factory golden was the RGB colour tile, not the network page its note claimed,
  and a BOOT click now moves to the next tile; five (the P4 and P4X EV chatbot clocks, two
  Guition xiaozhi pages, the T-Display-S3-AMOLED colour test's last step) declare `blank = true`
  and rest on their console lines.
- Six proofs passed although their firmware crashed or reset: the Freenove OpenAI builds booted
  without their bootloader and hit a BREAK in the synthetic app entry on the first boot (they
  boot through the vendor's bootloader now and do not crash); two P4 xiaozhi proofs went on past
  the documented LVGL rotation-buffer crash (they end at LVGL's start); five firmware restart on
  purpose (`resets = 1`).

Model mutation (`regress.py --mutate KIND`; a proof that claims the broken part should fail):

| Mutation | Proofs run | Detected | Survivors |
| --- | --- | --- | --- |
| `display-blank` | 53 (one per family, a third of the families) | 53 | none; `catalog.py --check` also shows that no golden accepts a black or flat screen |
| `wifi-off` | 9 (every proof that joins the access point) | 9 | none |
| `touch-dead` | 25 (every scripted touch) | 24 | `t-display-p4/lvgl-touch-draw`: its thin trace is under 1 % of the golden; it allows 0.3 % now |
| `keys-dead` | 120 (every scripted key, encoder and knob) | 115 | three Vietnam xiaozhi proofs pressed volume + unchecked (they check the new volume now); `esp32-s3-touch-lcd-4.3c/xiaozhi` presses BOOT but claims only the setup screen; `dial/uiflow2`'s knob bypassed the mutation (fixed; detected now); `atk-dnesp32s3-box3/xiaozhi`: the audio test its note credited to K0 starts 2.1 s in without any input (open: a key reading pressed at start, or the firmware) |
| `i2c-absent` | 84 (one proof per family, every other family, whose run reached an I2C chip) | 66 | 18 whose checks never depend on a chip (screens on SPI, firmware that tolerates a missing codec) |
| `i2c-corrupt` | 84 (the same) | 27 | 57: firmware configures codecs and sensors without reading them back, and the proofs check screens and boot lines; I2C read paths are weakly proven |
| `gpio-irq` | 57 (every scripted touch, a third of the key proofs) | 12 | 45: most drivers poll (`iot_button`, LVGL's touch read), so these proofs show inputs, not GPIO interrupts |

Per-proof coverage (`m5emu --coverage`, recorded by `regress.py --coverage` into
[docs/coverage.json](../coverage.json)) lists for each passing proof the board parts its run
reached (an I2C chip that acknowledged a transfer, an SPI device, a panel switched on or drawn
to, a card that took commands, UART, USB, audio, camera and LED parts that moved data) and, per
SoC, the register blocks reached through a model or through the register RAM fallback.
Of the 148 modelled chips on devices with a proof, 138 are reached by at least one proof, and
1702 of the 2621 pairs of a proof and a chip its device carries reach the chip: the phase-1
count of "proofs on devices that carry it" overstated chip evidence by about a third. No proof
reaches `aw8737a`, `ns4150b`, `tpa6211a1`, `msm261d4030h1cpm`, `sph0645lm4h_b`, `pcm5100a` (parts
without a control interface the instrument counts), `eta6098` (a charger), `bmm150` (behind the
BMI270's auxiliary bus), `sc7a20` and `tlv320aic3104`; 33 proofs reach no chip at all. No proven device carries `aht30`,
`bme280`, `chsc5816`, `gt9895`, `gxhtc3`, `lis2dh12`, `mpr121`, `msm261dhp006`, `nt26`, `sc101iot`,
`ssd2677` or `tas5805m`. Every
proof also touches registers without a model (register RAM): all 309 S3 proofs, for instance.
`catalog.py` writes the E4 line of every SoC README and the whole section of every chip and
device family README from it; `--check` fails when a proof has none.

## Where the evidence is circular

- Goldens: all 391, written by `--update`. A golden shows what the emulator drew when someone
  last looked; a regression to another plausible picture passes or fails by tolerance, not by
  truth.
- Chip unit tests that replay a reference driver and assert the model's answers: the driver's
  sequence is real, the expected answers mostly the model's own.
- JIT parity and lockstep: the interpreter is the oracle, so they prove the JIT equals the
  interpreter, not that either equals the silicon. Since WP2 the interpreters are compared with
  Espressif's QEMU ([oracle.md](oracle.md)), itself a model: where they agree the evidence is two
  independent implementations of the same ISA reference, not the silicon.
- Proof console lines are the firmware's own output: not circular, but they show the firmware
  got there, not that a model behaved as the hardware.

## Gaps that would raise confidence most

1. Done (WP4): strict proof verdicts ([above](#proof-strength-wp4)). Still weak: I2C reads
   and GPIO interrupts, which few proofs notice when broken.
2. Written (WP2), not run yet: lockstep, branch and snapshot tests and the QEMU oracle in a
   nightly workflow, the tests on an arm64 runner.
3. Done (WP2): an instruction-semantics oracle (QEMU) for both ISAs, and decoder fuzz against
   binutils ([oracle.md](oracle.md)).
4. ~~Register truth from SVDs for `esp-periph` and the SoCs.~~ Done in WP1
   ([regtruth.md](regtruth.md), [census.md](census.md)).
5. Done (WP4): per-proof coverage of chips and register blocks; E4 lines are generated from it.
