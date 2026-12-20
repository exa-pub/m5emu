# Minsi K08 Dual Network (敏思科技)

A K08 'transparent mecha' speaker retrofitted with an ESP32-S3, a 240x240 TFT LCD (ST7789, SPI)
and an ML307R 4G module beside Wi-Fi; audio: INMP441 and MAX98357.

Emulated as `--device minsi-k08-dual` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
(no chip select), the INMP441 and MAX98357 on I2S, the WS2812, BOOT and volume keys, the
charger's status on GPIO 3. Firmware: [firmware.toml](firmware.toml); it starts on the 4G module,
and a double click of BOOT switches it to Wi-Fi.

## Summary

- SoC: ESP32-S3 N16R8 (the vendor README), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 240x240 TFT LCD (ST7789, SPI)
- Audio: MAX98357; mics: 1 x INMP441; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| amp | [MAX98357A](../../../../crates/chips/src/audio/max98357a) | I2S |
| mic | [INMP441](../../../../crates/chips/src/audio/inmp441) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- product: https://item.taobao.com/item.htm?id=889892765588
- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/minsi-k08-dual)

## Looks

- inputs: BOOT (GPIO 0); volume up (GPIO 47); volume down (GPIO 46)
- battery: a large battery (the README; capacity unknown); ADC1 CH0 voltage

## Known discrepancies

- The ML307R has no model.
- The glass's orientation (a quarter turn, source lines reversed) is inferred from xiaozhi's
  swap, mirror and offset settings.
- The board is taken to be on USB and charging (GPIO 3 high).
- The battery ADC and the lamp on GPIO 18 (which is also the microphone's data line in the board
  code) are not modelled.
- The looks are estimated (no photo); the battery's capacity and the speaker are unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 4 modelled parts, not inmp441, ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
