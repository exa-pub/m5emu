# GenjuTech ESP32-S3 1.54-inch TFT (亘具科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `genjutech-s3-1.54tft` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/genjutech-s3-1.54tft)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/576)

## Looks (from the research only)

- inputs: BOOT GPIO0; volume up GPIO42; volume down GPIO41
- battery: Li-ion (ADC2 CH4 voltage, charge-detect GPIO16); capacity unknown

## Confidence

low - Board code only (PR #576 has no hardware detail). PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found. Amp part, mic part and battery unknown.
