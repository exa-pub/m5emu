# Xiaozhi AI-IoT Vietnam S3 LCD 2.4 ML307

ESP32-S3 board with a 2.4" 320x240 TFT LCD (ILI9341, SPI) display; audio: ES8311 + ES7210.

Research records: `fork-xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307` (fit good). Not emulated: no image of firmware can be downloaded for it — the Vietnamese xiaozhi fork publishes this board's source but no release image of it (its releases and web flasher carry other boards).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 2.4" 320x240 TFT LCD (ILI9341, SPI)
- Audio: ES8311 + ES7210; mics: ? x analog; duplex full, echo reference board-loopback (unverified)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307)
- sources: [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307.cc), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-s3-lcd-2.4-ml307/config.json), [xiaozhi-esp32: szpi-esp32s3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lckfb/szpi-esp32s3/config.h)

## Looks (from the research only)

- inputs: BOOT GPIO0; Volume up GPIO3; Volume down GPIO46
- battery: power_manager.h reads ADC1 channel 9; not instantiated in the board class

## Confidence

low - Despite the name, the board class is a WifiBoard with no ML307 code, so the 4G modem is not verified. The README is a copy of the zhengchen-cam README. Audio section copied from LCKFB 立创实战派 S3 but display pins differ, so it is a different, unidentified board. 16 MB from the 16m partition table.
