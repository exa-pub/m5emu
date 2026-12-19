# GenjuTech ESP32-S3 1.54-inch TFT (亘具科技)

ESP32-S3 board with a 1.54" 240x240 TFT LCD (ST7789, SPI) display; audio: ES8311.

Research records: `genjutech-s3-1.54tft` (fit good). Emulated as `--device genjutech-s3-1.54tft` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the WS2812, BOOT and volume keys, the charger's
status on GPIO 16. Proven with xiaozhi v2.6.0 (`genjutech-s3-1.54tft`): it boots to the Wi-Fi
configuration screen and plays its prompt; volume + raises the volume.

Known discrepancies: the board is taken to be on USB and charging (GPIO 16 high); the battery ADC
is not modelled; amplifier and microphone are not named; the looks are a guess (nothing about
the hardware is published), memory sizes are xiaozhi's defaults.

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

- firmware images to test with: [firmware.toml](firmware.toml)
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/genjutech-s3-1.54tft)
- sources: [github.com](https://github.com/78/xiaozhi-esp32/pull/576)

## Looks

- inputs: BOOT GPIO0; volume up GPIO42; volume down GPIO41
- battery: Li-ion (ADC2 CH4 voltage, charge-detect GPIO16); capacity unknown

## Confidence

low - Board code only (PR #576 has no hardware detail). PSRAM octal and 16 MB flash are only implied by the xiaozhi ESP32-S3 defaults (sdkconfig.defaults.esp32s3: SPIRAM_MODE_OCT; 16m partition table); no hardware source found. Amp part, mic part and battery unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden recorded from the emulator; they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
