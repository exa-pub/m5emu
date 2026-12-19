# Audit summary

The project audit of December 2026: phase 1 mapped the modules ([map.md](map.md)), graded how
each is known to work ([evidence.md](evidence.md)), ranked what could break
([risks.md](risks.md)) and planned five work packages ([plan.md](plan.md)); phase 2 ran them on
`dev/multi-soc` (79 commits from `c56f1c93`). Every crate, SoC, chip and device family README
ends with a `## Correctness` section saying by [evidence level](evidence.md#levels) what proves
it and what does not; the chip and family sections and every E4 line are counted by
`scripts/catalog.py`, whose `--check` fails when one is stale.

## What each package found and fixed

| Package | Found | Fixed or added |
| --- | --- | --- |
| WP1 register truth ([regtruth.md](regtruth.md), [census.md](census.md)) | 6953 distinct registers the 480 proofs reached without a model or in a model's fallback storage; the models' registers against Espressif's SVDs: 14,759 registers on the seven SoCs | one sub-word access policy for every SoC; TIMG and SYSTIMER alarms as the TRMs' trigger tables; the RTC watchdog on every SoC, the timer-group watchdog (MWDT) everywhere; fallback storage answers from the register descriptions instead of echoing writes; SVD reset values. 7844 differences stay with a reason (3716 by class, 850 reviewed, 2926 never read by a proof), 352 open |
| WP2 CPUs ([oracle.md](oracle.md)) | 4,000,057 instructions on the ESP32, S3, C3 and P4 against Espressif's QEMU, every difference triaged; 10^6 random words per ISA against binutils, no difference | the Xtensa and RISC-V semantic and decoding bugs [listed there](oracle.md#bugs-found-and-fixed-here); the JIT leaves a block after a store into its own code; JIT edge tests in CI; a nightly workflow and an arm64 test job (written, not run yet) |
| WP3 determinism, snapshots ([CONTRIBUTING](../../CONTRIBUTING.md#determinism)) | three leaks (clock chips from the host's clock, a hash order and a host address in snapshots); three snapshot gaps; three unbounded buffers | `regress.py --twice`: 1,440 of 1,440 comparisons identical over 480 proofs (again, branched, from a snapshot at a random time); the exact knobs 120 of 120; every knob named, logged and in a snapshot's header; `soak.py`, five emulated minutes on each SoC |
| WP4 proof strength ([evidence.md](evidence.md#proof-strength-wp4)) | strict verdicts failed 53 proofs that had passed: 26 checked emulator observations as guest output, 27 goldens a wrong screen passed, 10 blank goldens, 6 runs that crashed or reset | strict verdicts; `--mutate` (seven kinds) and `--coverage`; 138 of the 148 carried chip models reached by a proof, 1702 of 2621 proof-chip pairs; E4 lines generated from coverage |
| WP5 robustness, architecture | five panics reachable from firmware or the network and eight more found by property tests; unbounded or owner-blind DMA walks; DNS rebinding and host paths through the API; board models in SoC crates; 9k lines of unbuilt WASM backend | property tests of the world, the chips, every SoC's registers, the USB host and the BLE peer; one bounded GDMA walk for the RISC-V SoCs; the Host check and `--files`; `tests/architecture.rs`; all 480 proofs on an overflow-checked build |
| Final step | the chip sections were a one-off phase-1 baseline (counts drifting, a model without a README, an I2C model outside the property tests); device families had no section; crate and SoC sections cited phase-1 facts (a run that stops early exits 0, no integration tests, stale test and guess counts) | the generator in `catalog.py` for chip and family sections; the Si5351 README; the TLV320AIC3204 in `crates/chips/tests/fuzz.rs`, and `--check` fails a chip with bus input outside it; crate and SoC sections brought to the results above |

## Risks

| Risk | Status | Left open |
| --- | --- | --- |
| [R1](risks.md#r1) vacuous proofs | closed (WP4) | I2C reads and GPIO interrupts weakly proven (mutation) |
| [R2](risks.md#r2) manual oracles, arm64 untested | re-ranked medium (WP2) | nightly and arm64 jobs not run yet; Xtensa parity x86-only |
| [R3](risks.md#r3) no ISA oracle | closed for what QEMU models (WP2) | S3 FPU and PIE, P4 Zcmp/Zcmt/PIE/loops, interrupts |
| [R4](risks.md#r4) panics from guest input | closed (WP5) | |
| [R5](risks.md#r5) DMA hangs, ownership | closed, one item open (WP5) | OUT_LINK RESTART reloads the list's head |
| [R6](risks.md#r6) sub-word register access | closed (WP1) | PMS alignment interrupt not modelled |
| [R7](risks.md#r7) timer alarms | closed (WP1) | |
| [R8](risks.md#r8) unmodelled registers | re-ranked (WP1) | radio blocks no SVD describes; super watchdog |
| [R9](risks.md#r9) determinism leaks | closed, two items open (WP3) | std floating point across platforms unchecked; the NAT's threads act with the host's network (`--record`/`--replay`) |
| [R10](risks.md#r10) JIT edge cases | re-ranked low (WP2) | u32 page versions wrap; pc 1 as empty slot; RISC-V parity without interrupts |
| [R11](risks.md#r11) snapshot completeness | closed (WP3) | |
| [R12](risks.md#r12) scheduler exactness | closed by end-to-end comparison (WP3) | no per-device test of additive time |
| [R13](risks.md#r13) BLE central wrap | closed (WP5) | no PHY update or encryption procedure |
| [R14](risks.md#r14) API trusts callers | closed (WP5) | no authentication (by design) |
| [R15](risks.md#r15) unbounded memory | closed, two items open (WP3) | web queues bounded only by the run loop; a flushed code cache keeps its pages |
| [R16](risks.md#r16) architecture rules | board models closed, shared IP open (WP5) | P4 and S31 depend on the C5 and C6 crates; the world on `esp-periph` |
| [R17](risks.md#r17) caches not storage | open, documented (WP1) | missing cache maintenance is invisible |
| [R18](risks.md#r18) silent wraps in release | closed (WP5) | |
| [R19](risks.md#r19) NAT TCP fidelity | open, documented (WP5) | partial overlaps dropped, no backoff |
| [R20](risks.md#r20) unbuilt code | closed (WP5) | |

## What remains open

- CI runs the unit, parity, encoder, edge, property and architecture tests and `catalog.py
  --check`. The proofs, `--twice`, lockstep, snapshot round trips and the QEMU oracle run by hand;
  the nightly workflow that automates part of them has not run (nothing is pushed yet).
- Goldens are recorded from the emulator (circular for the pixels); chip unit tests mostly assert
  the model's own answers; only the WiFi access point was compared with real hardware.
- No oracle for the S3's FPU and PIE, the P4's PIE and hardware loops, interrupts, or the radio
  blocks; the page (`web/`) has no tests (E0).
- 10 carried chip models no proof reaches, 12 models on no proven device, 45 models without a test
  of their own; 352 register differences open.

## How to rerun each check

| Check | Command |
| --- | --- |
| Unit, parity, property, architecture tests (CI) | `cargo test --release --workspace` |
| Catalog, Correctness sections, proof rules (CI) | `python3 scripts/catalog.py --check`; `python3 scripts/test_scripts.py` |
| Proofs, strict | `M5EMU_FIRMWARE_DIR=<cache> python3 scripts/regress.py -j 4 --strict` |
| Coverage, then the counted sections | `python3 scripts/regress.py -j 4 --coverage`; `python3 scripts/catalog.py` |
| Mutation | `python3 scripts/regress.py --mutate i2c-corrupt` (kinds in `m5emu --help`) |
| Determinism, branches, snapshots | `python3 scripts/regress.py -j 4 --twice same+branch+snapshot` |
| Exact knobs | `python3 scripts/regress.py --twice env:M5EMU_EAGER_DEVICES=1 <proofs>` |
| Register truth | `python3 scripts/regtruth.py --check`; `cargo test -p <soc> --test regtruth` |
| Unmodelled-register census | `python3 scripts/census.py run -j 4`; `python3 scripts/census.py report` |
| QEMU and binutils oracles | `sh scripts/qemu-oracle.sh setup DIR`; `sh scripts/qemu-oracle.sh test DIR` |
| Lockstep, branch, snapshot, stress | the `#[ignore]`d tests with image lists, as `.github/workflows/nightly.yml` runs them |
| Overflow-checked suite, fuzz campaigns | [CONTRIBUTING, Input from the guest](../../CONTRIBUTING.md#input-from-the-guest) |
| Long runs | `python3 scripts/soak.py core2-v1.3/uplink --minutes 10` |
