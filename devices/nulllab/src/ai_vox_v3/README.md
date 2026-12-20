# NullLab AI Vox V3

ESP32-S3 voice board with a 1.54" 240x240 TFT LCD (ST7789, SPI) on a connector, an ES8311 codec
with a 3 W NS4150B, a WS2812B, a microSD slot and an ML307R 4G module.

Emulated as `--device nulllab-ai-vox-v3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with the always-on NS4150B, the WS2812B, BOOT and the two keys, the charger's
status on GPIO 47. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8 on the board (not a module), 2 cores at 240 MHz; 16 MB external flash, 8 MB
  octal PSRAM
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

Other parts: WS2812B (GPIO 41)

## Links

- hardware document (Feishu): https://dcnmu33qx4fc.feishu.cn/docx/VXHzdBYH0ohpNAxw2ifc3P2InBe
- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nulllab-ai-vox-v3)
  and its [pull request](https://github.com/78/xiaozhi-esp32/pull/1900)
- [NullLab xiaozhi fork](https://github.com/nulllaborg/xiaozhi_ai_vox3_ai_smart)
- [ESPHome HA voice satellite](https://github.com/nulllaborg/ai-vox3_home_assistant_voice_satellite)
- [Arduino / PlatformIO ai_vox](https://github.com/nulllaborg/ai_vox)

## Looks

- inputs: BOOT GPIO 0; volume up GPIO 46; volume down GPIO 45; power key (short press on or
  reset, long press off)
- battery: external Li-ion; ADC on GPIO 18, charging pin GPIO 47

## Known discrepancies

- The ML307R, the microSD slot (pins not in the board code), the battery ADC and the power key's
  circuit are not modelled.
- The board is taken to be on USB and charging (GPIO 47 high).
- The board's size is an estimate; the microphone and charger parts and the battery's capacity
  are not known.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 2 of 4 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
