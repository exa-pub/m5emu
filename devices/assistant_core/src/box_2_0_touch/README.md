# D-Solution 2.0" 2-mic touch box (Assistant Core 2.0" / OSTB Xiaozhi 3ST)

ESP32-S3 board with a 2.0" 296x240 TFT LCD (NV3030B, SPI) display; audio: ES8311 + ES7210 + NS4150.

Research records: `fork-assistantcore-2.0-touch` (fit ideal). Not emulated: no image of official firmware can be downloaded for it — its firmware is a xiaozhi fork's source (Assistant Core, the Vietnamese fork's `ostb-xiaozhi-3st`) with no release image of this board; upstream xiaozhi v2.6.0 has no build of it.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8 (per OEM sibling ostb-xiaozhi-3st README), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.0" 296x240 TFT LCD (NV3030B, SPI); touch CST816S (I2C 0x15, on the codec bus)
- Display options: 2.0" 296x240 TFT (NV3030B / NV3023, SPI)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x analog; duplex full, echo reference board-loopback (unverified)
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
