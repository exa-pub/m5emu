# ESP32-S3-EYE

`esp32-s3-eye`, an ESP32-S3 device with a 1.3" 240x240 TFT LCD (ST7789, SPI); audio: an I2S MEMS
microphone; camera: OV2640.

- Product page: <https://www.espressif.com/en/products/devkits/esp-s3-eye/overview>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; from esp-bsp `esp32_s3_eye`
  and the getting-started guide)

Emulated: the ESP-WHO default firmware v0.2.0 (v2.2 build) boots, finds the OV2640 over SCCB and
streams its picture (the page's test card, a picture or the webcam) to the LCD, with the
wake-word engine listening on the microphone. Not modelled: the QMA7981 accelerometer and the
microSD slot (SDMMC). Guesses: the key ladder rests at 3.3 V; ESP-WHO's names for the four
ladder keys follow esp-bsp's order.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1 with ESP32-S3R8 and 8 MB flash, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 1.3" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x MSM261S4030H0R; duplex half, echo reference none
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

Other parts: microSD slot (storage)

## Links

- product: https://www.espressif.com/en/products/devkits/esp-s3-eye/overview
- wiki: https://github.com/espressif/esp-who/blob/master/docs/en/get-started/ESP32-S3-EYE_Getting_Started_Guide.md
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-EYE-MB_20211201_V2.2.pdf
- schematic: https://dl.espressif.com/dl/schematics/SCH_ESP32-S3-EYE_SUB_V1.1_20210913.pdf
- firmware: [ESP-WHO default firmware](https://github.com/espressif/esp-who/tree/master/default_bin/esp32-s3-eye)
- firmware: [esp-bsp esp32_s3_eye](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_eye)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- bare main board (OV2640 camera, Micro-USB, microSD, green power and red charge LEDs) plus sub board with the 1.3" LCD; no enclosure sold
- dimension drawings (PDF/DXF) in the [getting started guide](https://github.com/espressif/esp-who/blob/master/docs/en/get-started/ESP32-S3-EYE_Getting_Started_Guide.md); 3D-print case: [top](https://github.com/espressif/esp-who/blob/master/docs/_static/get-started/ESP32-S3-EYE_3dpcase_top.STL), [bottom](https://github.com/espressif/esp-who/blob/master/docs/_static/get-started/ESP32-S3-EYE_3dpcase_btm.STL)
- inputs: button: six function buttons incl. RST; imu: QMA7981 (QST) - 3-axis accelerometer
- battery: optional Li-ion via solder points

## Confidence

high - Memory, camera, accelerometer, charger from the getting-started guide; mic part from schematic. Display controller ST7789 from esp-bsp (guide says only '1.3-inch LCD'). Backlight control not checked. Duplex set to 'half' only because there is no output path.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
