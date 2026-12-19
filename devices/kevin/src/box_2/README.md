# Kevin Box 2 (Tudouzi)

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C) display; audio: ES8311 + ES7210.

Research records: `kevin-box-2` (fit partial). Emulated as `--device kevin-box-2` ([mod.rs](mod.rs), [device.toml](device.toml)): the SSD1306,
the AXP2101 (power key, battery), the ES8311 with its amplifier enable and the ES7210, the
WS2812, BOOT and volume keys. Proven with xiaozhi v2.6.0 (`kevin-box-2`): it starts on the 4G
module and waits for it; a double click of BOOT switches to Wi-Fi and reboots into the Wi-Fi
configuration screen, which plays its prompt; volume + raises the volume.

Known discrepancies: the ML307R has no model; which AXP2101 output supplies which part is not
published (all parts are taken to be on the system rail); the OLED is taken to be mounted half
a turn from its controller's scan (xiaozhi drives it unmirrored, where boards with the usual
mounting mirror both axes); the amplifier is not named; the looks are guesses (no photo or
drawing).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
- Note: Tudouzi config.h is byte-identical to kevin/box-2 (groups 4, 5).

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

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board kevin/box-2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/kevin/box-2)
- firmware: [104gogo xiaozhi fork (tudouzi)](https://github.com/104gogo/xiaozhi-esp32/tree/main/main/boards/tudouzi)
- sources: [xiaozhi-esp32: box-2/kevin_box_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/box-2/kevin_box_board.cc), [xiaozhi-esp32: box-2/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/kevin/box-2/config.json), [104gogo/xiaozhi-esp32](https://github.com/104gogo/xiaozhi-esp32), [xiaozhi-esp32: tudouzi/config.h](https://github.com/104gogo/xiaozhi-esp32/blob/main/main/boards/tudouzi/config.h), [xiaozhi-esp32: tudouzi/kevin_box_board.cc](https://github.com/104gogo/xiaozhi-esp32/blob/main/main/boards/tudouzi/kevin_box_board.cc) (+2 more in the research)

## Looks

- inputs: BOOT button GPIO0; volume up GPIO1; volume down GPIO2; AXP2101 PWRON key (4 s hold = off)
- battery: 1S Li-ion (capacity not stated)

## Confidence

low - Board code only; no vendor listing or schematic found. Module, PSRAM/flash sizes, mic count and amp unverified (empty sdkconfig_append implies octal PSRAM and >=16 MB flash). 'tudouzi' is the same hardware under its legacy name.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 5 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
