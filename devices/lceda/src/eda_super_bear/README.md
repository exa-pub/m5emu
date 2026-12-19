# LCEDA Course Example EDA-Super-Bear (EDA 课程案例)

ESP32-S3 board without a display; audio: MAX98357 module.

Research records: `lceda-course-examples-eda-super-bear` (fit partial). Emulated as `--device eda-super-bear` ([mod.rs](mod.rs), [device.toml](device.toml)): the
INMP441 and MAX98357 modules on I2S and the BOOT key on GPIO 38. Proven with xiaozhi v2.6.0
(`lceda-course-examples-eda-super-bear`): it boots into Wi-Fi configuration and plays its prompt;
BOOT starts the audio test.

Known discrepancies: the six servos are not modelled (their PWM goes nowhere), nor the battery;
the looks are estimated.

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 module (BOM 'ESP32S3-N16R8', LCSC C2913202), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: MAX98357 module; mics: 1 x INMP441 module; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-introduce.html
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-hardware.html
- firmware: [xiaozhi board eda-super-bear](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-super-bear)
- sources: [xiaozhi-esp32: eda-super-bear/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-super-bear/config.h)

## Looks

- legged robot with 6 SG90/MG90 servos, 2 tactile buttons, 2x 18650 in series, small OLED (estimate from soldering notes) ([course page](https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-superbear/eda-superbear-introduce.html)); 3D structure on that site
- inputs: BOOT button GPIO38; touch button GPIO14 (same pin as the right-foot servo in config.h); 6 SG90/MG90 servos: right leg 11, right foot 14, left leg 13, left foot 12, left hand 21, right hand 10
- battery: 2x 18650 in series

## Confidence

medium - Pins from code; BOM from the LCEDA wiki (module listed as both 'ESP32S3R8N16' and 'ESP32S3-N16R8' C2913202, INMP441, MAX98357, AMS1117, 18650 holders, 6 servos). Speaker spec not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
