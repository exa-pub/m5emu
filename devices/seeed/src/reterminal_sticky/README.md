# Seeed reTerminal Sticky (e-ink)

ESP32-S3 board with a 3.97" 800x480 e-paper (SSD1677 (v1) or SSD2677 (v2), auto-detected, SPI) display; audio: unnamed.

Research records: `seeed-reterminal-sticky` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8, 2 cores at 240 MHz; 32 MB flash, 8 MB octal, 80 MHz PSRAM
- Display: 3.97" 800x480 e-paper (SSD1677 (v1) or SSD2677 (v2), auto-detected, SPI); touch GT911 (Goodix)
- Audio: unnamed; mics: 1 x PDM; duplex half, echo reference none

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [PDM mic (part not named)](../../../../crates/chips/src/audio/pdm_mic) | PDM |
| display | [SSD1677](../../../../crates/chips/src/display/ssd1677) | SPI |
| display (alt) | [SSD2677](../../../../crates/chips/src/display/ssd2677) | SPI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| power | [BQ25616](../../../../crates/chips/src/power/bq25616) | I2C |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| sensor | [SHT40](../../../../crates/chips/src/sensor/sht40) | I2C |
| imu | [LSM6DS3TR-C](../../../../crates/chips/src/motion/lsm6ds3tr_c) | I2C |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |

Other parts: CH343P (USB-UART bridge (per community YAML)); microSD slot (SD card (shares SPI with e-paper))

## Links

- product: https://www.seeedstudio.com/reTerminal-Sticky-p-6861.html
- wiki: https://www.seeedstudio.com/sticky/docs/en/quick-start/
- schematic: https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/main/hardware/schematics/reTerminal_Sticky_Schematic_diagram_260609.pdf
- pinout: https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/blob/main/examples/esp-idf/peripherals/main/pin_config.h
- firmware: [Seeed ESP-IDF examples (peripherals, dashboard) + factory firmware](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky)
- firmware: [Seeed firmware playground](https://www.seeedstudio.com/sticky/playground/firmware/)
- firmware: [ESPHome epaper_spi model seeed-reterminal-sticky](https://github.com/esphome/esphome/blob/dev/esphome/components/epaper_spi/models/seeed_sticky.py)
- firmware: [Community voice companion YAML (sira-fiinikkusu)](https://github.com/sira-fiinikkusu/reterminal-sticky-voice-companion)
- sources: [seeedstudio.com](https://www.seeedstudio.com/sticky/docs/en/device-guide/esp-basics), [cnx-software.com](https://www.cnx-software.com/2026/07/31/reterminal-sticky-3-97-inch-magnetic-touch-epaper-display-is-supported-by-four-open-source-firmware-projects/), [github.com](https://github.com/esphome/esphome/pull/16950)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 800x480 e-paper with touch, microSD; 3D: [reTerminal_Sticky_3D.stp](https://github.com/Seeed-Projects/OSHW-reTerminal-Sticky/tree/main/hardware/mechanical)
- inputs: 3 buttons: POWER/OK/AI (GPIO4), UP (GPIO5), DOWN (GPIO6); capacitive touch (GT911); IMU LSM6DS3TR-C
- battery: 750 mAh Li-ion

## Confidence

high - Parts from Seeed's OSHW repo README and pin_config.h. Mic part, panel maker and SSD2677 maker unknown (schematic not parsed).
