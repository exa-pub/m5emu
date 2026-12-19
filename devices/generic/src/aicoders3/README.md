# "AiCoderS3"

An ESP32-S3 board known only from one community ESPHome configuration (RealDeco's, in a
"testing" folder): a 240x296 TFT LCD (ST7789V, SPI), an ES8311 codec, a WS2812 and a battery
divider. Its pin map matches no upstream xiaozhi board or listing; product, maker and price are
unknown.

Emulated as `--device aicoders3` ([mod.rs](mod.rs), [device.toml](device.toml)): the 240 × 296
ST7789V (backlight on GPIO 13), the ES8311 with the speaker's enable on GPIO 9, BOOT, the WS2812
and the battery's divider. The configuration is published as source only;
[firmware.toml](firmware.toml) builds it at a pinned commit with ESPHome 2026.1.5, the last
release whose voice assistant keeps the timers in the map the configuration's lambdas read.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown (the YAML sets octal)
- Display: 240x296 TFT LCD (ST7789V, SPI)
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

Other parts: WS2812 (GPIO 48)

## Links

- [RealDeco xiaozhi-esphome AiCoderS3.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/testing/AiCoderS3.yaml)

## Looks

- inputs: main key GPIO 0
- battery: voltage ADC on GPIO 10

## Known discrepancies

- The glass's place in the ST7789V's RAM and its colours without INVON are what the
  configuration implies.
- The battery's divider (1:2) and the module (N16R8) are guesses; the flash size and the PSRAM
  come from the YAML, not a datasheet. The microphone and amplifier are unknown.
- The board's look is an estimate (no product, photo or drawing found).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
