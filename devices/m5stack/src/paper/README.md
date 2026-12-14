# M5Stack Paper

ESP32-D0WDQ6-V3 (16 MB flash, 8 MB PSRAM) with a 4.7" 960 × 540 e-paper behind an IT8951
controller, a GT911, an SHT30, a BM8563, three keys on a side switch, a microSD slot and a
1150 mAh battery. Not emulated yet: the IT8951 (its host interface over SPI — preamble words,
commands such as SYS_RUN, LD_IMG_AREA, DPY_AREA, its register reads, the HRDY line — and its
16-level frame) has no model.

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
| display | IT8951 + ED047TC1 (no model) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |
| sensor | SHT30 | I2C 0x44 |

## Links

- [M5EPD library](https://github.com/m5stack/M5EPD), [M5GFX](https://github.com/m5stack/M5GFX)
  (`Panel_IT8951`)

## Looks

118 × 66 × 10 mm, white; the e-paper on the front, the side switch on the right edge.
