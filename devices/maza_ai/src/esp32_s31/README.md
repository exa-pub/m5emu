# Maza AI ESP32-S31

The Maza AI ESP32-S3 board's design on an ESP32-S31: a 2.9" 128x296 e-paper (SPI), an ES8311
codec with an NS4150B amplifier, a ZTS6216 microphone and four keys.

Emulated as `--device maza-ai-esp32-s31` ([mod.rs](mod.rs), [device.toml](device.toml)): the
e-paper on GP-SPI3 (through the S31's AXI DMA), the ES8311 and NS4150B, the keys. Firmware:
[firmware.toml](firmware.toml); xiaozhi marks the esp32s31 target as a preview needing ESP-IDF
6.1 or later.

## Summary

- SoC: ESP32-S31, in an ESP32-S31 module (part not named); flash size unknown, PSRAM unknown
- Display: 2.9" 128x296 e-paper (SSD16xx-compatible (shared epd_display driver; exact IC
  unverified), SPI)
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

- product: https://maza-ai.com/#board
- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/maza-ai/esp32-s31),
  [maza-ai.com/xiaozhi](https://maza-ai.com/xiaozhi),
  [xiaozhi PR 2185](https://github.com/78/xiaozhi-esp32/pull/2185),
  [ZTS6216 at LCSC](https://lcsc.com/product-detail/mems-microphones_zilltek-zts6216_C481302.html)

## Looks

- inputs: control key (GPIO 1); touch key (GPIO 12); volume up (GPIO 4); volume down (GPIO 61)

## Known discrepancies

- Not modelled: the built-in LED (RMT), the battery.
- The module's cores, clock, PSRAM, flash and BLE are not stated by any source.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
