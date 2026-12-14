# Yunliao S3 (小智云聊)

ESP32-S3 board with a 2.8" 320x240 IPS LCD (ST7789, SPI) display; audio: ES8388.

Research records: `yunliao-s3` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 2.8" 320x240 IPS LCD (ST7789, SPI)
- Audio: ES8388; mics: ? x analog; duplex full, echo reference board-loopback (unverified)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/yunliao-s3)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/1179)

## Looks (from the research only)

- inputs: single button GPIO2 (power, wake, 4G/Wi-Fi switch, AEC mode, re-provision by click count)
- battery: 2000 mAh (README)

## Confidence

low - Code and README only. Maker, PMU part, amp, mic, memory sizes unverified. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.
