# Waveshare ESP32-C6-Touch-AMOLED-1.8

Emulated as `esp32-c6-touch-amoled-1.8` (V1: SH8601, FT3168) and `esp32-c6-touch-amoled-1.8-v2`
(V2: CO5300, CST820). Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

V1 and V2 are the same board (Rev1.1 schematic, same pins); only the panel module (display and
touch IC, on the FPC) differs. Software tells them apart by the touch address (V2 0x15, V1 0x38);
no physical marking is documented.

## Common to all variants

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (part unlabeled); duplex full, echo reference
  codec-internal

## Variants

### V2 (CO5300)

- Display: 1.8" 368x448 AMOLED (CO5300, QSPI); touch CST820 (Hynitron)

### V1 (SH8601)

- Display: 1.8" 368x448 AMOLED (SH8601, QSPI); touch FT3168 / FT6146 (FocalTech, FT5x06 family)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI | V2 |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C | V2 |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |  |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| touch (alt) | [CST816](../../../../crates/chips/src/touch/cst816) | I2C | V2 |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |  |
| display | [SH8601](../../../../crates/chips/src/display/sh8601) | QSPI | V1 |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C | V1 |
| touch (alt) | [FT6146](../../../../crates/chips/src/touch/ft6146) | I2C | V1 |
| touch (alt) | [FT5x06](../../../../crates/chips/src/touch/ft5x06) | I2C | V1 |

Other parts: XM25QH128DHIQT (16 MB SPI flash)

## Links

- product: https://www.waveshare.com/esp32-c6-touch-amoled-1.8.htm
- wiki: https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.8
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-1.8/ESP32-C6-Touch-AMOLED-1.8-Schematic.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-C6-Touch-AMOLED-1.8/ESP32-C6-Touch-AMOLED-1.8-schematic.pdf.pdf
- firmware: [Waveshare demos (ESP-IDF; Arduino V1 and V2 sets)](https://github.com/waveshareteam/ESP32-C6-Touch-AMOLED-1.8)
- firmware: [ESP-IDF BSP waveshare/esp32_c6_touch_amoled_1_8 (detects V1/V2 by touch address)](https://components.espressif.com/components/waveshare/esp32_c6_touch_amoled_1_8)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-1.8-v2)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-touch-amoled-1.8)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.8/Resources-And-Documents), [docs.waveshare.com](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.8/FAQ)

## Looks

- black watch-style case 37.6 x 45.2 x 15.0 mm, visible 28.70 x 34.94 mm; right edge: BOOT
  (top), USB-C, PWR (bottom) per the back label; left edge: microSD slot, speaker slit, mic hole
  (estimate from the photo); back: 4 screws on 27.6 x 27.6 mm;
  [dimensions](https://docs.waveshare.com/ESP32-C6-Touch-AMOLED-1.8#dimensions)
- inputs: BOOT button (GPIO9); PWR button (AXP2101 PWRON); capacitive touch (V2: CST820 at I2C
  0x15, driven by the CST816S driver; V1: FT3168/FT6146 at 0x38); IMU QMI8658 (QMI8658A on V1)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Known discrepancies

- The factory image is built for V1 only (SH8601 and FT5x06 drivers): on V2 its touch set-up gets
  no answer at 0x38 and aborts, as it would on that board.
- The factory image sets the brightness (a polling SPI transaction) while the LVGL task may start
  a flush on the same SPI device, without a lock; IDF refuses that, so whether a frame is drawn
  depends on timing. On the board, as in the model, they miss each other.
- That EXIO3 reads the PWR key, the AXP2101's start-up programming (ALDO1 on) and the QMI8658's
  address are guesses.
- The V3 board (PCB V1.2: reworked AXP2101 and button circuit, the SD on the QSPI's GPIO0-2,
  other pins) is not modelled; xiaozhi has no separate V3 config.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden (recorded here); they reached 7 of 11 modelled parts, not ns4150b, pcf85063a, qmi8658, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 3 guesses marked in the code.
