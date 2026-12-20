# ESP32-S3-EYE

ESP32-S3 AI camera board: a main board with an OV2640 camera, an I2S MEMS microphone, a QMA7981
accelerometer and a microSD slot, and a sub board with a 1.3" 240x240 LCD.

Emulated as `--device esp32-s3-eye` ([mod.rs](mod.rs), [device.toml](device.toml); pins from
esp-bsp `esp32_s3_eye` and the getting-started guide, in a table at the top of mod.rs): the
ST7789, the OV2640 over SCCB and DVP (fed by the page's test card, a picture or the webcam), the
microphone and the key ladder. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 with ESP32-S3R8 and 8 MB flash, 2 cores at 240 MHz; 8 MB
  flash, 8 MB octal PSRAM
- Display: 1.3" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x MSM261S4030H0R; duplex half (no output path), echo reference none
- Camera: OV2640

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| power | [ME4054B](../../../../crates/chips/src/power/me4054b) | none |
| imu | [QMA7981](../../../../crates/chips/src/motion/qma7981) | I2C |

Other parts: microSD slot

## Links

- product: https://www.espressif.com/en/products/devkits/esp-s3-eye/overview
- getting started: https://github.com/espressif/esp-who/blob/master/docs/en/get-started/ESP32-S3-EYE_Getting_Started_Guide.md
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-EYE-MB_20211201_V2.2.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-EYE_SUB_V1.1_20210913.pdf
- source: [ESP-WHO default firmware](https://github.com/espressif/esp-who/tree/master/default_bin/esp32-s3-eye),
  [esp-bsp esp32_s3_eye](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_eye)

## Looks

- bare main board (camera, Micro-USB, microSD, green power and red charge LEDs) and the LCD sub
  board; no enclosure sold
- dimension drawings (PDF, DXF) in the getting-started guide; 3D-print case:
  [top](https://github.com/espressif/esp-who/blob/master/docs/_static/get-started/ESP32-S3-EYE_3dpcase_top.STL),
  [bottom](https://github.com/espressif/esp-who/blob/master/docs/_static/get-started/ESP32-S3-EYE_3dpcase_btm.STL)
- inputs: six function keys including RST
- battery: optional Li-ion through solder points

## Known discrepancies

- Not modelled: the QMA7981 accelerometer and the microSD slot (SDMMC).
- The key ladder is taken to rest at 3.3 V; ESP-WHO's names for the four ladder keys are taken to
  follow esp-bsp's order.
- The display controller ST7789 is from esp-bsp (the guide says only "1.3-inch LCD"); the
  backlight control is not checked.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
