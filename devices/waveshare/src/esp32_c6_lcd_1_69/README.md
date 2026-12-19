# Waveshare ESP32-C6-LCD-1.69

Emulated as `esp32-c6-lcd-1.69`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.69" 240x280 IPS LCD (ST7789V2, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (unlabeled); duplex full, echo reference
  codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSIQ (16 MB SPI flash)

## Links

- product: https://www.waveshare.com/esp32-c6-lcd-1.69.htm
- wiki: https://www.waveshare.com/wiki/ESP32-C6-LCD-1.69
- wiki: https://docs.waveshare.com/ESP32-C6-LCD-1.69
- schematic: https://files.waveshare.com/wiki/ESP32-C6-LCD-1.69/ESP32-C6-LCD-1.69-Schematic.pdf
- firmware: [Waveshare demo package (ESP-IDF/Arduino)](https://files.waveshare.com/wiki/ESP32-C6-LCD-1.69/ESP32-C6-LCD-1.69-Demo.zip)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-lcd-1.69)

## Looks

- bare module, no case: visible 32.63 x 27.97 mm, board 37.12 x 30.00 mm, 4 holes on 29 x 26 mm;
  RST/BOOT/PWR on the top edge, USB-C bottom; [dimensions](https://docs.waveshare.com/ESP32-C6-LCD-1.69#dimensions)
- inputs: BOOT button; PWR button (GPIO18); RST button; IMU QMI8658A (QST)
- speaker: spec not given
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); onboard antenna

## Known discrepancies

- The QMI8658 is taken at 0x6B (SA0 high, as on Waveshare's other boards); the amplifier as always
  on; the board as on USB whatever GPIO15 says; the cell as 3.9 V.
- The factory test's Wi-Fi test joins an access point named WSTEST; given one
  (`--wifi ssid=WSTEST,psk=waveshare0755`) the C6's connection stalls and the UI stops (not
  investigated).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 8 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 8 with console checks, 2 with a golden (recorded here); they reached 4 of 6 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
