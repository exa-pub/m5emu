# Wiring: the board's own tables

The tables of a family's `wiring` besides its buses and parts ([wiring-parts.md](wiring-parts.md));
[wiring.md](wiring.md) says how they are merged and how lines are read.

- `lines`: named lines. `outputs` lists the lines the page shows, by name, in order.
- `key`: `id` of the look's key with `pin` (a contact to ground: open, it drives nothing and the pin is
  pulled up, unless `pull` says otherwise; `active = "high"` drives it high while held, pulled down
  otherwise, or without a pin is only `key.<id>`),
  `expander` and `input`, `ladder` (its pad) and `volts`, `touch_key`, `encoder` (`[clk, dt]`),
  `hook`, `keypad` (a keyboard controller's id) with `cell` (its row and column in the chip's
  matrix), `latch` (a key that works the cell's latch only: on USB the SoC sees nothing) or
  `toggle` (a switch each press moves: `key.<id>` reads it, a `pin` takes it).
  `ladder`: `pin`, `idle_v`. `strip`: `id`, `pin`, `leds`. `pull`: `pin`, `level`. `battery`: `pin`,
  `ratio` of the divider.
- `input`: a level the board drives, `to` a SoC pin (`gpio21`) or an expander's input
  (`io.p10`), high while `from` (a line) is asserted, floating while it floats.
- `analog`: a pad `pin` at the voltage of `from`, a chip's analog output (`dac.vout`).
- `wire`: lists of SoC pins connected to each other (`[[9, 10]]`, a jumper): they have one level.
- `load`: `base_ma` and `terms`, each `ma` × the value of `of` (`backlight`, an output, a line or
  a source, SoC pins included), `ceil`ed if asked; with `on_ma` the term is `on_ma + ma × value`
  while the value is above 0. Without it, 70 + 85 × backlight mA.
- `speaker`: a SoC pin that drives a buzzer or speaker directly: the SoC turns the PWM or the
  level it puts there into sound, which a part on that pin (`dout`) plays to the host.
- `expander_line`: `line` (64 or more), a number a bus pin or a select names, that follows `from`
  (`io.pN`: an expander's output, high while it is an input), as `Board::with_expander_lines`.
- `coprocessor`: a second chip with firmware of its own, `soc` (`esp32c6`), `enable` (a SoC pin
  or a line), `sdio_slot` (the main chip's SD host slot of its SDIO slave), `flash_mb`.

## Shared pins

`scripts/pinshare.py` lists every SoC pin a device gives more than one use (bus lines, part
pins, lines, keys, headers, the SoC's strapping and flash pins) and names the class that explains
it; `catalog.py` writes each family's into its README and the totals into
[catalog.md](catalog.md#shared-pins), and `catalog.py --check` fails on a pin no class explains or
on a class that marks a probable error. A new kind of sharing gets a class in the script's
`CLASSES`, with its reason, not an exception for one device.

Parts that take their clocks from shared pins hear what is on them: before each I2S transfer the
SoC tells the board which clocks the GPIO matrix routes to which pins, and the board kit's
`audio_clock` decides whether each part runs, stays silent or sends what does not follow the
sound (a PDM microphone whose pin carries a word clock).
