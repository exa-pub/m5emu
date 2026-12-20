# Wiring as data

A family whose `device.toml` has a `wiring` table is built from it: `board_kit::data::build`
puts the chips of `board_kit::data::registry` on their buses and gives the board a generic
`Wiring` that turns the outputs of power chips, IO expanders and SoC pins into the parts' supply,
reset, backlight and other lines. Such a family has no Rust: its vendor's `lib.rs` lists it with
`board_kit::data_family!("<dir>")`. `m5emu --wiring <device>` prints the wiring as JSON, and
`scripts/catalog.py` writes the family README's `## Wiring` section from it.

`[common.wiring]` is merged into every `[[device]]`'s `wiring` as `look` is, except: a list of
tables with an `id` (`bus`, `part`, `key`, `strip`) is merged by id (a device's entry is laid onto
the common entry with its id or added at the end; `omit = true` removes it), and a device's line
replaces the common line of its name whole. The M5Stack Core2 is the full example.

## Tables

- `bus`: `id`, `kind` (`i2c`, `spi`, `i2s`, `uart`, `sdmmc`) and its pins by name: `sda`, `scl`;
  `sclk`, `mosi`, `miso`; `mclk`, `bclk`, `ws`, `dout` (data from the SoC), `din` (into it);
  `tx`, `rx`; `clk`, `cmd`, `data` (DAT0..3).
- `part`, in the order the chips go on their buses: `id`; `chip`, the model by its directory in
  `crates/chips` (`registry::CHIPS`; `microphone` for a PDM microphone without a model of its
  own, `sdcard` for a card socket; any other chip on an SPI bus is a display controller, with
  `dc` unless it is a QSPI one); `part`, the part on the board where `chip` is a generic model;
  no `chip` for a part the SoC covers (an I2S amplifier), built as nothing, whose `supply`,
  `reset` and `enable` decide whether its output is heard; `hook` instead of `chip` for a part
  in Rust.
- On a part: `bus` with `address` (I2C) or `cs` (SPI, a pin or a line); `dc`, `busy`, `te`,
  `int` (SoC pins); the lines `reset`, `supply`, `enable` (an amplifier's), `backlight` (a
  display's), `pwdn` (a camera's); for audio `i2s`, `din` (the SoC input it drives), `dout` (the
  SoC output it plays), `after` (an analog stage after another part), `echo_of` with
  `echo_inputs` (the inputs, from 1, that hear that part's output); for a display `panel` (a
  spec name, default the first of the device's `panels`) or `glass` (a known spec cut and
  mounted as `GlassSpec` says); for a touch panel `size` (default the look's `touch`) and
  `mount`; the model's settings `variant`, `otp`, `cell` (`PartSpec` says them); `megabytes` of
  a card (0: empty socket); `channel` (`left`, `right`) of an I2S microphone or amplifier;
  `measures` (`pmic.battery`, `pmic.input`) and `shunt_mohm` of a current monitor.
- `lines`: named lines. `outputs` lists the lines the page shows, by name, in order.
- `key`: `id` of the look's key with `pin` (to ground; `active = "high"` drives it high while
  held), `expander` and `input`, `ladder` (its pad) and `volts`, `touch_key`, `encoder` (`[clk,
  dt]`), `hook`, or `latch` (a key the SoC never sees on USB power). `ladder`: `pin`, `idle_v`.
  `strip`: `id`, `pin`, `leds`. `pull`: `pin`, `level`. `battery`: `pin`, `ratio` of the
  divider.
- `input`: a level the board drives, `to` a SoC pin (`gpio21`) or an expander's input
  (`io.p10`), high while `from` (a line, not a SoC pin) is asserted, floating while it floats.
- `load`: `base_ma` and `terms`, each `ma` × the value of `of` (`backlight`, an output, a line or
  a source), `ceil`ed if asked; with `on_ma` the term is `on_ma + ma × value` while the value is
  above 0. Without it, 70 + 85 × backlight mA.

## Lines

A line is a SoC pin (a number), a source or named line (a string), or a table. Sources: `gpioN`,
`high`, `low`, and `<part>.<output>`: a power chip's rail or pin as its `PowerChip::out` names it
(`pmic.ldo2`, `pmic.gpio4`, `pmic.pwm1`, `pmic.pwron`), `on` of a power chip, an IO expander's
`pN` (P1_n of a 16-pin part is 8 + n) or other output by `IoExpander::out` (`io.pwm`), `int`
of a touch panel, expander or clock, an output of a hook,
`key.<id>` of a key the wiring holds.

A table has `from` or else `all` / `any` (lists of lines), and `active` (the asserting level,
`high` by default; a rail is high while on), `pull` (`up`, `down`: the level while nothing drives
it), `min_mv` (a rail is on from it), `curve` (a rail's value 0..1 by a curve of
`wiring::Curve`: `knee`, `proportional`).

A line's value is a pin's PWM average (inverted when active low), a rail through its curve, a
sink's low share, a PWM output's duty, the product of the values of `all` (a dimmer behind an
enable), else 1 while asserted. The board reads: the display's `supply`, `reset` and
`backlight` (no line: full with a display, none without), the card's `supply`, the touch panel's
`reset`, the audio parts' `supply` and `reset`, an amplifier's `enable`, a camera's `pwdn` and
`reset` (plain SoC pins go to the camera port), a `cs` that is not a SoC pin (a bus line from 64
up), and a line named `powered`.

## Guesses and hooks

`guess = "why"` on a part, key, line table, bus or load marks a guessed value: catalog.py lists
it in the README's `## Wiring` and counts it as E1; say it under Known discrepancies too.

A hook is a part written in Rust for logic data cannot say: it implements `board_kit::data::Hook`
(its outputs by name, the keys it takes, time) and the family registers it,
`data_family!("<dir>", &[("name", make)])`, from a `mod.rs` that holds only hooks.
