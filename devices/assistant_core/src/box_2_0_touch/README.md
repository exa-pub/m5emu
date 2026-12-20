# D-Solution 2.0" 2-mic touch box (Assistant Core 2.0" / OSTB Xiaozhi 3ST)

ESP32-S3 box with a 2.0" touch screen and two microphones. The Assistant Core fork's config.h
names its OEM SKU ostb-xiaozhi-3st; the OEM pinout ("Box D-Solution 2.0" 2-Mic") lists the parts
below.

Emulated as `--device assistantcore-2.0-touch` ([mod.rs](mod.rs), [device.toml](device.toml)):
the [1.83" box](../box_1_83_2mic)'s parts with the 2.0" NV3030B glass (landscape, half a turn)
and the CST816S on the codecs' bus. Its firmware is the Assistant Core fork's source (and the
Vietnam fork's `ostb-xiaozhi-3st`) with no image; upstream xiaozhi v2.6.0 has no build of it, so
[firmware.toml](firmware.toml) builds it.

## Summary

- SoC: ESP32-S3 in ESP32-S3-WROOM-1-N16R8 (per the ostb-xiaozhi-3st README), 2 cores at 240 MHz;
  16 MB flash, 8 MB octal PSRAM
- Display: 2.0" 296x240 TFT LCD (NV3030B / NV3023, SPI); touch CST816S (I2C 0x15, on the codec
  bus)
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
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

## Links

- product: https://docs.assistantcore.com/devices/supported-boards
- product: https://dsolution.vn/ (did not resolve)
- pinout: https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/PINOUT.md
- [Assistant Core fork, board assistantcore-2.0-touch](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch): [config.h](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch/config.h),
  [assistantcore_board.cc](https://github.com/assistant-core/xiaozhi-esp32/tree/assistantcore/main/boards/assistantcore-2.0-touch/assistantcore_board.cc)
- [Vietnam fork, board ostb-xiaozhi-3st](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st) (the same OEM board): [README](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/README.md),
  [config.h](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/config.h), [ostb-xiaozhi-3st.cc](https://github.com/TienHuyIoT/xiaozhi-esp32_vietnam/tree/develop_vn/main/boards/ostb-xiaozhi-3st/ostb-xiaozhi-3st.cc)

## Looks

- inputs: BOOT (GPIO 0), volume up (GPIO 40), volume down (GPIO 39); capacitive touch (a tap
  wakes, a double tap toggles the chat)
- battery: LiPo (ADC on GPIO 17, ADC2_CH6)

## Known discrepancies

- The glass's mounting is what the fork's swap and mirrors imply.
- The touch panel's mounting is a guess (the firmware only counts touches).
- The charger is not modelled.
- The box's size and the places on it are estimates (no drawing or photo with dimensions).
- No schematic or listing: the microphone part, the speaker and the charger are unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 4 of 5 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
