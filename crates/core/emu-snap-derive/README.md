# emu-snap-derive

`#[derive(Snap)]` for [emu-snap](../emu-snap): visits every field of a structure, or of an
enum's current variant, in declaration order; `#[snap(skip)]`, `#[snap(with = path)]` and
`#[snap(default)]` as documented at the top of `src/lib.rs`.

## Correctness

Evidence by [level](../../../CONTRIBUTING.md#evidence-levels):

- E3: exercised by emu-snap's unit tests, which derive it.
- E5 (manual): through the snapshot and branch tests of `crates/m5emu/tests` (see emu-snap).
- Gaps: no tests of its own (an enum whose variant changes on load, a skipped field without
  `#[snap(default)]`).
