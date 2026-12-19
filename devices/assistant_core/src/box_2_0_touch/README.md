# D-Solution 2.0" 2-mic touch box (Assistant Core 2.0" / OSTB Xiaozhi 3ST)

ESP32-S3 board with a 2.0" 296x240 TFT LCD (NV3030B, SPI) display; audio: ES8311 + ES7210 + NS4150.

Research records: `fork-assistantcore-2.0-touch` (fit ideal). Emulated as `--device assistantcore-2.0-touch` ([mod.rs](mod.rs), [device.toml](device.toml)): the
1.83" box's parts with the 2.0" NV3030B glass (landscape, half a turn) and the CST816S on the
codecs' bus. Its firmware is the Assistant Core fork's source (and the Vietnam fork's
`ostb-xiaozhi-3st`) with no image; upstream xiaozhi v2.6.0 has no build of it. Proven with the
Assistant Core fork's own build of the board (2.6.1, `scripts/xiaozhi/build.sh`, the `build`
entry in [firmware.toml](firmware.toml)): it reads the touch chip's ID, boots to the Wi-Fi
configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the glass's mounting is what the fork's swap and mirrors imply; the touch
panel's mounting is a guess (the firmware only counts touches); the charger is not modelled; the
box's size and the places on it are estimates (no drawing or photo with dimensions).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (per OEM sibling ostb-xiaozhi-3st README), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.0" 296x240 TFT LCD (NV3030B, SPI); touch CST816S (I2C 0x15, on the codec bus)
- Display options: 2.0" 296x240 TFT (NV3030B / NV3023, SPI)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x analog; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
- Note: config.h names OEM SKU ostb-xiaozhi-3st (group 5).

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [NV3030B](../../../../crates/chips/src/display/nv3030b) | SPI |
| display (alt) | [NV3023](../../../../crates/chips/src/display/nv3023) |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://docs.assistantcore.com/devices/supported-boards
- product: https://dsolution.vn/
- pinout: https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/PINOUT.md
- firmware: [Assistant Core xiaozhi fork (board assistantcore-2.0-touch)](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch)
- firmware: [Vietnam fork: ostb-xiaozhi-3st (same OEM board)](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st)
- sources: [xiaozhi-esp32: assistantcore-2.0-touch/config.h](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch/config.h), [xiaozhi-esp32: assistantcore-2.0-touch/assistantcore_board.cc](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch/assistantcore_board.cc), [xiaozhi-esp32_vietnam: ostb-xiaozhi-3st/README.md](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/README.md), [xiaozhi-esp32_vietnam: ostb-xiaozhi-3st/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/config.h), [xiaozhi-esp32_vietnam: ostb-xiaozhi-3st/ostb-xiaozhi-3st.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/ostb-xiaozhi-3st.cc)

## Looks (from the research only)

- inputs: BOOT button GPIO0; Volume up GPIO40; Volume down GPIO39; capacitive touch (tap wakes, double tap toggles chat)
- battery: LiPo (ADC on GPIO17, ADC2_CH6)

## Confidence

medium - config.h says 'OEM SKU: ostb-xiaozhi-3st' and the Assistant Core site confirms it; the OEM pinout (D-Solution 'Box D-Solution 2.0" 2-Mic') states WROOM-1 N16R8, ES8311 + ES7210 + NS4150, NV3030B/NV3023 and CST816S. No schematic, price or listing; dsolution.vn did not resolve. Mic part, speaker, charger unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 5 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
