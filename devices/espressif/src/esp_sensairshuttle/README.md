# Espressif ESP-SensairShuttle

ESP32-C5 board with a 1.83" 240x284 TFT LCD (ST7789P3, SPI) display; audio: NS4150B.

Research records: `espressif-esp-sensairshuttle` (fit poor). Emulated as `--device esp-sensairshuttle` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789P3, the CST816D touch panel, the BOOT key and the speaker's enable. Proven with xiaozhi
v2.6.0: it starts its Wi-Fi setup access point, and a touch starts the audio test. Its screen
stays black: the emote engine rejects the layout in the image's own assets ("Invalid layout
item: missing required fields") and draws nothing — the firmware's, as far as m5emu can tell.

Known discrepancies: the glass's place in the RAM is xiaozhi's gap and its mounting is not
checked against a picture; the backlight is taken as always lit; the microphone (the C5's ADC in
continuous mode) and the PDM speaker are not modelled; the BMI270, the BMM350 and the WS2812
are left out; sizes and places are estimates.

## Summary

- SoC: ESP32-C5, in ESP32-C5-WROOM-1-N16R8, 1 cores at 240 MHz; 16 MB flash, 8 MB quad PSRAM
- Display: 1.83" 240x284 TFT LCD (ST7789P3, SPI); touch CST816T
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

Other parts: LMV321IDBVR (mic preamp); WS2812B (RGB LED); SAM8108 (power on/off)

## Links

- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c5/esp-sensairshuttle/user_guide_v1.0.html
- schematic: https://dl.espressif.com/AE/esp-dev-kits/SCH_SCH-ESP-SensairShuttle-MainBoard-V1_0_2025-12-16.pdf
- datasheet: https://dl.espressif.com/AE/esp-dev-kits/1.83-inch-LCD-P183B001-V4-CTP.pdf
- firmware: [ESP-SensairShuttle factory demo (esp-dev-kits)](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp-sensairshuttle)
- firmware: [xiaozhi board espressif/esp-sensairshuttle](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp-sensairshuttle)
- firmware: [ESP Board Manager esp_sensairshuttle](https://github.com/espressif/esp-board-manager/tree/main/esp_boards/esp_sensairshuttle)
- sources: [esp-dev-kits: esp-sensairshuttle/user_guide_v1.0.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp-sensairshuttle/user_guide_v1.0.rst)
- firmware: [Factory demo](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp-sensairshuttle/examples/factory_demo) (factory; no launchpad image found)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: touch: CST816T (Hynitron) - I2C 0x15; button: BOOT GPIO28, POWER (SAM8108); imu: BMI270 (Bosch Sensortec) - on ShuttleBoard-BMI270&BMM350 daughterboard; sensor: BMM350 (Bosch Sensortec) - magnetometer, daughterboard; sensor: BME690 (Bosch Sensortec) - gas/temp/humidity/pressure, ShuttleBoard-BME690
- battery: external 3.7 V Li-ion via HC-1.25-2P (not included per guide)

## Confidence

high - Module, LCD/touch ICs, sensors, amp, charger from the official guide and schematic. Mic and speaker are external and unspecified. Census hint 'ILI9341' is the driver used for the ST7789P3. Census lists no touch; xiaozhi drives CST816 touch.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 0 with a golden recorded from the emulator; they reached 2 of 4 modelled parts, not bmi270, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
