# M5Stack Core2

Core2 v1.0, v1.1 and v1.3 (`core2-v1.0`, `core2-v1.1`, `core2-v1.3`). Parts on pins and wiring,
with the GPIO map and what each power chip output feeds: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

- Product pages: <https://docs.m5stack.com/en/core/core2>,
  <https://docs.m5stack.com/en/core/Core2%20v1.1>, <https://docs.m5stack.com/en/core/Core2_v1.3>
- How real code drives the board: [M5Unified](https://github.com/m5stack/M5Unified) and its
  [examples](https://github.com/m5stack/M5Unified/tree/master/examples),
  [M5GFX](https://github.com/m5stack/M5GFX); "(code)" below marks what was confirmed there.

## Summary

- SoC: ESP32, in ESP32-D0WDQ6-V3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad (SPI) PSRAM
- Display: 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08), SPI); touch FT6336U
- Audio: NS4168; mics: 1 x SPM1423; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423) | PDM |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c) | SPI |
| touch | [FT6336U](../../../../crates/chips/src/touch/ft6336u) | I2C 0x38 |
| power | [AXP192](../../../../crates/chips/src/power/axp192) (v1.0, v1.3) | I2C 0x34 |
| power (v1.1) | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C 0x34 |
| power (v1.1) | [INA3221](../../../../crates/chips/src/power/ina3221) | I2C 0x40 |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C 0x51 |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) (v1.3) | I2C 0x68 |
| imu (v1.0, v1.1) | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C 0x68 |
| storage | [SD card](../../../../crates/chips/src/storage/sdcard) | SPI |

Other parts: USB-UART on UART0 (G1, G3), which resets and enters boot through DTR / RTS
(CH9102F on v1.3, CH9102 on v1.1, CP2104 or CH9102 on v1.0); SY7088 5 V boost for M-Bus and
Port A; 1027 vibration motor; 500 mAh Li-Po (M5Unified charges it at 390 mA).

## Hardware notes

- PSRAM: 4 MB of the 8 are mapped at 0x3F80_0000; it sits on SPI0 with CS1 = G16, CLK = G17.
- G0 is both the NS4168's LRCK and the SPM1423's PDM clock, and a strapping pin; G34 is PDM data.
- AXP192 as M5Unified drives it: backlight voltage (DCDC3, reg 0x27) = (brightness >> 3) + 72;
  the LED on GPIO1 runs as PWM1, reg 0x92 = 0x02, reg 0x9A = 255 - brightness (code);
  setLDO3(0) stops the motor (code). Register meanings are in the AXP192 model's code.
- The left key is the AXP192 power key: a short press switches on (reg 0x46 bit 1), a 6 s press
  off. The BM8563's INT goes to the same input. The key on the bottom is reset.
- The touch panel's rows 240 and below are the buttons A / B / C, roughly x 0-109, 110-219,
  220-319. The LED is blue on v1.1, green on the others.
- M5GFX detects the board: the AXP192 answers at 0x34, reset is released through its GPIO4, the
  panel ID read over SPI (0x04) must be 0xE3, and touch answers at 0x38 (0x2E is the Tough).

## Looks

- size 54.0 x 54.0 x 16.5 mm, 54.9 g ([docs](https://docs.m5stack.com/en/core/core2))
- power button, reset button, three touch zones under the screen (marked circles), power LED,
  vibration motor; ports: USB-C, Grove Port A, microSD
- 3D models: [Core2 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010_Core2/Structures),
  [v1.1 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010-V11_Core2_v1.1/Structures),
  [v1.3 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010-V13_Core2_v1.3/Structures)

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 4 with console checks, 5 with a golden (recorded here); they reached 9 of 11 modelled parts, not ns4168, spm1423 ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
