# Espressif ESP-Mosaico

ESP32-S31 board with a 2.16" 480x480 AMOLED (CO5300, QSPI) display; audio: ES8311 + NS4150B.

Research records: `espressif-esp-mosaico` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S31, in chip-on-board ESP32-S31NRV16 + GD25Q128EWIGR 16 MB NOR + GD5F1GM7UEYIGR 1 Gbit SPI NAND, 2 cores at 320 MHz; 16 MB flash, 16 MB octal PSRAM
- Display: 2.16" 480x480 AMOLED (CO5300, QSPI); touch CST9220
- Audio: ES8311 + NS4150B; mics: 1 x LMA2718B331-OE1; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S31](../../../../crates/soc/esp32s31) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [LMA2718B331-OE1](../../../../crates/chips/src/audio/lma2718b331_oe1) | analog |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST9220](../../../../crates/chips/src/touch/cst9220) | I2C |
| camera | [OV3640](../../../../crates/chips/src/camera/ov3640) | DVP |
| camera (alt) | [SC101IOT](../../../../crates/chips/src/camera/sc101iot) | DVP |
| power | [TP4057](../../../../crates/chips/src/power/tp4057) | none |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu | [BMM150](../../../../crates/chips/src/motion/bmm150) | I2C |

Other parts: GD25Q128EWIGR (16 MB SPI NOR flash); GD5F1GM7UEYIGR (1 Gbit SPI NAND (assets)); HUSB320 (USB Type-C CC controller); SAM8108 (power on/off controller)

## Links

- product: https://mosaico.ai/en
- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s31/esp-mosaico/user_guide.html
- schematic: https://dl.espressif.com/AE/Mosaico/SCH_SCH_ESP-Mosaico_CoreBoard_V1_2_1_2026-09-24.pdf
- schematic: https://dl.espressif.com/AE/Mosaico/SCH_SCH_ESP-Mosaico_BaseBoard_A_V1_2_1_2026-09-24.pdf
- datasheet: https://dl.espressif.com/AE/H0216F002AMT004-1%20V1%E8%A7%84%E6%A0%BC%E4%B9%A62.16%E5%AF%B8%20480X480%20QSPI%20MIPI%20%20AMOLED.pdf
- datasheet: https://documentation.espressif.com/esp32-s31_datasheet_en.pdf
- firmware: [ESP-Mosaico software (GitHub org)](https://github.com/esp-mosaico)
- firmware: [Online firmware update](https://mosaico.espressif.com/firmware-update/)
- firmware: [xiaozhi board espressif/esp-mosaico (v1.0 and v1.2)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-mosaico)
- firmware: [esp-brookesia boards esp_mosaico_v1_0 / v1_2](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif)
- sources: [esp-dev-kits: esp-mosaico/user_guide.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp-mosaico/user_guide.rst), [jlcpcb.com](https://jlcpcb.com/partdetail/LMA2718B331-OE1/C19267416), [esp32.co.uk](https://esp32.co.uk/espressif-esp-mosaico-esp32-s31-development-kit/)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: touch: CST9220 (Hynitron) - panel touch, INT GPIO6; button: AI button GPIO7, BOOT GPIO61, POWER (SAM8108); imu: BMI270 (Bosch Sensortec) - 6-axis, 0x69; sensor: BMM150 x2 (Bosch Sensortec) - magnetometers 0x11/0x12 (magnetic module detection); other: vibration motor - GPIO8
- battery: Li-ion 3.7 V 65 mAh

## Confidence

high - Parts from the official V1.2 user guide component table and confirmed in the CoreBoard schematic text. Revisions: V1.0 (Early Makers) vs V1.2 differ in LCD_RST/LCD_SCL swap, I2C bus pins (V1.0 GPIO0/1, V1.2 GPIO56/3 + separate external bus), codec power switch and status LED only on V1.0, charge-LED colours. Speaker spec and HUSB320/SAM8108/TP4057 makers not verified. Price varies by source.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 6 modelled parts, not bmi270, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
