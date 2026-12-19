# M5Stack Paper

ESP32-D0WDQ6-V3 (16 MB flash, 8 MB PSRAM) with a 4.7" 960 × 540 e-paper behind an IT8951
controller, a GT911, an SHT30, a BM8563, three keys on a side switch, a microSD slot and a
1150 mAh battery.

`paper`: parts on pins and wiring in [mod.rs](mod.rs), the description and looks in
[device.toml](device.toml), the [IT8951](../../../../crates/chips/src/display/it8951) and the
[SHT30](../../../../crates/chips/src/sensor/sht30) modelled for it. Emulated: the factory test's
launcher, UIFlow 2 (M5GFX's autodetect finds the board by the IT8951's HRDY and device info) and
UIFlow 1 reach their start pages, drawn upright in portrait.

Not yet: the factory test's microSD mount fails (no SPI traffic reaches the card; not
investigated); the battery reading (the ESP32 model's ADC does not take the board's analog
levels); powering down from the battery (the board runs as on USB).

- Product page: <https://docs.m5stack.com/en/core/m5paper>
- Official firmware: [firmware.toml](firmware.toml)

## Summary

- SoC: ESP32, in ESP32-D0WDQ6-V3; 16 MB flash, 8 MB PSRAM
- Display: 4.7" 960x540 e-paper (IT8951, SPI)
- Audio: none

## Pins (M5GFX `generated/esp32_d0wdq6_board_data.hpp` paper, M5Unified)

| Function | GPIO |
| --- | --- |
| IT8951 SCK, MOSI, MISO, CS, HRDY (busy) | 14, 12, 13, 15, 27 |
| microSD CS (same SPI bus) | 4 |
| main power hold | 2 |
| e-paper power enable (M5EPD `M5EPD_EPD_PWR_EN_PIN`), which M5GFX drives as the reset | 23 |
| I2C SDA, SCL (GT911 0x5D/0x14, SHT30 0x44, BM8563 0x51) | 21, 22 |
| side switch up, press, down | 37, 38, 39 |

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) | |
| display | [IT8951](../../../../crates/chips/src/display/it8951) + ED047TC1 | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |
| sensor | [SHT30](../../../../crates/chips/src/sensor/sht30) | I2C 0x44 |

## Links

- [M5EPD library](https://github.com/m5stack/M5EPD), [M5GFX](https://github.com/m5stack/M5GFX)
  (`Panel_IT8951`)

## Looks

118 × 66 × 10 mm, white; the e-paper on the front, the side switch on the right edge.

## Known discrepancies

- The board runs as with USB connected, whatever GPIO2 says; the cell is taken as 3.9 V.
- The IT8951's timing, its boot time after the supply comes and how a refresh looks are the
  model's guesses (see the [IT8951](../../../../crates/chips/src/display/it8951/README.md)).
- The page shows the glass turned a quarter (portrait), as the factory firmware and UIFlow draw.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
