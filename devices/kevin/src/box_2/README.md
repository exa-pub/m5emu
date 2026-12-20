# Kevin Box 2 (Tudouzi)

ESP32-S3 voice box with a 128x64 OLED (SSD1306, I2C), an AXP2101 power manager, ES8311 + ES7210
and an ML307R 4G module. Known from the board code only (no vendor listing or schematic);
`tudouzi` in the 104gogo fork is the same hardware under its legacy name (byte-identical
config.h).

Emulated as `--device kevin-box-2` ([mod.rs](mod.rs), [device.toml](device.toml)): the SSD1306,
the AXP2101 (power key, battery), the ES8311 with its amplifier enable and the ES7210, the
WS2812, BOOT and volume keys. xiaozhi starts on the 4G module and waits for it; a double click of
BOOT switches to Wi-Fi. Firmware: [firmware.toml](firmware.toml).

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
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- [xiaozhi board kevin/box-2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/box-2)
- [104gogo xiaozhi fork, tudouzi](https://github.com/104gogo/xiaozhi-esp32/tree/main/main/boards/tudouzi)

## Looks

- inputs: BOOT GPIO 0; volume up GPIO 1; volume down GPIO 2; AXP2101 PWRON key (4 s hold = off)
- battery: 1S Li-ion (capacity not stated)

## Known discrepancies

- The ML307R has no model.
- Which AXP2101 output supplies which part is not published (all parts are taken to be on the
  system rail).
- The OLED is taken to be mounted half a turn from its controller's scan (xiaozhi drives it
  unmirrored, where boards with the usual mounting mirror both axes).
- The amplifier is not named; the looks are guesses (no photo or drawing).
- Unverified: the module, the PSRAM and flash sizes (the empty sdkconfig_append implies octal
  PSRAM and at least 16 MB flash), the microphones' count.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 4 of 5 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
