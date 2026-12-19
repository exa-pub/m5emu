# LCEDA Course Example EDA-Super-Bear (EDA 课程案例)

ESP32-S3 legged robot from the LCEDA course examples, without a display: INMP441 and MAX98357
modules, six servos, two 18650 cells.

Emulated as `--device eda-super-bear` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware in
[firmware.toml](firmware.toml): the INMP441 and MAX98357 modules on I2S and the BOOT key on GPIO
38. Pins from xiaozhi's config.h; the BOM from the LCEDA wiki.

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 module (BOM 'ESP32S3-N16R8' and 'ESP32S3R8N16', LCSC
  C2913202), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: MAX98357 module; mics: 1 x INMP441 module; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |

## Links

- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-introduce.html
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-hardware.html
- xiaozhi: [board eda-super-bear](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-super-bear),
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-super-bear/config.h)

## Looks

- 2 tactile keys, a small OLED (an estimate from the soldering notes), 3D structure on the
  [course page](https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-introduce.html)
- inputs: BOOT (GPIO 38); touch key (GPIO 14, the same pin as the right foot's servo in config.h);
  6 SG90/MG90 servos: right leg 11, right foot 14, left leg 13, left foot 12, left hand 21, right
  hand 10
- battery: 2x 18650 in series

## Known discrepancies

- The six servos are not modelled (their PWM goes nowhere), nor the battery.
- The looks are estimated; the speaker is not specified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
