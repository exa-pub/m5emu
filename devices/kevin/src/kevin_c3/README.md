# Kevin C3

ESP32-C3 board without a display, with an ES8311 codec and a ring of eight RGB LEDs. Known from
xiaozhi's board code only; no vendor page found.

Emulated as `--device kevin-c3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ES8311 with
its amplifier enable, the ring of eight WS2812, BOOT. The firmware burns the VDD_SPI_AS_GPIO
eFuse. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C3, 1 core at 160 MHz; flash size unknown, no PSRAM
- Display: none
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |

Other parts: 8x addressable RGB LED ring (data GPIO 5, controllable over MCP tools)

## Links

- [xiaozhi board kevin/c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/c3):
  [kevin_c3_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/c3/kevin_c3_board.cc), [config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/c3/config.json)

## Looks

- inputs: BOOT (GPIO 6)

## Known discrepancies

- The amplifier is not named; the microphone and the power parts are unknown.
- The flash size is xiaozhi's default (its C3 partition table implies at least 16 MB).
- The enclosure is a guess.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden (recorded here); they reached 1 of 1 modelled part ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
