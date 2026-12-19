# Kevin Box 1

An ESP32-S3 xiaozhi box with a 128x64 OLED (SSD1306, I2C), an ES8311 + ES7210 pair and an ML307
4G module; known from the board code of a xiaozhi fork only (no vendor page found). Unlike the
[Box 2](../box_2) it has no PMIC.

Emulated as `--device kevin-box-1` ([mod.rs](mod.rs), [device.toml](device.toml)): the SSD1306,
the ES8311 with its amplifier enable and the ES7210, the WS2812, BOOT and volume keys. Firmware:
[firmware.toml](firmware.toml) (xiaozhi v1.9.4 is the last release with the board).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- sources: [Freenove xiaozhi fork kevin-box-1](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/kevin-box-1)
  ([kevin_box_board.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/kevin-box-1/kevin_box_board.cc))

## Looks

- inputs: BOOT (GPIO 0, push-to-talk); volume up (GPIO 6); volume down (GPIO 7)

## Known discrepancies

- The ML307 is not modelled, so the firmware never gets a network.
- The OLED is taken to be mounted half a turn from its controller's scan (xiaozhi drives it
  unmirrored, as on the Box 2).
- The amplifier and microphones are not named.
- The looks are a guess; the memory sizes are xiaozhi's defaults (octal PSRAM, >=16 MB flash).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 4 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
