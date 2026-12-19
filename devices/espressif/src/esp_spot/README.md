# Espressif ESP-Spot (C5; Kconfig also lists Spot-S3)

ESP32-C5 voice puck without a display; audio: ES8311 + NS4150B. The hardware exists in S3
(ESP32-S3-WROOM-1-N16R8) and C5 versions, merged on one board in V1.3; xiaozhi's config.json
builds only `esp-spot-c5` (legacy name esp-spot), and this family describes the C5 build.

Emulated as `--device esp-spot` ([mod.rs](mod.rs), [device.toml](device.toml)): the ES8311 with
the NS4150B, the BMI270, the WS2812, the BOOT key and the KEY (active high), the MCU and
peripheral supply switches. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1-N8R8 (per xiaozhi's README; 8 MB flash per its
  config.json), 1 core at 240 MHz; 8 MB flash, 8 MB quad PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x ZTS6216
  ([LCSC](https://lcsc.com/product-detail/MEMS-Microphones_ZILLTEK-ZTS6216_C481302.html));
  duplex full, echo reference codec-internal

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
- board manager: https://docs.espressif.com/projects/esp-board-manager/en/latest/references/boards/esp32_c5_spot.html
  (its "dual ES8311" is one ES8311 declared as ADC and DAC device)
- firmware: [xiaozhi board espressif/esp-spot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-spot),
  [esp_friends_boards esp32_c5_spot](https://components.espressif.com/components/espressif/esp_friends_boards)

## Looks

- inputs: KEY (GPIO 5) and BOOT (GPIO 28); BMI270 (INT on GPIO 3); the S3 build has 5 touch
  channels, the C5 no touch sensor
- battery: LiPo 3.7 V 300 mAh (702025)

## Known discrepancies

- The codec and the IMU are taken to hang on the peripheral supply (GPIO 0) for their audio paths
  only.
- The battery's divider is not documented and not modelled.
- A 3-axis magnetometer is mentioned without a part number and left out.
- The charger and power ICs are unknown.
- The shell's size and places are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 2 of 3 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
