# M5Stack Cardputer Adv

`cardputer`, the M5Stack Cardputer (v1): an ESP32-S3 device with a 1.14" 240x135 TFT LCD (ST7789V2,
SPI); audio: NS4168 and a PDM microphone. `cardputer-adv`, the Cardputer-Adv: the same body with
the keyboard on a TCA8418, an ES8311 with an NS4150B and a BMI270. 2 variants below.

- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from xiaozhi's board and M5GFX's Cardputer data)

Emulated: the Cardputer with its 56-key keyboard on the 74HC138. UIFlow2 v2.5.5 boots to its
screen; xiaozhi v2.6.0 boots to WiFi configuration and plays its prompt through the NS4168; the
User Demo v1.1 detects a Cardputer (by the IR driver holding G44 low) and starts its launcher on
a key press (M5GFX sends a frame's canvas as one GDMA chain over several SPI transactions). The Cardputer-Adv: its User Demo v0.3 detects the board by the pull-ups of its I2C
bus, reads the keyboard through the TCA8418 and clicks each key through the ES8311.

## Common to all variants

- Display: 1.14" 240x135 TFT LCD (ST7789V2, SPI)

## Variants

### M5Stack Cardputer Adv

- SoC: ESP32-S3, in M5Stamp-S3A (ESP32-S3FN8), 2 cores at 240 MHz; 8 MB flash, no PSRAM
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal

### M5Stack Cardputer

- SoC: ESP32-S3, in M5Stamp-S3 (ESP32-S3FN8); Cardputer v1.1 uses Stamp-S3A, also ESP32-S3FN8, 2 cores at 240 MHz; 8 MB flash, no PSRAM
- Audio: NS4168; mics: 1 x SPM1423HM4H-B; duplex half, echo reference none

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S | M5Stack Cardputer Adv |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | M5Stack Cardputer Adv |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog | M5Stack Cardputer Adv |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |  |
| power | [TP4057](../../../../crates/chips/src/power/tp4057) | none |  |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C | M5Stack Cardputer Adv |
| amp | [NS4168](../../../../crates/chips/src/audio/ns4168) | I2S | M5Stack Cardputer |
| mic | [SPM1423HM4H-B](../../../../crates/chips/src/audio/spm1423) | PDM | M5Stack Cardputer |

Other parts: microSD slot (storage (SPI)); WS2812 (RGB LED on Stamp-S3)

## Links

- product: https://docs.m5stack.com/en/core/Cardputer-Adv
- product: https://docs.m5stack.com/en/core/Cardputer
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1178/Sch_M5CardputerAdv_v1.0_2025_06_20_17_19_58.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1150/Sch_StampS3_v0.3.3.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/481/Sch_M5Cardputer.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/522/Sch_M5StampS3_v0.2.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/SPM1423HM4H-B_datasheet_en.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/NS4168_CN_datasheet.pdf
- firmware: [xiaozhi m5stack/cardputer-adv](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/cardputer-adv)
- firmware: [M5Unified / M5GFX (board_M5CardputerADV)](https://github.com/m5stack/M5Unified)
- firmware: [xiaozhi m5stack/cardputer](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/cardputer)
- firmware: [M5Cardputer-UserDemo (factory)](https://github.com/m5stack/M5Cardputer-UserDemo)
- sources: [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-cardputer-adv-version-esp32-s3), [shop.m5stack.com](https://shop.m5stack.com/products/m5stack-cardputer-kit-w-m5stamps3)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- Cardputer 84.0 x 54.0 x 19.7 mm, 92.3 g; Cardputer-Adv 84.0 x 54.0 x 19.6 mm, 81.0 g ([docs](https://docs.m5stack.com/en/core/Cardputer-Adv))
- 1.14" 240x135 screen above a 56-key keyboard; Adv adds a 3.5 mm jack and EXT 2.54-14P header next to HY2.0-4P
- 3D models: [Cardputer STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K132_Cardputer/Structures), [v1.1 STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K132-V11_Cardputer_v1.1/Structures), [Adv STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/K132-Adv_Cardputer-Adv/Structures)
- M5Stack Cardputer Adv: inputs: keyboard: TCA8418RTWR (Texas Instruments) - 56 keys (4x14), I2C 0x34; imu: BMI270 (Bosch Sensortec) - 6-axis, I2C 0x68; ir: IR emitter only (G44); button: BOOT/user button, power switch
- M5Stack Cardputer Adv: battery: 1500 mAh Li-ion (1750 mAh before 2026-07-13)
- M5Stack Cardputer: inputs: keyboard: 74HC138 decoder + GPIO matrix - 56 keys (4x14); button: BOOT/user button (G0), reset; ir: IR emitter only (G44)
- M5Stack Cardputer: battery: 120 mAh internal + 1400 mAh in base

## Confidence

M5Stack Cardputer Adv: high - ES8311, NS4150B, MSM381A3729H9BPC, TCA8418RTWR, BMI270, TP4057 on the schematic; ESP32-S3FN8 on the Stamp-S3A schematic. Amp wattage not stated.; M5Stack Cardputer: high - Parts confirmed on the Cardputer schematic (SPM1423HM4H-B, NS4168, TP4057) and Stamp-S3 schematic (ESP32-S3FN8). Shared GPIO43 confirmed by schematic net + xiaozhi README. Amp wattage and v1.1 (Stamp-S3A) differences beyond the module not verified.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 6 with a golden recorded from the emulator; they reached 5 of 9 modelled parts, not ns4150b, sdcard, sk6812, spm1423 ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
