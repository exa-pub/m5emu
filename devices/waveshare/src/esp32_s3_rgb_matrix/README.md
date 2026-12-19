# Waveshare ESP32-S3-RGB-Matrix

ESP32-S3 HUB75 driver board behind a 64 × 64 LED panel (FM6126A shift drivers, 1/32 scan); audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-rgb-matrix` (fit ideal). Emulated as `--device esp32-s3-rgb-matrix`
([mod.rs](mod.rs), [device.toml](device.toml)): the panel ([hub75.rs](../../../../crates/chips/src/display/hub75.rs))
fed by LCD_CAM's endless i80 stream from a GDMA ring ([dma.rs](../../../../crates/soc/esp32s3/src/bus/dma.rs)),
the octal flash in OPI mode, the codecs, the sensors, the microSD card and BOOT. Proven with the
factory test, Waveshare's xiaozhi 2.1.0 and xiaozhi v2.6.0; the WLED images boot with a dark panel,
as on a fresh board: WLED drives it only after LED settings are saved in its web UI.

Known discrepancies: the panel is shown as one refresh's light per LED against its row's whole
time, in sRGB, 25 times a second; the FM6126A's registers do not change the picture (guess); the
flash part (MXIC C2 80 39) is a guess; GDMA interrupts of the stream come up to 512 clocks late;
the SHTC3 (0x70) and QMI8658 (0x6b) addresses are their datasheets'.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-2-N32R16V, 2 cores at 240 MHz; 32 MB octal flash, 16 MB octal PSRAM
- Display: 64x64 HUB75 LED panel (FM6126A, per xiaozhi config; external panel)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [FM6126A](../../../../crates/chips/src/display/fm6126a) | HUB75 |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: TF-07F (microSD (TF) slot)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-rgb-matrix.htm
- wiki: https://docs.waveshare.com/ESP32-S3-RGB-Matrix
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-S3-RGB-Matrix/main/hardware/schematics/ESP32-S3-RGB-Matrix-Schematics.pdf
- firmware: [Waveshare demos](https://github.com/waveshareteam/ESP32-S3-RGB-Matrix), [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-rgb-matrix), [esp-hub75](https://github.com/esphome-libs/esp-hub75)

## Looks

- [dimensions](https://docs.waveshare.com/ESP32-S3-RGB-Matrix#dimensions); drawn as the panel's front, BOOT below
- ports: HUB75 output; 5 V outputs for up to six 64x64 panels

## Confidence

high - Schematic read. A driver board for external panels (64x64, 64x32, 80x40, 96x48).

## Known discrepancies

- The octal flash's part (C2 80 39) is a guess.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 5 with console checks, 4 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
