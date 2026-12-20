# LCEDA Course Example EDA-Robot-Pro (EDA 课程案例)

ESP32-S3 four-legged robot from the LCEDA course examples, with a 0.96" 128x64 OLED (SSD1306 or
SSD1315, I2C), INMP441 and MAX98357 modules and four servos.

Emulated as `--device eda-robot-pro` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware in
[firmware.toml](firmware.toml): the SSD1306, the INMP441 and MAX98357 modules on I2S, the BOOT and
touch keys. Pins from xiaozhi's config.h; parts from the LCEDA hardware page.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (the part the course links), 2 cores at 240 MHz;
  16 MB flash, 8 MB octal PSRAM
- Display: 0.96" 128x64 OLED (SSD1306 (or SSD1315), I2C)
- Audio: MAX98357 module; mics: 1 x INMP441 module; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |

## Links

- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-robot-pro/eda-robot-pro-introduce.html
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-robot-pro/eda-robot-pro-hardware.html
- xiaozhi: [board eda-robot-pro](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-robot-pro),
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-robot-pro/config.h)

## Looks

- inputs: BOOT (GPIO 0), touch key (GPIO 14); 4 SG90/MG90 servos: LF GPIO 47, LR GPIO 21, RF
  GPIO 9, RR GPIO 10
- battery: 2x 14500 Li-ion in series (8.4 V full)

## Known discrepancies

- The four servos are not modelled (their PWM goes nowhere), nor the battery.
- The touch key's chip is taken to pull low while touched.
- The looks are estimated.
- Builders may fit another module (the README mentions 8 MB modules).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
