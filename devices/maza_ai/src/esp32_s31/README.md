# Maza AI ESP32-S31

ESP32-S31 board with a 2.9" 128x296 e-paper (SSD16xx-compatible (shared epd_display driver; exact IC unverified), SPI) display; audio: ES8311 + NS4150B.

Research records: `maza-ai-esp32-s31` (fit partial). Emulated as `--device maza-ai-esp32-s31` ([mod.rs](mod.rs), [device.toml](device.toml)): the e-paper on GP-SPI3 (through the S31's AXI DMA), the ES8311 and NS4150B, the keys. xiaozhi reaches Wi-Fi configuration mode with its soft AP on the air. Not modelled: the built-in LED (RMT), the battery.

## Summary

- SoC: ESP32-S31, in ESP32-S31 module (part not named); flash size unknown, PSRAM unknown
- Display: 2.9" 128x296 e-paper (SSD16xx-compatible (shared epd_display driver; exact IC unverified), SPI)
- Audio: ES8311 + NS4150B; mics: ? x ZTS6216; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S31](../../../../crates/soc/esp32s31) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog |
| display | [SSD16xx (exact IC unverified)](../../../../crates/chips/src/display/ssd16xx) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://maza-ai.com/#board
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/maza-ai/esp32-s31)
- sources: [maza-ai.com](https://maza-ai.com/xiaozhi), [github.com](https://github.com/78/xiaozhi-esp32/pull/2185), [lcsc.com](https://lcsc.com/product-detail/mems-microphones_zilltek-zts6216_C481302.html)

## Looks (from the research only)

- inputs: control key GPIO1; touch-button GPIO12; volume up GPIO4; volume down GPIO61

## Confidence

medium - Same vendor sources as the S3 board. xiaozhi marks the target esp32s31 as preview, needing ESP-IDF >= 6.1. Cores, clock, PSRAM, flash and BLE of the S31 module not stated by any source read.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
