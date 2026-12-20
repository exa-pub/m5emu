# Wiring tables

The tables of a family's `wiring` ([wiring.md](wiring.md) says how they are merged and how lines
are read).

- `bus`: `id`, `kind` and its pins by name: `i2c` `sda`, `scl`; `spi` `sclk`, `mosi`, `miso`;
  `i2s` `mclk`, `bclk`, `ws`, `dout` (data from the SoC), `din` (into it); `uart` `tx`, `rx`
  (the SoC's); `sdmmc` `clk`, `cmd`, `data` (DAT0..3, 255 for one not wired); `i80` (an Intel
  8080 parallel display bus) `wr`, `data` (D0..D7); `hub75` `data` (R1 G1 B1 R2 G2 B2, A..E,
  LAT, OE, CLK; 255 for one left open); `rgb`, `dsi` (a display the SoC's LCD or DSI controller drives) none. An `spi`
  bus's `lines` names pins something else drives (`sclk = "io.p2"`: an expander's outputs as a
  3-wire SPI), set after the selects, data before clock.
- `part`, in the order the chips go on their buses: `id`; `chip`, the model by its directory in
  `crates/chips` (`registry::CHIPS`; `microphone` for a PDM microphone without a model of its
  own, `sdcard` for a card socket; any other chip on an SPI or i80 bus but the SPI slaves below is
  a display controller, with `dc` unless it is a QSPI one); `part`, the part on the board where
  `chip` is a generic model; no `chip` for a part the SoC covers (an I2S amplifier), built as
  nothing, whose `supply`, `reset` and `enable` decide whether its output is heard; `hook`
  instead of `chip` for a part in Rust.
- Where a part's bus puts it: on `i2c` at `address`; on `spi` a display controller (its panel
  from `panel` or `glass`; `te` its tearing-effect output), a `sdcard`, or a slave (a radio, a
  DSP, a resistive touch panel: `registry::SPI_SLAVES`) with `cs` and `busy`, or on I2C with
  `spi`, its SPI bus; on `i80` a display controller with `cs` and `dc`; on `rgb` or `dsi` the
  display (`chip` the controller, its panel from `panel` or `glass`); on `hub75` a matrix of
  `chip` `fm6126a` or `hub75` (plain shift drivers) with `matrix` (`name`, `panel` `[w, h]`,
  `places` `[[x, y]]`, `glass` `[w, h]`); on `uart` a modem, with `uart_lines` (`name`, `pin`,
  `by = "part"` for one the part drives) and `supply`. A part that answers on the SoC's USB pins
  (`rndis_4g`) has no bus.
- On a part: `bus` with `address` (I2C) or `cs` (SPI, a pin or a line); `dc`, `busy`, `te`, `int`
  (SoC pins); the lines `reset`, `supply`, `enable` (an amplifier's), `backlight` (a display's),
  `pwdn` (a camera's); for audio `i2s`, `din` (the SoC input it drives), `dout` (the SoC output it
  plays), `after` (an analog stage after another part), `echo_of` with `echo_inputs` (the inputs,
  from 1, that hear that part's output); for a display `panel` (a spec name, default the first of
  the device's `panels`) or `glass` (`base`, `name`, `width`, `height`, `x`, `y`, `mem_width`,
  `mem_height` and mounting flags); for a touch panel `size` (default the look's `touch`) and
  `mount`; `megabytes` of a card (0: empty socket); `channel` (`left`, `right`) of an I2S
  microphone or amplifier; `leds` of a chip that drives LEDs and `strip`, the look's strip that
  shows them; `turns` of a display whose glass is mounted turned (quarter turns clockwise);
  `behind` of a chip on another chip's auxiliary I2C interface (a BMM150 behind a BMI270) at
  `address`; `measures` (`pmic.battery`, `pmic.input`) and `shunt_mohm` of a current monitor.
- What a chip's constructor takes, on its part: `variant` (`registry::make` lists each model's,
  the first being the default: `es8388` `out1`/`out2`, `gt911` `gt911`/`gt1151`, ...); `channel`
  `mix` of an amplifier that plays both slots; `cell_mah` of a fuel gauge's cell (or an AXP192's, 80 % charged); `otp` of an
  AXP2101 (`[register, value]` pairs its factory programming sets); `key_points` of a CST816
  (`[x, y]` it reports for its key areas); `factory_size` of a GT911 (the resolution its factory
  configuration reports); `addresses` of a chip that latches one of several at reset (a GT911,
  put on the bus at each) with `latched`, the one it has at power-on when not its default;
  `calibration` of an XPT2046 (`x_min`, `x_max`, `y_min`, `y_max`, `swap_xy`); `version` of an
  XU316 (3 bytes, or 5 for the one with SPI control).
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
- `speaker`: a SoC pin that drives a buzzer or speaker directly.
- `coprocessor`: a second chip with firmware of its own, `soc` (`esp32c6`), `enable` (a SoC pin
  or a line), `sdio_slot` (the main chip's SD host slot of its SDIO slave), `flash_mb`.
