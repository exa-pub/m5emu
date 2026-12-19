# Waveshare ESP32-S3-Touch-AMOLED-1.32

Emulated as `esp32-s3-touch-amoled-1.32`. Parts on pins and wiring: [mod.rs](mod.rs); description
and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml). The board
has no IMU, RTC or SD slot. The CO5300 and CST820 are named by the wiki (panel FPC).

## Summary

- SoC: ESP32-S3-PICO-1-N8R8, in ESP32-S3-PICO-1-N8R8 (SiP), 2 cores at 240 MHz; 8 MB flash, 8 MB
  octal PSRAM (octal by Espressif's ordering code, not on the schematic)
- Display: 1.32" 466x466 AMOLED (CO5300, QSPI); touch CST820 (Hynitron)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

## Links

- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.32.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.32
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.32/ESP32-S3-Touch-AMOLED-1.32-Schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.32)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_1_32](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_1_32)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.32)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.32/Resources-And-Documents)

## Looks

- bare round module, no case: glass dia. 36.4 mm, active dia. 33.75 mm, board dia. 36.5 mm, 10 mm
  thick; BOOT/PWR on the upper right edge, USB-C on the left; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.32#dimensions)
- inputs: BOOT button (GPIO0); PWR button (GPIO17); capacitive touch CST820
- battery: MX1.25 2-pin 3.7 V Li-po header

## Known discrepancies

- The glass is taken to be mounted half a turn (both images draw with MADCTL C0h) and the CO5300 to
  scan 478 x 466, so that its mirrors turn the picture within the glass.
- The battery voltage reads 0 (its ADC divider is not modelled), and the latch does not cut the
  supply.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 3 of 5 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
