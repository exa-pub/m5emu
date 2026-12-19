# Surfer C3 1.14-inch TFT

ESP32-C3 voice board with a 1.14" 240x135 TFT LCD (ST7789, SPI) and an ES8311 codec, known from
its xiaozhi code and README only. The README says it derives from the LCKFB 立创实战派 C3 board
with another backlight pin and a battery ADC; maker and product page are unknown.

Emulated as `--device surfer-c3-1.14tft` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789 (135 x 240, drawn landscape), the ES8311, BOOT. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C3, 1 core at 160 MHz; 16 MB flash (README), no PSRAM
- Display: 1.14" 240x135 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/surfer-c3-1.14tft)
  and its [pull request](https://github.com/78/xiaozhi-esp32/pull/914)

## Looks

- inputs: BOOT GPIO 9
- battery: voltage on GPIO 2 (ADC1 CH2), no charge-detect pin; capacity unknown

## Known discrepancies

- The battery on GPIO 2 is not modelled (it reads 0 V).
- The glass's place in the ST7789's RAM is the usual 135 x 240 module's, inferred from xiaozhi's
  offsets.
- The board's looks are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
