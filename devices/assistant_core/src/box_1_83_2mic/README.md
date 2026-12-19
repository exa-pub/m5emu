# OEM 1.83" 2-mic box (Assistant Core / Vietnam 1st / RealDeco Xingzhi Cube 1.83 2-mic)

ESP32-S3 board with a 1.83" 284x240 TFT LCD (NV3030B, SPI) display; audio: ES8311 + ES7210 + NS4150.

Research records: `fork-assistantcore-1.83-2mic` (fit good). Emulated as `--device assistantcore-1.83-2mic` ([mod.rs](mod.rs), [device.toml](device.toml)): the
NV3030B glass (landscape, normally black, backlight on GPIO 13), the ES8311 into the NS4150
(CTRL on GPIO 4), the ES7210, BOOT and the volume keys, the cell on GPIO 17's divider. Its
firmware is the Assistant Core fork's source with a web flasher and no image; upstream xiaozhi
v2.6.0 has no build of it. Proven with the fork's own build of the board (2.6.1,
`scripts/xiaozhi/build.sh`, the `build` entry in [firmware.toml](firmware.toml)): it boots to the
Wi-Fi configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the glass's mounting and its need for INVON are what the fork's swap,
mirror and table imply; the power latch (GPIO 21) and the charger are not modelled (the box stays
on, not charging); the box's size and the places on it are estimates (no drawing or photo with
dimensions).

## Summary

- SoC: ESP32-S3, in ESP32-S3 N16R8 (per assistant-core config.h comment), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM. RealDeco YAML: flash_size 16MB, psram mode octal 80 MHz; assistant-core config.h comment: 'MCU: ESP32-S3 (N16R8)'. TienHuyIoT fork config.json inherits xiaozhi defaults (16 MB, octal). Module vs bare chip not confirmed.
- Display: 1.83" 284x240 TFT LCD (NV3030B, SPI)
- Display options: 284x240 TFT (NV3030B-class (esp_lcd NV3023 driver), SPI)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x analog; duplex full, echo reference board-loopback (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no schematic read; wired in the model)
- Note: Same pins, panel offset and ES8311+ES7210 in all three (group 5); OEM unconfirmed. Group 4 notes that a codec-less TienHuyIoT build also uses the "1.83 cube" name.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [NV3030B](../../../../crates/chips/src/display/nv3030b) | SPI |
| display (alt) | [NV3023](../../../../crates/chips/src/display/nv3023) |  |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://assistantcore.com
- product: https://docs.assistantcore.com/devices/supported-boards
- product: https://www.facebook.com/XiaozhiAI.IoTVietnam
- firmware: [Assistant Core xiaozhi fork (board assistantcore-1.83-2mic)](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic)
- firmware: [RealDeco ESPHome: Xingzhi Cube 1.83 2-mic (same pin map)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Xingzhi/xingzhi-cube-1.83-2mic.yaml)
- firmware: [Vietnam xiaozhi fork: xiaozhi-ai-iot-vietnam-1st](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-1st)
- firmware: [Web flasher](https://tienhuyiot.github.io/esp_web_flasher/)
- firmware: [TienHuyIoT fork board xingzhi-cube-1.83tft-wifi (no upstream folder)](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xingzhi-cube-1.83tft-wifi)
- firmware: [RealDeco ESPHome YAML xingzhi-cube-1.83-2mic](https://github.com/RealDeco/xiaozhi-esphome/tree/main/devices/Xingzhi)
- firmware: [assistant-core fork board assistantcore-1.83-2mic](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic)
- sources: [xiaozhi-esp32: assistantcore-1.83-2mic/config.h](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic/config.h), [xiaozhi-esp32: assistantcore-1.83-2mic/assistantcore_board.cc](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic/assistantcore_board.cc), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-1st/config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-1st/config.h), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-1st/xiaozhi-ai-iot-vietnam-1st.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-1st/xiaozhi-ai-iot-vietnam-1st.cc), [xiaozhi-esp32_vietnam: xiaozhi-ai-iot-vietnam-1st/config.json](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-1st/config.json)

## Looks (from the research only)

- inputs: BOOT button GPIO0; Volume up GPIO39; Volume down GPIO40
- battery: LiPo (ADC on GPIO17 via 100k/100k divider)

## Confidence

medium - From the vendor's own board code (config.h comments name N16R8, ES8311 + ES7210 + NS4150, NV3030B). The same pin map (audio, display, buttons, 284x240 offset 36) appears in RealDeco's 'Xingzhi Cube 1.83 2-mic' ESPHome YAML and the Vietnam fork's 'xiaozhi-ai-iot-vietnam-1st', so it is one OEM box sold under several names; the OEM is not confirmed. No schematic, BOM, price or listing found; mic part, amp wattage, speaker and charger unknown. NV3030B maker not verified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
