# Waveshare ESP32-C6-Touch-LCD-1.54

ESP32-C6 board with a 1.54" 240x240 IPS LCD (ST7789, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-touch-lcd-1.54` (fit poor). Not emulated yet.

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.54" 240x240 IPS LCD (ST7789, SPI); touch CST816 (0x15)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/chips/src/soc/esp32_c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSIQ (16 MB SPI flash); ECJ23001-4FCBD6 (power-key latch (soft power switch, KEY/OUT pins)); TF card slot (microSD over SPI (shared with LCD bus))

## Links

- product: https://www.waveshare.com/esp32-c6-lcd-1.54.htm
- product: https://www.waveshare.net/shop/ESP32-C6-Touch-LCD-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-LCD-1.54
- schematic: https://github.com/waveshareteam/ESP32-C6-Touch-LCD-1.54/raw/main/Hardware/schematics/ESP32-C6-Touch-LCD-1.54.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-1.54)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-lcd-1.54)

## Looks (from the research only)

- inputs: BOOT button; PLUS button (GPIO18); PWR button (power latch); capacitive touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); onboard antenna

## Confidence

high - Schematic read: U2 ESP32-C6, U1 W25Q128JVSIQ, U7 ES8311, U8 ES7210 (0x40), U9 NS4150B, U4 QMI8658, U5 ETA6098, U6 TMI3112H, MIC1/MIC2 unlabeled. Touch CST816 from docs (on FPC; xiaozhi drives it as CST816S). No RTC fitted. Speaker spec not given.
