# M5Stack StackChan (CoreS3 + Feetech SCS servo neck)

ESP32-S3 board with a 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08-07), SPI) display; audio: ES7210 + AW88298; camera: GC0308.

Research records: `m5stack-stackchan` (fit ideal). Emulated as `--device stackchan` ([mod.rs](mod.rs), [device.toml](device.toml)): the head
is the CoreS3 as `cores3` models it, the base's PY32 is the M5IOE1 model at 0x6F (servo power
on IO1, the 12 LEDs from its LED RAM, shown on the page). Proven with the StackChan User Demo
V1.6.2 (welcome screen; Start opens the servo test) and with xiaozhi v2.6.0 (it powers the
servos and shows its face on the Wi-Fi setup screen).

Known discrepancies: the SCS0009 servos and their serial bus are not modelled (the firmware
finds no neck), nor the Si12T touch zones, the IR parts, the NFC reader and the base's battery
and power path; the "StackChan Core" is taken to be a CoreS3 in every respect; the base's
looks are approximate.

Related: Same main unit as m5stack-core-s3 plus a servo base.

## Summary

- SoC: ESP32-S3, in chip on board: ESP32-S3 + external quad PSRAM (U7 'ESPSRAM') + W25Q128 16 MB flash, 2 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: 2.0" 320x240 IPS LCD (ILI9342C (ILI9342E from 2026-08-07), SPI); touch FT6336U (FocalTech)
- Audio: ES7210 + AW88298; mics: 2 x MSM381A3729H9BPC; duplex full, echo reference board-loopback (ES7210 MIC3 from the AW88298's speaker output, per the schematic; wired in the model)
- Camera: GC0308

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [AW88298](../../../../crates/chips/src/audio/aw88298) | I2C + I2S |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ILI9342C](../../../../crates/chips/src/display/ili9342c) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| power | [INA226](../../../../crates/chips/src/power/ina226) | I2C |
| ioexp | [AW9523B](../../../../crates/chips/src/io_expander/aw9523b) | I2C |
| rtc | [BM8563](../../../../crates/chips/src/rtc/bm8563) | I2C |
| sensor | [LTR-553ALS](../../../../crates/chips/src/sensor/ltr553) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu | [BMM150](../../../../crates/chips/src/motion/bmm150) | I2C |
| touch | [Si12T](../../../../crates/chips/src/touch/si12t) | I2C |

Other parts: W25Q128 (16 MB flash); microSD slot (storage (SPI)); PY32L020 (base IO expander MCU (I2C 0x6F/0x71); IO1 = servo power VM_EN); WS2812C x12 (RGB LEDs (base)); ST25R3916 (NFC reader (base, I2C 0x50))

## Links

- product: https://docs.m5stack.com/en/StackChan
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/490/Sch_M5_CoreS3_v1.0.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1205/SCH_Adapter.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1205/SCH_Power.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1205/SCH_Ring.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1205/SCH_Touch.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1205/SCS0009.pdf
- firmware: [xiaozhi m5stack/stackchan](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/stackchan)
- firmware: [m5stack/StackChan (factory firmware, app, server)](https://github.com/m5stack/StackChan)
- firmware: [StackChan-BSP (Arduino)](https://github.com/m5stack/StackChan-BSP)
- firmware: [M5Stack ESPHome stackchan-voice-assistant.factory.yaml](https://github.com/m5stack/esphome-yaml/blob/main/examples/voice-assistant/stackchan-voice-assistant.factory.yaml)
- sources: [shop.m5stack.com](https://shop.m5stack.com/products/stackchan-core-esp32-s3)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 61.5 x 70.5 x 54.0 mm, 187.2 g; CoreS3-style head with 2.0" 320x240 screen and GC0308 camera ([docs](https://docs.m5stack.com/en/StackChan))
- 3D models: [StackChan STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K151_StackChan/Structures) (body, base, servo parts, light guides)
- inputs: touch: FT6336U (FocalTech) - capacitive touch panel; imu: BMI270 (Bosch Sensortec) - 6-axis; imu: BMM150 (Bosch Sensortec) - 3-axis magnetometer; sensor: LTR-553ALS-WA (Lite-On) - proximity and ambient light; button: power and reset buttons; no user button; touch: Si12T - 3-zone touch on top of the base (I2C 0x68); ir: IRM-56384 receiver + IR LED - IR TX G5, RX G10 (base); other: SCS0009 x2 (Feetech) - serial-bus feedback servos (pan 360 continuous, tilt 90); TX G6 / RX G7, 1 Mbaud per xiaozhi
- battery: 550 mAh in the base; host battery not stated for StackChan Core

## Confidence

medium - Host = CoreS3-class 'StackChan Core' (C156, 16 MB/8 MB per shop); docs say the StackChan app rejects plain CoreS3, so the Core may differ in firmware or a detail not documented. Base parts from the M5 docs page; TPS61088, INA226, ST25R3916, IRM-56384 seen in base schematic text; PY32L020 and Si12T from docs only (Ring board schematic has no text layer). Host battery capacity not stated for StackChan.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden recorded from the emulator; they reached 11 of 14 modelled parts, not bmm150, ina226, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
