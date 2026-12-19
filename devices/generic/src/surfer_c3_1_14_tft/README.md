# Surfer C3 1.14-inch TFT

ESP32-C3 board with a 1.14" 240x135 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `surfer-c3-1.14tft` (fit poor). Emulated as `--device surfer-c3-1.14tft` ([mod.rs](mod.rs), [device.toml](device.toml)) on the
ESP32-C3: the ST7789 (135 x 240, drawn landscape), the ES8311, BOOT. Proven with xiaozhi v2.6.0
(`surfer-c3-1.14tft`): it boots to the Wi-Fi configuration screen and plays its prompt; BOOT
starts the audio test.

Known discrepancies: the battery on GPIO 2 is not modelled (it reads 0 V); the glass's place in
the ST7789's RAM is the usual 135 x 240 module's, inferred from xiaozhi's offsets; the board's
looks are estimates.

## Summary

- SoC: ESP32-C3, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.14" 240x135 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C3](../../../../crates/soc/esp32c3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/surfer-c3-1.14tft)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/914)

## Looks

- inputs: BOOT GPIO9
- battery: battery voltage on GPIO2 (ADC1 CH2), no charge-detect pin; capacity unknown

## Confidence

low - Code and README only. README: derived from the LCKFB 立创实战派 C3 board with a changed backlight pin and battery ADC; 16 MB flash. Maker and product page unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
