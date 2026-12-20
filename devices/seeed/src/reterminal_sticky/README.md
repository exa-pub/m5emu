# Seeed reTerminal Sticky (e-ink)

ESP32-S3 e-paper note with touch and sensors, published by Seeed as open hardware. The e-paper
controller is an SSD1677 on the first panel version and an SSD2677 on the second; firmware tells
them apart by probing command 70h (an SSD2677 answers 07h).

Emulated as `--device reterminal-sticky`, a unit with the SSD1677 panel ([mod.rs](mod.rs),
[device.toml](device.toml)): the SSD1677, the GT911, the BQ27220, the PCF8563, the SHT40, the
LSM6DS3TR-C and the SD card; the 32 MB flash is reached above 16 MB with 32-bit addresses.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3R8, 2 cores at 240 MHz; 32 MB flash, 8 MB octal, 80 MHz PSRAM
- Display: 3.97" 800x480 e-paper (SSD1677 (v1) or SSD2677 (v2), auto-detected, SPI); touch
  GT911 (Goodix)
- Audio: unnamed; mics: 1 x PDM; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| display | [SSD1677](../../../../crates/chips/src/display/ssd1677) | SPI |
| display (alt) | [SSD2677](../../../../crates/chips/src/display/ssd2677) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [BQ25616](../../../../crates/chips/src/power/bq25616) | I2C |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| sensor | [SHT40](../../../../crates/chips/src/sensor/sht40) | I2C |
| imu | [LSM6DS3TR-C](../../../../crates/chips/src/motion/lsm6ds3tr_c) | I2C |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |

Other parts: CH343P USB-UART bridge (per a community YAML); microSD slot (shares SPI with the
e-paper)

## Links

- product: https://www.seeedstudio.com/reTerminal-Sticky-p-6861.html
- wiki: https://www.seeedstudio.com/sticky/docs/en/quick-start/
- ESP basics: https://www.seeedstudio.com/sticky/docs/en/device-guide/esp-basics
- schematic: https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/main/hardware/schematics/reTerminal_Sticky_Schematic_diagram_260609.pdf
- pinout: https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/main/examples/esp-idf/peripherals/main/pin_config.h
- source: [OSHW-reTerminal-Sticky](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky)
  (ESP-IDF examples and factory firmware),
  [ESPHome epaper_spi model](https://github.com/esphome/esphome/blob/dev/esphome/components/epaper_spi/models/seeed_sticky.py)
  and its [pull request](https://github.com/esphome/esphome/pull/16950),
  [community voice companion YAML](https://github.com/sira-fiinikkusu/reterminal-sticky-voice-companion)
- [Seeed firmware playground](https://www.seeedstudio.com/sticky/playground/firmware/)
- [CNX article](https://www.cnx-software.com/2026/07/31/reterminal-sticky-3-97-inch-magnetic-touch-epaper-display-is-supported-by-four-open-source-firmware-projects/)

## Looks

- 3D: [reTerminal_Sticky_3D.stp](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/tree/main/hardware/mechanical)
- inputs: three keys: POWER/OK/AI (GPIO 4), UP (GPIO 5), DOWN (GPIO 6); capacitive touch
- battery: 750 mAh Li-ion

## Known discrepancies

- The flash ID is a W25Q256JV's, a guess.
- Not modelled: the SSD2677 of the second panel version (its own UC81xx-like command set with
  2-bit grey frames, `seeed_epaper/driver/ssd2677.c`), the BQ25616 charger (no I2C traffic to it
  seen), the e-paper picture's orientation (the factory UI is portrait; shown as the controller's
  RAM).
- Unknown: the microphone part, the panel's maker and the SSD2677's maker.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 7 of 7 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
