# m5emu

The executable: options, the run loop generic over the SoC (`chip.rs`), the list of devices,
branches (`branch.rs`, `--branches`), snapshot files (`snapshot.rs`), the co-processor's build
(`coproc.rs`), the lockstep test (`lockstep.rs`) and the crash report (`crash.rs`). Usage is in
the [README](../../README.md), development in [CONTRIBUTING](../../CONTRIBUTING.md).

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E5 (manual): `scripts/regress.py --twice same+branch+snapshot` ran every proof again, branched
  and from a snapshot saved at a random time: 1,440 of 1,440 comparisons byte-identical over the
  480 proofs (WP3); `tests/branch.rs` and `tests/snapshot.rs` (branched and restored runs against
  the uninterrupted one, three points per image on every SoC), `src/lockstep.rs` (JIT against
  interpreter, six images in WP2), `tests/stress.rs` (many runs at once, for crashes in unsafe
  code). They need ROMs and firmware; `.github/workflows/nightly.yml` runs them on one image per
  SoC but has not run yet ([R2](../../docs/audit/risks.md#r2)).
- E4: the proofs run this binary through `scripts/regress.py`; a headless run that stops before
  its end exits non-zero; `--coverage` and `--mutate` measure what the proofs notice
  ([evidence.md](../../docs/audit/evidence.md#proof-strength-wp4)).
- E3: `tests/knobs.rs` (every environment variable read is a documented knob),
  `tests/architecture.rs` (the layering rules of CLAUDE.md), `src/api_spec.rs`
  (`api/openapi.yaml` against the routes, messages, board commands and every device's state and
  description, both ways).
- Gaps: the round trips and lockstep are by hand until the nightly workflow runs; the crash
  handler formats text inside a signal handler (it runs only when the process is lost).
