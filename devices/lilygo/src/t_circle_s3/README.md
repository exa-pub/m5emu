# LILYGO T-Circle-S3

ESP32-S3 board with a 0.75" 160x160 TFT LCD (GC9D01N, SPI) display; audio: MAX98357A. 2 variants below.

`t-circle-s3` (V1.0) and `t-circle-s3-v1.1`: parts on pins and wiring in [mod.rs](mod.rs), the
description and looks in [device.toml](device.toml).

Emulated: the Original_Test V1.0.1 reads the CST816D's ID, follows touches through its tests and
fades the backlight; xiaozhi v2.6.0 (V1.1) boots to its WiFi configuration screen and plays its
prompt through the MAX98357A. Not modelled: the APA102 LED (two-wire, no model).

## Common to all variants

- SoC: ESP32-S3, in ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 0.75" 160x160 TFT LCD (GC9D01N, SPI); touch CST816D

## Variants

### V1.0 (I2S MSM261 mic)

- Audio: MAX98357A; mics: 1 x MSM261S4030H0R; duplex full, echo reference software-only

### V1.1 (PDM mic)

- Audio: MAX98357A; mics: 1 x MP34DT05-A; duplex full, echo reference software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |  |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S | V1.0 |
| display | [GC9D01N](../../../../crates/chips/src/display/gc9d01n) | SPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |  |
| mic | [MP34DT05-A](../../../../crates/chips/src/audio/mp34dt05_a) | PDM | V1.1 |

Other parts: APA102 (2020) (RGB LED)

## Links

- product: https://lilygo.cc/products/t-circle-s3
- wiki: https://github.com/Xinyuan-LilyGO/T-Circle-S3
- datasheet: https://github.com/Xinyuan-LilyGO/T-Circle-S3/tree/main/information
- firmware: [LilyGO examples + factory Original_Test binaries](https://github.com/Xinyuan-LilyGO/T-Circle-S3)
- firmware: [xiaozhi board lilygo/t-circle-s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-circle-s3)
- firmware: [xiaozhi board lilygo/t-circle-s3-v11](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-circle-s3-v11)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- V1.0 (I2S MSM261 mic): inputs: BOOT button (GPIO0); capacitive touch (CST816D)
- V1.1 (PDM mic): inputs: BOOT button (GPIO0); capacitive touch (CST816D)

## Confidence

V1.0 (I2S MSM261 mic): high - Mic from the LilyGO README (V1.0 2024-08). Speaker rating unknown. The 'reference' claim in xiaozhi is not a real loopback (inferred from code: stereo I2S RX of a single mic).; V1.1 (PDM mic): high - Mic and pins from the LilyGO README and xiaozhi V1.1 README. Speaker rating unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 5 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 4 with console checks, 4 with a golden recorded from the emulator; they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
