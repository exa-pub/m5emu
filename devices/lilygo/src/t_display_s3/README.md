# LILYGO T-Display-S3

ESP32-S3R8 board (16 MB flash, 8 MB octal PSRAM) with a 1.9" 170 × 320 ST7789 on an 8-bit
parallel (Intel 8080) bus, two keys, a battery connector; the touch version adds a CST816 over
the glass. Not emulated yet: the panel's 8080 bus is driven by the S3's LCD_CAM in i80 mode,
which m5emu models only in RGB mode.

- Product page: <https://lilygo.cc/products/t-display-s3>
- Official firmware: [firmware.toml](firmware.toml)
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

## For the model

What adding it needs: the S3's LCD_CAM in i80 mode (LCD_CMD and data phases from LCD_USER, the
data through GDMA out-channel trigger 5, the D/C level per phase), delivering commands and data to
the panel's DCS model; then a device as `t_display_s3_amoled` is one.

## Looks

About 62 × 26 mm (the T-Display layout), the glass over most of the face, held in landscape.
