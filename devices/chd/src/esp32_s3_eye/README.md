# CHD ESP32-S3-EYE (虫洞)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311; camera: yes, sensor unnamed.

Research records: `chd-esp32s3-eye` (fit good). Emulated as `--device chd-esp32s3-eye` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the camera on the shared I2C bus, the BOOT key.
Proven with xiaozhi v2.6.0 (`chd-esp32s3-eye`): it detects the camera, takes its first frame and
boots to the Wi-Fi configuration screen.

Known discrepancies: the camera sensor is not named; it is taken to be the OV2640 of Espressif's
ESP32-S3-EYE, whose display and camera pins this board repeats one for one. Amplifier and
microphone are not named; the looks are a guess (nothing about the hardware is published),
memory sizes are xiaozhi's defaults.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (README; flash/PSRAM variant not stated), 2 cores at 240 MHz; flash size unknown, PSRAM unknown. README names ESP32-S3-WROOM-1 without the N/R suffix; config.json leaves xiaozhi defaults (16 MB flash, octal PSRAM). Camera frame buffer is in PSRAM.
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

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/blob/main/main/boards/chd/chd-esp32s3-eye/README.md
- firmware: [xiaozhi board chd-esp32s3-eye](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/chd/chd-esp32s3-eye)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2270)

## Looks (from the research only)

- inputs: BOOT button (GPIO0)

## Confidence

low - Board code plus a one-line upstream README (WROOM-1, 1.54" screen). Memory sizes, camera sensor, mic, amp, power unverified. Not Espressif's ESP32-S3-EYE pinout (that board has no speaker codec).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
