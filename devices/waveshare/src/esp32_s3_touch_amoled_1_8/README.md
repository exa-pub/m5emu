# Waveshare ESP32-S3-Touch-AMOLED-1.8

Emulated as `esp32-s3-touch-amoled-1.8-v2` (CO5300, CST820) and `esp32-s3-touch-amoled-1.8`
(V1: SH8601, FT3168). Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

Only the panel module differs between V1 and V2; the pins are the same and one schematic covers
both (no V2 schematic is published). The label on the back tells them apart. V2 needs a 16-pixel
column offset (xiaozhi `DISPLAY_OFFSET_X 16`, Arduino_CO5300's column offset); xiaozhi drives the
CST820 with its cst816s driver and the FT3168 with ft5x06.

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal;
  mic and speaker parts unlabeled

## Variants

### V2 (CO5300)

- Display: 1.8" 368x448 AMOLED (CO5300, QSPI); touch CST820 (Hynitron)

### V1 (SH8601)

- Display: 1.8" 368x448 AMOLED (SH8601, QSPI); touch FT3168 (FocalTech)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI | V2 |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C | V2 |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |  |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |  |
| display | [SH8601](../../../../crates/chips/src/display/sh8601) | QSPI | V1 |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C | V1 |

Other parts: W25Q128JVSIQ (16 MB SPI flash); TF card slot (SD over SPI)

## Links

- product: https://www.waveshare.com/esp32-s3-touch-amoled-1.8.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.8
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.8
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-1.8/ESP32-S3-Touch-AMOLED-1.8.pdf
- datasheet: https://files.waveshare.com/wiki/common/SH8601A0_DataSheet_Preliminary_V0.0_UCS_191107_1_.pdf
- datasheet: https://files.waveshare.com/wiki/common/FT3168.pdf
- firmware: [Waveshare demos (examples/arduino-v2 for V2)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-1.8)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_1_8](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_1_8)
- firmware: [esp-brookesia board](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/waveshare)
- firmware: xiaozhi config [V2](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.8-v2), [V1](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-1.8)

## Looks

- black watch-style case 37.6 x 45.2 x 15.0 mm, visible 28.70 x 34.94 mm; right edge: BOOT
  (top), USB-C, PWR (bottom) per the back label; left edge: microSD slot, speaker slit, mic hole
  (estimate from the photo); [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.8#dimensions)
- inputs (both): BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU
  QMI8658C (QST)
- battery (both): MX1.25 2-pin 3.7 V Li-po header (PH1.25 on schematic), RTC backup battery pads

## Known discrepancies

- Which of the TCA9554's EXIO0..2 resets what is not documented (xiaozhi pulses all three; EXIO1
  is taken for the AMOLED, EXIO2 for the touch panel), and EXIO4 is taken to be the PWR key as on
  the AMOLED-1.75.
- The AXP2101's start-up programming is a guess.
- The microSD card in SDMMC mode is not modelled.
- The places of the keys and ports are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden (recorded here); they reached 9 of 10 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
