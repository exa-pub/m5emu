# Nologo Xingzhi Metal 1.54-inch Wi-Fi (无名科技星智)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `nologo-xingzhi-metal-1.54-wifi` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty sdkconfig_append, so xiaozhi defaults apply (16 MB flash, octal PSRAM); sizes and module not confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://www.nologo.tech/product/intelligence/ai_chatbot/xiaozhi_cnc/xiaozhi_cnc.html
- firmware: [xiaozhi board nologo/xingzhi-metal-1.54-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-metal-1.54-wifi)
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.h](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.h), [xiaozhi-esp32: xingzhi-metal-1.54-wifi/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/nologo/xingzhi-metal-1.54-wifi/README.md)

## Looks

- case: aluminium alloy ("铝合金款"); buttons: power, volume+, volume-, BOOT (short press talk, hold 5 s toggles Wi-Fi/4G) ([product](https://www.nologo.tech/product/intelligence/ai_chatbot/xiaozhi_cnc/xiaozhi_cnc.html)); dimensions and port side not published
- inputs: BOOT button (GPIO0); power key (GPIO47 sense); three touch keys (left vol-, centre talk, right vol+) via CST816 at I2C 0x15 (SDA41/SCL42)
- battery: LiPo; battery voltage on ADC1_CH6 (GPIO7), USB-in sense on ADC1_CH0 (GPIO1)

## Confidence

low - Board code and upstream README only (README: upgrade of the 1.54 molded version, CST816 touch replaces physical keys, aluminium case). Nologo's CNC guide for '星智 AI 铝合金款' describes Wi-Fi AND 4G modes (Boot long-press 5 s), while this upstream folder is Wi-Fi only (WifiBoard, no ML307 pins): there may be a 4G metal SKU with other firmware. SoC module, memory sizes, mic, amp, charger unverified.
