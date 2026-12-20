# Qebabe Xiaoche (小车 robot car)

A DIY robot car, not a product: the xiaozhi breadboard reference wiring (bread-compact-wifi) on an
ESP32-S3 with a 128x32 or 128x64 OLED (SSD1306, SH1106 option, I2C) and a TC1508 driver for two
motors.

Emulated as `--device qebabe-xiaoche` ([mod.rs](mod.rs), [device.toml](device.toml)): the I2S
microphone and amplifier, the 128 × 64 SSD1306 on I2C 41/42, BOOT, touch and volume keys, the
WS2812, with the motor driver's four inputs and the lamp shown as outputs. Its firmware is
qebabe's xiaozhi fork's source with no release image (upstream xiaozhi has no build of it);
[firmware.toml](firmware.toml) builds it, with ESP-IDF v5.5.2 for the reason given there.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x32 or 128x64 OLED (SSD1306 (SH1106 option), I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| display (alt) | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: TC1508 (dual DC motor driver for two N20 gear motors, GPIO 12, 13, 14, 21)

## Links

- sources: [qebabe xiaozhi fork board](https://github.com/qebabe/xiaozhi-esp32/tree/main/main/boards/qebabe-xiaoche)
  (qebabe-xiaoche, -128x64): [config.h](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.h),
  [compact_wifi_board.cc](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/compact_wifi_board.cc), [config.json](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.json)

## Looks

- inputs: BOOT (GPIO 0); touch key (GPIO 47); volume up (GPIO 40); volume down (GPIO 39)

## Known discrepancies

- The motors are not modelled.
- The microphone and amplifier are generic I2S parts (left slot).
- The module (N16R8) and the car's layout are guesses.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
