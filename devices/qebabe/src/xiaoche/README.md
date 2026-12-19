# Qebabe Xiaoche (小车 robot car)

ESP32-S3 board with a 128x32 or 128x64 OLED (SSD1306 (SH1106 option), I2C) display; audio: unnamed.

Research records: `fork-qebabe-xiaoche` (fit partial). Emulated as `--device qebabe-xiaoche` ([mod.rs](mod.rs), [device.toml](device.toml)): the
breadboard wiring (I2S microphone and amplifier, the 128 × 64 SSD1306 on I2C 41/42, BOOT, touch
and volume keys, the WS2812) with the motor driver's four inputs and the lamp shown as outputs.
Its firmware is qebabe's xiaozhi fork's source with no release image; upstream xiaozhi v2.6.0 has
no build of it. Proven with the fork's own build of the board (2.1.0, `qebabe-xiaoche-128x64`,
`scripts/xiaozhi/build.sh` in ESP-IDF v5.5.2, the `build` entry in [firmware.toml](firmware.toml)):
it boots to the Wi-Fi configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the motors are not modelled; the microphone and amplifier are generic I2S
parts (left slot); the module (N16R8) and the car's layout are guesses. Built with ESP-IDF
v5.5.3 or later (its CI's release-v5.5) the fork panics in `app_main`, on a board as in m5emu: it
installs the LEDC fade service before any LEDC channel exists, which those releases' driver
dereferences (LoadProhibited at address 0); v5.5.2 is the last 5.5 release whose driver
tolerates it.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 128x32 or 128x64 OLED (SSD1306 (SH1106 option), I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| display (alt) | [SH1106](../../../../crates/chips/src/display/sh1106) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: TC1508 (dual DC motor driver for two N20 gear motors (GPIO 12, 13, 14, 21))

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [qebabe xiaozhi fork (qebabe-xiaoche, -128x64)](https://github.com/qebabe/xiaozhi-esp32/tree/main/main/boards/qebabe-xiaoche)
- sources: [xiaozhi-esp32: qebabe-xiaoche/config.h](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.h), [xiaozhi-esp32: qebabe-xiaoche/compact_wifi_board.cc](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/compact_wifi_board.cc), [xiaozhi-esp32: qebabe-xiaoche/config.json](https://github.com/qebabe/xiaozhi-esp32/blob/main/main/boards/qebabe-xiaoche/config.json)

## Looks (from the research only)

- inputs: BOOT GPIO0; touch button GPIO47; Volume up GPIO40; Volume down GPIO39

## Confidence

low - DIY robot car: the xiaozhi breadboard reference wiring (bread-compact-wifi) plus a TC1508 motor driver. Not a product; no BOM or listing. Memory, mic and amp parts unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
