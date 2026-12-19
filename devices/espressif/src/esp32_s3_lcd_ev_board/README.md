# Espressif ESP32-S3-LCD-EV-Board (1, 2)

ESP32-S3 development kit for RGB displays: a main board with a 3.95" 480x480 sub board (2) or,
as LCD-EV-Board-2, a 4.3" 800x480 sub board (3); audio: ES8311 + ES7210 + NS4150.

Emulated as `--device esp32-s3-lcd-ev-board` (main board v1.5), `esp32-s3-lcd-ev-board-v1.4`
(both with sub board 2) and `esp32-s3-lcd-ev-board-2` (v1.5 with sub board 3)
([mod.rs](mod.rs), [device.toml](device.toml)); pins from esp-bsp `esp32_s3_lcd_ev_board`.
Firmware: [firmware.toml](firmware.toml). The RGB panel is configured over a 3-wire SPI
bit-banged through the TCA9554; firmware tells the sub boards apart by whether a GT1151 answers,
so xiaozhi's `esp-s3-lcd-ev-board-2` build does not run on sub board 2. The launchpad's
"Factory 1.0.3" image is the [ESP32-S3-USB-OTG](../esp32_s3_usb_otg)'s factory demo.

## Common to all variants

- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)
- Keys: Boot and Reset; no battery (USB 5 V)

## Variants

### LCD-EV-Board (sub-board 1.4/1.5)

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16V (MB v1.5) or ESP32-S3-WROOM-1-N16R8 (MB v1.4 and
  earlier), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 3.95" 480x480 TFT LCD (GC9503CV, RGB); touch FT5x06

### LCD-EV-Board-2

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16V (MB v1.5), 2 cores at 240 MHz; 16 MB flash, 16 MB
  octal PSRAM
- Display: 4.3" 800x480 TFT LCD (ST7262E43, RGB); touch GT1151

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |  |
| display | [GC9503](../../../../crates/chips/src/display/gc9503) | RGB | LCD-EV-Board |
| touch | [FT5x06](../../../../crates/chips/src/touch/ft5x06) | I2C | LCD-EV-Board |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| display | [ST7262](../../../../crates/chips/src/display/st7262) | RGB | LCD-EV-Board-2 |
| touch | [GT1151](../../../../crates/chips/src/touch/gt1151) | I2C | LCD-EV-Board-2 |

Other parts: CP2102N (USB-UART bridge); PCA9306DCUR (I2C level translator); WS2812C (RGB LED)

## Links

- user guide: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-lcd-ev-board/user_guide.html
- user guide v1.4: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-lcd-ev-board/user_guide_v1.4.html
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-Ev-Board-MB_V1.5_20231009.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-EV-Board-SUB2_V1.3_20231010.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-EV-Board-SUB3_V1.1_20230315.pdf
- datasheet: https://dl.espressif.com/AE/esp-dev-kits/GC9503CV%20DataSheet%20V1.2.pdf
- datasheet: https://dl.espressif.com/dl/schematics/ST7262E43_V0.1_201905.pdf
- sources: [esp-dev-kits examples](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp32-s3-lcd-ev-board),
  [esp-bsp esp32_s3_lcd_ev_board](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_lcd_ev_board),
  [xiaozhi esp32-s3-lcd-ev-board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board),
  [xiaozhi esp32-s3-lcd-ev-board-2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board-2),
  [ordering info](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s3-lcd-ev-board/ordering-info.inc)

## Known discrepancies

- Sub board 3's GT1151 has no reset or interrupt line from the SoC; that it answers at 0x14
  because of how the sub board straps INT is a guess (the BSP looks for it there).
- The looks are approximate (no dimension drawing read).
- The speaker is not included or rated in the docs; the panel makers are unknown (only spec-sheet
  part numbers).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 6 with a golden (recorded here); they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
