# Espressif ESP-Spot (C5; Kconfig also lists Spot-S3)

ESP32-C5 board without a display; audio: ES8311 + NS4150B.

Research records: `espressif-esp-spot` (fit poor). Emulated as `--device esp-spot` (the C5 build; [mod.rs](mod.rs), [device.toml](device.toml)):
the ES8311 with the NS4150B, the BMI270, the WS2812, the BOOT key and the KEY (active high), the
MCU and peripheral supply switches. Proven with xiaozhi v2.6.0 (`espressif-esp-spot-c5`): it
boots to its Wi-Fi setup access point and the KEY starts the audio test. Bringing it up gave the
C5 model its RMT (the WS2812) and its SAR ADC (the battery's voltage), both the C6's.

Known discrepancies: the codec and the IMU are taken to hang on the peripheral supply (GPIO 0)
for their audio paths only; the battery's divider is not documented and not modelled; the
magnetometer without a part number is left out; the shell's size and places are estimates.

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1-N8R8, 1 cores at 240 MHz; 8 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [ZTS6216](../../../../crates/chips/src/audio/zts6216) | analog |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: WS2812 (RGB status LED)

## Links

- product: https://oshwhub.com/esp-college/esp-spot
- firmware: [xiaozhi board espressif/esp-spot (build esp-spot-c5)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-spot)
- firmware: [esp_friends_boards esp32_c5_spot](https://components.espressif.com/components/espressif/esp_friends_boards)
- sources: [docs.espressif.com](https://docs.espressif.com/projects/esp-board-manager/en/latest/references/boards/esp32_c5_spot.html), [lcsc.com](https://lcsc.com/product-detail/MEMS-Microphones_ZILLTEK-ZTS6216_C481302.html)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: button: KEY (C5 GPIO5) and BOOT (C5 GPIO28); imu: BMI270 (Bosch Sensortec) - INT C5 GPIO3; a 3-axis magnetometer is mentioned without part number; touch: ESP32-S3 touch pads (Espressif) - S3 build only (5 touch channels); ESP32-C5 has no touch sensor
- battery: LiPo 3.7 V 300 mAh (702025)

## Confidence

medium - Census variant name 'Spot-S3' is a mislabel: config.json builds only esp-spot-c5 (legacy name esp-spot); this entry describes the C5 build. Hardware exists in both S3 (ESP32-S3-WROOM-1-N16R8) and C5 versions; V1.3 merges both on one board. C5 module code from the xiaozhi README (C5-WROOM-1-N8R8), flash 8 MB from config.json. Parts from oshwhub text/BOM; schematic not read. Charger/power ICs, magnetometer part unknown. 'Dual ES8311' in the board-manager doc is one ES8311 declared as ADC and DAC devices.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
