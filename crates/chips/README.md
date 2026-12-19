# chips

The chips found on boards, modelled at the level firmware sees them, one directory per chip under
`src/<function>/<chip>/` with its `README.md` (sources, known discrepancies, devices using it).
The host-facing traits per function (`PowerChip`, `MotionSensor`, `RealTimeClock`,
`TouchPanel`, `Display`, `AudioChip`, `CameraSensor`, `IoExpander`, ...) let the generic board
offer controls without per-device code. A chip never knows which board it is on.

## Correctness

Evidence by [level](../../docs/audit/evidence.md#levels): each chip's README has its own section.
In sum (phase 1, 2026-12-19):

- E4: 148 of the 160 models (7 of them stubs) sit on devices with proofs, but proofs are not instrumented, so whether
  a proof talks to a chip is unknown; 12 models are on no proven device.
- E3: 256 tests in 115 chip directories, mostly replaying a reference driver's sequence and
  asserting the model's answers; datasheet vectors are rare. 45 models have no test.
- E2: 139 READMEs cite pinned drivers or datasheets for the facts the model uses.
- E1: 171 guesses in the code.
- Gaps: commands from firmware that can panic a model (an e-paper window, camera frame sizes)
  ([R4](../../docs/audit/risks.md#r4)); RTC chips read the host's clock when built
  ([R9](../../docs/audit/risks.md#r9)).
