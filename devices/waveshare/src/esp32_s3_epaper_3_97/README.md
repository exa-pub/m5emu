# Waveshare ESP32-S3-e-Paper-3.97

Emulated as `esp32-s3-epaper-3.97`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

The PMIC is an X-Powers TG28; xiaozhi drives it with its Axp2101 class (the nets are named
AXP_SCL/SDA/IRQ), so it is register-compatible. The glass's first gate line is at the bottom: both
firmwares write the RAM with Y counting down from row 479 (data entry 01h) with the gate scan not
reversed (01h TB = 0), as LovyanGFX's driver for this panel explains ("Gates are reversed on this
panel", `Panel_SSD1677.inl` L285-312). The model shows the rows the other way round, so the
factory launcher (portrait) and xiaozhi (landscape) both read correctly.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
  (Waveshare's product page swaps them; the module and the docs say this)
- Display: 3.97" 800x480 e-paper (SSD1677, SPI), 4 grey levels; panel maker not stated
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (part unlabeled); duplex full, echo reference
  codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [SSD1677](../../../../crates/chips/src/display/ssd1677) | SPI |
| power | [TG28](../../../../crates/chips/src/power/tg28) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: TF-07F (microSD (TF) slot)

## Links

- product: https://www.waveshare.com/esp32-s3-epaper-3.97.htm
- wiki: https://docs.waveshare.com/ESP32-S3-ePaper-3.97
- schematic: https://files.waveshare.com/wiki/ESP32-S3-ePaper-3.97/ESP32-S3_e-Paper-3.97-schematic.pdf
- datasheet: https://files.waveshare.com/wiki/3.97inch_e-Paper_HAT%2B/3.97inch_e-Paper.pdf
- datasheet: https://files.waveshare.com/wiki/common/TG28_Datasheet_V1.0_en.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-ePaper-3.97)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-epaper-3.97)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-ePaper-3.97/Resources-And-Documents)

## Looks

- bare board 99.5 x 60.0 mm, R2 corners, active area 86.40 x 51.84 mm; rotary dial on the top
  edge, buttons on the bottom edge; [dimensions](https://www.waveshare.com/img/devkit/LCD/ESP32-S3-ePaper-3.97/ESP32-S3-ePaper-3.97-details-size.jpg);
  mechanical: [PDF/DXF/STEP zip](https://files.waveshare.com/wiki/ESP32-S3-ePaper-3.97/ESP32-S3-EPAPER-3.97.zip)
- inputs: BOOT button; PWR button; 3-way rotary/dial navigation switch (up, press, down); IMU
  QMI8658A (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header; MX1.25 RTC backup battery header

## Known discrepancies

- The TG28 is modelled as an AXP2101.
- The QMI8658 is put at 0x6B; 0x6A and 0x6B both appear in the sources.
- Not modelled: the microSD card (SDMMC) and the LEDs.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden (recorded here); they reached 5 of 5 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
