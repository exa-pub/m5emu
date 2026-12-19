# Kevin Box 1

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C) display; audio: ES8311 + ES7210.

Research records: `fork-kevin-box-1` (fit partial). Emulated as `--device kevin-box-1` ([mod.rs](mod.rs), [device.toml](device.toml)): the
SSD1306, the ES8311 with its amplifier enable and the ES7210, the WS2812, BOOT and volume keys.
Proven with xiaozhi v1.9.4 (`kevin-box-1`, the last release with the board): it starts its
codecs and waits for its 4G module, showing that it is detecting it; volume + raises the volume.

Known discrepancies: the ML307 is not modelled, so the firmware never gets a network. The OLED
is taken to be mounted half a turn from its controller's scan (xiaozhi drives it unmirrored, as
on the Box 2); amplifier and microphones are not named; the looks are a guess, memory sizes are
xiaozhi's defaults.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [Freenove xiaozhi fork kevin-box-1](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/kevin-box-1)
- sources: [xiaozhi-esp32: kevin-box-1/kevin_box_board.cc](https://github.com/Freenove/xiaozhi-esp32/blob/main/main/boards/kevin-box-1/kevin_box_board.cc)

## Looks (from the research only)

- inputs: BOOT button GPIO0 (push-to-talk); volume up GPIO6; volume down GPIO7

## Confidence

low - Fork board code only; no vendor page found. Module, PSRAM size and flash size unverified (empty sdkconfig_append implies octal PSRAM and >=16 MB flash under xiaozhi defaults). No PMIC in code, unlike box-2.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
