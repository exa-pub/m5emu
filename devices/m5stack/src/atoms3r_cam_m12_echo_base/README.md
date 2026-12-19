# M5Stack AtomS3R CAM/M12 + Echo Base

ESP32-S3 board without a display; audio: ES8311 + NS4150B; camera: GC0308 (AtomS3R-CAM) or OV3660 (AtomS3R-M12).

Research records: `m5stack-atoms3r-cam-m12-echo-base` (fit ideal). Emulated as `--device atoms3r-cam-echo-base` (GC0308) and
`--device atoms3r-m12-echo-base` (OV3660) ([mod.rs](mod.rs), [device.toml](device.toml)): the
camera on the DVP port with its power switch on GPIO 18, the BMI270, the Echo Base's ES8311,
NS4150B and PI4IOE5V6408. Proven with xiaozhi v2.6.0: it finds and configures the camera, finds
the Echo Base and starts its Wi-Fi setup access point (xiaozhi's board has no key; the
controller has no screen); M5Stack's ESPHome camera image sets up the M12's BMI270 and camera;
the M12 User Demo is a USB webcam the emulated host opens like Linux's uvcvideo and receives
whole 1920x1080 MJPEG frames from ([usb_host/uvc.rs](../../../../crates/core/esp-soc/src/usb_host/uvc.rs);
source: the CAM's [AtomS3R-CAM-UserDemo](https://github.com/m5stack/AtomS3R-CAM-UserDemo/tree/be215f1d8458dec0a4ee9bb210104c8fdd8c8dc5)
with its [usb_device_uvc](https://github.com/m5stack/AtomS3R-CAM-UserDemo/tree/be215f1d8458dec0a4ee9bb210104c8fdd8c8dc5/components/usb_device_uvc);
the M12's frame list, 1920x1080 first, is in the [sdkconfig of a copy of the M12 demo](https://github.com/wesen/ATOMS3R-CAM-M12-UserDemo/blob/d9c2a2fe2483e7c1291f0dd3969c3bd7bbac93a2/sdkconfig)).

Known discrepancies: the AtomS3R-CAM's BMI270 is put on the camera's SCCB lines (GPIO 12/9), as
the schematic is read; the M12's is on GPIO 45/0, where M5Stack's ESPHome example for it looks; the BMM150 behind it and the PMS150G helper MCU are not modelled; the User
Demo's console goes with the USB connector to its webcam, so only the host's lines show; places of the lens and LED are estimates.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal
- Camera: GC0308 (AtomS3R-CAM) or OV3660 (AtomS3R-M12)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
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

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 4 with console checks, 0 with a golden recorded from the emulator; they reached 5 of 6 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
