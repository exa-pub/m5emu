# M5Stack Chain Captain

ESP32-S3 board with a 1.54" 240x240 TFT LCD (JD9853A, SPI) display; audio: ES8311 + AW8737A.

Research records: `m5stack-chain-captain` (fit ideal). Emulated as `--device chain-captain` ([mod.rs](mod.rs), [device.toml](device.toml)): the
JD9853 panel (a new DCS stub), the M5IOE1 that powers, resets and lights it and drives the RGB
LED by PWM, the ES8311 with the AW8737A, the BMI270, the RX8130CE, the M5PM1 and the three keys.
Proven with the Chain Captain User Demo V0.2 (its launcher; NEXT turns the carousel).

Known discrepancies: the JD9853's RAM size and mounting are what the User Demo's LovyanGFX
settings imply; the Chain ports and their modules, the IR parts, the battery and the power key
are not modelled; places of the keys, LED and ports are estimates.

## Summary

- SoC: ESP32-S3, in ESP32-S3R8 (chip on board, 8 MB in-package octal PSRAM) + W25Q128JVPIQ 16 MB flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.54" 240x240 TFT LCD (JD9853A, SPI)
- Audio: ES8311 + AW8737A; mics: 1 x LMA3729T381-OY3S; duplex full, echo reference codec-internal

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

Other parts: W25Q128JVPIQ (16 MB SPI flash); TPS2116DRLR (power mux (x2)); AW35112FDR (rail switches x5 (function inferred from placement, not verified)); MT9700-N (current-limited 5 V switches for ports (x3))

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
- sources: [M5GFX: boards/m5chaincaptain.json](https://github.com/m5stack/M5GFX/tree/master/extras/board_spec/boards/m5chaincaptain.json), [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h), [shop.m5stack.com](https://shop.m5stack.com/products/chain-captain-dev-kit-esp32-s3), [components.espressif.com](https://components.espressif.com/components/mydazy/esp_lcd_jd9853)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 56.0 x 40.0 x 17.0 mm, 43.9 g; 1.54" 240x240 screen; 3 user buttons + power ([docs](https://docs.m5stack.com/en/chain/Chain_Captain))
- ports: USB-C, Chain (HY2.0-4P), Grove (HY2.0-4P), Ext.Port 2.54-15P; 3D model: [Chain Captain STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C160_Chain_Captain/Structures)
- inputs: button: 3 user buttons (G1 OK, G4 PREV, G5 NEXT) + power button on M5PM1 (click on, double-click off, long press download mode); imu: BMI270 (Bosch Sensortec) - 0x68, INT to M5PM1 G4 for wake; ir: XL-IRM0038D (RX) + MHS153IRCT (TX) (XINGLIGHT / MEIHUA) - IR receive G47, transmit G48
- battery: 3.7 V 800 mAh Li-ion, built in

## Confidence

high - Parts confirmed on the V0.6 schematic and the spec table. xiaozhi README names the panel HSD015BPN2-A0 (panel maker not confirmed) and drives the JD9853A through the gc9a01 driver with vendor init commands (Y gap 80). Display type given only as 'LCD'. JD9853A maker Jadard per the esp_lcd_jd9853 component page (links jadard.com); the JD9853 datasheet text does not name the maker. Amp wattage unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 6 of 7 modelled parts, not aw8737a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
