# WK ESP32-S3 Dev Board (维控智能开发板)

ESP32-S3 board with a selectable in menuconfig (128x32 .. 320x480) OLED (one of ST7789, ILI9341, GC9A01, NV3030B, ILI9486 (SPI LCD) or SSD1306/SH1106 (I2C OLED), SPI (LCD) / I2C (OLED)) display; audio: unnamed.

Research records: `wk-esp32s3-dev` (fit good). Emulated as `--device wk-esp32-s3-dev` ([mod.rs](mod.rs), [device.toml](device.toml)):
the build of xiaozhi's published image — the SSD1306 128 × 32 OLED on I2C, the I2S microphone and
amplifier, the WS2812, BOOT and the volume keys. Proven with xiaozhi v2.6.0 (Wi-Fi setup on the
OLED; BOOT starts the audio test).

Known discrepancies: the microphone's and the amplifier's parts are generic; the board's other
display choices (menuconfig) and the motor variant are not modelled.

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (README: ESP32-S3N16R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal (R8) PSRAM
- Display: selectable in menuconfig (128x32 .. 320x480) OLED (one of ST7789, ILI9341, GC9A01, NV3030B, ILI9486 (SPI LCD) or SSD1306/SH1106 (I2C OLED), SPI (LCD) / I2C (OLED))
- Audio: unnamed; mics: ? x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI (LCD) / I2C (OLED) |
| display (alt) | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI (LCD) / I2C (OLED) |
| display (alt) | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI (LCD) / I2C (OLED) |
| display (alt) | [NV3030B](../../../../crates/chips/src/display/nv3030b) | SPI (LCD) / I2C (OLED) |
| display (alt) | [ILI9486](../../../../crates/chips/src/display/ili9486) | SPI (LCD) / I2C (OLED) |
| display (alt) | [SSD1306](../../../../crates/chips/src/display/ssd1306) | SPI (LCD) / I2C (OLED) |
| display (alt) | [SH1106](../../../../crates/chips/src/display/sh1106) | SPI (LCD) / I2C (OLED) |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://item.taobao.com/item.htm?id=922489696592
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wk-esp32s3-dev)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2030)

## Looks (from the research only)

- inputs: BOOT GPIO0; volume up GPIO38; volume down GPIO39 (no-motor variant only)

## Confidence

medium - Module from the vendor README; pins from code. Mic/amp parts, which display ships, battery and price unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
