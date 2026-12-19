# CHD ESP32-S3-EYE (虫洞)

ESP32-S3 camera board with a 1.54" 240x240 TFT LCD (ST7789, SPI), a camera and an ES8311 codec.
Known from the board code and a one-line README in xiaozhi; nothing else about the hardware is
published. Its display and camera pins repeat Espressif's ESP32-S3-EYE one for one, but it is not
that board (which has no speaker codec).

Emulated as `--device chd-esp32s3-eye` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the camera on the shared I2C bus, the BOOT key.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (no N/R suffix stated), 2 cores at 240 MHz; flash size
  unknown, PSRAM unknown (config.json keeps xiaozhi's defaults, 16 MB flash and octal PSRAM; the
  camera's frame buffer is in PSRAM)
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) (assumed) | DVP + SCCB |

## Links

- [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/chd/chd-esp32s3-eye/README.md)
  and [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/chd/chd-esp32s3-eye);
  its [pull request](https://github.com/78/xiaozhi-esp32/pull/2270)

## Looks

- inputs: BOOT (GPIO 0)

## Known discrepancies

- The camera sensor is not named; it is taken to be the OV2640 of Espressif's ESP32-S3-EYE.
- Amplifier and microphone are not named; the power circuit is unknown.
- The looks are a guess; the memory sizes are xiaozhi's defaults.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
