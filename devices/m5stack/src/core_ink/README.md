# M5Stack Core Ink

ESP32-PICO-D4 (4 MB flash) with a 1.54" 200 × 200 e-paper (GDEW0154M09, or GDEW0154D67 on
early units), a BM8563, a three-way switch and two keys, a buzzer, a green LED and a 390 mAh
battery held on by GPIO12. Not emulated yet: the GDEW0154M09's controller (a UC8151-like
command set: 10h/13h data, 12h refresh, 50h CDI, 04h/02h power, 07h deep sleep, BUSY low while
busy, M5GFX `Panel_GDEW0154M09`) has no model; the D67 is an SSD1681, which has one, but M5GFX
tells the two apart by reads (2Fh, 70h) the model would have to answer as the D67 does.

- Product page: <https://docs.m5stack.com/en/core/coreink>
- Official firmware: [firmware.toml](firmware.toml)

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
| display | GDEW0154M09 (no model) or GDEW0154D67 ([SSD1681](../../../../crates/chips/src/display/ssd1681)) | SPI |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |

## Links

- [M5Unified](https://github.com/m5stack/M5Unified), [M5GFX](https://github.com/m5stack/M5GFX),
  [M5Core-Ink library](https://github.com/m5stack/M5Core-Ink)

## Looks

56 × 40 × 16 mm, white; the e-paper on the front, the switch on the right side, the keys on
top.
