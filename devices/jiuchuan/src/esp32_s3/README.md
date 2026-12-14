# Jiuchuan ESP32-S3 (九川智能)

ESP32-S3 board with a 240x296 TFT LCD (GC9309NA, SPI) display; audio: ES8311.

Research records: `jiuchuan-s3` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x296 TFT LCD (GC9309NA, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [GC9309NA](../../../../crates/chips/src/display/gc9309na) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/jiuchuan-s3)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/775)

## Looks (from the research only)

- inputs: BOOT GPIO0; power button GPIO3 (long press, deep-sleep wake); Wi-Fi button GPIO6; CMD button GPIO7
- battery: Li-ion, ADC1 CH3 (GPIO4) voltage estimation; capacity unknown

## Confidence

low - Board code only; the README calls it 九川科技小智 AI 音箱 (a smart speaker). Panel size, amp, mic, battery capacity, PSRAM/flash not found. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.
