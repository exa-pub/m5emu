# Waveshare ESP32-C6-Touch-AMOLED-1.32

ESP32-C6 board with a 1.32" 466x466 AMOLED (CO5300, QSPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-c6-touch-amoled-1.32` (fit poor). Emulated as `--device esp32-c6-touch-amoled-1.32` ([mod.rs](mod.rs),
[device.toml](device.toml)): the CO5300 AMOLED on quad SPI, the CST820, the ES8311 with the
NS4150B, BOOT and PWR, the power latch. Proven with Waveshare's factory firmware (its backlight
test) and xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: the glass is taken to be mounted half a turn (xiaozhi and the factory image
draw with MADCTL C0h) and the CO5300 to scan 478 × 466, as on the ESP32-S3 sibling; the latch
does not cut the supply; the battery voltage is not modelled.

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.32" 466x466 AMOLED (CO5300, QSPI); touch CST820
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

Other parts: W25Q128JVSIQ (16 MB SPI flash)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-touch-amoled-1.32.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.32
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-1.32/ESP32-C6-Touch-AMOLED-1.32-Schematic.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-1.32)
- firmware: [ESP-IDF BSP waveshare/esp32_c6_touch_amoled_1_32](https://components.espressif.com/components/waveshare/esp32_c6_touch_amoled_1_32)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-1.32)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.32/Resources-And-Documents)

## Looks

- bare round module, no case (same outline as the ESP32-S3-Touch-AMOLED-1.32: glass dia. 36.4 mm, active dia. 33.75 mm, about 10 mm thick, estimate); [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.32#dimensions)
- inputs: BOOT button (GPIO9); PWR button (GPIO1); capacitive touch CST820 (Hynitron)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Confidence

high - Schematic read (U8 ES8311, U7 NS4150B, U3 ETA6098, U6 W25Q128JVSIQ). Display and touch ICs sit on the panel FPC, so CO5300/CST820 come from the wiki; xiaozhi drives the panel with its SH8601 driver and does not init touch. Mic part unlabeled. No IMU, RTC or SD on the schematic.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 5 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
