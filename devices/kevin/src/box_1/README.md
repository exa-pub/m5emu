# Kevin Box 1

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C) display; audio: ES8311 + ES7210.

Research records: `fork-kevin-box-1` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback (unverified)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Freenove xiaozhi fork kevin-box-1](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/kevin-box-1)
- sources: [xiaozhi-esp32: kevin-box-1/kevin_box_board.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/kevin-box-1/kevin_box_board.cc)

## Looks (from the research only)

- inputs: BOOT button GPIO0 (push-to-talk); volume up GPIO6; volume down GPIO7

## Confidence

low - Fork board code only; no vendor page found. Module, PSRAM size and flash size unverified (empty sdkconfig_append implies octal PSRAM and >=16 MB flash under xiaozhi defaults). No PMIC in code, unlike box-2.
