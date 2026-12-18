# Zhengchen 1.54" TFT (征辰科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed.

Research records: `zhengchen-1.54tft` (fit good). Not emulated: the only images of firmware for it, xiaozhi
v2.6.0's `zhengchen-1.54tft-wifi` and `-ml307` builds ([firmware.toml](firmware.toml)), crash at
start in the board's own code: `ZHENGCHEN_LcdDisplay::SetupHighTempWarningPopup`, called right
after the display is constructed, takes the theme's text font and dereferences it, null at that point
(v2.6.0 loads the fonts with the assets after the board is built; inferred from its source) (`Guru Meditation Error: Core 1 panic'ed (LoadProhibited)`,
EXCVADDR 0), so they restart in a loop; nothing in that path depends on the
hardware, so they would on the board as well. A device written for it
ran them so (pins from config.h: the ST7789 on SCLK 42, MOSI 41, CS 21, D/C 40, reset 45, SPI
mode 3, backlight 20; the microphone on WS 4, SCK 5, data 6; the amplifier on LRCK 16, BCLK 15,
data 7; BOOT 0, volume 10 and 39; the battery on ADC1 CH7 (GPIO 8), charging on GPIO 9).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty sdkconfig_append (xiaozhi defaults: 16 MB flash, octal PSRAM); sizes not confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Note: Both builds share pins.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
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
