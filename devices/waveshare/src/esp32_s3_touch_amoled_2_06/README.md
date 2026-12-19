# Waveshare ESP32-S3-Touch-AMOLED-2.06

Emulated as `esp32-s3-touch-amoled-2.06`. Parts on pins and wiring: [mod.rs](mod.rs); description
and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

The vibration motor runs from ALDO3 through Q1, switched by GPIO18. The board has no IO expander.
xiaozhi drives the CO5300 with its command-compatible sh8601 driver; Waveshare's docs, wiki and
product page name the CO5300 and the FT3168.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 32 MB flash, 8 MB octal PSRAM
- Display: 2.06" 410x502 AMOLED (CO5300, QSPI); touch FT3168 (FocalTech)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (the product page says digital; the
  schematic shows two 4-pin mics biased from MICBIAS12 into the ES7210's differential MIC1/MIC2);
  duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the
  schematic; wired in the model); speaker spec not given

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: GD25Q256EYIGR (32 MB SPI flash); TF card slot (SD over SPI)

## Links

- product: https://www.waveshare.com/esp32-s3-touch-amoled-2.06.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-2.06
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06/ESP32-S3-Touch-AMOLED-2.06.pdf
- pinout: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06/Esp32-s3-touch-amoled-2_06_dimensions.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.06)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_2_06](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_2_06)
- firmware: [ESPHome community (RealDeco)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/ESP32-S3-Touch-AMOLED-2.06-Watch.yaml)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-2.06)

## Looks

- black watch case 42.0 x 50.8 x 12.9 mm (13.6 with buttons), visible 33.09 x 40.51 mm, R9.2
  screen corners; right edge: BOOT (top), USB-C (middle), PWR (bottom) and two mic holes; 22 mm
  strap lugs, strap 250 mm; [dimensions](https://www.waveshare.com/img/devkit/ESP32-S3-Touch-AMOLED-2.06/ESP32-S3-Touch-AMOLED-2.06-details-size.jpg)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658C (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header

## Known discrepancies

- Which AXP2101 outputs its factory programming starts is a guess made from the official firmware:
  ALDO1, ALDO2 (the AMOLED's power enable) and ALDO3 (the vibration motor's supply) are taken to
  start on at 3.3 V, since the factory image never switches them yet the AMOLED lights and its
  Vibration app drives only GPIO18. An amplifier's enable is taken to be pulled low while its GPIO
  floats.
- Not modelled: the TE output and the SD card in SDMMC mode.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 3 with a golden (recorded here); they reached 7 of 9 modelled parts, not ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
