# Waveshare ESP32-S3-Touch-AMOLED-2.06

ESP32-S3 board with a 2.06" 410x502 AMOLED (CO5300, QSPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-amoled-2.06` (fit ideal). Emulated as `--device esp32-s3-touch-amoled-2.06` ([mod.rs](mod.rs), [device.toml](device.toml)). The factory image boots to its esp-brookesia launcher and opens its apps by touch; xiaozhi v2.6.0 boots to Wi-Fi configuration and plays its prompt through the ES8311 and the NS4150B. The factory Vibration app counts a held press and runs the motor (GPIO18 through Q1, from ALDO3). Open: the AXP2101's ALDO1, ALDO2 and ALDO3 are taken to start on at 3.3 V (the factory image never switches them, yet the AMOLED lights and its Vibration app drives only GPIO18); the TE output and the SD card in SDMMC mode are not modelled.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 32 MB flash, 8 MB octal PSRAM
- Display: 2.06" 410x502 AMOLED (CO5300, QSPI); touch FT3168 (FocalTech)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [FT3168](../../../../crates/chips/src/touch/ft3168) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: GD25Q256EYIGR (32 MB SPI flash); TF card slot (SD over SPI)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-touch-amoled-2.06.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-2.06
- wiki: https://www.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06/ESP32-S3-Touch-AMOLED-2.06.pdf
- pinout: https://files.waveshare.com/wiki/ESP32-S3-Touch-AMOLED-2.06/Esp32-s3-touch-amoled-2_06_dimensions.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.06)
- firmware: [ESP-IDF BSP waveshare/esp32_s3_touch_amoled_2_06](https://components.espressif.com/components/waveshare/esp32_s3_touch_amoled_2_06)
- firmware: [ESPHome community (RealDeco)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/ESP32-S3-Touch-AMOLED-2.06-Watch.yaml)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-amoled-2.06)

## Looks

- black watch case 42.0 x 50.8 x 12.9 mm (13.6 with buttons), visible 33.09 x 40.51 mm, R9.2 screen corners; right edge: BOOT (top), USB-C (middle), PWR (bottom) and two mic holes; 22 mm strap lugs, strap 250 mm; [dimensions](https://www.waveshare.com/img/devkit/ESP32-S3-Touch-AMOLED-2.06/ESP32-S3-Touch-AMOLED-2.06-details-size.jpg)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON); capacitive touch; IMU QMI8658C (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header

## Confidence

high - Schematic read (U1 ES8311, U2 ESP32-S3R8, U3 GD25Q256EYIGR, U4 NS4150B, U5 QMI8658C, U6 PCF85063ATL, U8 ES7210); same PDF in the GitHub repo (V1.0). Census hint SH8601 is only the xiaozhi driver choice (esp_lcd_sh8601, command-compatible); Waveshare docs, wiki and product page all name CO5300 + FT3168. No IO expander on this board. Product page says 'dual digital microphones', but the schematic shows two 4-pin MEMS mics biased from MICBIAS12 into ES7210 MIC1/MIC2 differential inputs (analog). Speaker spec not given.

## Known discrepancies

- Which AXP2101 outputs its factory programming starts is a guess made from the official firmware
  (ALDO1, ALDO2, the AMOLED's power enable, and ALDO3, the vibration motor's supply); an amplifier's
  enable is taken to be pulled low while its GPIO floats.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 3 with a golden (recorded here); they reached 7 of 9 modelled parts, not ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
