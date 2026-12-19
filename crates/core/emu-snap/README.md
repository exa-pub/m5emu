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

- E5 (manual): `crates/m5emu/tests/snapshot.rs` and `tests/branch.rs` compare a loaded or
  branched run with the uninterrupted one byte for byte (console, air trace, registers, screen);
  `#[ignore]`d, they need ROMs and firmware and do not run in CI.
- E4: every `regress.py` run with `--snapshots` or branching starts proofs from snapshots.
- E3: 3 unit tests in `src/lib.rs` (containers grow on load, shared parts once, shape mismatch refused).
- Gaps: no check that a `#[snap(skip)]` field is not guest-visible (25 of them, mostly in
  `esp_soc::Machine`); no round trip at random points. See [risks](../../../docs/audit/risks.md).
