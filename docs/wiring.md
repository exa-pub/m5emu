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

What the data says is checked when a device is built (`board_kit::data::check`): references, pins the SoC
has, shared addresses and selects, lines that read themselves or that nothing reads, members a part
does not follow. The error names the file's table, its id and the member.

## Tables

The tables are listed in [wiring-parts.md](wiring-parts.md) (`bus`, `part`) and
[wiring-board.md](wiring-board.md) (the board's own: `key`, `input`, `load`, ...).

## Lines

A line is a SoC pin (a number), a source or named line (a string), or a table. Sources: `gpioN`,
`high`, `low`, and `<part>.<output>`: a power chip's rail or pin as its `PowerChip::out` names it
(`pmic.ldo2`, `pmic.gpio4`, `pmic.pwm1`, `pmic.pwron`), `on` of a power chip, an IO expander's
`pN` (the `IoExpander` numbering: P1_n of a 16-pin part is 8 + n) or other output by
`IoExpander::out` (`io.pwm`), `int` of a chip with an interrupt output (a touch panel, an
expander, a clock, a keyboard controller: low while asserted, released otherwise), another
chip's outputs (an LP5562's channels `r`, `g`, `b`, `w`), an output of a hook, `key.<id>` of a
key the wiring holds, `<display>.ips` (the panel fitted, which the page may switch, has an IPS
glass).

A table has `from` or else `all` / `any` (lists of lines), and `active` (the asserting level,
`high` by default; a rail is high while on), `pull` (`up`, `down`: the level while nothing drives
it), `min_mv` (a rail is on from it), `curve` (a rail's value 0..1). Curves: `knee` (`from_mv`,
`to_mv`, `floor`: an LED driver dark below `from_mv`), `proportional` (`full_mv`, `min`).

A line's value is a pin's PWM average (inverted when active low), a rail through its curve, a
sink's low share, a PWM output's duty, else 1 while asserted; `gate` (a line) holds it at 0 while
that line is not asserted (a dimmer behind an enable). The board reads the value where a part
responds to the average (a backlight, a lamp, the outputs the page shows, `load`) and the level
everywhere else (supplies, resets, enables, latches, `all` / `any`, `gate`, inputs): a pin or
output carrying PWM is at the level it has most of the period, high while its duty is above one
half. A lamp on a PWM pin is the pin itself (`led = 1`), not `{ all = [1] }`. The board reads: the display's `supply`,
`reset` and `backlight` (no line: full with a display, none without), the card's `supply`, the
touch panel's `reset`, the audio parts' `supply`, `analog_supply` and `reset`, an amplifier's `enable` (those of
an analog stage, `after`, switch only what comes out of it), a camera's
`pwdn` and `reset` (plain SoC pins go to the camera port) and its `dvp` bus (the SoC's camera
interface takes its frames through the pins its GPIO matrix routes from these), a `cs` that is not a SoC pin (a bus
line from 64 up: 64 plus the pin of an expander's), the `supply` of a part on a UART, the
co-processor's `enable` where it is no SoC pin, a line named `powered`, and on a board without a
display a line named `backlight`. Inputs, selects, camera lines, `load`
terms and these may read SoC pins too: they follow the pins as the board last saw them change.

## Guesses, states and hooks

`guess = "why"` on a part, key, line table, bus or load marks a guessed value: catalog.py lists
it in the README's `## Wiring` and counts it as E1; say it under Known discrepancies too.
`assumed = "what"` marks a value that is no guess about the board but a state the model picks for
it: on USB, the charger charging, a cell at 3.9 V. How a glass is mounted is no guess where it
is the one mounting that shows the vendor's firmware upright and in its colours (its MADCTL and
inversion settle it; the golden shows it).

`scripts/wiring_sources.py --check` compares the wiring with board definitions that others
published, its touch mounts with theirs (extract: `tests/wiring/sources.json`);
`scripts/wiring_firmware.py`
compares it with the pins that the vendors' firmware uses in a run of the proofs.

A hook is a part written in Rust for logic data cannot say: it implements `board_kit::data::Hook`
(its outputs by name, its inputs, which the part's `chip_inputs` drive from lines, the keys it
takes, time) and the family registers it,
`data_family!("<dir>", &[("name", make)])`, from a `mod.rs` that holds only hooks.
