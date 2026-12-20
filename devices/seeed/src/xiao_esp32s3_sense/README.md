# Seeed Studio XIAO ESP32-S3 / XIAO ESP32-S3 Sense

`xiao-esp32s3-sense` (OV5640, current), `xiao-esp32s3-sense-ov3660`, `xiao-esp32s3-sense-ov2640`
(first units) and `xiao-esp32s3` (the module alone): the thumb-sized ESP32-S3R8 module (8 MB
flash, 8 MB octal PSRAM), and with the Sense board on its B2B connector a DVP camera, a PDM
microphone and a microSD slot.

Emulated as these four ids ([mod.rs](mod.rs), [device.toml](device.toml)): the module, and with
the Sense board the camera, the microphone and the microSD. Pins from the wiki's pin map and
esp32-camera's `CAMERA_MODEL_XIAO_ESP32S3`. Firmware: [firmware.toml](firmware.toml).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3R8](../../../../crates/soc/esp32s3) | |
| camera | [OV5640](../../../../crates/chips/src/camera/ov5640), [OV3660](../../../../crates/chips/src/camera/ov3660) or [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP, SCCB on G40/G39 |
| mic | MSM261D3526H1CPM, as the [PDM microphone](../../../../crates/chips/src/audio/pdm_mic) | PDM, clock G42, data G41 |
| storage | [microSD](../../../../crates/chips/src/storage/sdcard) | SPI, CS G21 |

The user LED is on G21 as well (lit while low).

## Links

- [Seeed wiki: getting started](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/),
  [camera usage](https://wiki.seeedstudio.com/xiao_esp32s3_camera_usage/),
  [microphone usage](https://wiki.seeedstudio.com/xiao_esp32s3_sense_mic/)
- [SSCMA-Micro](https://github.com/Seeed-Studio/SSCMA-Micro) (the AT protocol),
  [SenseCraft Web Toolkit](https://github.com/Seeed-Studio/SenseCraft-Web-Toolkit) (the flasher)
- [esp32-camera](https://github.com/espressif/esp32-camera)

## Looks

21 × 17.8 mm, 15 mm high with the Sense board (wiki); the camera module on top, USB-C at one
end, the microSD slot at the other, castellated pins down the long sides.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 4 of 4 devices ([firmware.toml](firmware.toml)), 4 with console checks, 0 with a golden (recorded here); they reached 3 of 4 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
