# M5Stack Stopwatch

Emulated as `stopwatch`: the CO5300 AMOLED, the CST820B touch panel, the ES8311 with the AW8737A,
the BMI270, the RX8130CE, the M5PM1 and the M5IOE1, through which the wiring powers and resets the
panel, the touch panel, the codec, the amplifier and the vibration motor; KEY A and KEY B. Parts
on pins and wiring: [mod.rs](mod.rs); description and looks: [device.toml](device.toml); official
firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in chip on board: ESP32-S3R8 + W25Q128JVPIQ 16 MB flash, 2 cores at 240 MHz;
  16 MB flash, 8 MB octal PSRAM
- Display: 1.75" 466x466 AMOLED (CO5300, QSPI); touch CST820B (Hynitron)
- Audio: ES8311 + AW8737A; mics: 1 x LMA3729T381-OY3S; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [AW8737A](../../../../crates/chips/src/audio/aw8737a) | analog (GPIO enable) |
| mic | [LMA3729T381-OY3S](../../../../crates/chips/src/audio/lma3729t381_oy3s) | analog |
| display | [CO5300](../../../../crates/chips/src/display/co5300) | QSPI |
| touch | [CST820](../../../../crates/chips/src/touch/cst820) | I2C |
| power | [M5PM1](../../../../crates/chips/src/power/m5pm1) | I2C |
| power | [LGS4056](../../../../crates/chips/src/power/lgs4056) | none |
| ioexp | [M5IOE1](../../../../crates/chips/src/io_expander/m5ioe1) | I2C |
| rtc | [RX8130CE](../../../../crates/chips/src/rtc/rx8130ce) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: CH442E (analog switch for ext GPIO); W25Q128JVPIQ (16 MB flash). Which chip
implements the M5PM1 is not stated (the one PY32L020 labelled is the M5IOE1).

## Links

- product: https://docs.m5stack.com/en/core/StopWatch
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/C152-SCH_Stopwatch_PRJ_Main_VA_20251201_2026_04_24_17_46_22.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CO5300_Datasheet.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CST820B_datasheet.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/M5PM1_Datasheet_EN.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1210/IO_Expander_Datasheet_EN.pdf
- firmware: [xiaozhi m5stack/stopwatch](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/stopwatch)
- firmware: [M5StopWatch-UserDemo](https://github.com/m5stack/M5StopWatch-UserDemo)
- firmware: [esp-bsp m5stack_stopwatch](https://github.com/espressif/esp-bsp/tree/master/bsp/m5stack_stopwatch)
- firmware: [M5Unified / M5GFX (board_M5StopWatch)](https://github.com/m5stack/M5Unified)
- sources: [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-stopwatch-dev-kit-esp32-s3)

## Looks

- size 52.0 x 52.0 x 15.5 mm, 39.0 g; round screen; 2 buttons + power; USB-C, HY2.0-4P
  ([docs](https://docs.m5stack.com/en/core/StopWatch)); on v1.0 units the pin labelled BAT is
  5V IN
- 3D model: [StopWatch STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C152_StopWatch/Structures)
- inputs: touch at I2C 0x15; KEYA, KEYB, power; BMI270 (a BMM150 footprint is marked NC on the
  schematic); vibration motor driven by PWM through the M5IOE1
- battery: 450 mAh Li-ion

## Known discrepancies

- The RX8130CE's and the BMI270's addresses are the parts' defaults.
- The M5IOE1's power-on registers, UID and revision are guesses.
- The CH442E on the expansion port, the battery and the power key are not modelled.
- Places of keys and ports are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 4 with a golden (recorded here); they reached 7 of 8 modelled parts, not aw8737a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
