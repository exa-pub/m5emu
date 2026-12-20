# Espressif ESP32-S3-BOX

ESP32-S3 voice and display box with a 2.4" 320x240 TFT LCD (ILI9342C, SPI) and TT21100 touch;
audio: ES8311 + ES7210 + NS4150B. Discontinued.

Emulated as `--device esp32-s3-box` ([device.toml](device.toml), [Wiring](#wiring)), firmware in
[firmware.toml](firmware.toml). Pins from esp-bsp `esp-box` and the xiaozhi board; it shares the
BOX-3's mute flip-flop (a hook in [esp32_s3_box_3/mod.rs](../esp32_s3_box_3/mod.rs)). The home key is a CapSense button of the TT21100.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ILI9342C, SPI); touch TT21100
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference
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
| imu | [ICM-42607-P](../../../../crates/chips/src/motion/icm_42607_p) | I2C |

Other parts: SN74LVC2G74 (mute latch); SN74LVC1G126 / SN74LVC1G17 (buffers of mute and ADC data)

## Links

- product: https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box/hardware_overview_for_box.md
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_v2.5/schematic
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_sub_v2.2/schematic
- firmware: [esp-box factory demo](https://github.com/espressif/esp-box),
  [esp-bsp esp-box (deprecated)](https://github.com/espressif/esp-bsp/tree/master/bsp/esp-box),
  [ESPHome voice assistant YAML](https://github.com/esphome/wake-word-voice-assistants/tree/main/esp32-s3-box),
  [xiaozhi esp32-s3-box](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box)
- sources: [esp-box specs](https://github.com/espressif/esp-box/blob/master/docs/_static/_table/specs_for_box.md),
  [BOM V2.5](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_v2.5/bom/BOM_ESP32-S3-BOX_V2.5_20211011.xlsx),
  [BOM SUB V2.2](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_sub_v2.2/bom/BOM_ESP32-S3-BOX-SUB_V2.2_20210909.xlsx),
  [schematic V2.5](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_v2.5/schematic/SCH_ESP32-S3-BOX_V2.5_20211011.pdf),
  [ESPHome esp32-s3-box.yaml](https://github.com/esphome/wake-word-voice-assistants/blob/main/esp32-s3-box/esp32-s3-box.yaml)

## Looks

- 66.1 x 61.2 x 17.6 mm ([specs](https://github.com/espressif/esp-box/blob/master/docs/_static/_table/specs_for_box.md));
  ports: USB-C, 2 Pmod headers on the back ([ports](https://github.com/espressif/esp-box/blob/master/docs/_static/_table/ports.md));
  3D: [shell STEP](https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_shell_step)
- keys: Reset, Boot, Mute (hardware mic mute through the SN74LVC2G74 flip-flop, net MUTE_PWR);
  the red circle on the touch panel is the home key
- battery: none (USB-C 5 V)

## Known discrepancies

- The mute flip-flop is taken to start unmuted.
- The backlight is taken to follow the duty of GPIO 45.
- A held TT21100 button is taken to read a signal of 0x0190.
- The TT21100 is known from esp-bsp only (it sits on the LCD module, not in the BOM).
- The display: the spec says ILI9342C; esp-bsp drives it with the st7789 driver and xiaozhi with
  the ili9341 driver plus a vendor init.
- The speaker's rating is not stated.

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 4 with a golden (recorded here); they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
