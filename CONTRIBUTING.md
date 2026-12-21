# Contributing

How the parts fit together is in [docs/architecture.md](docs/architecture.md); each crate's
README describes its part. Options are in `m5emu --help`, and each script's in its own `--help`.

## Build, test, run

```sh
sh scripts/fetch-rom.sh rom                   # the mask ROMs, once
sh scripts/fetch-firmware.sh cores3           # a device's official firmware, into firmware/
cargo build --profile fast -p m5emu           # target/fast/m5emu
cargo test --profile fast --workspace
python3 scripts/catalog.py --check            # catalogs, Correctness sections, links, proof rules
python3 scripts/doclint.py                    # the size of the Markdown
python3 scripts/wiring_sources.py --check     # the wiring against others' board definitions
python3 -m unittest discover -s scripts -p 'test_*.py'
```

The `fast` profile links in a fraction of the release profile's time. Run
`python3 scripts/catalog.py` after changing a device.toml, a firmware.toml, a proof or a chip
directory: it regenerates the catalogs and the counted parts of the Correctness sections.

A model is finished when real firmware runs on it, not when its unit tests pass:

```sh
m5emu --device fire --no-web --fast --seconds 10 --screenshot out.png firmware.bin
```

When firmware misbehaves, try `--timing ideal` and `--no-jit` first. The JIT's own checks
(lockstep, the QEMU oracle, the stress test) are in [docs/jit.md](docs/jit.md).

## Where things go

- The SoC crates model hardware only and know no board or chip on it. A chip model never knows
  its board. `crates/m5emu/tests/architecture.rs` checks the layers on every `cargo test`; an
  exception goes into its `ALLOWED` list with its reason.
- A device is parts on pins, its wiring and its description, with no protocol code: see
  [devices/README.md](devices/README.md), which also shows how to add a chip.
- A new SoC: see [crates/m5emu](crates/m5emu/README.md).
- A change to the HTTP API or the state it reports goes into `api/openapi.yaml`;
  `crates/m5emu/src/api_spec.rs` fails until it is there.
- Firmware and the network are untrusted input: whatever the guest writes must not panic or hang
  the emulator. Model what the hardware does with it, or stop with a diagnostic. A new parser,
  chip or peripheral goes into the property tests (`tests/fuzz.rs` of the world and the chips,
  `crates/soc/tests/register_fuzz.rs`), whose headers say how to run a longer campaign; the
  `regress-checked` profile of Cargo.toml runs the proofs with overflow checks.

## Proofs

Unit tests do not show that a device runs its firmware; proofs do. Each device's
`firmware.toml` names the firmware that proves it, the input to drive it and the expected result:
console lines and a small picture of the screen in `tests/golden/<device>/` (fields in
[devices/README.md](devices/README.md)). `scripts/regress.py` runs them; its `--help` describes
the verdict, branches, snapshots, coverage and mutation.

A proof must fail when what it claims breaks, so its verdict is strict: the run must reach its
end; console lines are the firmware's, never the emulator's; a golden must tell a working screen
from a dead one. Do not weaken a check to make a proof pass: a proof that fails strictly is a
model bug to fix or a proof to strengthen.

Before delivering a change to the core, a SoC, a chip or a device, run the proofs of what it
touches and say what failed. A change meant to alter a picture comes with its golden, written
with `--update` and looked at. A new device comes with a proof.

## Evidence levels

Every crate, SoC, chip and device family README has a `## Correctness` section: one line per
level that applies, naming what proves it.

- **E5** a differential test against an independent oracle (binutils, QEMU, the interpreter, the
  uninterrupted run, a capture from hardware).
- **E4** firmware proofs with console checks or a golden picture.
- **E3** unit tests; say whether their expected values come from a source or from the model.
- **E2** behaviour cited to a pinned source (datasheet, TRM, vendor driver), untested.
- **E1** a guess, said in a comment and under the module's Known discrepancies.
- **E0** nothing.

Mark evidence *(manual)* when its test is `#[ignore]`d and CI does not run it, and *(circular)*
when the expected value was recorded from the emulator. `scripts/catalog.py` counts the E4 lines
and the sections of chips and families; other bullets are written by hand and kept. Open risks
are in [docs/risks.md](docs/risks.md).

## Determinism

A run repeats byte for byte when its binary, options, seed, epoch and firmware repeat. No model
reads the host's clock or random numbers, maps reach the guest or a snapshot in key order, and
the only threads, the web server's and the NAT's, meet the machine at fixed points. Every
environment variable a run reads is listed in `m5emu --help` with what it may change
(`crates/m5emu/tests/knobs.rs` fails on one that is not); a snapshot's header holds them.
`python3 scripts/regress.py --twice` checks all of it.

## Releases

CI derives the version from the latest `vX.Y.Z` tag and the
[Conventional Commits](https://www.conventionalcommits.org) subjects since it (the rules are at the
top of `.github/workflows/ci.yml`). A push to `main` that passes the tests tags the release and
publishes static binaries for Linux and macOS and the Docker image on `ghcr.io`, with the mask
ROM built in. A pull request builds as `<version>-g<sha>` and is never released.
