# m5emu

The executable: options, the run loop generic over the SoC (`chip.rs`), the list of devices,
branches (`branch.rs`, `--branches`), snapshot files (`snapshot.rs`), the co-processor's build
(`coproc.rs`), the lockstep test (`lockstep.rs`) and the crash report (`crash.rs`). Usage is in
the [README](../../README.md), development in [CONTRIBUTING](../../CONTRIBUTING.md).

## Correctness

Evidence by [level](../../docs/audit/evidence.md#levels):

- E5 (manual): `scripts/regress.py --twice` (every proof again, branched, and from a snapshot
  at a random time, byte for byte), `tests/branch.rs` and `tests/snapshot.rs` (branched and
  restored runs against the uninterrupted one), `src/lockstep.rs` (JIT against interpreter),
  `tests/stress.rs` (many runs at once, for crashes in unsafe code); all by hand, needing ROMs
  and firmware.
- E3: `tests/knobs.rs`: every environment variable read is a documented knob.
- E4: the proofs run this binary through `scripts/regress.py`.
- E3: `src/api_spec.rs` checks `api/openapi.yaml` against the server's routes, the protocol's
  messages, the board commands, and the state and description every device writes, both ways.
- Gaps: a run that stops early still exits 0 (`regress.py` fails it by its emulated time,
  [R1](../../docs/audit/risks.md#r1)); the crash handler allocates.
