# board-kit

What every device is assembled from: `Board` (parts on pins, I2C and SPI buses, displays, keys,
LEDs, audio paths, cameras, USB parts, a co-processor's wiring), the `Wiring` trait that says how
power, reset and backlight reach the parts, the `device.toml` schema (`info.rs`), and the board
commands the page and the HTTP API send. Device-neutral: a device adds parts and data, never
code here.

## Correctness

Evidence by [level](../../CONTRIBUTING.md#evidence-levels):

- E4: every proof runs on a `Board`.
- E3: 21 tests (I2C and SPI buses, bit-banged I2C, device descriptions, every listed board
  command handled); every device crate's `describes_itself` checks its description with
  `check_family`; `crates/m5emu/src/api_spec.rs` checks every device's state and description
  and `BOARD_COMMANDS` against `api/openapi.yaml`.
- Gaps: a clock chip that is not the board's RTC starts at 2000-01-01, not at the epoch
  ([R9](../../docs/audit/risks.md#r9)). Host paths in board commands from the page and the API
  are confined by the machine (`--files`, [R14](../../docs/audit/risks.md#r14)), not here.
