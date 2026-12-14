# Waveshare ESP32-S3-e-Paper-3.97

ESP32-S3 board with a 3.97" 800x480 e-paper (SSD1677, SPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-s3-epaper-3.97` (fit ideal). Not emulated yet.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 3.97" 800x480 e-paper (SSD1677, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [SSD1677](../../../../crates/chips/src/display/ssd1677) | SPI |
| power | [TG28](../../../../crates/chips/src/power/tg28) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: TF-07F (microSD (TF) slot)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-epaper-3.97.htm
- wiki: https://docs.waveshare.com/ESP32-S3-ePaper-3.97
- schematic: https://files.waveshare.com/wiki/ESP32-S3-ePaper-3.97/ESP32-S3_e-Paper-3.97-schematic.pdf
- datasheet: https://files.waveshare.com/wiki/3.97inch_e-Paper_HAT%2B/3.97inch_e-Paper.pdf
- datasheet: https://files.waveshare.com/wiki/common/TG28_Datasheet_V1.0_en.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-ePaper-3.97)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-epaper-3.97)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-ePaper-3.97/Resources-And-Documents)

## Looks

- bare board 99.5 x 60.0 mm, R2 corners, active area 86.40 x 51.84 mm; rotary dial on the top edge, buttons on the bottom edge; [dimensions](https://www.waveshare.com/img/devkit/LCD/ESP32-S3-ePaper-3.97/ESP32-S3-ePaper-3.97-details-size.jpg); mechanical: [PDF/DXF/STEP zip](https://files.waveshare.com/wiki/ESP32-S3-ePaper-3.97/ESP32-S3-EPAPER-3.97.zip)
- inputs: BOOT button; PWR button; 3-way rotary/dial navigation switch (up, press, down); IMU QMI8658A (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header; MX1.25 RTC backup battery header

## Confidence

high - Schematic read: PMIC is UP1 = TG28 (X-Powers), not an AXP2101 part number; xiaozhi drives it with its Axp2101 class (net names AXP_SCL/SDA/IRQ), so it is register-compatible. Panel datasheet: Driver IC SSD1677, 800x480, 4 grey levels per Waveshare; panel maker not stated. One mic (MIC2 footprint) into ES8311; mic part unlabeled. Waveshare's product page swaps flash/PSRAM ('8MB Flash and 16MB PSRAM'); the N16R8 module and docs say 16 MB flash, 8 MB PSRAM.
