# Minsi K08 Dual Network (敏思科技)

ESP32-S3 board with a 240x240 TFT LCD (ST7789, SPI) display; audio: MAX98357.

Research records: `minsi-k08-dual` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (README: ESP32S3N16R8), 2 cores at 240 MHz; 16 MB flash, 8 MB octal (R8) PSRAM
- Display: 240x240 TFT LCD (ST7789, SPI)
- Audio: MAX98357; mics: 1 x INMP441; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://item.taobao.com/item.htm?id=889892765588
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/minsi-k08-dual)

## Looks (from the research only)

- inputs: BOOT GPIO0; volume up GPIO47; volume down GPIO46
- battery: large battery (README, capacity unknown); ADC1 CH0 voltage

## Confidence

medium - Module, amp and mic named in the vendor README; pins from code. It is a retrofitted K08 'transparent mecha' speaker. Battery capacity, speaker and price unverified.
