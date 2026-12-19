# LILYGO T-Display-S3 AMOLED

`t-display-s3-amoled` and `t-display-s3-amoled-touch`: an ESP32-S3R8 with 16 MB of flash and a
1.91" 240 × 536 AMOLED on an RM67162 over quad SPI, two keys (one on the touch version, whose
IO21 carries the CST816T's interrupt), a green LED, a STEMMA QT port and a battery connector.

- Product page: <https://www.lilygo.cc/products/t-display-s3-amoled>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from LilyGO's factory example, pinout picture and
  the LilyGo-AMOLED-Series board table)

Emulated: the LilyGo-AMOLED-Series factory (20261111) tells the two versions apart by the
CST816T and draws its watch face on the RM67162; the repository's first factory example shows
its colour bars and LVGL UI. Guesses: the LED on IO38 (which the library calls the PMIC
enable) lights while high and does not switch the AMOLED's supply.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3R8](../../../../crates/soc/esp32s3) | |
| display | [RM67162](../../../../crates/chips/src/display/rm67162) | QSPI |
| touch | [CST816T](../../../../crates/chips/src/touch/cst816) (touch version) | I2C 0x15 on IO3/IO2 |

## Links

- [T-Display-S3-AMOLED](https://github.com/Xinyuan-LilyGO/T-Display-S3-AMOLED) (non-touch: examples,
  schematic, 3D files), [LilyGo-AMOLED-Series](https://github.com/Xinyuan-LilyGO/LilyGo-AMOLED-Series)
  (both versions, the factory images)

## Looks

About 62 × 26 mm (the T-Display layout), black; the AMOLED over nearly the whole face, held in
landscape with the USB-C at the right end, BOOT on the top edge and IO21 on the bottom edge.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
