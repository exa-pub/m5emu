# GenjuTech ESP32-S3 1.54-inch TFT (亘具科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) and an ES8311 codec. Nothing about its
hardware is published: it is known from xiaozhi's board code only
([PR 576](https://github.com/78/xiaozhi-esp32/pull/576) has no hardware detail).

Emulated as `--device genjutech-s3-1.54tft` ([mod.rs](mod.rs), [device.toml](device.toml)),
firmware in [firmware.toml](firmware.toml): the ST7789, the ES8311 with its amplifier enable, the
WS2812, BOOT and volume keys, the charger's status on GPIO 16.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/genjutech-s3-1.54tft)

## Looks

- keys: BOOT (GPIO 0), volume up (GPIO 42), volume down (GPIO 41)
- battery: Li-ion (voltage on ADC2 CH4, charge detect GPIO 16); capacity unknown

## Known discrepancies

- The board is taken to be on USB and charging (GPIO 16 high); the battery ADC is not modelled.
- The amplifier, the microphone and the battery are unknown.
- The looks are a guess.
- Memory sizes are xiaozhi's ESP32-S3 defaults (octal PSRAM in `sdkconfig.defaults.esp32s3`, the
  16 MB partition table); no hardware source.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
