# Waveshare ESP32-C6-Touch-LCD-1.83

ESP32-C6 board with a 1.83" 240x284 IPS LCD (ST7789P, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-touch-lcd-1.83` (fit poor).

`esp32-c6-touch-lcd-1.83`: parts on pins and wiring in [mod.rs](mod.rs), the description and
looks in [device.toml](device.toml). Emulated: the factory firmware (esp-brookesia's launcher with
the AXP2101's battery) and xiaozhi v2.6.0 (its configuration access point).

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.83" 240x284 IPS LCD (ST7789P, SPI); touch CST816D
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSIQ (16 MB SPI flash); TF card slot (microSD over SPI (shared with LCD bus))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-touch-lcd-1.83.htm
- wiki: https://www.waveshare.com/wiki/ESP32-C6-Touch-LCD-1.83
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-LCD-1.83
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-LCD-1.83/ESP32-C6-Touch-LCD-1.83_Rev1.2.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-LCD-1.83)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-lcd-1.83)

## Looks

- black watch-style case 37.2 x 44.2 x 19.0 mm (17.7 body), visible 29.9 x 35.3 mm; right edge: BOOT (top), USB-C (middle), PWR (bottom); back: 4 screws on 26.4 x 33.0 mm; [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-LCD-1.83#dimensions)
- inputs: BOOT button; PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658C (QST)
- battery: 1.2 mm 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); onboard chip antenna

## Confidence

high - Schematic Rev1.2 read: U1 ESP32-C6, U2 W25Q128JVSIQ, U9 ES8311, U12 ES7210 (0x40), U13 NS4150B, U5 QMI8658C, U6 PCF85063ATL, AXP2101. Second mic has no designator. Display/touch controllers from docs (on FPC; xiaozhi drives CST816D as CST816S). Speaker spec not given.

## Known discrepancies

- The AXP2101 starts ALDO1 as on the S3 version (a guess carried over); the PWR key on GPIO18 is
  taken as active low (xiaozhi treats it as an ordinary button); the I2C addresses are the S3
  version's.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
