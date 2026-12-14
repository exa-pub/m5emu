# M5Stack Core2

ESP32 board with a 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08), SPI) display; audio: NS4168.

Research records: `m5stack-core2` (fit partial). In m5emu as: core2 (v1.3), core2-v11, core2-v10.

## Summary

- SoC: ESP32, in ESP32-D0WDQ6-V3, 2 cores at 240 MHz; 16 MB flash, 8 MB quad (SPI) PSRAM
- Display: 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08), SPI); touch FT6336U
- Audio: NS4168; mics: 1 x SPM1423; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32) |  |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423hm4h_b) | PDM |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| power | [AXP192](../../../../crates/chips/src/power/axp192) | I2C |
| power (alt) | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| power (alt) | [INA3221](../../../../crates/chips/src/power/ina3221) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu (alt) | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C |

Other parts: CH9102F (USB-UART)

## Links

- product: https://docs.m5stack.com/en/core/Core2%20v1.3
- product: https://docs.m5stack.com/en/core/core2
- notes: [docs/hardware.md](../../../../docs/hardware.md)
- firmware: [M5Unified](https://github.com/m5stack/M5Unified)

## Looks (from the research only)

- inputs: FT6336U touch (3 virtual buttons); imu: BMI270 (MPU6886 on v1.0/v1.1)

## Confidence

high - Not in the census (xiaozhi has no Core2 board). Parts from the m5emu hardware notes and MicroStation board code; price not collected.
