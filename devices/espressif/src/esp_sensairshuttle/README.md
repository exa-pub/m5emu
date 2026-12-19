# Espressif ESP-SensairShuttle

ESP32-C5 sensor development board with a 1.83" 240x284 TFT LCD (ST7789P3, SPI) and CST816 touch,
an NS4150B amplifier and Bosch sensor shuttle boards. The microphone and the speaker are external
and unspecified.

Emulated as `--device esp-sensairshuttle` ([mod.rs](mod.rs), [device.toml](device.toml)),
firmware in [firmware.toml](firmware.toml): the ST7789P3, the CST816D touch panel, the BOOT key
and the speaker's enable. xiaozhi drives the ST7789P3 with its ILI9341 driver.

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1-N16R8, 1 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: 1.83" 240x284 TFT LCD (ST7789P3, SPI); touch CST816T (Hynitron, I2C 0x15)
- Audio: NS4150B; mics: 1 x analog electret; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C5](../../../../crates/soc/esp32c5) |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [TP4057](../../../../crates/chips/src/power/tp4057) | none |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |
| imu | [BMM350](../../../../crates/chips/src/motion/bmm350) | I2C |

Other parts: LMV321IDBVR (mic preamp); WS2812B (RGB LED); SAM8108 (power on/off); the BMI270
and the BMM350 magnetometer sit on the ShuttleBoard-BMI270&BMM350, a BME690 (gas, temperature,
humidity, pressure) on the ShuttleBoard-BME690

## Links

- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c5/esp-sensairshuttle/user_guide_v1.0.html
  ([source](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp-sensairshuttle/user_guide_v1.0.rst))
- schematic: https://dl.espressif.com/AE/esp-dev-kits/SCH_SCH-ESP-SensairShuttle-MainBoard-V1_0_2025-12-16.pdf
- datasheet: https://dl.espressif.com/AE/esp-dev-kits/1.83-inch-LCD-P183B001-V4-CTP.pdf
- firmware: [esp-dev-kits examples](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp-sensairshuttle)
  with the [factory demo](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp-sensairshuttle/examples/factory_demo)
  (no launchpad image found),
  [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-sensairshuttle),
  [ESP Board Manager](https://github.com/espressif/esp-board-manager/tree/main/esp_boards/esp_sensairshuttle)

## Looks

- keys: BOOT (GPIO 28), POWER (SAM8108)
- battery: external 3.7 V Li-ion through an HC-1.25-2P connector (not included per the guide)

## Known discrepancies

- The glass's place in the RAM is xiaozhi's gap and its mounting is not checked against a
  picture.
- The backlight is taken as always lit.
- The microphone (the C5's ADC in continuous mode) and the PDM speaker are not modelled; the
  BMI270, the BMM350 and the WS2812 are left out.
- Sizes and places are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden (recorded here); they reached 2 of 4 modelled parts, not bmi270, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
