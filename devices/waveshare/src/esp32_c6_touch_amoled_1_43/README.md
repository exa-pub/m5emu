# Waveshare ESP32-C6-Touch-AMOLED-1.43

ESP32-C6 board with a 1.43" 466x466 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-touch-amoled-1.43` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.43" 466x466 AMOLED (CO5300, QSPI); touch FT6146 (FocalTech)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/chips/src/soc/esp32_c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [FT6146](../../../../crates/chips/src/touch/ft6146) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSI (16 MB SPI flash)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-touch-amoled-1.43.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-1.43/ESP32-C6-Touch-AMOLED-1.43_Rev1.3.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-1.43)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-1.43)
- firmware: [ESPHome community YAML (RealDeco, testing; not checked)](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Under_Development/testing)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43/Resources-And-Documents)

## Looks

- -B version: black round case dia. 48 x 12.3 mm, visible dia. 36.75 mm; side: one button, a hole and USB-C; back: two 2x4 female headers and BAT/SPK sockets, 4 screws on 31.5 x 23 mm; the plain version is a bare board dia. 46 mm; [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.43#dimensions)
- inputs: BOOT button (GPIO9); PWR button; capacitive touch FT6146 (I2C 0x38); IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Confidence

high - Schematic Rev1.3 read: U10 ES8311, ES7210 (designator not extracted), U11 NS4150B, U6 ETA6098, U4 PCF85063ATL, U7 QMI8658, U5 W25Q128JVSI, 16-pin IO expander U1 (TCA9554PWR per wiki). Touch FT6146 per wiki/product page. Panel IC on FPC, so CO5300 from wiki; xiaozhi uses the SH8601 driver.
