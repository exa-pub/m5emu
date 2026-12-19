# Spotpear ESP32-S3 AI driver board (1.28 Box / 1.54 MUMA / Ball v2)

ESP32-S3 board with a 1.28" 240x240 TFT LCD (GC9A01, SPI) display; audio: ES8311.

Research records: `spotpear-sp-esp32-s3-1.28-box` (fit good). Emulated as `--device
sp-esp32-s3-1.28-box` (GC9A01, round) and `--device sp-esp32-s3-1.54-muma` (ST7789)
([mod.rs](mod.rs), [device.toml](device.toml)): panel, CST816D, ES8311 with the amplifier enable,
WS2812 and BOOT. Proven with xiaozhi v2.6.0 (`spotpear-sp-esp32-s3-1.28-box`, `-1.54-muma`): both
boot to the WiFi configuration screen and play its prompt, a tap on the Box's touch panel starts
the audio test; and with the vendor's touch clock (Box) and weather clock (MUMA) images; the Box's SD video demo
mounts the card on the SD host and looks for its video there.

Known discrepancies: the Box's GC9A01 glass is taken to have its source lines reversed (xiaozhi
mirrors X for it only); the microSD socket's pins are not published and are taken from
Spotpear's SD video demo (CLK 17, CMD 18, DAT0 21, one data line); the battery ADC and the charge
status are not modelled; the amplifier is not named; the looks are estimated from photos.

## Summary

- SoC: ESP32-S3, in N16R8 (per Spotpear product title; module type not named), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI); touch CST816D (Hynitron), I2C 0x15 on a separate bus (SDA11/SCL7), touch SKUs only
- Display options: 1.54" 240x240 LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Note: One Spotpear driver board with a 1.28" GC9A01 (Box, Ball v2) or 1.54" ST7789 (MUMA) panel; pinouts identical (group 3).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

Other parts: WS2812 RGB LED (status LED GPIO48); SD card slot (storage (no card included))

## Links

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-Round-LCD-BOX-TouchScreen.html
- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html
- product: https://spotpear.cn/shop/ESP32-S3-AI-1.54-inch-LCD-Display-TouchScreen-N16R8-muma-DeepSeek/sp-esp32-s3-1.54-muma-W-Bat.html
- wiki: https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-Round-LCD-BOX-TouchScreen.html
- wiki: https://spotpear.cn/wiki/ESP32-S3-AI-1.54-inch-LCD-Display-TouchScreen-N16R8-muma-DeepSeek.html
- firmware: [xiaozhi upstream board spotpear/sp-esp32-s3-1.28-box](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box)
- firmware: [Spotpear wiki tutorial and firmware](https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-Round-LCD-BOX-TouchScreen.html)
- firmware: [ESPHome YAML (RealDeco 'Ball v2', same pinout)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls/Ball_v2.yaml)
- firmware: [xiaozhi upstream board spotpear/sp-esp32-s3-1.54-muma](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.54-muma)
- firmware: [Spotpear xiaozhi source (Gitee)](https://gitee.com/spotpear/xiaozhi-esp32s3-1.54)
- firmware: [Spotpear wiki firmware (xiaozhi V1/V2, weather clock, SD player)](https://spotpear.cn/wiki/ESP32-S3-AI-1.54-inch-LCD-Display-TouchScreen-N16R8-muma-DeepSeek.html)
- firmware: [ESPHome YAML (RealDeco Muma)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Muma/Muma.yaml)
- sources: [xiaozhi-esp32: sp-esp32-s3-1.28-box/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/config.h), [xiaozhi-esp32: sp-esp32-s3-1.28-box/sp-esp32-s3-1.28-box.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/sp-esp32-s3-1.28-box.cc), [xiaozhi-esp32: sp-esp32-s3-1.28-box/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/README.md), [xiaozhi-esphome: HW/ball_v2_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v2_hw.yaml), [xiaozhi-esp32: sp-esp32-s3-1.54-muma/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.54-muma/config.h) (+4 more in the research)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT key (GPIO0): wake/interrupt/flash/Wi-Fi setup; power key; capacitive touch (Touch SKU)
- battery: optional LiPo (-Bat SKUs); capacity not published

## Confidence

medium - Chips from xiaozhi board code (ES8311, GC9A01, CST816D probe) and Spotpear shop titles (N16R8). No schematic published: mic, amp, charger parts and speaker spec unknown. The xiaozhi README links both the BOX and the round 'legs' 1.28-inch product, so this board definition covers both enclosures (the latter is RealDeco's 'Ball v2').

## Known discrepancies

- The microSD socket's pins (CLK 17, CMD 18, DAT0 21, one data line) are taken from Spotpear's SD
  video demo, as no pinout is published.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 7 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
