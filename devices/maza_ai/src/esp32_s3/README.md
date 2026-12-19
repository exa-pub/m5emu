# Maza AI ESP32-S3

ESP32-S3 board with a 2.9" 128x296 e-paper (SSD16xx-compatible (command set 0x01/0x0C/0x2C/0x3A/0x3B/0x44/0x45/0x4E/0x4F; exact IC unverified), SPI) display; audio: ES8311 + NS4150B.

Research records: `maza-ai-esp32-s3` (fit good). Emulated as `--device maza-ai-esp32-s3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
e-paper with its BUSY line, the ES8311 with the NS4150B, the WS2812, the control, touch and
volume keys. Proven with xiaozhi v2.6.0 (`maza-ai-esp32-s3`): it boots to the Wi-Fi
configuration screen on the e-paper, drawn landscape.

Known discrepancies: which SSD16xx the panel carries is not published (the model is the SSD16xx
command set at 128x296); the glass is taken to be mounted landscape, a quarter turn clockwise,
as xiaozhi's e-paper driver draws on it; what GPIO 12 switches is not published; the looks are
a guess and memory sizes are xiaozhi's defaults.

## Summary

- SoC: ESP32-S3, in ESP32-S3 module (part not named), 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 2.9" 128x296 e-paper (SSD16xx-compatible (command set 0x01/0x0C/0x2C/0x3A/0x3B/0x44/0x45/0x4E/0x4F; exact IC unverified), SPI)
- Audio: ES8311 + NS4150B; mics: ? x ZTS6216; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog |
| display | [SSD16xx (exact IC unverified)](../../../../crates/chips/src/display/ssd16xx) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://maza-ai.com/#board
- product: https://maza-ai.com/xiaozhi
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/maza-ai/esp32-s3)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/2185), [lcsc.com](https://lcsc.com/product-detail/mems-microphones_zilltek-zts6216_C481302.html)

## Looks (from the research only)

- inputs: control key GPIO9 (BOOT_BUTTON_GPIO); touch-button GPIO10; volume up GPIO8; volume down GPIO0

## Confidence

medium - Codec, amp, mic part and panel from the vendor README, PR #2185 and maza-ai.com; pins from code. Module part, PSRAM/flash size, battery, mic count and EPD controller IC not stated. PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
