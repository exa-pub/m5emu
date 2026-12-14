# Surfer C3 1.14-inch TFT

ESP32-C3 board with a 1.14" 240x135 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `surfer-c3-1.14tft` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32-C3, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.14" 240x135 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/chips/src/soc/esp32_c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/surfer-c3-1.14tft)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/914)

## Looks (from the research only)

- inputs: BOOT GPIO9
- battery: battery voltage on GPIO2 (ADC1 CH2), no charge-detect pin; capacity unknown

## Confidence

low - Code and README only. README: derived from the LCKFB 立创实战派 C3 board with a changed backlight pin and battery ADC; 16 MB flash. Maker and product page unknown.
