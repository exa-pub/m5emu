# Xiaozhi AI-IoT Vietnam DTD

ESP32-S3 board with a 240x320 TFT LCD (ILI9341, SPI) display; audio: unnamed.

Research records: `fork-xiaozhi-ai-iot-vietnam-dtd` (fit partial). Not emulated: no image of firmware can be downloaded for it — the Vietnamese xiaozhi fork publishes this board's source but no release image of it (its releases and web flasher carry other boards).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x320 TFT LCD (ILI9341, SPI); touch XPT2046 resistive (optional, CONFIG_TOUCH_PANEL_ENABLE, off in config.json)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ILI9341](../../../../crates/chips/src/display/ili9341) | SPI |
| touch | [XPT2046](../../../../crates/chips/src/touch/xpt2046) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-dtd](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd)
- sources: [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/config.json), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-dtd/xiaozhi_ai_iot_vietnam_dtd.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-dtd/xiaozhi_ai_iot_vietnam_dtd.cc)

## Looks (from the research only)

- inputs: BOOT GPIO0; Volume up GPIO2; Volume down GPIO1; optional XPT2046 touch

## Confidence

low - DIY breadboard-style reference wiring with a selectable SPI LCD (config.h lists ST7789/ILI9341/ILI9488/GC9A01 options; config.json picks ILI9341 240x320 non-IPS). Not a product; README only lists sdkconfig steps; the meaning of the name is not given. Memory and module unknown.
