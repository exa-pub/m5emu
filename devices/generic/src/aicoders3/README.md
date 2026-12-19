# "AiCoderS3"

ESP32-S3 board with a 240x296 TFT LCD (ST7789V, SPI) display; audio: ES8311.

Research records: `generic-aicoders3` (fit good). Emulated as `--device aicoders3` ([mod.rs](mod.rs), [device.toml](device.toml)): the
240 × 296 ST7789V (backlight on GPIO 13), the ES8311 with the speaker's enable on GPIO 9, BOOT, the
WS2812 and the battery's divider. Its only firmware is RealDeco's community ESPHome configuration,
published as source; proven with ESPHome's build of it at a pinned commit (`scripts/esphome/build.sh`
with ESPHome 2026.1.5, the last release whose voice assistant keeps the timers in the map the
configuration's lambdas read; the `build` entry in [firmware.toml](firmware.toml)): it joins the
M5EMU access point and shows its idle illustration.

Known discrepancies: the glass's place in the ST7789V's RAM and its colours without INVON are what
the configuration implies; the battery's divider (1:2) and the module (N16R8) are guesses; the
board's look is an estimate (no product, photo or drawing found).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 240x296 TFT LCD (ST7789V, SPI)
- Audio: ES8311; mics: 1 x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

Other parts: WS2812 (RGB LED GPIO48)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [RealDeco xiaozhi-esphome AiCoderS3 (testing)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/testing/AiCoderS3.yaml)

## Looks (from the research only)

- inputs: Main button GPIO0
- battery: battery voltage ADC GPIO10

## Confidence

low - Only one community ESPHome YAML in a 'testing' folder. The pin map matches no upstream xiaozhi board or listing we found; flash 16 MB and octal PSRAM come from the YAML, not a datasheet. Product, maker, mic, amp and price unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
