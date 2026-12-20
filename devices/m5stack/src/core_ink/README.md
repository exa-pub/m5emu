# M5Stack Core Ink

ESP32-PICO-D4 (4 MB flash) with a 1.54" 200 × 200 e-paper (GDEW0154M09, or GDEW0154D67 on
early units), a BM8563, a three-way switch and two keys, a buzzer, a green LED and a 390 mAh
battery held on by GPIO12.

Emulated as `core-ink`: a unit with the GDEW0154M09 panel, whose JD79653A controller is in the
[UC81xx model](../../../../crates/chips/src/display/jd79653a); M5GFX finds the panel by its
revision read. Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

- Product page: <https://docs.m5stack.com/en/core/coreink>

## Summary

- SoC: ESP32, in ESP32-PICO-D4; 4 MB flash, no PSRAM
- Display: 1.54" 200x200 e-paper (GDEW0154M09 or GDEW0154D67, SPI)
- Audio: buzzer

## Pins (M5GFX `generated/esp32_d0wdq6_board_data.hpp` coreink, M5Unified)

| Function | GPIO |
| --- | --- |
| e-paper SCK, MOSI, MISO, CS, D/C, reset, BUSY | 18, 23, 34, 9, 15, 0, 4 |
| power hold (high keeps it on) | 12 |
| top key (EXT), power key | 5, 27 |
| three-way switch up, press, down | 37, 38, 39 |
| I2C SDA, SCL (BM8563 0x51) | 21, 22 |
| buzzer, LED | 2, 10 |

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-PICO-D4](../../../../crates/soc/esp32) | |
| display | GDEW0154M09 ([JD79653A](../../../../crates/chips/src/display/jd79653a)) or GDEW0154D67 ([SSD1681](../../../../crates/chips/src/display/ssd1681)) | SPI |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |

## Links

- [M5Unified](https://github.com/m5stack/M5Unified), [M5GFX](https://github.com/m5stack/M5GFX),
  [M5Core-Ink library](https://github.com/m5stack/M5Core-Ink)

## Looks

56 × 40 × 16 mm, white; the e-paper on the front, the switch on the right side, the keys on
top.

## Known discrepancies

- The board runs as with USB connected, whatever the hold pin says; the cell is taken as 3.9 V.
  Powering down from the battery is not modelled.
- The battery reading is wrong (the factory test prints a wrong voltage): the ESP32 model's ADC
  does not take the board's analog levels.
- The early units' GDEW0154D67 (an SSD1681, which has a model) is not emulated: M5GFX tells the
  two panels apart by a read of 2Fh that the model does not answer as the D67 does.
- The e-paper's timing and its refresh look are the model's guesses (see the
  [JD79653A](../../../../crates/chips/src/display/jd79653a/README.md)).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
