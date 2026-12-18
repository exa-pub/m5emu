# "AiCoderS3"

ESP32-S3 board with a 240x296 TFT LCD (ST7789V, SPI) display; audio: ES8311.

Research records: `generic-aicoders3` (fit good). Not emulated: no image of official firmware can be downloaded for it — the only firmware is a community ESPHome configuration under test (RealDeco), with no image and no vendor.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 240x296 TFT LCD (ST7789V, SPI)
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

Other parts: WS2812 (RGB LED GPIO48)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [RealDeco xiaozhi-esphome AiCoderS3 (testing)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/testing/AiCoderS3.yaml)

## Looks (from the research only)

- inputs: Main button GPIO0
- battery: battery voltage ADC GPIO10

## Confidence

low - Only one community ESPHome YAML in a 'testing' folder. The pin map matches no upstream xiaozhi board or listing we found; flash 16 MB and octal PSRAM come from the YAML, not a datasheet. Product, maker, mic, amp and price unknown.
