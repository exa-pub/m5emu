# LC-S3-WIFI 1.54-inch TFT

ESP32-S3 voice board with a 1.54" 240x240 TFT LCD (ST7789, SPI) and an ES8311 codec, known from
its xiaozhi code and README only; its
[pull request](https://github.com/78/xiaozhi-esp32/pull/2293) says it follows
genjutech-s3-1.54tft.

Emulated as `--device lc-s3-wifi-1.54tft` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the LED (as the WS2812 xiaozhi drives), BOOT and
volume keys, the charger's status on GPIO 38. Firmware: [firmware.toml](firmware.toml).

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

- [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lc-s3-wifi-1.54tft)

## Looks

- inputs: BOOT GPIO 0; volume up GPIO 40; volume down GPIO 39
- battery: voltage on ADC1 CH8, charge detect GPIO 38; capacity unknown

## Known discrepancies

- The board is taken to be on USB and charging (GPIO 38 high); the battery ADC and the relay LED
  on GPIO 17 are not modelled.
- Amplifier and microphone are not named; the maker and a product page are unknown.
- The looks are a guess; the memory sizes are xiaozhi's defaults (octal PSRAM and 16 MB flash,
  from sdkconfig.defaults.esp32s3 and the 16m partition table).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
