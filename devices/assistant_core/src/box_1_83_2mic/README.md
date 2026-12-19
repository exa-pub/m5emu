# OEM 1.83" 2-mic box (Assistant Core / Vietnam 1st / RealDeco Xingzhi Cube 1.83 2-mic)

ESP32-S3 box with a 1.83" 284x240 TFT LCD (NV3030B, SPI); audio: ES8311 + ES7210 + NS4150. The
same pin map (audio, display, keys, 284x240 at offset 36) appears in the Assistant Core fork,
RealDeco's "Xingzhi Cube 1.83 2-mic" ESPHome YAML and the Vietnam fork's
"xiaozhi-ai-iot-vietnam-1st", so it is one OEM box sold under several names; the OEM is not
confirmed. A codec-less TienHuyIoT build also uses the "1.83 cube" name.

Emulated as `--device assistantcore-1.83-2mic` ([mod.rs](mod.rs), [device.toml](device.toml)):
the NV3030B glass (landscape, normally black, backlight on GPIO 13), the ES8311 into the NS4150
(CTRL on GPIO 4), the ES7210, BOOT and the volume keys, the cell on GPIO 17's divider. Its
firmware is the Assistant Core fork's source with a web flasher and no image; upstream xiaozhi
v2.6.0 has no build of it, so [firmware.toml](firmware.toml) builds it.

## Summary

- SoC: ESP32-S3 N16R8 (per the assistant-core config.h comment), 2 cores at 240 MHz; 16 MB
  flash, 8 MB octal PSRAM (RealDeco's YAML: octal at 80 MHz). Module or bare chip not confirmed.
- Display: 1.83" 284x240 TFT LCD (NV3030B, SPI; the esp_lcd NV3023 driver)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x analog; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)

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

- product: https://assistantcore.com
- product: https://docs.assistantcore.com/devices/supported-boards
- product: https://www.facebook.com/XiaozhiAI.IoTVietnam
- [Assistant Core xiaozhi fork, board assistantcore-1.83-2mic](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic): [config.h](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic/config.h),
  [assistantcore_board.cc](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-1.83-2mic/assistantcore_board.cc)
- [Vietnam fork, board xiaozhi-ai-iot-vietnam-1st](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xiaozhi-ai-iot-vietnam-1st);
  [board xingzhi-cube-1.83tft-wifi](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/xingzhi-cube-1.83tft-wifi) (no upstream folder);
  [web flasher](https://tienhuyiot.github.io/esp_web_flasher/)
- [RealDeco ESPHome YAML xingzhi-cube-1.83-2mic](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Xingzhi/xingzhi-cube-1.83-2mic.yaml)

## Looks

- inputs: BOOT (GPIO 0), volume up (GPIO 39), volume down (GPIO 40)
- battery: LiPo (ADC on GPIO 17 through a 100k/100k divider)

## Known discrepancies

- The glass's mounting and its need for INVON are what the fork's swap, mirror and table imply.
- The power latch (GPIO 21) and the charger are not modelled (the box stays on, not charging).
- The box's size and the places on it are estimates (no drawing or photo with dimensions).
- No schematic, BOM or listing found: the microphone part, the amplifier's wattage, the speaker
  and the charger are unknown; the NV3030B's maker is not verified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
