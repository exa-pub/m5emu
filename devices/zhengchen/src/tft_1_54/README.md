# Zhengchen 1.54" TFT (征辰科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed.

Research records: `zhengchen-1.54tft` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty sdkconfig_append (xiaozhi defaults: 16 MB flash, octal PSRAM); sizes not confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Note: Both builds share pins.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://e.tb.cn/h.6Gl2LC7rsrswQZp
- firmware: xiaozhi boards [1.54tft-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-ml307), [1.54tft-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-wifi)
- sources: [item.taobao.com](https://item.taobao.com/item.htm?id=910415649347)

## Looks (from the research only)

- inputs: BOOT button (GPIO0); volume+ (GPIO10); volume- (GPIO39)
- battery: LiPo; battery ADC on ADC1_CH7 (GPIO8)

## Confidence

low - Board code only; the Taobao page needs login, no schematic or spec text found. Mic/amp parts, module, PSRAM/flash sizes, charger and battery unverified. Both builds share pins (4G adds ML307 on 11/12).
