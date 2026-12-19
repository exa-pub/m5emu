# LILYGO T-Display-S3

`t-display-s3` and `t-display-s3-touch`: an ESP32-S3R8 board (16 MB flash, 8 MB octal PSRAM)
with a 1.9" 170 × 320 ST7789 on an 8-bit parallel (Intel 8080) bus, two keys, a battery
connector; the touch version adds a CST816 over the glass.

- Product page: <https://lilygo.cc/products/t-display-s3>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from the factory example's `pin_config.h`)

Emulated: the factory image brings the panel up with esp_lcd's i80 driver on the S3's LCD_CAM
and shows its WiFi scan and connection screens; LVGL's widgets demo runs on the touch version.
Guesses: the backlight is on at full brightness while IO38 is high (the AW9364's pulse-counted
brightness is not modelled), and the panel's supply does not follow POWER_ON (IO15).
- Repository: <https://github.com/Xinyuan-LilyGO/T-Display-S3> (examples, schematic, 3D files)

## Summary

- SoC: ESP32-S3, in ESP32-S3R8; 16 MB flash, 8 MB octal PSRAM
- Display: 1.9" 170x320 TFT LCD (ST7789, i80 8-bit)
- Audio: none

## Pins (LilyGO `examples/factory/pin_config.h`)

| Function | GPIO |
| --- | --- |
| LCD D0-D7 | 39, 40, 41, 42, 45, 46, 47, 48 |
| LCD WR, RD, D/C, CS, reset | 8, 9, 7, 6, 5 |
| backlight | 38 |
| peripheral power (POWER_ON, high = on) | 15 |
| keys (low = pressed) | 0 (BOOT), 14 |
| battery voltage / 2 | 4 |
| touch I2C SDA, SCL, interrupt, reset (touch version) | 18, 17, 16, 21 |

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) | |
| display | [ST7789](../../../../crates/chips/src/display/st7789) (170 × 320 glass) | i80 8-bit |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) (touch version) | I2C |

## Looks

About 62 × 26 mm (the T-Display layout), the glass over most of the face, held in landscape.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
- E1: 1 guess marked in the code.
