# NullLab AI Vox V3

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311 + NS4150B.

Research records: `nulllab-ai-vox-v3` (fit good). Emulated as `--device nulllab-ai-vox-v3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789 on its connector, the ES8311 with the always-on NS4150B, the WS2812B, BOOT and the two
keys, the charger's status on GPIO 47. Proven with xiaozhi v2.6.0 (`nulllab-ai-vox-v3`) and
NullLab's own xiaozhi build v2.0.0: both boot to the Wi-Fi configuration screen and play the
prompt; the key on GPIO 46 raises the volume.

Known discrepancies: the ML307R, the microSD slot (pins not in the board code), the battery ADC
and the power key's circuit are not modelled; the board is taken to be on USB and charging
(GPIO 47 high); the board's size is an estimate.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 chip on board (not a module) + 16 MB external flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (R8) PSRAM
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

Other parts: WS2812B (RGB LED GPIO41)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- wiki: https://dcnmu33qx4fc.feishu.cn/docx/VXHzdBYH0ohpNAxw2ifc3P2InBe
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nulllab-ai-vox-v3)
- firmware: [NullLab xiaozhi fork](https://github.com/nulllaborg/xiaozhi_ai_vox3_ai_smart)
- firmware: [ESPHome HA voice satellite](https://github.com/nulllaborg/ai-vox3_home_assistant_voice_satellite)
- firmware: [Arduino / PlatformIO ai_vox](https://github.com/nulllaborg/ai_vox)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/1900)

## Looks

- inputs: BOOT GPIO0; button GPIO46 (volume up); button GPIO45 (volume down); power key (short press on/reset, long press off)
- battery: external Li-ion; ADC on GPIO18, charging pin GPIO47

## Confidence

medium - Vendor README lists ESP32-S3R8, 16 MB flash, ES8311, NS4150B 3 W, analog mics, WS2812B, SD; pins from code. Mic part, charger part, battery capacity, price not found. Hardware doc is on Feishu (not read).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 2 of 4 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
