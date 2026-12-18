# Xiaozhi AI-IoT Vietnam NVT

ESP32-S3 board with a 240x280 TFT LCD (ST7789, SPI) display; audio: unnamed.

Research records: `fork-xiaozhi-ai-iot-vietnam-nvt` (fit partial). Not emulated: no image of firmware can be downloaded for it — the Vietnamese xiaozhi fork publishes this board's source but no release image of it (its releases and web flasher carry other boards).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 240x280 TFT LCD (ST7789, SPI); touch XPT2046 resistive (optional, CONFIG_TOUCH_PANEL_ENABLE, off in config.json)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [XPT2046](../../../../crates/chips/src/touch/xpt2046) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-nvt](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-nvt)
- sources: [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-nvt/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-nvt/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-nvt/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-nvt/config.json), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-nvt/xiaozhi_ai_iot_vietnam_ntv.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-nvt/xiaozhi_ai_iot_vietnam_ntv.cc)

## Looks (from the research only)

- inputs: BOOT GPIO0; Volume up GPIO2; Volume down GPIO1; optional XPT2046 touch

## Confidence

low - DIY breadboard-style reference wiring with a selectable SPI LCD (config.h lists ST7789/ILI9341/ILI9488/GC9A01 options; config.json picks ST7789 240x280). Not a product; README only lists sdkconfig steps; the meaning of the name is not given. Differs from DTD only in LCD pins and panel; build name in config.json is 'xiaozhi-ai-iot-vietnam-vnt'.
