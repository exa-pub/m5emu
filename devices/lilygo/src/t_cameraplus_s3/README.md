# LILYGO T-CameraPlus-S3 (V1.0-V1.2)

ESP32-S3 board with a 1.3" 240x240 TFT LCD (ST7789V, SPI) display; audio: MAX98357A; camera: OV2640 (OV5640 option sold).

Research records: `lilygo-t-cameraplus-s3` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (per LilyGO shop listing), 2 cores at 240 MHz; 16 MB flash, 8 MB quad (xiaozhi sets CONFIG_SPIRAM_MODE_QUAD; conflicts with the R8 = octal part name) PSRAM
- Display: 1.3" 240x240 TFT LCD (ST7789V, SPI); touch CST816 (README: CST816S; example named CST816D)
- Audio: MAX98357A; mics: 1 x MSM261S4030H0R; duplex full, echo reference software-only
- Camera: OV2640 (OV5640 option sold)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [SY6970](../../../../crates/chips/src/power/sy6970) | I2C |

Other parts: AP1511B (IR-cut filter driver); microSD slot (SD card)

## Links

- product: https://lilygo.cc/products/t-camera-plus-s3
- wiki: https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3
- datasheet: https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3/tree/main/information
- firmware: [LilyGO examples + factory Lvgl_UI and xiaozhi V2.1.0 binaries](https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3)
- firmware: [xiaozhi board lilygo/t-cameraplus-s3 (builds lilygo-t-cameraplus-s3, -v1.2)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-cameraplus-s3)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- 1.3" 240x240 touch screen, OV2640 camera, KEY1 and BOOT buttons ([repo](https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3))
- 3D: [PCB STEP V1.0-V1.1 and V1.2](https://github.com/Xinyuan-LilyGO/T-CameraPlus-S3/tree/arduino-esp32-libs_V2.0.14/structure)
- inputs: BOOT button (GPIO0); KEY1 button; capacitive touch (CST816)
- battery: LiPo connector (capacity not stated)

## Confidence

high - Parts from the LilyGO README and xiaozhi code. PSRAM mode conflicts (shop: S3R8, xiaozhi: quad). Battery capacity, speaker spec in kit, panel maker unknown. V1.2 (2025-04) swaps the mic to MP34DT05-A PDM and has its own xiaozhi build; not a separate census variant.
