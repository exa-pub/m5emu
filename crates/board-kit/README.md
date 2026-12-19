# board-kit

What every device is assembled from: `Board` (parts on pins, I2C and SPI buses, displays, keys,
LEDs, audio paths, cameras, USB parts, a co-processor's wiring), the `Wiring` trait that says how
power, reset and backlight reach the parts, the `device.toml` schema (`info.rs`), and the board
commands the page and the HTTP API send. Device-neutral: a device adds parts and data, never
code here.

## Correctness

Evidence by [level](../../docs/audit/evidence.md#levels):

- E4: every proof runs on a `Board`.
- E3: 20 tests (I2C and SPI buses, bit-banged I2C, device descriptions); every device crate's
  `describes_itself` checks its description with `check_family`.
- Gaps: board commands take host paths for SD card images and camera pictures from the page and
  the API ([R14](../../docs/audit/risks.md#r14)); a part's clock that is not the board's RTC
  keeps the host's time ([R9](../../docs/audit/risks.md#r9)).
