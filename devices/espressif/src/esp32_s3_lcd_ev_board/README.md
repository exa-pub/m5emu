# Espressif ESP32-S3-LCD-EV-Board (1, 2)

`esp32-s3-lcd-ev-board` (main board v1.5) and `esp32-s3-lcd-ev-board-v1.4`, ESP32-S3 devices with
sub board 2: a 3.95" 480x480 TFT LCD (GC9503CV, RGB); `esp32-s3-lcd-ev-board-2`, the v1.5 main
board with sub board 3: a 4.3" 800x480 TFT LCD (ST7262E43, RGB) with a GT1151; audio: ES8311 +
ES7210 + NS4150.

- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from esp-bsp `esp32_s3_lcd_ev_board`)

Emulated with sub board 2: the LVGL demos (v5.5) run on the RGB panel, which they configure over
a 3-wire SPI bit-banged through the TCA9554, and take touches; xiaozhi v2.6.0 (1p4 build) boots
to its WiFi configuration screen and plays its prompt. With sub board 3 (LCD-EV-Board-2) the
LVGL demos find it by its GT1151 and run on the 800 x 480 glass, and xiaozhi's
`esp-s3-lcd-ev-board-2` build boots to its WiFi configuration screen; that build fails on sub
board 2, where no GT1151 answers. The looks are approximate (no dimension drawing read). The
launchpad's "Factory 1.0.3" image is the ESP32-S3-USB-OTG's factory demo; it is listed and proven
there ([esp32_s3_usb_otg](../esp32_s3_usb_otg)).

Known discrepancies: sub board 3's GT1151 has no reset or interrupt line from the SoC; that it
answers at 0x14 because of how the sub board straps INT is a guess (the BSP looks for it there).

## Common to all variants

- Audio: ES8311 + ES7210 + NS4150; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Variants

### LCD-EV-Board (sub-board 1.4/1.5)

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16V (MB v1.5) or ESP32-S3-WROOM-1-N16R8 (MB v1.4 and earlier), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 3.95" 480x480 TFT LCD (GC9503CV, RGB); touch FT5x06

### LCD-EV-Board-2

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R16V (MB v1.5), 2 cores at 240 MHz; 16 MB flash, 16 MB octal PSRAM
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

- product: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-lcd-ev-board/user_guide.html
- product: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-lcd-ev-board/user_guide_v1.4.html
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-Ev-Board-MB_V1.5_20231009.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-EV-Board-SUB2_V1.3_20231010.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-LCD-EV-Board-SUB3_V1.1_20230315.pdf
- datasheet: https://dl.espressif.com/AE/esp-dev-kits/GC9503CV%20DataSheet%20V1.2.pdf
- datasheet: https://dl.espressif.com/dl/schematics/ST7262E43_V0.1_201905.pdf
- firmware: [esp-dev-kits examples](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp32-s3-lcd-ev-board)
- firmware: [esp-bsp esp32_s3_lcd_ev_board](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_lcd_ev_board)
- firmware: [xiaozhi esp32-s3-lcd-ev-board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board)
- firmware: [xiaozhi esp32-s3-lcd-ev-board-2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board-2)
- sources: [esp-dev-kits: esp32-s3-lcd-ev-board/user_guide.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s3-lcd-ev-board/user_guide.rst), [esp-dev-kits: esp32-s3-lcd-ev-board/user_guide_v1.4.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s3-lcd-ev-board/user_guide_v1.4.rst), [esp-dev-kits: esp32-s3-lcd-ev-board/ordering-info.inc](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s3-lcd-ev-board/ordering-info.inc), [xiaozhi-esp32: esp32-s3-lcd-ev-board/config.h](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board/config.h), [xiaozhi-esp32: esp32-s3-lcd-ev-board-2/config.h](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-lcd-ev-board-2/config.h)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- LCD-EV-Board (sub-board 1.4/1.5): inputs: button: Boot and Reset; touch: FT5x06 (FocalTech) - capacitive
- LCD-EV-Board (sub-board 1.4/1.5): battery: none (USB 5 V)
- LCD-EV-Board-2: inputs: button: Boot and Reset; touch: GT1151 - capacitive
- LCD-EV-Board-2: battery: none (USB 5 V)

## Confidence

LCD-EV-Board (sub-board 1.4/1.5): high - Module, codecs, amp, mics, display/touch ICs from dev-kit guide (v1.5 and v1.4) and MB schematic. Speaker not included/rated in docs. Panel makers unknown (only spec-sheet part numbers). Census hint 'GC9503' is correct for this kit; xiaozhi supports only the 480x480 SUB2.; LCD-EV-Board-2: high - Module, codecs, amp, mics, display/touch ICs from dev-kit guide (v1.5 and v1.4) and MB schematic. Speaker not included/rated in docs. Panel makers unknown (only spec-sheet part numbers). Price only from a reseller.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 6 with a golden recorded from the emulator; they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
