# M5Stack Chain Captain

Emulated as `chain-captain`: the JD9853 panel, the M5IOE1 that powers, resets and lights it and
drives the RGB LED by PWM, the ES8311 with the AW8737A, the BMI270, the RX8130CE, the M5PM1 and
the three keys. Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (chip on board, 8 MB in-package octal PSRAM) + W25Q128JVPIQ 16 MB
  flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.54" 240x240 TFT LCD (JD9853A, SPI). The docs say only "LCD"; xiaozhi's README names
  the panel HSD015BPN2-A0 (maker not confirmed) and drives the JD9853A through the gc9a01 driver
  with vendor init commands (Y gap 80). The JD9853A's maker is Jadard per the esp_lcd_jd9853
  component page; its datasheet does not name one.
- Audio: ES8311 + AW8737A (wattage unknown); mics: 1 x LMA3729T381-OY3S; duplex full, echo
  reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [AW8737A](../../../../crates/chips/src/audio/aw8737a) | analog (GPIO enable) |
| mic | [LMA3729T381-OY3S](../../../../crates/chips/src/audio/lma3729t381_oy3s) | analog |
| display | [JD9853](../../../../crates/chips/src/display/jd9853) | SPI |
| power | [M5PM1](../../../../crates/chips/src/power/m5pm1) | I2C |
| power | [LGS4056](../../../../crates/chips/src/power/lgs4056) | none |
| ioexp | [M5IOE1](../../../../crates/chips/src/io_expander/m5ioe1) | I2C |
| rtc | [RX8130CE](../../../../crates/chips/src/rtc/rx8130ce) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: W25Q128JVPIQ (16 MB SPI flash); 2 x TPS2116DRLR (power mux); 5 x AW35112FDR (rail
switches, function inferred from placement, not verified); 3 x MT9700-N (current-limited 5 V
switches for the ports)

## Links

- product: https://docs.m5stack.com/en/chain/Chain_Captain
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1295/Chain_Captain_V0.6_SCH_PDF_20261104.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/M5PM1_Datasheet_EN.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1210/IO_Expander_Datasheet_EN.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1157/ES8311.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/RX8130CE_cn.pdf
- firmware: [M5Chain-Captain-UserDemo (factory demo, releases)](https://github.com/m5stack/M5Chain-Captain-UserDemo)
- firmware: [xiaozhi m5stack/chain-captain](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/chain-captain)
- firmware: [M5GFX/M5Unified (board_M5ChainCaptain)](https://github.com/m5stack/M5GFX/blob/master/extras/board_spec/boards/m5chaincaptain.json)
- sources: [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h),
  [shop.m5stack.com](https://shop.m5stack.com/products/chain-captain-dev-kit-esp32-s3),
  [components.espressif.com](https://components.espressif.com/components/mydazy/esp_lcd_jd9853)

## Looks

- size 56.0 x 40.0 x 17.0 mm, 43.9 g ([docs](https://docs.m5stack.com/en/chain/Chain_Captain))
- ports: USB-C, Chain (HY2.0-4P), Grove (HY2.0-4P), Ext.Port 2.54-15P; 3D model:
  [Chain Captain STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C160_Chain_Captain/Structures)
- inputs: 3 user buttons (G1 OK, G4 PREV, G5 NEXT); power button on the M5PM1 (click on,
  double-click off, long press download mode); BMI270 at 0x68, INT to M5PM1 G4 for wake; IR
  receiver XL-IRM0038D on G47, transmitter MHS153IRCT on G48
- battery: 3.7 V 800 mAh Li-ion, built in

## Known discrepancies

- The JD9853's RAM size and mounting are what the User Demo's LovyanGFX settings imply.
- The Chain ports and their modules, the IR parts, the battery and the power key are not
  modelled.
- Places of the keys, LED and ports are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 6 of 7 modelled parts, not aw8737a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
