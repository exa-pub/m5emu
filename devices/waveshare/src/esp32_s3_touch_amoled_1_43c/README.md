# Waveshare ESP32-S3-Touch-AMOLED-1.43C

ESP32-S3 board with a 1.43" 466x466 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-amoled-1.43c` (fit ideal). Emulated as `--device esp32-s3-touch-amoled-1.43c` ([mod.rs](mod.rs),
[device.toml](device.toml)): the CO5300 AMOLED on quad SPI, the CST820, the ES8311 with the
NS4150B, the ES7210, the LED and BOOT. Proven with Waveshare's factory firmware (its launcher; a
tap opens Touch Test) and xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: both images turn their picture half a turn (MADCTL C0h, a column gap of 8)
and the CO5300 is taken to scan 466 gates on this glass; the touch panel is taken to be turned as
well (the factory image turns its coordinates); the PWR key's IC and the battery are not
modelled.

## Summary

- SoC: ESP32-S3-PICO-1-N8R8, in ESP32-S3-PICO-1-N8R8 (SiP), 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 1.43" 466x466 AMOLED (CO5300, QSPI); touch CST820 (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

Other parts: ECJ23001-4FCBD6 (single-button power on/off controller (BAT/OUT/KEY pins))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.43c.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.43C
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.43C/blob/main/hardware/schematic/ESP32-S3-Touch-AMOLED-1.43C-Schematic.pdf
- firmware: [Waveshare demos and factory firmware](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.43C)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.43c)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.43C/Resources-And-Documents)

## Looks

- black round case dia. 50.2 mm (bezel dia. 48), 14.5 mm thick, visible dia. 36.55 mm; side: 2 buttons, mic holes and USB-C at the bottom; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.43C#dimensions)
- mechanical: [PDF](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.43C/blob/main/hardware/mechanical/ESP32-S3-Touch-AMOLED-1.43C-Drawing-20260309.pdf), [DXF](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.43C/blob/main/hardware/mechanical/ESP32-S3-Touch-AMOLED-1.43C-Drawing-20260309.dxf)
- inputs: BOOT button (GPIO0); PWR button (via power-key IC U8); capacitive touch CST820; LED (GPIO5)
- battery: MX1.25 2-pin 3.7 V Li-po header (wiki; schematic footprint PH1.25)

## Confidence

high - Schematic read: U1 ESP32-S3-PICO-1-N8R8, U2 ES8311, U9 ES7210, U3 NS4150B, U5 ETA6098, U6 TPS63020DSJR, U4 RT9193-33PB, U8 ECJ23001-4FCBD6 (maker unknown), MIC1+MIC2. CO5300/CST820 from wiki (census hint SH8601 is xiaozhi's driver name). PSRAM type octal from the ordering code. No IMU, RTC or SD. Speaker spec not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden recorded from the emulator; they reached 4 of 6 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
