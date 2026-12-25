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
- A key or an encoder is a contact to ground on a pin the board pulls up (`pull` says otherwise): that
  the pull-up is on the board, not only in the pad, is a guess where no schematic is cited.
- Battery voltage on an ADC pad (`with_battery_divider`): the pad follows the cell of the board's
  power model when the page or a script changes it and at start, not as the cell drains.
- An RGB panel takes the LCD's data signals 0 to 15 as B, G, R from the lowest bit up: the wiring
  lists no pads for them, so firmware that routes one to a wrong pad still shows right colours.
- Echo references (`Board::with_audio_reference`): the wired codec input hears the first output of
  the codec on the speaker line (before any amplifier after it), frame for frame, through the
  board's resistors and the input's gain; filters and any delay are not modelled. Boards without a
  published schematic are wired as their xiaozhi configuration reads the reference, through the usual
  divider or, where it reads it at 0 dB, directly (unverified, said in their READMEs).
- The page's microphone is the sound the board's microphones hear, full scale 94 dB SPL; each adds
  its own noise ([audio/air.rs](../chips/src/audio/air.rs)).
- What a part makes of the I2S clocks on its pins is partly guessed: `audio_clock` lists how.
- Interrupts of motion and light sensors reach no pin: their models drive none.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E4: every proof runs on a `Board`.
- E5: a board looked at only when it asks against one looked at all the time, and one saved and loaded
  against the uninterrupted one, bit for bit under random firmware and page traffic, for every device
  (`crates/m5emu/src/board_props.rs`); there too: a supply switched off and on leaves every part as
  new, lines settle.
- E3: every member of every `device.toml` mistyped or misset in turn is refused by name
  (`tests/hostile_data.rs`); tests of the I2C and SPI buses, bit-banged I2C, device descriptions and that every listed
  board command is handled; of the data interpreter (`data/tests.rs`: merging, hooks, errors,
  the curves bit for bit against the code they replaced), and over every device built from data
  (`crates/m5emu/src/devices.rs`: builds, addresses, lines, keys, switched supplies); every device crate's `describes_itself` checks its description with
  `check_family`; `crates/m5emu/src/api_spec.rs` checks every device's state and description
  and `BOARD_COMMANDS` against `api/openapi.yaml`.
- Gaps: a clock chip that is not the board's
  RTC starts at 2000-01-01, not at the epoch. Host paths in board commands from the page and the
  API are confined by the machine (`--files`), not here.
