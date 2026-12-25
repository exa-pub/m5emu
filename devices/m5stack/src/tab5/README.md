# M5Stack Tab5

Emulated as `tab5` (chip rev v1.x) and `tab5-p4x` (v3) with the ILI9881C panel and the GT911, and
as `tab5-st7123` and `tab5-st7121` (v1.x) with the ST7123 or ST7121 TDDI, whose touch half answers
at 0x55. The panel's and touch's resets follow the PI4IOE5V6408 at 0x43; the ESP32-C6 sits on SDIO
slot 1 (`--coprocessor`; M5Stack publishes no image for it). xiaozhi tells the panels apart by the
touch firmware version. Parts on pins, wiring, description and looks:
[device.toml](device.toml), the GPIO map under [Wiring](#wiring); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-P4NRW32 with an XM25QH128CHIQ flash, chip rev v1.x on early units and v3 on later
  ones, 2 cores at 360 MHz; 16 MB flash, 32 MB hex PSRAM (M5Stack's docs say octal; ESP-IDF
  supports only hex mode on the P4); Wi-Fi co-processor ESP32-C6
- Display: 5.0" 720x1280 IPS LCD (ILI9881C (to 2025-10) / ST7123 TDDI (2025-10 to 2026-04) /
  ST7121 TDDI (from 2026-04-28), MIPI-DSI; panel maker unknown); touch GT911 (Goodix) with
  ILI9881C; integrated in ST7123/ST7121 (I2C 0x55)
- Audio: ES8388 + ES7210 + NS4150B; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the ES8388's HPOUT_L, per the schematic; wired in the model)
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

Other parts: SIT3088 (RS-485 transceiver); CH9102F (USB-UART); PMS150G-U06 (IMU wake helper MCU);
microSD slot (storage)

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
- firmware: [M5Unified / M5GFX (board_M5Tab5, board_M5Tab5X)](https://github.com/m5stack/M5GFX);
  board_M5Tab5X is likely the P4 rev v3 hardware, not verified
- sources: [esphome-yaml: board/audio.yaml](https://github.com/m5stack/esphome-yaml/blob/main/common/tab5-hmi/board/audio.yaml),
  [esp-idf: esp32p4/Kconfig.spiram](https://github.com/espressif/esp-idf/blob/master/components/esp_psram/esp32p4/Kconfig.spiram),
  [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-tab5-iot-development-kit-esp32-p4)

## Looks

- size 128.0 x 80.0 x 12.0 mm, 120.9 g ([docs](https://docs.m5stack.com/en/core/Tab5))
- ports: USB-A host, USB-C, HY2.0-4P, M5-Bus, Ext.Port 2.54-10P, RS485 HC1.25-6P
- [size drawing](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/C145_Model_Size_page_01.png);
  3D model: [Tab5 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C145_Tab5/Structures)
- inputs: touch by panel revision; imu: BMI270 (Bosch Sensortec), 6-axis, wake via the
  PMS150G-U06 helper MCU; buttons: power and reset
- battery: NP-F550 7.4 V 2000 mAh removable (K145 kit only)

## Known discrepancies

- The microSD's supply switch (an expander line) is taken as on.
- The touch controller's address pull-up on INT is a guess.
- The ST7121 Tab5's chip revision is taken to be v1.x because M5Stack's ESPHome image for it is
  built for v1.x.
- The SC2356 camera, the IP2326 charger and the C6's power switch are not modelled.

## Wiring

Generated by `scripts/catalog.py` from the `wiring` of [device.toml](device.toml);
`m5emu --wiring <device>` prints it as JSON.

| GPIO | wired to |
| --- | --- |
| 22 | lcd (ili9881c) backlight (tab5, tab5-p4x); lcd (st7123) backlight (tab5-st7123); lcd (st7121) backlight (tab5-st7121) |
| 23 | touch (gt911) INT; pulled high (tab5, tab5-p4x); tddi (st7123) INT; pulled high (tab5-st7123, tab5-st7121) |
| 26 | I2S `i2s` DOUT; codec (es8388) data in from the SoC |
| 27 | I2S `i2s` BCLK |
| 28 | I2S `i2s` DIN; adc (es7210) data out to the SoC |
| 29 | I2S `i2s` WS |
| 30 | I2S `i2s` MCLK |
| 31 | I2C `i2c` SDA |
| 32 | I2C `i2c` SCL |
| 36 | CSI `csi` XCLK |
| 39 | SDMMC `sd` DAT0 |
| 40 | SDMMC `sd` DAT1 |
| 41 | SDMMC `sd` DAT2 |
| 42 | SDMMC `sd` DAT3 |
| 43 | SDMMC `sd` CLK |
| 44 | SDMMC `sd` CMD |
| 49 | co-processor (esp32c6) enable |

Pins with more than one use, by the class of `scripts/pinshare.py` that explains each (its `CLASSES` say why):

| GPIO | class | uses |
| --- | --- | --- |
| 23 (tab5, tab5-p4x) | pull-up | touch INT; pull high |
| 23 (tab5-st7123, tab5-st7121) | pull-up | tddi INT; pull high |
| 27 | i2s-duplex | i2s.bclk of `i2s` |
| 29 | i2s-duplex | i2s.WS of `i2s` |
| 30 | shared-mclk | i2s.mclk of `i2s` |
| 36 | strap-output | csi.xclk of `csi`; strap |

| Part | Chip | Bus | Address, select | Lines |
| --- | --- | --- | --- | --- |
| io1 | pi4ioe5v6408 | i2c | 0x43 |  |
| io2 | pi4ioe5v6408 | i2c | 0x44 |  |
| codec | es8388 | i2c | 0x10 |  |
| adc | es7210 | i2c | 0x40 | echo reference: inputs 3 hear codec |
| amp | ns4150b |  | after codec | enable io1.p1, pulled down |
| imu | bmi270 | i2c | 0x68 |  |
| rtc | rx8130ce | i2c | 0x32 |  |
| monitor | ina226 | i2c | 0x41 |  |
| touch (tab5, tab5-p4x) | gt911 | i2c | 0x5d, 0x5d / 0x14 | reset io1.p5, active low |
| lcd (tab5, tab5-p4x) | ili9881c | dsi |  | reset io1.p4, active low; backlight GPIO22 |
| lcd (tab5-st7123) | st7123 | dsi |  | reset io1.p4, active low; backlight GPIO22 |
| lcd (tab5-st7121) | st7121 | dsi |  | reset io1.p4, active low; backlight GPIO22 |
| card | sdcard | sd |  |  |
| camera | — (sc2356) | i2c | 0x36 | reset io1.p6, active low |
| tddi (tab5-st7123, tab5-st7121) | st7123 | i2c | 0x55 | reset io1.p5, active low |

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 11 proofs on 4 of 4 devices ([firmware.toml](firmware.toml)), 10 with console checks, 11 with a golden (recorded here); they reached 10 of 10 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: no unit tests.
