# LILYGO T-Display-S3

An ESP32-S3R8 board with a 1.9" 170 × 320 ST7789 on an 8-bit parallel (Intel 8080) bus, two keys
and a battery connector; the touch version adds a CST816 over the glass.

Emulated as `--device t-display-s3` and `t-display-s3-touch` ([device.toml](device.toml), with the
[Wiring](#wiring) from the factory example's `pin_config.h`): the panel on the S3's
LCD_CAM in i80 mode, the keys, the battery's divider, the touch panel. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3R8; 16 MB flash, 8 MB octal PSRAM
- Display: 1.9" 170x320 TFT LCD (ST7789, i80 8-bit)
- Audio: none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) | |
| display | [ST7789](../../../../crates/chips/src/display/st7789) (170 × 320 glass) | i80 8-bit |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) (touch version) | I2C |

## Links

- product: https://lilygo.cc/products/t-display-s3
- repository (examples, schematic, 3D files): https://github.com/Xinyuan-LilyGO/T-Display-S3

## Looks

About 62 × 26 mm (the T-Display layout), the glass over most of the face, held in landscape.

## Known discrepancies

- The backlight is taken to be on at full brightness while IO38 is high (the AW9364's
  pulse-counted brightness is not modelled).
- The panel's supply is taken not to follow POWER_ON (IO15).

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
- E1: 1 guess marked in the code.
