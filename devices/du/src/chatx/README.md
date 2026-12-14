# Du ChatX Wi-Fi (嘟嘟开发板)

ESP32-S3 board with a 128x160 TFT LCD (ST7789 (driver used; panel IC unverified), SPI) display; audio: unnamed.

Research records: `du-chatx` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x160 TFT LCD (ST7789 (driver used; panel IC unverified), SPI)
- Audio: unnamed; mics: ? x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/du-chatx)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/128)

## Looks (from the research only)

- inputs: BOOT GPIO0
- battery: ADC1 CH5 voltage, charge-detect GPIO6; capacity unknown

## Confidence

low - Code only. PR #128 author calls it his own open-source circuit board, but no design files were found. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.
