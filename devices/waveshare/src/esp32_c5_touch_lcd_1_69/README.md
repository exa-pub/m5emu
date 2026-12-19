# Waveshare ESP32-C5-Touch-LCD-1.69

ESP32-C5 board with a 1.69" 240x280 IPS LCD (ST7789V2, SPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-c5-touch-lcd-1.69` (fit poor). Emulated as `--device esp32-c5-touch-lcd-1.69` ([mod.rs](mod.rs), [device.toml](device.toml)): the SoC and the panel; the I2C chips are not modelled yet.

## Summary

- SoC: ESP32-C5HR8, 1 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: 1.69" 240x280 IPS LCD (ST7789V2, SPI); touch CST816T
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash); EC190708-4-A427 (power-key latch (soft power switch, KEY/OUT pins))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c5-touch-lcd-1.69.htm
- wiki: https://docs.waveshare.com/ESP32-C5-Touch-LCD-1.69
- schematic: https://github.com/waveshareteam/ESP32-C5-Touch-LCD-1.69/raw/main/hardware/schematic/ESP32-C5-Touch-LCD-1.69.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C5-Touch-LCD-1.69)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c5-touch-lcd-1.69)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C5-Touch-LCD-1.69/Resources-And-Documents)

## Looks

- bare module, no case: cover glass 41.13 x 33.13 mm, visible 32.63 x 27.97 mm, board 37.12 x 29.83 mm, 6.4 mm thick; RST/BOOT/PWR on one long edge, USB-C on the other; [dimensions](https://docs.waveshare.com/ESP32-C5-Touch-LCD-1.69#dimensions)
- inputs: BOOT button; PWR button (power latch); RST button; capacitive touch; IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header; SH1.0 CR2032 RTC battery header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); IPEX antenna connector

## Confidence

high - Schematic read: U5 ESP32-C5HR8 (8 MB in-package PSRAM, product page confirms 8 MB PSRAM), U9 XM25QH128D 16 MB flash, U13 ES8311, U11 NS4150B, U12 TCA9554PWR, U4 BQ27220, U1 ETA6098. Touch IC sits on the LCD FPC: CST816T from product page (xiaozhi drives it as CST816S). Mic part unlabeled; speaker spec not given. Docs mention an RGB LED not identified on the schematic.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 8 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 7 with console checks, 2 with a golden recorded from the emulator; they reached 5 of 9 modelled parts, not eta6098, ns4150b, pcf85063a, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
