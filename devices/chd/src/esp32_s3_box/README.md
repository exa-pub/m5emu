# CHD ESP32-S3-BOX (虫洞)

ESP32-S3 box with a 2.8" 320x240 TFT LCD (ST7789, SPI) or a 3.5" ST7796, touch, ES8311 + ES7210
with two microphones, a camera, a battery and an optional ML307 4G module. Despite the name it
does not have the pinout of Espressif's ESP32-S3-BOX-3. Known from the board code and the vendor's
README in xiaozhi; no product page, schematic or listing.

Emulated as `--device chd-esp32-s3-box` (2.8" ST7789) and `--device chd-esp32-s3-box-lcd35`
(3.5" ST7796) ([mod.rs](mod.rs), [device.toml](device.toml)): the panel, the FT5x06 touch panel,
the ES8311 with its amplifier, the ES7210 and BOOT. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1, 2 cores at 240 MHz; 16 MB flash, 8 MB PSRAM per the README
  (config.json keeps xiaozhi's default, octal PSRAM)
- Display: 2.8" 320x240 TFT LCD (ST7789, SPI); touch FT6336 (FocalTech, FT5x06 driver) or GT911
  (Goodix), auto-detected on the codec I2C bus
- Audio: ES8311 + ES7210; mics: 2 x analog MEMS; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)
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

- [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/chd/chd-esp32s3-box/README.md)
  and [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/chd/chd-esp32s3-box)
  (builds chd-esp32s3-box and chd-esp32s3-box-lcd35); its
  [pull request](https://github.com/78/xiaozhi-esp32/pull/2270)

## Looks

- inputs: BOOT (GPIO 0: click, double-click toggles AEC, 5 clicks); an extra key (GPIO 1);
  capacitive touch screen (swipe gestures)
- battery: LiPo (README); battery ADC on ADC1_CH0

## Known discrepancies

- The camera's sensor is not named, so the camera port is left empty (the images report no
  camera).
- The touch controller is taken to be the FT5x06 the images try first.
- The 4G edition (an ML307) and the battery are not modelled.
- Unverified: the amplifier, speaker, microphones, charger, camera sensor, the battery ADC pin and
  the 3.5" panel.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
