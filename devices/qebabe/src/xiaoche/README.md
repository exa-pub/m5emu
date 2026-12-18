# Qebabe Xiaoche (小车 robot car)

ESP32-S3 board with a 128x32 or 128x64 OLED (SSD1306 (SH1106 option), I2C) display; audio: unnamed.

Research records: `fork-qebabe-xiaoche` (fit partial). Not emulated: no image of firmware can be downloaded for it — its firmware is a xiaozhi fork's source (`qebabe-xiaoche`) with no release image; upstream xiaozhi v2.6.0 has no build of it.

Related: Audio/display wiring as the xiaozhi breadboard (bread-compact-wifi).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x32 or 128x64 OLED (SSD1306 (SH1106 option), I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| display (alt) | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: TC1508 (dual DC motor driver for two N20 gear motors (GPIO 12, 13, 14, 21))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [qebabe xiaozhi fork (qebabe-xiaoche, -128x64)](https://github.com/qebabe/xiaozhi-esp32/tree/main/main/boards/qebabe-xiaoche)
- sources: [xiaozhi-esp32: qebabe-xiaoche/config.h](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.h), [xiaozhi-esp32: qebabe-xiaoche/compact_wifi_board.cc](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/compact_wifi_board.cc), [xiaozhi-esp32: qebabe-xiaoche/config.json](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.json)

## Looks (from the research only)

- inputs: BOOT GPIO0; touch button GPIO47; Volume up GPIO40; Volume down GPIO39

## Confidence

low - DIY robot car: the xiaozhi breadboard reference wiring (bread-compact-wifi) plus a TC1508 motor driver. Not a product; no BOM or listing. Memory, mic and amp parts unknown.
