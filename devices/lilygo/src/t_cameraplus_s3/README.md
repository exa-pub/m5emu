# LILYGO T-CameraPlus-S3 (V1.0-V1.2)

ESP32-S3 camera board with a 1.3" 240x240 TFT LCD (ST7789V, SPI) and CST816 touch; audio:
MAX98357A; camera: OV2640 (OV5640 option sold). V1.2 (2025-04) swaps the microphone for an
MP34DT05-A (PDM) and has its own xiaozhi build.

Emulated as `--device t-cameraplus-s3` (V1.0-V1.1) and `--device t-cameraplus-s3-v1.2`
([mod.rs](mod.rs), [device.toml](device.toml)), firmware in [firmware.toml](firmware.toml): panel,
touch, charger, camera, microSD, amplifier and microphone, BOOT and KEY1.

xiaozhi v2.6.0 never enables its I2S channels, on the board as here, so it plays no prompt:
xiaozhi's PR #1748 moved `i2s_channel_enable` out of `AudioCodec::Start` into each codec, and the
board's own `Tcamerapluss3AudioCodec` (whose `EnableInput`/`EnableOutput` only record the state)
was not given it ([v2.6.0 source](https://github.com/78/xiaozhi-esp32/blob/v2.6.0/main/boards/lilygo/t-cameraplus-s3/tcamerapluss3_audio_codec.cc)).

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (per the LilyGO shop), 2 cores at 240 MHz; 16 MB flash, 8 MB
  PSRAM, quad in xiaozhi (`CONFIG_SPIRAM_MODE_QUAD`), against the octal R8 part name
- Display: 1.3" 240x240 TFT LCD (ST7789V, SPI); touch CST816 (README: CST816S; example named
  CST816D)
- Audio: MAX98357A; mics: 1 x MSM261S4030H0R; duplex full, echo reference software-only
- Camera: OV2640 (OV5640 option sold)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [SY6970](../../../../crates/chips/src/power/sy6970) | I2C |

Other parts: AP1511B (IR-cut filter driver); microSD slot (SD card)

## Links

- product: https://lilygo.cc/products/t-camera-plus-s3
- wiki, examples and the factory binaries: https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3
- datasheet: https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3/tree/main/information
- [xiaozhi board lilygo/t-cameraplus-s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-cameraplus-s3)
  (builds lilygo-t-cameraplus-s3, -v1.2)

## Looks

- 3D: [PCB STEP V1.0-V1.1 and V1.2](https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3/tree/arduino-esp32-libs_V2.0.14/structure)
- inputs: BOOT (GPIO 0), KEY1, the touch screen
- battery: LiPo connector (capacity not stated)

## Known discrepancies

- The MAX98357A's SD_MODE strap is taken to play the mix of both slots.
- On V1.2 the microphone and the amplifier are taken to be off unless GPIO 18 is driven low
  (xiaozhi drives it low).
- The MSM261S4030H0R is taken to answer in the left slot.
- The AP1511B IR-cut filter and the battery connector's NTC are not modelled.
- The looks are estimated from photos.
- The PSRAM is modelled as quad (`chip.psram`): every image for the board carries only ESP-IDF's
  quad driver, against the shop's ESP32-S3R8.
- Unknown: the battery's capacity, the kit's speaker, the panel's maker.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 5 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 4 with a golden (recorded here); they reached 7 of 7 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 5 unit tests.
- E1: 1 guess marked in the code.
