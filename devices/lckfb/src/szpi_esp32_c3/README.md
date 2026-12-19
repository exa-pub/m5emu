# LCKFB SZPI ESP32-C3 (立创·实战派)

ESP32-C3 board with a 2.0" 240x320 IPS LCD (ST7789, SPI) display; audio: ES8311 + NS4150B.

Research records: `lckfb-szpi-esp32c3` (fit poor). Emulated as `--device szpi-esp32c3` ([mod.rs](mod.rs), [device.toml](device.toml)) on the
ESP32-C3: the ST7789 (drawn landscape, as on the S3 board), the ES8311 with the NS4150B on GPIO 13,
BOOT. Proven with xiaozhi v2.6.0 (`lckfb-lichuang-c3-dev`): it boots to the Wi-Fi configuration
screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the FT6336, QMI8658C and QMC5883L are not modelled (the board code does not
use them); the glass's mounting is the S3 board's; the looks are taken from the S3 board.

## Summary

- SoC: ESP32-C3 (QFN32), 1 cores at 160 MHz; 8 MB flash, no PSRAM. single-core RISC-V; ESP32-C3 has no PSRAM interface; 8 MB external flash (xiaozhi CONFIG_ESPTOOLPY_FLASHSIZE_8MB)
- Display: 2.0" 240x320 IPS LCD (ST7789, SPI); touch FT6336 (FocalTech), I2C 0x38; not initialised by the xiaozhi board code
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

- firmware images to test with: [firmware.toml](firmware.toml)
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32c3/
- wiki: https://wiki.lckfb.com/zh-hans/szpi-esp32c3/beginner/peripheral-routines.html
- schematic: https://oshwhub.com/li-chuang-kai-fa-ban/xd-esp32c3-aiot-v1_3_2
- firmware: [xiaozhi board lckfb/szpi-esp32c3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lckfb/szpi-esp32c3)
- firmware: [LCKFB open-source software / ESP-IDF examples](https://wiki.lckfb.com/zh-hans/szpi-esp32c3/open-source-software/open-source-software.html)

## Looks

- inputs: BOOT button (IO9); reset button; capacitive touch; QMI8658C IMU; QMC5883L magnetometer

## Confidence

medium - Vendor wiki tutorials name ES8311, NS4150B, ST7789, FT6336, QMI8658C, QMC5883L, GXHTC3 and 8 MB flash; the OSHWHub page has no BOM/preview, so mic part, speaker, exact C3 variant and power ICs are unverified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 5 modelled parts, not ft6336u, ns4150b, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
