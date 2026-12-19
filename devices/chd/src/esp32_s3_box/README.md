# CHD ESP32-S3-BOX (虫洞)

ESP32-S3 board with a 2.8" 320x240 TFT LCD (ST7789, SPI) display; audio: ES8311 + ES7210; camera: yes, sensor unnamed.

Research records: `chd-esp32s3-box` (fit good). Emulated as `--device chd-esp32-s3-box` (2.8" ST7789) and `--device chd-esp32-s3-box-lcd35`
(3.5" ST7796) ([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the FT5x06 touch panel,
the ES8311 with its amplifier, the ES7210 and BOOT. Proven with xiaozhi v2.6.0's two builds (Wi-Fi
setup screen; BOOT starts the audio test).

Known discrepancies: the camera's sensor is not named, so the camera port is left empty (the
images report no camera); the touch controller is taken to be the FT5x06 the images try first;
the 4G edition (an ML307) and the battery are not modelled.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (16 MB flash, 8 MB PSRAM per README), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM. README states ESP32-S3-WROOM-1, 16 MB flash, 8 MB PSRAM (N16R8-class); config.json leaves xiaozhi defaults (octal PSRAM).
- Display: 2.8" 320x240 TFT LCD (ST7789, SPI); touch FT6336 (FocalTech, FT5x06 driver) or GT911 (Goodix), auto-detected on the codec I2C bus
- Audio: ES8311 + ES7210; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| touch (alt) | [FT5x06](../../../../crates/chips/src/touch/ft5x06) | I2C |
| touch (alt) | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://github.com/78/xiaozhi-esp32/blob/main/main/boards/chd/chd-esp32s3-box/README.md
- firmware: [xiaozhi board chd-esp32s3-box (builds chd-esp32s3-box, chd-esp32s3-box-lcd35)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/chd/chd-esp32s3-box)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2270)

## Looks (from the research only)

- inputs: BOOT button (GPIO0: click, double-click toggles AEC, 5-click); extra button (GPIO1); capacitive touch screen (swipe gestures)
- battery: LiPo (README); battery ADC on ADC1_CH0

## Confidence

medium - Board code plus the vendor-written upstream README (WROOM-1 16 MB/8 MB, 2.8" 320x240 ST7789, ES8311 + ES7210 dual mic, device AEC, battery, ML307). No product page, schematic or listing found. Unverified: amp, speaker, mics, charger, camera sensor, battery ADC pin, the 3.5" panel. Despite the name it is not Espressif's ESP32-S3-BOX-3 pinout.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
