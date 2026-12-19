# M5Stack Tab5

ESP32-P4 board with a 5.0" 720x1280 IPS LCD (ILI9881C (to 2025-10) / ST7123 TDDI (2025-10 to 2026-04) / ST7121 TDDI (from 2026-04-28), MIPI-DSI) display; audio: ES8388 + ES7210 + NS4150B; camera: SC2356 (xiaozhi selects the SC202CS driver).

Research records: `m5stack-tab5` (fit good). Emulated as `--device tab5` (v1.x chip) and `tab5-p4x` (v3) with the ILI9881C panel and GT911, `tab5-st7123` and `tab5-st7121` (v1.x chip) with the ST7123 or ST7121 TDDI and its touch half at 0x55 ([mod.rs](mod.rs), [device.toml](device.toml)): the two PI4IOE5V6408 (the panel's and touch's resets follow expander 0x43), ES8388, ES7210, BMI270, RX8130CE, INA226, and the ESP32-C6 on SDIO slot 1 (`--coprocessor`; M5Stack publishes no slave image). The UserDemo reaches its board diagram, xiaozhi its Wi-Fi configuration screen on every panel (it tells them apart by the touch firmware version), and M5Stack's ESPHome HMI builds for each panel their home page (touch proven on the TDDIs); the ST7121 Tab5's silicon is taken to be v1.x because M5Stack's ESPHome image for it is built for it; the SC2356 camera, the IP2326 charger and the C6's power switch are not modelled.

## Summary

- SoC: ESP32-P4 (ESP32-P4NRW32); early units chip rev v1.x, later units rev v3 (xiaozhi ships m5stack-tab5 and m5stack-tab5-p4x builds), in chip on board: ESP32-P4NRW32 + XM25QH128CHIQ 16 MB flash, 2 cores at 360 MHz; 16 MB flash, 32 MB hex PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor)
- Display: 5.0" 720x1280 IPS LCD (ILI9881C (to 2025-10) / ST7123 TDDI (2025-10 to 2026-04) / ST7121 TDDI (from 2026-04-28), MIPI-DSI); touch GT911 (Goodix) with ILI9881C; integrated in ST7123/ST7121 (I2C 0x55)
- Audio: ES8388 + ES7210 + NS4150B; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the ES8388's HPOUT_L, per the schematic; wired in the model)
- Camera: SC2356 (xiaozhi selects the SC202CS driver)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ILI9881C](../../../../crates/chips/src/display/ili9881c) | MIPI-DSI |
| display (alt) | [ST7123](../../../../crates/chips/src/display/st7123) | MIPI-DSI |
| display (alt) | [ST7121](../../../../crates/chips/src/display/st7121) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| camera | [SC2356](../../../../crates/chips/src/camera/sc2356) | MIPI-CSI |
| power | [IP2326](../../../../crates/chips/src/power/ip2326) | none |
| power | [INA226](../../../../crates/chips/src/power/ina226) | I2C |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |
| ioexp | [PI4IOE5V6408](../../../../crates/chips/src/io_expander/pi4ioe5v6408) | I2C |
| rtc | [RX8130CE](../../../../crates/chips/src/rtc/rx8130ce) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: SIT3088 (RS-485 transceiver); CH9102F (USB-UART); PMS150G-U06 (IMU wake helper MCU); microSD slot (storage)

## Links

- product: https://docs.m5stack.com/en/core/Tab5
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/Tab5_Schematics_PDF.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/Tab5_Overall_Design_Block_Diagram.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1141/ES8388.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/ST7123_SPEC_Preliminary_V0.5.pdf
- firmware: [xiaozhi m5stack/tab5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/tab5)
- firmware: [M5Tab5-UserDemo](https://github.com/m5stack/M5Tab5-UserDemo)
- firmware: [esp-bsp m5stack_tab5](https://github.com/espressif/esp-bsp/tree/master/bsp/m5stack_tab5)
- firmware: [M5Stack ESPHome tab5-hmi.factory.yaml](https://github.com/m5stack/esphome-yaml/blob/main/examples/hmi/tab5-hmi.factory.yaml)
- firmware: [M5Unified / M5GFX (board_M5Tab5, board_M5Tab5X)](https://github.com/m5stack/M5GFX)
- sources: [esphome-yaml: board/audio.yaml](https://github.com/m5stack/esphome-yaml/blob/main/common/tab5-hmi/board/audio.yaml), [esp-idf: esp32p4/Kconfig.spiram](https://github.com/espressif/esp-idf/blob/master/components/esp_psram/esp32p4/Kconfig.spiram), [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-tab5-iot-development-kit-esp32-p4)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 128.0 x 80.0 x 12.0 mm, 120.9 g; 5" 1280x720 IPS, SC2356 camera; power button ([docs](https://docs.m5stack.com/en/core/Tab5))
- ports: USB-A host, USB-C, HY2.0-4P, M5-Bus, Ext.Port 2.54-10P, RS485 HC1.25-6P
- [size drawing](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/C145_Model_Size_page_01.png); 3D model: [Tab5 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C145_Tab5/Structures)
- inputs: touch: GT911 or ST7123/ST7121 integrated - by panel revision; imu: BMI270 (Bosch Sensortec) - 6-axis, wake via PMS150G-U06 helper MCU; button: power and reset
- battery: NP-F550 7.4 V 2000 mAh removable (K145 kit only)

## Confidence

high - ES8388 + ES7210 (no ES8311: census hint came from a leftover define), 2x MSM381A3729H9BPC, NS4150B, IP2326, INA226, RX8130CE, PI4IOE5V6408, ESP32-C6-MINI-1U and the HPOUT_L -> ES7210 AEC loop on the schematic. M5 docs call the PSRAM 'Octal'; ESP-IDF supports only hex mode on P4. M5GFX has a separate board_M5Tab5X id (likely the P4 rev v3 hardware), not verified. Panel maker unknown.

## Known discrepancies

- The microSD's supply switch (an expander line) is taken as on.
- The touch controller's address pull-up on INT is a guess.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 4 of 4 devices ([firmware.toml](firmware.toml)), 8 with console checks, 9 with a golden (recorded here); they reached 10 of 10 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
