# MCP4725

Microchip 12-bit DAC, I2C, address 0x60 to 0x67 (part variant and the A0 pin). No device of this
repository carries it; the boards of `scripts/esp-hal-tests.py` do, with its output on an ADC pad.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Writes: fast mode (2 bytes), the DAC or the DAC and the EEPROM (3 bytes); a read returns the
  status, the DAC and the EEPROM ([linux mcp4725.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/dac/mcp4725.c#L41-L130), [MCP4725.cpp](https://github.com/RobTillaart/MCP4725/blob/61cd48a60dfa6e5c70e9336c8d17ada132586b38/MCP4725.cpp#L139-L251)).
- Output: code / 4096 of the supply; its line in a board's wiring is `<part>.vout`.

## Known discrepancies

- The EEPROM's first value is half scale (guess), and a write to it completes at once.
- A power-down mode puts the output at 0 V, whatever its resistor and load.
- The supply is 3.3 V; the general-call reset and wake-up are not modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (Microchip)](https://ww1.microchip.com/downloads/en/devicedoc/22039d.pdf)

## Reference drivers

- [linux: iio/dac/mcp4725.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/dac/mcp4725.c)
- [RobTillaart/MCP4725](https://github.com/RobTillaart/MCP4725/blob/61cd48a60dfa6e5c70e9336c8d17ada132586b38/MCP4725.cpp)
