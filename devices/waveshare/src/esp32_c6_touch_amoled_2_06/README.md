# Waveshare ESP32-C6-Touch-AMOLED-2.06

ESP32-C6 board with a 2.06" 410x502 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-touch-amoled-2.06` (fit poor). Emulated as `--device esp32-c6-touch-amoled-2.06` ([mod.rs](mod.rs),
[device.toml](device.toml)): the CO5300 AMOLED on quad SPI, the FT3168, the AXP2101, the ES8311
with the NS4150B, the ES7210, the PCF85063A, the QMI8658, BOOT and PWR. Proven with Waveshare's
factory firmware (its launcher) and xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio
test).

Known discrepancies: the AXP2101's start-up programming (ALDO1..3 on, as on the S3 sibling) and
the QMI8658's address are guesses; places of the keys and ports are estimates.

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 2.06" 410x502 AMOLED (CO5300, QSPI); touch FT3168 (FocalTech)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-touch-amoled-2.06.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.06
- schematic: https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-2.06/blob/main/Schematic/ESP32-C6-Touch-AMOLED-2.06-Schematic-V1.0.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-2.06)
- firmware: [ESP-IDF BSP waveshare/esp32_c6_touch_amoled_2_06](https://components.espressif.com/components/waveshare/esp32_c6_touch_amoled_2_06)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-2.06)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.06/Resources-And-Documents)

## Looks

- black watch case 42.0 x 50.8 x 12.9 mm (13.6 with buttons), visible 33.09 x 40.51 mm, R9.2 screen corners; right edge: BOOT (top), USB-C (middle), PWR (bottom) and two mic holes; 22 mm strap lugs, strap 250 mm; [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-2.06#dimensions)
- inputs: BOOT button (GPIO9); PWR button (AXP2101); capacitive touch FT3168; IMU QMI8658C (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Confidence

high - Schematic V1.0 read: U1 ES8311, U8 ES7210, U4 NS4150B, AXP2101, U6 PCF85063ATL, U5 QMI8658C, U3 XM25QH128DHIQT, MIC1+MIC2. Wiki: CO5300 + FT3168 (census hint said SH8601: that is xiaozhi's driver name). No SD slot, no IO expander. Speaker spec not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden recorded from the emulator; they reached 5 of 8 modelled parts, not ns4150b, pcf85063a, qmi8658 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
