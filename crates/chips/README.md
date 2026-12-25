# chips

The chips found on boards, modelled at the level firmware sees them, one directory per chip under
`src/<function>/<chip>/` with its `README.md` (sources, known discrepancies); which devices carry
a chip is in [docs/catalog.md](../../docs/catalog.md#chips).
The host-facing traits per function (`PowerChip`, `MotionSensor`, `RealTimeClock`,
`TouchPanel`, `Display`, `AudioChip`, `CameraSensor`, `IoExpander`, ...) let the generic board
offer controls without per-device code. A chip never knows which board it is on.

## Adding a chip

A chip goes into `crates/chips/src/<function>/<chip>/mod.rs`, named by its lower-case part
number, which is what `components` in a `device.toml` refers to. It knows nothing about boards:

- It implements its bus (`esp_periph::i2c::I2cDevice`; a display controller is a `PanelSpec`
  for `chips::display::Panel`) and the host-facing trait of its function (`PowerChip`,
  `MotionSensor`, `TouchPanel`, `AudioChip`, ...), so that the generic board offers web controls
  for it with no further code.
- Variants that share a register map are one model with a variant parameter.
- It has unit tests against its datasheet, a README with its sources and guesses, and a place in
  `crates/chips/tests/fuzz.rs` when it takes bus input. A model that only answers what drivers
  need to start begins its documentation with "Stub".
- On a board, a part on an I2S data line implements `AudioIn` or `AudioOut` and goes on its pin
  with `with_audio_in` / `with_audio_out`; an `AudioChip` with `with_audio_chip_in` /
  `with_audio_chip_out`, which pass the page's sound through its `Path`; a microphone without
  registers with `with_microphone`. The wiring powers them through `Rails::audio_in_power` /
  `audio_out_power`, and their analog side alone through `audio_in_analog` / `audio_out_analog`.
  A board that wires a codec input to the speaker path says so with
  `with_audio_reference`, cited from its schematic.

## Known discrepancies

- A panel's tearing-effect (TE) output, once TEON switches it on, pulses high for 1 ms at the start
  of every 60 Hz frame; the frame rate and pulse width are guesses.
- The end-of-run report of a display says when firmware's MADCTL.BGR or inversion does not suit the
  glass; where only some firmware of a board disagrees it is that firmware's fault. MADCTL bits 1:0
  of the MIPI-DSI controllers (the scan directions some drivers mirror with) are not applied.
- Codecs follow the SoC's I2S clocks whatever their own dividers say. A codec put on a data line
  through its `AudioChip` path hears the same sound on both microphone inputs.
- What a microphone makes of the sound (level, noise) follows its datasheet or a typical one;
  the assumptions are at the top of [audio/air.rs](src/audio/air.rs).
- Not modelled: the MPU9250 and SH200Q IMUs.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels): each chip's README has its own section,
written by `scripts/catalog.py` from the tests, [docs/coverage.json](../../docs/coverage.json) and
the README (`--check` fails when one is stale). Across the crate:

- E5: vendor and reference drivers, compiled natively, set and read some forty models each night
  ([driver oracle](../../tests/driver-oracle/README.md)); each chip's section names them.
- E4: most models sit on devices with proofs and are reached by at least one proof's run
  (`regress.py --coverage`); a chip that is carried but never reached says so in its section.
  Proofs fail far more often with I2C chips absent than with I2C reads corrupted: firmware rarely
  reads back what it configures, so read paths are weakly proven.
- E3: unit tests mostly replay a reference driver's sequence and assert the model's answers
  (circular for the answers); datasheet vectors are rare. A model without tests of its own says
  so in its section.
- E3 (robustness): `tests/fuzz.rs`, property tests with overflow checks that any I2C transaction
  to an I2C model, any command stream to every display spec, any SPI transfer and any AT line is
  taken without a panic. `catalog.py` fails a model that takes I2C, SPI or UART input and is not
  in it.
- E2: the READMEs cite pinned drivers or datasheets for the facts the model uses.
- E1: the READMEs' Known discrepancies, and the lines of the code that call something a guess.
- Determinism: no chip reads the host's clock; a clock chip starts at 2000-01-01 until the board
  sets it to the world's epoch.
