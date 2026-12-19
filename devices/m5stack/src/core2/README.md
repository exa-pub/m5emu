# M5Stack Core2

Core2 v1.0, v1.1 and v1.3 (`core2-v1.0`, `core2-v1.1`, `core2-v1.3`): an ESP32 board with a 2.0"
320x240 IPS LCD (ILI9342C, ILI9342E from 2026-08, SPI); audio: NS4168.

- Product pages: <https://docs.m5stack.com/en/core/core2>, <https://docs.m5stack.com/en/core/Core2%20v1.1>,
  <https://docs.m5stack.com/en/core/Core2_v1.3>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs)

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
| touch | [FT6336U](../../../../crates/chips/src/touch/ft6336u) | I2C |
| power | [AXP192](../../../../crates/chips/src/power/axp192) (v1.0, v1.3) | I2C |
| power (v1.1) | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| power (v1.1) | [INA3221](../../../../crates/chips/src/power/ina3221) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) (v1.3) | I2C |
| imu (v1.0, v1.1) | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C |
| storage | [SD card](../../../../crates/chips/src/storage/sdcard) | SPI |

Other parts: CH9102F (USB-UART)

## Links

- notes: [docs/hardware.md](../../../../docs/hardware.md)
- firmware: [M5Unified](https://github.com/m5stack/M5Unified), [M5Unified examples](https://github.com/m5stack/M5Unified/tree/master/examples) (Arduino / PlatformIO)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 54.0 x 54.0 x 16.5 mm, 54.9 g ([docs](https://docs.m5stack.com/en/core/core2))
- power button, reset button, three touch zones under the screen (marked circles), green power LED, vibration motor; ports: USB-C, Grove Port A, microSD
- 3D models: [Core2 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010_Core2/Structures), [v1.1 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010-V11_Core2_v1.1/Structures), [v1.3 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K010-V13_Core2_v1.3/Structures)
- inputs: FT6336U touch (3 virtual buttons); imu: BMI270 (MPU6886 on v1.0/v1.1)

## Confidence

high - Not in the census (xiaozhi has no Core2 board). Parts from the m5emu hardware notes and MicroStation board code; price not collected.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 4 with console checks, 5 with a golden recorded from the emulator; they reached 9 of 11 modelled parts, not ns4168, spm1423 ([coverage](../../../../docs/coverage.json)).
- E3: 4 unit tests.
