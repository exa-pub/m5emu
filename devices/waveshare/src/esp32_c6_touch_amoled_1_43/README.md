# Waveshare ESP32-C6-Touch-AMOLED-1.43

Emulated as `esp32-c6-touch-amoled-1.43`. Parts on pins and wiring: [mod.rs](mod.rs); description
and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.43" 466x466 AMOLED (CO5300, QSPI); touch FT6146 (FocalTech, per the wiki and product
  page); the panel IC sits on the FPC, so CO5300 is from the wiki (xiaozhi uses the SH8601 driver)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [FT6146](../../../../crates/chips/src/touch/ft6146) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [TCA9554 (per the wiki)](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSI (16 MB SPI flash)

## Links

- product: https://www.waveshare.com/esp32-c6-touch-amoled-1.43.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-1.43/ESP32-C6-Touch-AMOLED-1.43_Rev1.3.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-1.43)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-1.43)
- firmware: [ESPHome community YAML (RealDeco, testing; not checked)](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Under_Development/testing)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43/Resources-And-Documents)

## Looks

- -B version: black round case dia. 48 x 12.3 mm, visible dia. 36.75 mm; side: one button, a hole
  and USB-C; back: two 2x4 female headers and BAT/SPK sockets, 4 screws on 31.5 x 23 mm; the plain
  version is a bare board dia. 46 mm; [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43#dimensions)
- inputs: BOOT button (GPIO9); PWR button; capacitive touch FT6146 (I2C 0x38); IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Known discrepancies

- The AMOLED's enable (EXIO2) is never driven by either image and is taken to be pulled up.
- The touch panel's INT reaches the SoC only through the expander and is not modelled.
- The QMI8658 fails the factory image's self-test.
- The battery latch does not cut the supply.
- Places on the rim are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
