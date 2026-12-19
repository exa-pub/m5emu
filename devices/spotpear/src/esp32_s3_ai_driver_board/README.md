# Spotpear ESP32-S3 AI driver board (1.28 Box / 1.54 MUMA / Ball v2)

One Spotpear ESP32-S3 driver board with a 1.28" GC9A01 round panel (the Box, and the round "legs"
product that RealDeco calls Ball v2) or a 1.54" ST7789 panel (MUMA); the pinouts are identical.

Emulated as `--device sp-esp32-s3-1.28-box` (GC9A01, round) and `--device sp-esp32-s3-1.54-muma`
(ST7789) ([mod.rs](mod.rs), [device.toml](device.toml)): panel, CST816D, ES8311 with the
amplifier enable, WS2812 and BOOT. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3 N16R8 (per Spotpear's product title; module type not named), 2 cores at 240 MHz;
  16 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI) or 1.54" 240x240 LCD (ST7789, SPI); touch CST816D
  (Hynitron), I2C 0x15 on a separate bus (SDA 11, SCL 7), touch SKUs only
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| display (alt) | [ST7789](../../../../crates/chips/src/display/st7789) |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

Other parts: WS2812 RGB LED (status, GPIO 48); SD card slot (no card included)

## Links

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-Round-LCD-BOX-TouchScreen.html
- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html
- product: https://spotpear.cn/shop/ESP32-S3-AI-1.54-inch-LCD-Display-TouchScreen-N16R8-muma-DeepSeek/sp-esp32-s3-1.54-muma-W-Bat.html
- wiki (tutorial and firmware): https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-Round-LCD-BOX-TouchScreen.html
- wiki (xiaozhi V1/V2, weather clock, SD player): https://spotpear.cn/wiki/ESP32-S3-AI-1.54-inch-LCD-Display-TouchScreen-N16R8-muma-DeepSeek.html
- xiaozhi boards: [sp-esp32-s3-1.28-box](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box) (its [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/config.h),
  [board code](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/sp-esp32-s3-1.28-box.cc), [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/README.md), which links
  both 1.28" products), [sp-esp32-s3-1.54-muma](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.54-muma) (its
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.54-muma/config.h)); [Spotpear's source (Gitee)](https://gitee.com/spotpear/xiaozhi-esp32s3-1.54)
- RealDeco ESPHome: [Ball v2](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls/Ball_v2.yaml)
  (same pinout; [hardware](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v2_hw.yaml)),
  [Muma](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Muma/Muma.yaml)

## Looks

- inputs: BOOT key (GPIO 0: wake, interrupt, flash, Wi-Fi setup); power key; capacitive touch
  (touch SKU)
- battery: optional LiPo (-Bat SKUs); capacity not published

## Known discrepancies

- The Box's GC9A01 glass is taken to have its source lines reversed (xiaozhi mirrors X for it
  only).
- The microSD socket's pins (CLK 17, CMD 18, DAT0 21, one data line) are taken from Spotpear's SD
  video demo, as no pinout is published.
- The battery ADC and the charge status are not modelled.
- No schematic is published: the microphone, amplifier and charger parts and the speaker are
  unknown.
- The looks are estimated from photos.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 7 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
