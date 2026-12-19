# WK ESP32-S3 Dev Board (维控智能开发板)

ESP32-S3 board whose display is chosen in menuconfig (128x32 to 320x480): an SPI LCD or an I2C
OLED, one of the parts below. Audio: an I2S microphone and amplifier (parts not named).

Emulated as `--device wk-esp32-s3-dev` ([mod.rs](mod.rs), [device.toml](device.toml)): the build
of xiaozhi's published image, with the SSD1306 128x32 OLED on I2C, the I2S microphone and
amplifier, the WS2812, BOOT and the volume keys. Pins from xiaozhi's board code. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3 N16R8 (per the vendor README), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: selectable in menuconfig (128x32 .. 320x480): ST7789, ILI9341, GC9A01, NV3030B,
  ILI9486 (SPI LCD) or SSD1306/SH1106 (I2C OLED)
- Audio: unnamed; mics: ? x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| display (alt) | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| display (alt) | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| display (alt) | [NV3030B](../../../../crates/chips/src/display/nv3030b) | SPI |
| display (alt) | [ILI9486](../../../../crates/chips/src/display/ili9486) | SPI |
| display (alt) | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| display (alt) | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- product: https://item.taobao.com/item.htm?id=922489696592
- [xiaozhi board wk-esp32s3-dev](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/wk-esp32s3-dev)
  and its [pull request](https://github.com/78/xiaozhi-esp32/pull/2030)

## Looks

- inputs: BOOT (GPIO 0); volume up (GPIO 38) and down (GPIO 39), on the variant without motor

## Known discrepancies

- The microphone's and the amplifier's parts are generic.
- The board's other display choices (menuconfig) and the motor variant are not modelled; which
  display ships is unknown.
- The battery is unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
