# Wiring tables

The tables of a family's `wiring` ([wiring.md](wiring.md) says how they are merged and how lines
are read).

- `bus`: `id`, `kind` (`i2c`, `spi`, `i2s`, `uart`, `sdmmc`) and its pins by name: `sda`, `scl`;
  `sclk`, `mosi`, `miso`; `mclk`, `bclk`, `ws`, `dout` (data from the SoC), `din` (into it);
  `tx`, `rx`; `clk`, `cmd`, `data` (DAT0..3, 255 for a lane not wired).
- `part`, in the order the chips go on their buses: `id`; `chip`, the model by its directory in
  `crates/chips` (`registry::CHIPS`; `microphone` for a PDM microphone without a model of its
  own, `sdcard` for a card socket; any other chip on an SPI bus is a display controller, with
  `dc` unless it is a QSPI one); `part`, the part on the board where `chip` is a generic model;
  no `chip` for a part the SoC covers (an I2S amplifier), built as nothing, whose `supply`,
  `reset` and `enable` decide whether its output is heard; `hook` instead of `chip` for a part
  in Rust.
- On a part: `bus` with `address` (I2C) or `cs` (SPI, a pin or a line); `dc`, `busy`, `te`, `int`
  (SoC pins); the lines `reset`, `supply`, `enable` (an amplifier's), `backlight` (a display's),
  `pwdn` (a camera's); for audio `i2s`, `din` (the SoC input it drives), `dout` (the SoC output it
  plays), `after` (an analog stage after another part), `echo_of` with `echo_inputs` (the inputs,
  from 1, that hear that part's output); for a display `panel` (a spec name, default the first of
  the device's `panels`) or `glass` (`base`, `name`, `width`, `height`, `x`, `y`, `mem_width`,
  `mem_height` and mounting flags); for a touch panel `size` (default the look's `touch`) and
  `mount`; `megabytes` of a card (0: empty socket); `channel` (`left`, `right`) of an I2S microphone
  or amplifier; `measures` (`pmic.battery`, `pmic.input`) and `shunt_mohm` of a current monitor.
- What a chip's constructor takes, on its part: `variant` (`registry::make` lists each model's,
  the first being the default: `es8388` `out1`/`out2`, `gt911` `gt911`/`gt1151`, ...); `channel`
  `mix` of an amplifier that plays both slots; `cell_mah` of a fuel gauge's cell; `otp` of an
  AXP2101 (`[register, value]` pairs its factory programming sets); `key_points` of a CST816
  (`[x, y]` it reports for its key areas); `factory_size` of a GT911 (the resolution its factory
  configuration reports); `addresses` of a chip that latches one of several at reset (a GT911,
  put on the bus at each) with `latched`, the one it has at power-on when not its default.
- `lines`: named lines. `outputs` lists the lines the page shows, by name, in order.
- `key`: `id` of the look's key with `pin` (to ground; `active = "high"` drives it high while held),
  `expander` and `input`, `ladder` (its pad) and `volts`, `touch_key`, `encoder` (`[clk, dt]`),
  `hook`, or `latch` (a key that works the cell's latch only: on USB the SoC sees nothing).
  `ladder`: `pin`, `idle_v`. `strip`: `id`, `pin`, `leds`. `pull`: `pin`, `level`. `battery`: `pin`,
  `ratio` of the divider.
- `input`: a level the board drives, `to` a SoC pin (`gpio21`) or an expander's input
  (`io.p10`), high while `from` (a line, not a SoC pin) is asserted, floating while it floats.
- `load`: `base_ma` and `terms`, each `ma` × the value of `of` (`backlight`, an output, a line or
  a source), `ceil`ed if asked; with `on_ma` the term is `on_ma + ma × value` while the value is
  above 0. Without it, 70 + 85 × backlight mA.
