# Movecall Moji 2.0

ESP32-C5 board with a 1.5" 360x360 IPS LCD (ST77916, QSPI) display; audio: ES8311.

Research records: `movecall-moji2-esp32c5` (fit poor). Emulated as `--device movecall-moji2` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST77916 on quad SPI, the ES8311, the WS2812, the BOOT key and the battery's divider. Proven with
xiaozhi v2.6.0: Wi-Fi setup screen, and BOOT starts the audio test. Bringing it up gave the C5
model the pads that carry GP-SPI2's chip selects (high between transactions, as on the S3).

Known discrepancies: the flash and PSRAM sizes are not published (16 MB and 8 MB assumed); the
amplifier is unnamed and taken as switched by the PA line; the slide switch and the charger are
not modelled; the shell's size and the places are estimates.

## Summary

- SoC: ESP32-C5, 1 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 1.5" 360x360 IPS LCD (ST77916, QSPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |

Other parts: status LED (GPIO10 behind light guide)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/movecall/moji2
- firmware: [xiaozhi board movecall/moji2-esp32c5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/moji2-esp32c5)
- sources: [xiaozhi-esp32: moji2-esp32c5/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji2-esp32c5/config.json), [xiaozhi-esp32: moji2-esp32c5/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji2-esp32c5/README.md)

## Looks

- case: desktop robot, matte white shell with a light guide, 46.3 x 46.3 mm acrylic front, 18 mm feet ([OSHWHub](https://oshwhub.com/movecall/moji2)); overall size not published
- front: 1.5" 360x360 round IPS (QSPI); side: slide power switch; USB-C (charge/flash); BOOT on the board; 2828 4 ohm 3 W speaker
- battery 500 mAh per the text, 602040 550 mAh per the BOM; mainboard 21 x 33.5 mm
- inputs: BOOT button GPIO28; side slide power switch
- battery: 1S Li-ion, 602040 550 mAh in BOM (text says 500 mAh)

## Confidence

medium - OSHWHub page confirms ESP32-C5, 1.5in 360x360 QSPI IPS, ES8311, battery, switch; controller ST77916 from code; quad PSRAM from CONFIG_SPIRAM_MODE_QUAD but module, PSRAM and flash sizes not stated (no flash override, so the xiaozhi 16 MB default applies); mic and amp parts not named.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
