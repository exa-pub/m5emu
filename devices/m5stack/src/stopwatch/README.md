# M5Stack Stopwatch

ESP32-S3 board with a 1.75" 466x466 AMOLED (CO5300, QSPI) display; audio: ES8311 + AW8737A.

Research records: `m5stack-stopwatch` (fit ideal). Emulated as `--device stopwatch` ([mod.rs](mod.rs), [device.toml](device.toml)): the CO5300
AMOLED, the CST820B touch panel, the ES8311 with the AW8737A, the BMI270, the RX8130CE, the
M5PM1 and the M5IOE1 (a new model) through which the wiring powers and resets the panel, the
touch panel, the codec, the amplifier and the vibration motor; KEY A and KEY B. Proven with the
StopWatch User Demo V1.0 (its guide, then holding A and B opens the launcher) and with xiaozhi
v2.6.0 (Wi-Fi setup screen; KEY A starts the audio test).

Known discrepancies: the RX8130CE's and the BMI270's addresses are the parts' defaults; the
M5IOE1's power-on registers, UID and revision are guesses; the CH442E on the expansion port,
the battery and the power key are not modelled; places of keys and ports are estimates.

## Summary

- SoC: ESP32-S3, in chip on board: ESP32-S3R8 + W25Q128JVPIQ 16 MB flash, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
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

Other parts: CH442E (analog switch for ext GPIO); W25Q128JVPIQ (16 MB flash)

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
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 52.0 x 52.0 x 15.5 mm, 39.0 g; 1.75" round 466x466 AMOLED; 2 buttons + power; USB-C, HY2.0-4P ([docs](https://docs.m5stack.com/en/core/StopWatch))
- 3D model: [StopWatch STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C152_StopWatch/Structures)
- inputs: touch: CST820B (Hynitron) - I2C 0x15; button: KEYA, KEYB, power; imu: BMI270 (Bosch Sensortec) - 6-axis; BMM150 footprint marked NC on the schematic; other: vibration motor - PWM via M5IOE1
- battery: 450 mAh Li-ion

## Confidence

high - ES8311, AW8737A, LMA3729T381-0Y3S mic, BMI270, RX8130CE, W25Q128JVPIQ, LGS4056 on the schematic; schematic block label reads 'ESP32-S3-R8N8' while docs say ESP32-S3R8 + 16 MB (W25Q128 confirms 16 MB external flash). Mic maker unknown. Which chip implements M5PM1 is not stated (only one PY32L020 labelled, for M5IOE1). v1.0 units: pin labelled BAT is actually 5V IN. Merge fix-up: the schematic writes the mic as LMA3729T381-0Y3S; LCSC lists LMA3729T381-OY3S as LinkMems (same reading as Echo Pyramid/Chain Captain), so maker set to LinkMems.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 4 with a golden recorded from the emulator; they reached 7 of 8 modelled parts, not aw8737a ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
