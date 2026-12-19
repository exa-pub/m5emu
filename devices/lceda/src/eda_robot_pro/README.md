# LCEDA Course Example EDA-Robot-Pro (EDA 课程案例)

ESP32-S3 board with a 0.96" 128x64 OLED (SSD1306 (or SSD1315), I2C) display; audio: MAX98357 module.

Research records: `lceda-course-examples-eda-robot-pro` (fit good). Emulated as `--device eda-robot-pro` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SSD1306, the INMP441 and MAX98357 modules on I2S, the BOOT and touch keys. Proven with xiaozhi
v2.6.0 (`lceda-course-examples-eda-robot-pro`): it boots to the Wi-Fi configuration screen and
plays its prompt; holding the touch key starts the audio test, releasing it ends it.

Known discrepancies: the four servos are not modelled (their PWM goes nowhere), nor the
battery; the touch key's chip is taken to pull low while touched; the looks are estimated.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (linked datasheet/purchase part), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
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

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-robot-pro/eda-robot-pro-introduce.html
- schematic: https://wiki.lceda.cn/zh-hans/course-projects/smart-internet/eda-robot-pro/eda-robot-pro-hardware.html
- firmware: [xiaozhi board eda-robot-pro](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lceda-course-examples/eda-robot-pro)
- sources: [xiaozhi-esp32: eda-robot-pro/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/lceda-course-examples/eda-robot-pro/config.h)

## Looks

- inputs: BOOT button GPIO0; touch button GPIO14; 4 SG90/MG90 servos: LF GPIO47, LR GPIO21, RF GPIO9, RR GPIO10
- battery: 2x 14500 Li-ion in series (8.4 V full)

## Confidence

medium - Pins from code; parts from the LCEDA hardware page (INMP441, MAX98357, SSD1306/SSD1315, AMS1117, 14500 cells, WROOM-1-N16R8 link). The census product_page points at the ESP8266 EDA-Robot page, not the Pro. The module could be swapped by builders (README mentions 8 MB modules).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
