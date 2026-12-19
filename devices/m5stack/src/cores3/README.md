# M5Stack CoreS3

`cores3`, an ESP32-S3 device with a 2.0" 320x240 IPS LCD (ILI9342C, ILI9342E from 2026-08-07, SPI);
audio: ES7210 + AW88298; camera: GC0308.

- Product page: <https://docs.m5stack.com/en/core/CoreS3>
- `cores3-se`: the CoreS3 SE, without camera, IMU, magnetometer and light sensor; its UserDemo v0.6
  boots, greys those parts out and opens its launcher by touch
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (pin table at its top; taken from M5GFX's CoreS3 support)

## Summary

- SoC: ESP32-S3, in chip on board: ESP32-S3 + external quad PSRAM (U7 'ESPSRAM') + W25Q128 16 MB flash, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08-07), SPI); touch FT6336U (FocalTech)
- Audio: ES7210 + AW88298; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the AW88298's speaker output, per the schematic; wired in the model)
- Camera: GC0308

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [AW88298](../../../../crates/chips/src/audio/aw88298) | I2C + I2S |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c) | SPI |
| touch | [FT6336U](../../../../crates/chips/src/touch/ft6336u) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| ioexp | [AW9523B](../../../../crates/chips/src/io_expander/aw9523b) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C |
| sensor | [LTR-553ALS](../../../../crates/chips/src/sensor/ltr553) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu | [BMM150](../../../../crates/chips/src/motion/bmm150) | I2C |
| storage | [SD card](../../../../crates/chips/src/storage/sdcard) | SPI |

Other parts: W25Q128 (16 MB flash)

## Links

- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/490/Sch_M5_CoreS3_v1.0.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/ES7210.PDF
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/AW88298.PDF
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/644/ILI9342E.pdf
- firmware: [xiaozhi m5stack/core-s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/core-s3)
- firmware: [esp-bsp m5stack_core_s3](https://github.com/espressif/esp-bsp/tree/master/bsp/m5stack_core_s3)
- firmware: [M5Stack ESPHome voice satellite (cores3.factory.yaml)](https://github.com/m5stack/esphome-yaml/blob/main/examples/voice-assistant/cores3.factory.yaml)
- firmware: [M5Unified / M5GFX (board_M5StackCoreS3)](https://github.com/m5stack/M5Unified)
- sources: [esphome-yaml: common/cores3-satellite-base.yaml](https://github.com/m5stack/esphome-yaml/blob/main/common/cores3-satellite-base.yaml), [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-cores3-esp32s3-iotdevelopment-kit)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- CoreS3 54.0 x 54.0 x 15.5 mm; with DinBase 69.0 x 54.0 x 31.5 mm; 72.7 g ([docs](https://docs.m5stack.com/en/core/CoreS3))
- GC0308 camera and LTR-553 proximity sensor above the screen; ports: USB-C, Port A on the unit; DinBase adds Port B, Port C and a DC 9-24 V 5521 jack
- drawing: [cores3.dxf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/core/CoreS3/cores3.dxf); 3D models: [CoreS3 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K128_CoreS3/Structures), [SE STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K128-SE_CoreS3-SE/Structures)
- inputs: touch: FT6336U (FocalTech) - capacitive touch panel; imu: BMI270 (Bosch Sensortec) - 6-axis; imu: BMM150 (Bosch Sensortec) - 3-axis magnetometer; sensor: LTR-553ALS-WA (Lite-On) - proximity and ambient light; button: power and reset buttons; no user button
- battery: 500 mAh Li-ion (internal)

## Confidence

high - All key parts on the v1.0 schematic (ES7210, AW88298, 2x MSM381A3729H9BPC, AXP2101, AW9523B, BM8563, BMM150, W25Q128) and the AEC loop (AW88298 out -> ES7210 MIC3). Speaker impedance not stated; display panel maker unknown. Census hint ILI9341 is wrong: ILI9342C/E.

## Known discrepancies

- CoreS3: that the AW9523B's outputs leave reset low, and that the backlight follows DLDO1's voltage
  as on the Core2, are guesses; the display is taken to be powered whenever the board is.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 5 with console checks, 5 with a golden (recorded here); they reached 11 of 12 modelled parts, not bmm150 ([coverage](../../../../docs/coverage.json)).
- E3: 5 unit tests.
- E1: 1 guess marked in the code.
