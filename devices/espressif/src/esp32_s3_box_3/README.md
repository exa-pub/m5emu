# Espressif ESP32-S3-BOX-3

`esp32-s3-box-3`, an ESP32-S3 device with a 2.4" 320x240 TFT LCD (ILI9342C, SPI); audio: ES8311 +
ES7210 + NS4150.

- Product page: <https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box_3/hardware_overview_for_box_3.md>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; from esp-bsp `esp-box-3`, the
  xiaozhi board and the main board's overview schematic)

Emulated: the factory demo 1.2.4 boots to its onboarding and menu, takes touches and the home key
(the red circle, a GT911 touch key); xiaozhi v2.6.0 boots to its WiFi configuration screen and
plays its prompts through the ES8311 and NS4150. The GT911 build is modelled; earlier units with a
TT21100 are not. Guesses: the mute flip-flop starts unmuted, the backlight follows the duty of
GPIO47.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 (16 MB quad flash, 16 MB octal PSRAM; exact ordering code not printed in docs), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ILI9342C, SPI); touch TT21100 or GT911 (esp-bsp supports both)
- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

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

Other parts: ATECC608A-TNGTLSU-B (secure element (on MB schematic))

## Links

- product: https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box_3/hardware_overview_for_box_3.md
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/SCH_ESP32-S3-BOX-3_V1.0
- firmware: [esp-box factory demo](https://github.com/espressif/esp-box)
- firmware: [esp-bsp esp-box-3](https://github.com/espressif/esp-bsp/tree/master/bsp/esp-box-3)
- firmware: [ESPHome voice assistant YAML](https://github.com/esphome/wake-word-voice-assistants/tree/main/esp32-s3-box-3)
- firmware: [xiaozhi esp32-s3-box-3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box-3)
- sources: [esp-box: box_3_hardware_overview/specs_for_box_3.png](https://github.com/espressif/esp-box/blob/master/docs/_static/box_3_hardware_overview/specs_for_box_3.png), [esp-box: SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-MB_V1.1_20230808.pdf](https://github.com/espressif/esp-box/blob/master/hardware/SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-MB_V1.1_20230808.pdf), [esp-box: SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-AMIC_V1.0_20230629.pdf](https://github.com/espressif/esp-box/blob/master/hardware/SCH_ESP32-S3-BOX-3_V1.0/SCH_ESP32-S3-BOX-3-AMIC_V1.0_20230629.pdf), [wake-word-voice-assistants: esp32-s3-box-3/esp32-s3-box-3.yaml](https://github.com/esphome/wake-word-voice-assistants/blob/main/esp32-s3-box-3/esp32-s3-box-3.yaml), [xiaozhi-esp32: esp32-s3-box-3/config.json](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box-3/config.json)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 61 x 66 x 16.6 mm, 292 g as the spec table says ([specs](https://github.com/espressif/esp-box/blob/master/docs/_static/box_3_hardware_overview/specs_for_box_3.png)); power and mute LEDs; USB-C and the gold-finger edge to the DOCK
- DOCK (stand): 2 Pmod headers, USB-A host, USB-C power-only
- 3D: [STEP and 3D-print shells](https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_3_shell)
- inputs: button: Reset, Boot, Mute (spec); hardware mute (MUTE_PWR/MUTE_DATA nets); touch: TT21100 / GT911 - capacitive, 10 points; red-circle home touch area; imu: ICM-42607-P (TDK InvenSense) - 3-axis gyro + accel; sensor: AHT30 - temp/humidity on optional ESP32-S3-BOX-3-SENSOR accessory, with IR TX/RX and radar; not on main unit
- battery: none on main unit (USB-C 5 V 2 A); 18650 slot on optional SENSOR accessory

## Confidence

high - Memory, display IC, codecs, amp, speaker, IMU from official spec table; mics (MSM381A3729H9BPC analog MEMS) and AEC loopback from schematics. The overview text calls the mics 'digital', but the AMIC board schematic shows analog MEMS into ES7210. Touch IC differs by batch (esp-bsp probes TT21100 and GT911). No BOM published for BOX-3, so module ordering code is not confirmed.

## Known discrepancies

- The mute flip-flop is taken to start unmuted.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 7 with a golden (recorded here); they reached 6 of 7 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
