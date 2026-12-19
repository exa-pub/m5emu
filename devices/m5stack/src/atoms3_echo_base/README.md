# M5Stack AtomS3 + Echo Base

`atoms3-echo-base`, an ESP32-S3 device with a 0.85" 128x128 IPS LCD (GC9107, SPI); audio: ES8311 +
NS4150B on the Atomic Echo Base.

- Product pages: <https://docs.m5stack.com/en/core/AtomS3>, <https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from M5GFX's AtomS3 data, the Echo Base schematic
  and the xiaozhi board)

Emulated: the AtomS3 UserDemo v0.1 boots and pages on the screen key; xiaozhi v2.6.0 reads the
panel's ID (GC9107), boots to its WiFi configuration screen and plays its prompt through the
ES8311 and NS4150B.

## Summary

- SoC: ESP32-S3, in ESP32-S3FN8 (chip on board, 8 MB in-package flash, no PSRAM), 2 cores at 240 MHz; 8 MB flash, no PSRAM
- Display: 0.85" 128x128 IPS LCD (GC9107, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| ioexp | [PI4IOE5V6408](../../../../crates/chips/src/io_expander/pi4ioe5v6408) | I2C |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C |

Other parts: WS2812 (RGB LED (schematic U3))

## Links

- product: https://docs.m5stack.com/en/core/AtomS3
- product: https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/472/Sch_M5_AtomS3_v1.0.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/472/Sch_AtomS3_IMU.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/903/Sch_ECHO_Base_v1.0.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/472/esp32-s3_datasheet_en.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/MEMS.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf
- firmware: [xiaozhi m5stack/atoms3-echo-base](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atoms3-echo-base)
- firmware: [M5Unified / M5GFX (board_M5AtomS3)](https://github.com/m5stack/M5Unified)
- sources: [M5GFX: m5/esp32s3.inl](https://github.com/m5stack/M5GFX/blob/master/src/board_detect/m5/esp32s3.inl), [shop.m5stack.com](https://shop.m5stack.com/products/atoms3-dev-kit-w-0-85-inch-screen), [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- AtomS3 24.0 x 24.0 x 12.9 mm, 6.9 g, 0.85" 128x128 screen on top that is also the button; Atomic Echo Base 24.0 x 24.0 x 14.1 mm, 6.5 g
- 3D models: [AtomS3 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C123_AtomS3/Structures), [Echo Base STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/A149_Atomic_Voice_Base/Structures)
- inputs: button: screen-press button (G41) + reset; imu: MPU6886 (TDK InvenSense) - 0x68 on G38/G39, shared with the Echo Base I2C

## Confidence

high - Controller confirmed on schematic + spec (ESP32-S3FN8, GC9107, MPU6886). M5GFX and xiaozhi also probe for an ST7735S panel on AtomS3, so some units may carry ST7735S instead of GC9107. Panel maker unknown. Product is EOL.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 5 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
