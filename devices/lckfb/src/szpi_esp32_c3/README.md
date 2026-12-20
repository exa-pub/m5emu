# LCKFB SZPI ESP32-C3 (立创·实战派)

ESP32-C3 development board with a 2.0" 240x320 IPS LCD and touch, an ES8311 codec and motion
and climate sensors; the C3 sibling of LCKFB's S3 board. The parts are named in the vendor
wiki's tutorials.

Emulated as `--device szpi-esp32c3` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(drawn landscape, as on the S3 board), the ES8311 with the NS4150B on GPIO 13, BOOT. Firmware:
[firmware.toml](firmware.toml) (xiaozhi's `lckfb-lichuang-c3-dev`).

## Summary

- SoC: ESP32-C3 (QFN32), 1 core at 160 MHz; 8 MB flash (xiaozhi
  CONFIG_ESPTOOLPY_FLASHSIZE_8MB), no PSRAM (the C3 has no PSRAM interface)
- Display: 2.0" 240x320 IPS LCD (ST7789, SPI); touch FT6336 (FocalTech), I2C 0x38; not
  initialised by xiaozhi's board code
- Audio: ES8311 + NS4150B; mics: 1 x unnamed; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |
| imu | [QMC5883L](../../../../crates/chips/src/motion/qmc5883l) | I2C |
| sensor | [GXHTC3](../../../../crates/chips/src/sensor/gxhtc3) | I2C |

## Links

- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32c3/
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32c3/beginner/peripheral-routines.html
- schematic: https://oshwhub.com/li-chuang-kai-fa-ban/xd-esp32c3-aiot-v1_3_2
- firmware: [xiaozhi board lckfb/szpi-esp32c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lckfb/szpi-esp32c3),
  [LCKFB open-source software and ESP-IDF examples](https://wiki.lckfb.com/zh-hans/szpi-esp32c3/open-source-software/open-source-software.html)

## Looks

- inputs: BOOT (IO9); reset; capacitive touch; QMI8658C IMU; QMC5883L magnetometer

## Known discrepancies

- The FT6336, QMI8658C and QMC5883L are not modelled (the board code does not use them).
- The glass's mounting is the S3 board's; the looks are taken from the S3 board.
- The OSHWHub page has no BOM: the microphone, speaker, exact C3 variant and power ICs are
  unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 5 modelled parts, not ft6336u, ns4150b, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
