# Espressif ESP32-S3-BOX-Lite

`esp32-s3-box-lite`, an ESP32-S3 device with a 2.4" 320x240 TFT LCD (ST7789V, SPI); audio: ES8156 +
ES7243E + NS4150B.

- Product page: <https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box_lite/hardware_overview_for_lite.md>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; from esp-bsp `esp-box-lite`)

Emulated: the factory demo 1.2.4 boots to its onboarding and takes the three keys under the
screen (a resistor ladder on GPIO1, read by the ADC). Guesses: the ladder rests at 3.3 V; which
way the portrait ST7789V is turned in the case is taken from the picture the factory demo draws.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 2.4" 320x240 TFT LCD (ST7789V, SPI)
- Audio: ES8156 + ES7243E + NS4150B; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8156](../../../../crates/chips/src/audio/es8156) | I2C + I2S |
| codec | [ES7243E](../../../../crates/chips/src/audio/es7243e) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://github.com/espressif/esp-box/blob/master/docs/hardware_overview/esp32_s3_box_lite/hardware_overview_for_lite.md
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_lite_MB_V1.1/schematic
- schematic: https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_lite_MIC_V1.0/schematic
- firmware: [esp-box factory demo](https://github.com/espressif/esp-box)
- firmware: [esp-bsp esp-box-lite (deprecated)](https://github.com/espressif/esp-bsp/tree/master/bsp/esp-box-lite)
- firmware: [ESPHome voice assistant YAML](https://github.com/esphome/wake-word-voice-assistants/tree/main/esp32-s3-box-lite)
- firmware: [xiaozhi esp32-s3-box-lite](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box-lite)
- sources: [esp-box: _table/specs_for_lite.md](https://github.com/espressif/esp-box/blob/master/docs/_static/_table/specs_for_lite.md), [esp-box: bom/BOM(V0.2)_ESP32-S3-BOX-Lite_MB_XX_TTNNVV.xlsx](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_lite_MB_V1.1/bom/BOM(V0.2)_ESP32-S3-BOX-Lite_MB_XX_TTNNVV.xlsx), [esp-box: bom/BOM(V0.1)_ESP32-S3-BOX-Lite_MIC_XX_TTNNVV.xlsx](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_lite_MIC_V1.0/bom/BOM(V0.1)_ESP32-S3-BOX-Lite_MIC_XX_TTNNVV.xlsx), [esp-box: schematic/SCH_ESP32-S3-BOX-Lite_MB_V1.1_20211221.pdf](https://github.com/espressif/esp-box/blob/master/hardware/esp32_s3_box_lite_MB_V1.1/schematic/SCH_ESP32-S3-BOX-Lite_MB_V1.1_20211221.pdf), [xiaozhi-esp32: esp32-s3-box-lite/box_audio_codec_lite.cc](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s3-box-lite/box_audio_codec_lite.cc)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 62.6 x 52.2 x 9.5 mm as the spec table says ([specs](https://github.com/espressif/esp-box/blob/master/docs/_static/_table/specs_for_lite.md)); USB-C, 2 Pmod headers
- 3D: [shell STEP](https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_lite_shell_step), [button board DXF](https://github.com/espressif/esp-box/tree/master/hardware/esp32_s3_box_lite_Button_V1.1/pcb)
- inputs: button: 3 front buttons (Prev/Enter/Next) on an ADC ladder (GPIO1), plus Boot and Reset; mute supported per spec
- battery: none (USB-C 5 V)

## Confidence

high - All key parts from BOM + spec. The MB schematic has an ICM-42607-P footprint, but it is not in the BOM and esp-bsp lists no IMU: treated as not fitted. Census hint 'ES7243' vs BOM 'ES7243E': BOM is authoritative (spec table says ES7243). xiaozhi drives the ST7789V with its ili9341 driver plus custom init. Speaker rating unknown. Discontinued.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
