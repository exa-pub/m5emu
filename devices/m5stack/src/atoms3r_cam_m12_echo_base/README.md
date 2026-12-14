# M5Stack AtomS3R CAM/M12 + Echo Base

ESP32-S3 board without a display; audio: ES8311 + NS4150B; camera: GC0308 (AtomS3R-CAM) or OV3660 (AtomS3R-M12).

Research records: `m5stack-atoms3r-cam-m12-echo-base` (fit ideal). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal
- Camera: GC0308 (AtomS3R-CAM) or OV3660 (AtomS3R-M12)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| camera (alt) | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP |
| ioexp | [PI4IOE5V6408](../../../../crates/chips/src/io_expander/pi4ioe5v6408) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu (alt) | [BMM150](../../../../crates/chips/src/motion/bmm150) | I2C |

Other parts: PMS150G-U6 (small helper MCU (mainboard U7))

## Links

- product: https://docs.m5stack.com/en/core/AtomS3R%20Cam
- product: https://docs.m5stack.com/en/core/AtomS3R-M12
- product: https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/681/main_board_schematic.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/681/ext_board_schematic.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/903/Sch_ECHO_Base_v1.0.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/MEMS.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf
- firmware: [xiaozhi m5stack/atoms3r-cam-m12-echo-base](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atoms3r-cam-m12-echo-base)
- firmware: [M5Stack ESPHome camera bases](https://github.com/m5stack/esphome-yaml/blob/main/common/atoms3r-cam-base.yaml)
- sources: [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- AtomS3R-M12 26.4 x 24.0 x 22.5 mm, 10.8 g, M12 lens camera (OV3660) ([docs](https://docs.m5stack.com/en/core/AtomS3R-M12)); Atomic Echo Base 24.0 x 24.0 x 14.1 mm
- 3D models: [AtomS3R-M12 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126-M12_AtomS3R-M12/Structures), [AtomS3R-CAM STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126-CAM_AtomS3R-CAM/Structures), [Echo Base STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/A149_Atomic_Voice_Base/Structures)
- inputs: button: no user button on the controller beyond reset/boot per xiaozhi README ('no extra keys'); xiaozhi maps BOOT_BUTTON G41; imu: BMI270 + BMM150 (Bosch Sensortec) - BMI270 0x68; BMM150 magnetometer behind the BMI270 aux I2C; ir: IR transmitter (G47)

## Confidence

high - Controller parts from schematics (ESP32-S3-PICO-1-N8R8, BMI270, BMM150) and spec pages (GC0308 / OV3660). One census variant covers two controllers that differ only in camera. Camera enable is GPIO18 low (also lights an LED). Amp wattage unknown.
