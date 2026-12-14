# CHD ESP32-S3-EYE (虫洞)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311; camera: yes, sensor unnamed.

Research records: `chd-esp32s3-eye` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (README; flash/PSRAM variant not stated), 2 cores at 240 MHz; flash size unknown, PSRAM unknown. README names ESP32-S3-WROOM-1 without the N/R suffix; config.json leaves xiaozhi defaults (16 MB flash, octal PSRAM). Camera frame buffer is in PSRAM.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/blob/main/main/boards/chd/chd-esp32s3-eye/README.md
- firmware: [xiaozhi board chd-esp32s3-eye](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/chd/chd-esp32s3-eye)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2270)

## Looks (from the research only)

- inputs: BOOT button (GPIO0)

## Confidence

low - Board code plus a one-line upstream README (WROOM-1, 1.54" screen). Memory sizes, camera sensor, mic, amp, power unverified. Not Espressif's ESP32-S3-EYE pinout (that board has no speaker codec).
