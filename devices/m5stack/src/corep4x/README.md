# M5Stack CoreP4X

Emulated as `corep4x`: the ST7102 on MIPI-DSI, the M5PM1 and the M5IOE1, the CST3530, the codecs,
the RTC and the IMU on the system I2C bus, the C6 on SDIO. Parts on pins and wiring:
[mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-P4X (ESP32-P4NRW32X, chip rev v3), in M5Stamp-P4X, 2 cores at 400 MHz; 16 MB flash,
  32 MB hex PSRAM (ESP-IDF supports only hex mode on the P4); Wi-Fi co-processor ESP32-C6
  (what the Wi-Fi add-on holds is not verified)
- Display: 2.64" 480x480 TFT LCD (ST7102, MIPI-DSI); touch CST3530 (Hynitron)
- Audio: ES8311 + ES7210 + AW8737A; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [AW8737A](../../../../crates/chips/src/audio/aw8737a) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7102](../../../../crates/chips/src/display/st7102) | MIPI-DSI |
| touch | [CST3530](../../../../crates/chips/src/touch/cst3530) | I2C |
| power | [M5PM1](../../../../crates/chips/src/power/m5pm1) | I2C |
| power | [LGS4056](../../../../crates/chips/src/power/lgs4056) | none |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |
| ioexp | [M5IOE1](../../../../crates/chips/src/io_expander/m5ioe1) | I2C |
| rtc | [RX8130CE](../../../../crates/chips/src/rtc/rx8130ce) | I2C |
| imu | [LSM6DS3TR-C](../../../../crates/chips/src/motion/lsm6ds3tr_c) | I2C |

Other parts: IP101GRI (Ethernet PHY); XM25UH128DHIQT (16 MB flash (Stamp-P4X)); microSD slot
(storage)

## Links

- product: https://docs.m5stack.com/en/core/CoreP4X
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1302/CoreP4X_SCH_20261112.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1308/StampP4X_V1.0_sche_20260624.pdf
- datasheet (the Huaxia panel module's spec): https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1302/ST7102.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1302/CST_3530_V1_0_adb72690f0.pdf
- firmware: [xiaozhi m5stack/corep4x](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/corep4x)
- firmware: [M5CoreP4X-UserDemo](https://github.com/m5stack/M5CoreP4X-UserDemo)
- firmware: [M5Unified / M5GFX (board_M5CoreP4X)](https://github.com/m5stack/M5Unified)
- sources: [esp-idf: esp32p4/Kconfig.spiram](https://github.com/espressif/esp-idf/blob/master/components/esp_psram/esp32p4/Kconfig.spiram),
  [cnx-software.com](https://www.cnx-software.com/2026/12/05/m5stack-corep4x-an-esp32-p4x-iot-controller-with-a-2-64-inch-touchscreen-ethernet-and-optional-wifi-6/)

## Looks

- size 54.0 x 54.0 x 23.5 mm, 51.7 g ([docs](https://docs.m5stack.com/en/core/CoreP4X))
- ports: USB-C (debug/device), USB-A (host), Port A (HY2.0-4P), M5-Bus; 3D model:
  [CoreP4X STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C157_CoreP4X/Structures)
- inputs: touch up to 5 points; LSM6DS3TR-C 6-axis IMU; IRM0038 IR receiver and IR LED
- battery: none included; 3.7 V battery input on MX1.25-2P

## Known discrepancies

- The ST7102's glass is taken as mounted turned by 180 degrees, as the firmware's MADCTL rights it.
- The panel's power, reset and backlight that the M5IOE1 switches are taken as on.
- The CST3530 fails the driver's configuration read.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 1 with a golden (recorded here); they reached 8 of 10 modelled parts, not aw8737a, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
