# chips

The chips found on boards, modelled at the level firmware sees them, one directory per chip under
`src/<function>/<chip>/` with its `README.md` (sources, known discrepancies, devices using it).
The host-facing traits per function (`PowerChip`, `MotionSensor`, `RealTimeClock`,
`TouchPanel`, `Display`, `AudioChip`, `CameraSensor`, `IoExpander`, ...) let the generic board
offer controls without per-device code. A chip never knows which board it is on.

## Known discrepancies

- A panel's tearing-effect (TE) output, once TEON switches it on, pulses high for 1 ms at the start
  of every 60 Hz frame; the frame rate and pulse width are guesses.
- Codecs follow the SoC's I2S clocks whatever their own dividers say. A codec put on a data line
  through its `AudioChip` path hears the same sound on both microphone inputs, and its echo
  reference (the chip's own playback fed back) carries silence.
- Not modelled: the MPU9250 and SH200Q IMUs.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels): each chip's README has its own section,
written by `scripts/catalog.py` from the tests, [docs/coverage.json](../../docs/coverage.json) and
the README (`--check` fails when one is stale). In sum (after the audit, December 2026):

- E4: of the 160 models (7 of them stubs), 148 sit on devices with proofs and 138 of those are
  reached by at least one proof's run (`regress.py --coverage`); 1702 of the 2621 pairs of a proof
  and a modelled chip its device carries reach the chip. The 10 carried but never reached and the
  12 on no proven device are in [evidence.md](../../docs/audit/evidence.md#proof-strength-wp4).
  Mutation: with I2C chips absent 66 of 84 proofs fail, with I2C reads corrupted only 27: firmware
  rarely reads back what it configures, so read paths are weakly proven.
- E3: 259 tests in 115 chip directories, mostly replaying a reference driver's sequence and
  asserting the model's answers (circular for the answers); datasheet vectors are rare. 45 models
  have no test of their own, 9 not even through a shared model.
- E3 (robustness): `tests/fuzz.rs`, property tests that any I2C transaction to the 76 I2C
  models, any command stream to every display spec, any SPI transfer and any AT line is taken
  without a panic (60,000 cases with overflow checks; found a DCS read underflow). `catalog.py`
  fails a model that takes I2C, SPI or UART input and is not in it.
- E2: 140 READMEs cite pinned drivers or datasheets for the facts the model uses.
- E1: 245 entries under the READMEs' Known discrepancies; 180 lines of the code call something a
  guess.
- Determinism: no chip reads the host's clock; a clock chip starts at 2000-01-01 until the board
  sets it to the world's epoch ([R9](../../docs/audit/risks.md#r9), closed).
