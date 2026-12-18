# LCEDA Course Example EDA-TV-Pro (EDA 课程案例)

ESP32-S3 board with a 1.3" 240x240 TFT LCD (ST7789, SPI) display; audio: MAX98357AETE+T module.

Research records: `lceda-course-examples-eda-tv-pro` (fit good). Not emulated: the only image of firmware for it, xiaozhi
v2.6.0's `lceda-course-examples-eda-tv-pro` build ([firmware.toml](firmware.toml)), is an 8.9 MB
merged image for a 16 MB layout (its `assets` partition at 0x800000..0xFFFFFF), while the board's
LCKFB-ESP32S3R8N8 has 8 MB of flash: it cannot be written to the board, and on an 8 MB flash it
does not start. Its pins are known (xiaozhi's config.h: the INMP441 on WS 4, SCK 5, data 6; the
MAX98357 on data 7, BCLK 15, LRCK 16; the ST7789 240 × 240 in SPI mode 2 on MOSI 11, CLK 12, D/C
47, reset 48, CS tied low, backlight 38; a WS2812 on 2; BOOT 0).

## Summary

- SoC: ESP32-S3, in LCKFB-ESP32S3R8N8 plug-in dev board (LCSC C20626143), 2 cores at 240 MHz; 8 MB flash, 8 MB octal (R8) PSRAM
- Display: 1.3" 240x240 TFT LCD (ST7789, SPI)
- Audio: MAX98357AETE+T module; mics: 1 x INMP441 module; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-introduce.html
- product: https://oshwhub.com/course-examples/esp32ai
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-hardware.html
- firmware: [xiaozhi board eda-tv-pro](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-tv-pro)
- sources: [xiaozhi-esp32: eda-tv-pro/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-tv-pro/config.h), [xiaozhi-esp32: eda-tv-pro/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-tv-pro/README.md)

## Looks

- mini-TV desk gadget: 1.3" ST7789 screen, 8 ohm 1 W speaker; 3D structure and case files on the [course page](https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/tv-pro/tv-pro-introduce.html); size not published
- inputs: BOOT button GPIO0; touch button GPIO40; ASR button GPIO21; 3 tact switches K2-1109DE-G4SW-04; LED GPIO2

## Confidence

high - Pins from code; BOM from the LCEDA hardware page (LCKFB-ESP32S3R8N8, INMP441, MAX98357, 1.3" ST7789, 8 ohm 1 W). Flash 8 MB from README and module name; PSRAM 8 MB from the 'R8' in the module name.
