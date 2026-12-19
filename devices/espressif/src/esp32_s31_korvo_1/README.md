# Espressif ESP32-S31-Korvo-1

ESP32-S31 board with a 4.3" 800x480 TFT LCD (ST7262E43 (LCD subboard ESP32-S3-LCD-EV-Board-SUB3), RGB) display; audio: ES8389 + NS4150B x2; camera: onboard DVP camera module; xiaozhi auto-detects OV3660 or SC101IOT.

Research records: `espressif-esp32-s31-korvo-1` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S31, in ESP32-S31-WROOM-3-N16R16V, 2 cores at 320 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 4.3" 800x480 TFT LCD (ST7262E43 (LCD subboard ESP32-S3-LCD-EV-Board-SUB3), RGB); touch GT1151
- Audio: ES8389 + NS4150B x2; mics: 2 x LMA3729T381-OY3S; duplex full, echo reference codec-internal
- Camera: onboard DVP camera module; xiaozhi auto-detects OV3660 or SC101IOT

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S31](../../../../crates/soc/esp32s31) |  |
| codec | [ES8389](../../../../crates/chips/src/audio/es8389) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [LMA3729T381-OY3S](../../../../crates/chips/src/audio/lma3729t381_oy3s) | analog |
| display | [ST7262](../../../../crates/chips/src/display/st7262) | RGB |
| touch | [GT1151](../../../../crates/chips/src/touch/gt1151) | I2C |
| camera | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP |
| camera (alt) | [SC101IOT](../../../../crates/chips/src/camera/sc101iot) | DVP |

Other parts: CP2102N (USB-UART bridge); WS2812B (RGB LED GPIO37); TPS2051C (USB power switch)

## Links

- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s31/esp32-s31-korvo-1/user_guide.html
- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s3/esp32-s3-lcd-ev-board/user_guide.html
- schematic: https://dl.espressif.com/schematics/esp32-s31-korvo-1-schematics.pdf
- datasheet: https://documentation.espressif.com/esp32-s31-wroom-3_datasheet_en.pdf
- firmware: [xiaozhi board espressif/esp32-s31-korvo-1 (preview, IDF >=6.1)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s31-korvo-1)
- firmware: [esp-brookesia board esp32_s31_korvo1](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif)
- firmware: [ESP Board Manager](https://components.espressif.com/components/espressif/esp_board_manager)
- sources: [esp-dev-kits: esp32-s31-korvo-1/user_guide.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s31-korvo-1/user_guide.rst), [raw.githubusercontent.com](https://raw.githubusercontent.com/espressif/esp-adf/master/components/esp_codec_dev/device/es8389/es8389.c), [lcsc.com](https://lcsc.com/product-detail/MEMS-Microphones_LinkMems-LMA3729T381-OY3S_C7587897.html)
- firmware: [Factory demo](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp32-s31-korvo/examples/factory_demo) (factory; needs ESP-IDF 6.1 or newer)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- bare board: [dimensions DXF](https://dl.espressif.com/schematics/esp32-s31-korvo-1-dimensions.dxf), [PDF](https://dl.espressif.com/schematics/esp32-s31-korvo-1-dimensions.pdf)
- inputs: touch: GT1151 (Goodix) - on LCD subboard; button: 4 ADC buttons on GPIO42 (PLAY/SET/VOL-/VOL+ per guide), BOOT GPIO61, RESET
- battery: none (USB 5 V, 3 A recommended)

## Confidence

high - Codec, mics, amps, module from official V1.1 guide and schematic text. Fitted camera sensor not named (guide/schematic show a 24-pin DVP FPC; xiaozhi probes OV3660/SC101IOT). LCD parts from xiaozhi README (ST7262E43, GT1151); panel maker not checked. Census hint display=[] is wrong: xiaozhi drives the RGB LCD subboard. Module ordering code inferred from guide (16 MB/16 MB) and WROOM-3 table.

## Known discrepancies

- The GT1151 answers at 0x14 from power-on (its address strap is a guess: no reset or interrupt line
  reaches it).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
