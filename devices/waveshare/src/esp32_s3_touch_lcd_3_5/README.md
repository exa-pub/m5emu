# Waveshare ESP32-S3-Touch-LCD-3.5 / 3.5B

Emulated as `esp32-s3-touch-lcd-3.5` (ST7796, FT6336) and `esp32-s3-touch-lcd-3.5b` (AXS15231B).
Parts on pins and wiring: [mod.rs](mod.rs); description and looks: [device.toml](device.toml);
official firmware: [firmware.toml](firmware.toml).

The 3.5B is a different product from the 3.5: a QSPI AXS15231B with integrated touch instead of
an SPI ST7796 and an FT6336, with the same audio, PMIC and camera. The old and new schematics of
each differ only in protection, filtering, RF and power details and run the same firmware.

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (part unlabeled); duplex full, echo reference
  codec-internal
- Camera: OV5640 (in the -C kit with case); OV2640 also supported

## Variants

### 3.5 (ST7796)

- Display: 3.5" 320x480 IPS LCD (ST7796, SPI); touch FT6336 (FocalTech, on the panel FPC);
  xiaozhi drives the panel with the esp_lcd ST7789 driver and ST7796 init commands, the touch
  with ft5x06

### 3.5B (AXS15231B)

- Display: 3.5" 320x480 IPS LCD (AXS15231B, QSPI); touch AXS15231B (integrated)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI | 3.5 |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C | 3.5 |
| camera | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |  |
| camera (alt) | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |  |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |  |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |  |
| display | [AXS15231B](../../../../crates/chips/src/display/axs15231b) | QSPI | 3.5B |
| touch | [AXS15231B (integrated touch)](../../../../crates/chips/src/display/axs15231b) |  | 3.5B |

Other parts: W25Q128JVSIQ (V1) / XM25QH128DHIQT (V2) (16 MB SPI flash); DVP camera connector
(24-pin 0.5 mm); TF card slot

## Links

- product: https://www.waveshare.com/esp32-s3-touch-lcd-3.5.htm
- product: https://www.waveshare.com/esp32-s3-touch-lcd-3.5b.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.5
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.5B
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.5/ESP32-S3-Touch-LCD-3.5-Schematic.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.5/ESP32-S3-Touch-LCD-3.5_Rev2.0.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.5B/ESP32-S3-Touch-LCD-3.5B-Schematic.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-3.5B/ESP32-S3-Touch-LCD-3.5B_V2.0.pdf
- firmware: Waveshare demos [3.5](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.5), [3.5B](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.5B)
- firmware: xiaozhi config [3.5](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.5), [3.5B](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-3.5b)
- firmware: [ESPHome (RealDeco, community; which 3.5 variant unverified)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/Waveshare-3.5.yaml)

## Looks

- bare: 92.44 x 61.00 x 11.5 mm, visible 73.44 x 48.96 mm, PWR/RESET/BOOT top, USB-C left; "-C"
  case: black 95.11 x 63.67 x 14.10 mm, buttons and microSD bottom, USB-C right, camera and 2x20
  header on the back; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.5#dimensions), [3.5B](https://docs.waveshare.com/ESP32-S3-Touch-LCD-3.5B#dimensions)
- mechanical: [3.5-C PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.5/blob/main/hardware/mechanical/ESP32-S3-Touch-LCD-3.5-C.pdf), [3.5B-C PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-3.5B/blob/main/hardware/mechanical/ESP32-S3-Touch-LCD-3.5B-C.pdf)
- inputs (both): BOOT button; PWR button (AXP2101 PWRON); RESET button; capacitive touch; IMU
  QMI8658 (QST)
- battery (both): MX1.25 2-pin 3.7 V Li-po header; SH1.0 RTC battery header

## Known discrepancies

- The camera of the -C kits and the microSD card (SDMMC) are not modelled (the images report both
  missing).
- The AXP2101's start-up programming (ALDO1 on) is a guess.
- The 3.5's glass is taken to be mirrored in X (the factory image draws with MADCTL 48h), as on
  Waveshare's C5 and P4 3.5" boards.
- The places of the keys and ports are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 4 with a golden (recorded here); they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
