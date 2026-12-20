# Espressif ESP32-S3-BOX-3

ESP32-S3 voice and display box with a 2.4" 320x240 TFT LCD (ILI9342C, SPI) and capacitive touch;
audio: ES8311 + ES7210 + NS4150. It docks into a stand (DOCK) or an optional SENSOR accessory.

Emulated as `--device esp32-s3-box-3` ([device.toml](device.toml), [Wiring](#wiring)), firmware in
[firmware.toml](firmware.toml). Pins from esp-bsp `esp-box-3`, the xiaozhi board and the main
board's overview schematic; the mute flip-flop is a hook in [mod.rs](mod.rs). The home key (the
red circle) is a GT911 touch key. Earlier units with a TT21100 are `esp32-s3-box-3-tt21100`.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1, 2 cores at 240 MHz; 16 MB quad flash, 16 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ILI9342C, SPI); touch TT21100 or GT911 by batch (esp-bsp probes
  both)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c) | SPI |
| touch | [TT21100](../../../../crates/chips/src/touch/tt21100) | I2C |
| touch (alt) | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| imu | [ICM-42607-P](../../../../crates/chips/src/motion/icm_42607_p) | I2C |

Other parts: ATECC608A-TNGTLSU-B (secure element, on the main board's schematic)

## Links

- product: https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box_3/hardware_overview_for_box_3.md
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/SCH_ESP32-S3-BOX-3_V1.0
- sources: [esp-box](https://github.com/espressif/esp-box),
  [esp-bsp esp-box-3](https://github.com/espressif/esp-bsp/tree/master/bsp/esp-box-3),
  [ESPHome voice assistant YAML](https://github.com/esphome/wake-word-voice-assistants/tree/main/esp32-s3-box-3),
  [xiaozhi esp32-s3-box-3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box-3),
  [spec table](https://github.com/espressif/esp-box/blob/master/docs/_static/box_3_hardware_overview/specs_for_box_3.png),
  [main board schematic](https://github.com/espressif/esp-box/blob/master/hardware/SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-MB_V1.1_20230808.pdf),
  [mic board schematic](https://github.com/espressif/esp-box/blob/master/hardware/SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-AMIC_V1.0_20230629.pdf)

## Looks

- 61 x 66 x 16.6 mm, 292 g as the spec table says; power and mute LEDs; USB-C and the
  gold-finger edge to the DOCK
- DOCK (stand): 2 Pmod headers, USB-A host, USB-C power-only
- 3D: [STEP and 3D-print shells](https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_3_shell)
- keys: Reset, Boot, Mute (hardware mute, nets MUTE_PWR and MUTE_DATA); the red circle on the
  touch panel is the home key
- battery: none on the main unit (USB-C 5 V 2 A); the SENSOR accessory has an 18650 slot, an
  AHT30, IR TX/RX and radar

## Known discrepancies

- The mute flip-flop is taken to start unmuted.
- The backlight is taken to follow the duty of GPIO 47.
- No BOM is published for the BOX-3, so the module's ordering code is not confirmed.
- The overview text calls the mics digital, but the AMIC board's schematic shows analog MEMS into
  the ES7210.

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 7 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
