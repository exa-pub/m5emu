# emu-snap

Snapshots of a machine's state: `Snap::snap` both saves and loads, so the two cannot disagree on
the order; `#[derive(Snap)]` ([emu-snap-derive](../emu-snap-derive)) visits every field that is
not `#[snap(skip)]`. How branches and snapshot files use it: [docs/snapshots.md](../../../docs/snapshots.md).

Contract: a machine built the same way (device, firmware, ROM, options) and loaded from a
snapshot runs on exactly as the machine that saved it. It relies on every guest-visible field
being visited: a skipped field must be a cache rebuilt after a load or host-side configuration.
`HashMap`s and `HashSet`s are written in the order of their keys' encodings, so a snapshot does
not depend on hash order.

## Correctness

Evidence by [level](../../../docs/audit/evidence.md#levels):

- E5 (manual): `scripts/regress.py --twice snapshot` saves every proof at a seeded random time,
  loads it in a new process and compares the rest with the straight run byte for byte;
  `crates/m5emu/tests/snapshot.rs` saves each image at three points and checks that two
  processes write the same file. Neither runs in CI (ROMs and firmware).
- E4: every `regress.py` run with `--snapshots` or branching starts proofs from snapshots.
- E3: 3 unit tests in `src/lib.rs` (containers grow on load, shared parts once, shape mismatch refused).
- Gaps: a skipped field that is guest-visible shows only when a proof reaches it after a
  snapshot ([R11](../../../docs/audit/risks.md#r11)); `M5EMU_SNAPSHOT_MAP` names the structure
  where two snapshots differ.
