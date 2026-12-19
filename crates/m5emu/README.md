# m5emu

The executable: options, the run loop generic over the SoC (`chip.rs`), the list of devices,
branches (`branch.rs`, `--branches`), snapshot files (`snapshot.rs`), the co-processor's build
(`coproc.rs`), the lockstep test (`lockstep.rs`) and the crash report (`crash.rs`). Usage is in
`m5emu --help`, development in [CONTRIBUTING](../../CONTRIBUTING.md).

A new SoC is a crate in `crates/soc`, an `impl Chip` in `src/chip.rs`, an arm in `run` of
`src/main.rs`, and its ROM in `scripts/fetch-rom.sh` and `build.rs`.

A board with a Wi-Fi co-processor (an ESP32-P4 with an ESP32-C6 on SDIO, running ESP-Hosted)
takes its firmware with `--coprocessor`: an application image, which gets ESP-Hosted's partition
table in front of it, or a merged image. The two chips run in turns; the co-processor's console
lines carry a `[uart0]` prefix.

## Known discrepancies

- A co-processor's flash gets ESP-Hosted's `partitions_eh_cp_ota_4m.csv` table in front of an
  application image and starts it without a bootloader; its MAC is the main chip's with the top bit
  of the last byte flipped; it runs 100 µs at a time in turns with the main chip, so its answers on
  SDIO come up to that late. All guesses.
- Every device boots the revision 3 ROM, although the ESP32-PICO-D4 of the M5StickC is revision 1.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E5 (manual): `scripts/regress.py --twice same+branch+snapshot` runs every proof again, branched
  and from a snapshot saved at a random time, byte for byte against the first run;
  `tests/branch.rs` and `tests/snapshot.rs` (branched and restored runs against the uninterrupted
  one, three points per image on every SoC), `src/lockstep.rs` (JIT against interpreter),
  `tests/stress.rs` (many runs at once, for crashes in unsafe code). They need ROMs and firmware;
  `.github/workflows/nightly.yml` runs them on one image per SoC (R2 in
  [risks](../../docs/risks.md)).
- E4: the proofs run this binary through `scripts/regress.py`; a headless run that stops before
  its end exits non-zero; `--coverage` and `--mutate` measure what the proofs notice.
- E3: `tests/knobs.rs` (every environment variable read is a documented knob),
  `tests/architecture.rs` (the layering rules of CLAUDE.md), `src/api_spec.rs`
  (`api/openapi.yaml` against the routes, messages, board commands and every device's state and
  description, both ways).
- Gaps: the round trips and lockstep run by hand or nightly, not in CI; the crash handler formats
  text inside a signal handler (it runs only when the process is lost).
