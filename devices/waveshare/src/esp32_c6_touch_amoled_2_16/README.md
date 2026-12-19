# Waveshare ESP32-C6-Touch-AMOLED-2.16

ESP32-C6 board with a 2.16" 480x480 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-touch-amoled-2.16` (fit poor). Emulated as `--device esp32-c6-touch-amoled-2.16` ([mod.rs](mod.rs),
[device.toml](device.toml)): the CO5300 AMOLED and the microSD card on one SPI bus, the CST9220,
the AXP2101 (its ALDO2 the amplifier's enable, ALDO3 the AMOLED's reset), the ES8311 with the
NS4150B, the ES7210, the PCF85063A, the QMI8658, BOOT and KEY. Proven with xiaozhi v2.6.0 (Wi-Fi
setup screen; BOOT starts the audio test); Waveshare publishes no factory image.

Known discrepancies: the glass is taken to be a quarter turn from the CO5300's scan, as on the
ESP32-S3 sibling, whose factory image is upright with xiaozhi's MADCTL A0h; the CO5300's 480
gates are a guess.

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 2.16" 480x480 AMOLED (CO5300, QSPI); touch CST9220 (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST9220](../../../../crates/chips/src/touch/cst9220) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| touch (alt) | [CST9217](../../../../crates/chips/src/touch/cst9217) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-touch-amoled-2.16.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.16
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-2.16/ESP32-C6-Touch-AMOLED-2.16-Schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-2.16)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-2.16)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.16/Resources-And-Documents)

## Looks

- white injection-moulded cube case 46 x 46 x 22.5 mm (R5.8 corners); top edge: 3 round buttons on 10 mm pitch (back label left to right: +/KEY, PWR, BOOT/-); left side: microSD slot and mic hole; bottom: USB-C (8.6 mm from the front) and a mic hole; back: 4 screws on 37 x 34 mm; 38.99 x 38.99 mm AMOLED window (glass 43.3 mm); [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.16#dimensions)
- inputs: BOOT button (GPIO9); PWR button (AXP2101); KEY button; capacitive touch CST9220 (driven by the CST9217 driver); IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header (1000 mAh battery in the battery version)
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); IPEX1 connector for external antenna (resistor re-solder)

## Confidence

high - Schematic read: U9 ES8311, U7 ES7210, U8 NS4150B, AXP2101, U6 PCF85063ATL, U5 QMI8658, U3 XM25QH128DHIQT, SD slot, MIC1+MIC2. Wiki: CO5300 + CST9220 (census hint SH8601 is xiaozhi's driver name). Speaker spec not given (2-pin pads).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 5 of 9 modelled parts, not ns4150b, pcf85063a, qmi8658, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
