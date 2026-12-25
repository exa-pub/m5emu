# Wiring: buses and parts

The `bus` and `part` tables of a family's `wiring` ([wiring.md](wiring.md) says how they are
merged and how lines are read; [wiring-board.md](wiring-board.md) lists the board's own tables).

- `bus`: `id`, `kind` and its pins by name: `i2c` `sda`, `scl`; `spi` `sclk`, `mosi`, `miso`;
  `i2s` `mclk`, `bclk`, `ws`, `dout` (data from the SoC), `din` (into it); `uart` `tx`, `rx`
  (the SoC's); `sdmmc` `clk`, `cmd`, `data` (DAT0..3, 255 for one not wired); `i80` (an Intel
  8080 parallel display bus) `wr`, `data` (D0..D7); `hub75` `data` (R1 G1 B1 R2 G2 B2, A..E,
  LAT, OE, CLK; 255 for one left open); `dvp` (a camera's parallel port) `xclk` (none where the
  sensor has an oscillator), `pclk`, `vsync`, `href`, `data` (D0..D7, esp32-camera's numbers);
  `csi` (a MIPI-CSI camera) `xclk` where a SoC pin clocks the sensor; `rgb`, `dsi` (a display the
  SoC's LCD or DSI controller drives) none. An `spi` bus's `lines` names pins something else drives
  (`sclk = "io.p2"`: an expander's outputs as a 3-wire SPI), set after the selects, data before
  clock.
- `part`, in the order the chips go on their buses: `id`; `chip`, the model by its directory in
  `crates/chips` (`registry::CHIPS`; `microphone` for a PDM microphone without a model of its
  own, `sdcard` for a card socket; any other chip on an SPI or i80 bus but the SPI slaves below is
  a display controller, with `dc` unless it is a QSPI one); `part`, the part on the board where
  `chip` is a generic model; no `chip` for a part the SoC covers (an I2S amplifier), built as
  nothing, whose `supply`, `reset` and `enable` decide whether its output is heard, for an
  analog stage without a model (`after`), which passes what reaches it unchanged, or for a part
  listed for its pins only (a card socket or camera the board does not model, with `part`; a bus
  only such parts are on is built as nothing too); `hook`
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
  `pwdn` (a camera's); `dvp`, a camera's `dvp` bus (its SCCB is its I2C `bus`); for audio `i2s`, `din` (the SoC input it drives), `dout` (the SoC output it
  plays: an I2S data output, a PDM one, whose PCM an analog amplifier after its filter hears, or
  the `speaker` pin), `after` (an analog stage after another part: its `supply`, `reset` and `enable`
  silence what comes out of it, never the part before it), `echo_of` with `echo_inputs` (the inputs,
  from 1, that hear that part's output) and the board's resistors in ohms, both legs of a pair
  together: `echo_series` (0: a direct wire) and `echo_shunt` across the input (default: the divider
  most boards copy from Espressif's); for a display `panel` (a spec name, default the first of
  the device's `panels`) or `glass` (`base`, `name`, `width`, `height`, `x`, `y`, `mem_width`,
  `mem_height` and mounting flags); for a touch panel `size` (default the look's `touch`) and
  `mount`; `megabytes` of a card (0: empty socket); `channel` (`left`, `right`) of an I2S
  microphone or amplifier; `leds` of a chip that drives LEDs and `strip`, the look's strip that
  shows them; `turns` of a display whose glass is mounted turned (quarter turns clockwise);
  `behind` of a chip on another chip's auxiliary I2C interface (a BMM150 behind a BMI270) at
  `address`; `power_chip = false` of a chip with a power model that switches nothing (a fuel
  gauge beside a charger without I2C): lines read it, it is not the board's power chip;
  `chip_inputs` (a chip's own inputs by the registry's names, each from a line: an
  XU316's `reset`, `mic_mute`); `loopback = false` of a chip that plays and records whose
  playback the board does not feed back into its capture; `int_from` of a touch panel whose INT
  an expander drives while the chip lets it go (the GT911 latches its address from it);
  `measures` (`pmic.battery`, `pmic.input`) and `shunt_mohm` of a current monitor.
- What a chip's constructor takes is on its part too: `variant` (`registry::make` lists each
  model's, the first the default), `channel` `mix`, `cell_mah`, `otp`, `key_points`,
  `factory_size`, `addresses` with `latched`, `calibration`, `version`: `PartSpec` in
  `crates/board-kit/src/data/mod.rs` says what each is.
