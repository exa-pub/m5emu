# board-kit

What every device is assembled from: `Board` (parts on pins, I2C and SPI buses, displays, keys,
LEDs, audio paths, cameras, USB parts, a co-processor's wiring), the `Wiring` trait that says how
power, reset and backlight reach the parts, the `device.toml` schema (`info.rs`), and the board
commands the page and the HTTP API send. Device-neutral: a device adds parts and data, never
code here.

`data` builds a board from the `wiring` of its `device.toml` ([docs/wiring.md](../../docs/wiring.md)):
`registry` makes chips by name with the roles their traits give them, `wiring` is the generic
`Wiring` that reads lines from SoC pins and chip outputs, `build` assembles the `Board`.
`audio_clock` decides what a part on an I2S line makes of the clocks the SoC puts on its pins.

## Known discrepancies

- A display's D/C line that firmware has not configured yet reads low (a command): xiaozhi reads the
  AtomS3 and AtomS3R panels' IDs that way and tells them apart on the devices (guess).
- Keys on a resistor ladder (ESP32-S3-BOX-Lite, EYE, Korvo-2) put the middle of the firmware's
  voltage window on the pad; the ladder's resting voltage with no key held (3.3 V) is a guess.
- Battery voltage on an ADC pad (`with_battery_divider`): the pad follows the cell of the board's
  power model when the page or a script changes it and at start, not as the cell drains.
- Echo references (`Board::with_audio_reference`): the wired codec input hears the first output of
  the codec on the speaker line (before any amplifier after it), frame for frame, through the
  input's gain; the boards' dividers, filters and any delay are not modelled. Boards without a
  published schematic are wired as their xiaozhi configuration reads the reference (unverified, said
  in their READMEs).
- The page's microphone is the sound the board's microphones hear.
- What a part makes of the I2S clocks on its pins is partly guessed: `audio_clock` lists how.
- A board built from data reads its `input` and camera lines from chips only: a level the
  board derives from a SoC pin needs a hook (the data refuses it).

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E4: every proof runs on a `Board`.
- E3: tests of the I2C and SPI buses, bit-banged I2C, device descriptions and that every listed
  board command is handled; of the data interpreter (`data/tests.rs`: merging, hooks, errors,
  the curves bit for bit against the code they replaced), and over every device built from data
  (`crates/m5emu/src/devices.rs`: builds, addresses, lines, keys, switched supplies); every device crate's `describes_itself` checks its description with
  `check_family`; `crates/m5emu/src/api_spec.rs` checks every device's state and description
  and `BOARD_COMMANDS` against `api/openapi.yaml`.
- Gaps (R9 and R14 in [docs/risks.md](../../docs/risks.md)): a clock chip that is not the board's
  RTC starts at 2000-01-01, not at the epoch. Host paths in board commands from the page and the
  API are confined by the machine (`--files`), not here.
