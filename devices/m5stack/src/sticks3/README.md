# M5Stack StickS3

`sticks3`, an ESP32-S3 device with a 1.14" 135x240 IPS LCD (ST7789P3, SPI; xiaozhi's README says
CO5300, but its code drives an ST7789); audio: ES8311 + AW8737A, which the M5PM1's G3 enables.
The M5PM1 is a PY32L020 running M5Stack's PMIC firmware.

- Product page: <https://docs.m5stack.com/en/core/StickS3>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from xiaozhi's board and the schematic)

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 1.14" 135x240 IPS LCD (ST7789P3, SPI)
- Audio: ES8311 + AW8737A; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [AW8737A](../../../../crates/chips/src/audio/aw8737a) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| power | [M5PM1](../../../../crates/chips/src/power/m5pm1) | I2C |
| power | [LGS4056](../../../../crates/chips/src/power/lgs4056) | none |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: AW32901 (USB input OVP)

## Links

- product: https://docs.m5stack.com/en/core/StickS3
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/K150_Stick_S3_PRJ_V0.6_20251111_2025_11_17_16_10_24.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/M5PM1_Datasheet_EN.pdf
- firmware: [xiaozhi m5stack/stick-s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/stick-s3)
- firmware: [M5Unified / M5GFX (board_M5StickS3)](https://github.com/m5stack/M5Unified)

## Looks

- size 48.0 x 24.0 x 15.0 mm, 20.0 g; USB-C ([docs](https://docs.m5stack.com/en/core/StickS3)); 3D
  model: [StickS3 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K150_StickS3/Structures)
- inputs: KEY1 G11, KEY2 G12, power key via the M5PM1; BMI270, its interrupt to the M5PM1; IR LED
  (TX G46) and VSOP38338 receiver (RX G42)
- battery: 250 mAh Li-ion

## Known discrepancies

- The LCD and audio supply (PM1 G2) is taken as on until firmware drives G2 low.
- The M5PM1 is a stub; its power key is not modelled.
- The looks are approximate.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 4 with a golden (recorded here); they reached 4 of 5 modelled parts, not aw8737a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
